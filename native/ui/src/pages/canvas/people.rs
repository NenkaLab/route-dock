//! The others on this canvas (app/src/controller/people.rs): a pointer with a name tag for each, and at the top left
//! a circle for each, in the same colour. The circles lie on one another until the pointer is on them.

use std::time::Duration;

use gpui::{
    Anchor, ClickEvent, Context, Hsla, IntoElement, MouseButton, MouseDownEvent, ParentElement, Role, SharedString,
    Styled, Window, deferred, div, prelude::*, px,
};
use routedock_core::i18n::tr;
use serde_json::{Value, json};
use web_time::Instant;

use super::{BlockMenu, CanvasPage, act};
use crate::{
    canvas::geom::P,
    theme::{ColorRoles, color::contrast_ratio, shape, typescale},
    ui::{StyledExt, chip::FilterChip, focus_ring, icon::Icon, menu::MenuEntry, motion},
};

const COLORS: [u32; 9] = [0x4f8ef7, 0xe8912d, 0x57ab5a, 0xe26ba5, 0x39c5bb, 0xb76de0, 0xd9b92f, 0xe5534b, 0x7c6cf2];
/// between two places told to the core
const EVERY: Duration = Duration::from_millis(50);
/// how fast a pointer drawn here gets to where it is (seconds to a third of the way left)
const GLIDE: f32 = 0.06;
/// how long one that left is still seen; a finger only comes to press, so its place stays a little
const FADE: f32 = 0.2;
const FADE_TOUCH: f32 = 0.9;
/// circles that show while they lie on one another
const SHOWN: usize = 5;
const CIRCLE: f32 = 32.0;
const OVERLAP: f32 = -12.0;
/// the lock on a circle, with its ring
const MARK: f32 = 18.0;
const POINTER: f32 = 24.0;

#[derive(Debug)]
struct Person {
    id: u64,
    name: String,
    pc: bool,
    held: bool,
    color: Hsla,
    /// where the pointer was last, and since when it is not there any more
    at: Option<P>,
    left: Option<Instant>,
    touch: bool,
    /// where it is drawn now
    shown: P,
}

impl Person {
    /// how much of its pointer is seen
    fn seen(&self) -> f32 {
        let over = if self.touch { FADE_TOUCH } else { FADE };
        match (self.at, self.left) {
            (None, _) => 0.0,
            (_, None) => 1.0,
            (_, Some(t)) => (1.0 - t.elapsed().as_secs_f32() / over).clamp(0.0, 1.0),
        }
    }

    fn on_color(&self) -> Hsla {
        let (dark, light) = (gpui::black(), gpui::white());
        if contrast_ratio(self.color, dark) > contrast_ratio(self.color, light) { dark } else { light }
    }
}

pub(super) struct People {
    others: Vec<Person>,
    /// this is the PC's window: it may hold them off and put them out
    may: bool,
    /// what the core was told last: whether the canvas is open here
    here: Option<bool>,
    /// this pointer's place and whether it is a finger, and what the core has of it
    want: (Option<P>, bool),
    told: (Option<P>, bool),
    waiting: bool,
    /// the pointer is on the window
    hovered: bool,
    follow: Option<u64>,
    open: bool,
    over: Option<u64>,
    stepped: Instant,
}

impl Default for People {
    fn default() -> Self {
        Self {
            others: vec![],
            may: false,
            here: None,
            want: (None, false),
            told: (None, false),
            waiting: false,
            hovered: false,
            follow: None,
            open: false,
            over: None,
            stepped: Instant::now(),
        }
    }
}

/// Whether a finger moves the pointer, and is on the screen now.
fn finger() -> (bool, bool) {
    #[cfg(target_family = "wasm")]
    return crate::web::finger();
    #[cfg(not(target_family = "wasm"))]
    (false, false)
}

impl CanvasPage {
    /// Whether the canvas is what this window shows: the others are told.
    pub fn be_here(&mut self, on: bool) {
        if self.people.here == Some(on) || !self.on_core() || !on && self.people.here.is_none() {
            return;
        }
        self.people.here = Some(on);
        if on {
            // (it may still have this window there, and then would not say who else is)
            self.send(json!({"cmd": "pointer", "canvas": false}));
            self.tell_pointer(self.people.want);
        } else {
            self.send(json!({"cmd": "pointer", "canvas": false}));
            (self.people.others, self.people.follow) = (vec![], None);
        }
    }

    /// The core starts over with this window: it may not know any more that the canvas is open.
    pub fn people_again(&mut self) {
        self.people.here = None;
        self.people.others.clear();
    }

    pub(super) fn pointer_out(&mut self, cx: &mut Context<Self>) {
        self.people.want.0 = None;
        self.tell_soon(cx);
    }

    /// Windows and Linux say that the pointer left the window only by this, not by an event.
    pub(super) fn hovered_window(&mut self, on: bool, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.people.hovered, on) && !on {
            self.pointer_out(cx);
        }
    }

    fn tell_pointer(&mut self, (at, touch): (Option<P>, bool)) {
        self.people.told = (at, touch);
        let at = at.map(|p| [p.0, p.1].map(|v| (f64::from(v) * 10.0).round() / 10.0));
        self.send(json!({"cmd": "pointer", "canvas": true, "at": at, "touch": touch}));
    }

    /// This pointer is at `s` (canvas pixels).
    pub(super) fn pointer_at(&mut self, s: P, cx: &mut Context<Self>) {
        let (w, h) = self.size();
        let inside = (0.0..w).contains(&s.0) && (0.0..h).contains(&s.1);
        let (touch, down) = finger();
        // (GPUI's pointer is taken away while a finger scrolls: web.rs, `unlit`)
        if touch && down && !inside {
            return;
        }
        self.people.want = (inside.then(|| self.view.to_world(s)), touch);
        self.tell_soon(cx);
    }

    fn tell_soon(&mut self, cx: &mut Context<Self>) {
        let p = &self.people;
        if p.waiting || p.want == p.told || p.others.is_empty() || p.here != Some(true) {
            return;
        }
        self.tell_pointer(self.people.want);
        self.people.waiting = true;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(EVERY).await;
            let _ = this.update(cx, |t, cx| {
                t.people.waiting = false;
                t.tell_soon(cx);
            });
        })
        .detach();
    }

    /// Who is here (ev "people").
    pub fn core_people(&mut self, v: &Value, cx: &mut Context<Self>) {
        if self.people.here != Some(true) {
            return;
        }
        let mut old = std::mem::take(&mut self.people.others);
        let list = v["list"].as_array().into_iter().flatten().filter(|p| p["id"] != v["me"]);
        self.people.others = list
            .filter_map(|p| {
                let id = p["id"].as_u64()?;
                let was = old.iter().position(|o| o.id == id).map(|i| old.swap_remove(i));
                let color = COLORS[p["color"].as_u64().unwrap_or(0) as usize % COLORS.len()];
                let pc = p["pc"] == true;
                let name = p["name"].as_str().filter(|n| !n.is_empty()).map(String::from);
                Some(Person {
                    id,
                    name: name.unwrap_or_else(|| if pc { "PC".into() } else { tr("Guest") }),
                    pc,
                    held: p["held"] == true,
                    color: gpui::rgb(color).into(),
                    at: was.as_ref().and_then(|w| w.at),
                    left: was.as_ref().and_then(|w| w.left),
                    touch: was.as_ref().is_some_and(|w| w.touch),
                    shown: was.as_ref().map_or((0.0, 0.0), |w| w.shown),
                })
            })
            .collect();
        self.people.may = v["may"] == true;
        let here = |id: &u64| self.people.others.iter().any(|p| p.id == *id);
        (self.people.follow, self.people.over) =
            (self.people.follow.filter(|id| here(id)), self.people.over.filter(|id| here(id)));
        if self.people.others.is_empty() {
            self.people.open = false;
        }
        // (nobody was there to be told where this pointer is)
        self.tell_soon(cx);
        cx.notify();
    }

    /// Somebody's pointer moved, or left (ev "pointer").
    pub fn core_pointer(&mut self, v: &Value, cx: &mut Context<Self>) {
        let Some(p) = self.people.others.iter_mut().find(|p| Some(p.id) == v["id"].as_u64()) else { return };
        let at = v["at"][0].as_f64().zip(v["at"][1].as_f64()).map(|(x, y)| (x as f32, y as f32));
        match at {
            Some(at) => {
                // (one that comes back is there at once)
                if p.at.is_none() || p.left.is_some() {
                    p.shown = at;
                }
                (p.at, p.left, p.touch) = (Some(at), None, v["touch"] == true);
            }
            None => p.left = p.left.or(Some(Instant::now())),
        }
        cx.notify();
    }

    /// Moves the pointers on by a frame, and the view with the one it follows. Whether any still moves.
    pub(super) fn step_people(&mut self, still: bool) -> bool {
        let dt = self.people.stepped.elapsed().as_secs_f32().min(0.1);
        self.people.stepped = Instant::now();
        let part = if still { 1.0 } else { 1.0 - (-dt / GLIDE).exp() };
        let near = 0.3 / self.view.zoom;
        let mut moving = false;
        for p in &mut self.people.others {
            let Some(at) = p.at else { continue };
            let by = (at.0 - p.shown.0, at.1 - p.shown.1);
            if by.0.abs() + by.1.abs() <= near {
                p.shown = at;
            } else {
                p.shown = (p.shown.0 + by.0 * part, p.shown.1 + by.1 * part);
                moving |= !still;
            }
            moving |= p.left.is_some() && p.seen() > 0.0;
        }
        let followed = self.people.others.iter().find(|p| Some(p.id) == self.people.follow && p.at.is_some());
        if let Some(at) = followed.map(|p| p.shown) {
            self.bring_to(at);
        }
        moving
    }

    fn bring_to(&mut self, (x, y): P) {
        self.center(&crate::canvas::geom::Rect::new(x, y, 0.0, 0.0));
    }

    /// The user moves the view: it follows nobody any more.
    pub(super) fn follow_none(&mut self) {
        self.people.follow = None;
    }

    fn follow(&mut self, id: u64) {
        self.people.follow = (self.people.follow != Some(id)).then_some(id);
    }

    fn go_to_person(&mut self, id: u64) {
        self.follow_none();
        if let Some(at) = self.people.others.iter().find(|p| p.id == id).and_then(|p| p.at) {
            self.bring_to(at);
        }
    }

    fn person_menu(&mut self, id: u64, at: gpui::Point<gpui::Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let entries = self.person_entries(id, cx);
        if !entries.is_empty() {
            self.show_menu(entries, at, Anchor::TopLeft, window, cx);
        }
    }

    fn person_entries(&self, id: u64, cx: &mut Context<Self>) -> Vec<MenuEntry> {
        let Some(p) = self.people.others.iter().find(|p| p.id == id) else { return vec![] };
        let page = cx.entity().downgrade();
        let item = |label: &str, icon: &'static str, f: Box<dyn Fn(&mut CanvasPage)>| {
            let run = act(page.clone(), move |p| {
                f(p);
                true
            });
            MenuEntry::item(tr(label), run).icon(icon)
        };
        let (nowhere, held) = (p.at.is_none(), p.held);
        let mut out = vec![
            MenuEntry::caption(p.name.clone()),
            item("Go to the pointer", "arrow_selector_tool", Box::new(move |p| p.go_to_person(id))).disabled(nowhere),
            item("Follow the pointer", "visibility", Box::new(move |p| p.follow(id)))
                .checked(self.people.follow == Some(id)),
        ];
        if self.people.may && !p.pc {
            let hold = json!({"cmd": "person_hold", "id": id, "on": !held});
            let put_out = json!({"cmd": "person_out", "id": id});
            out.extend([
                MenuEntry::Separator,
                item("Lock editing", "lock", Box::new(move |p| p.send(hold.clone()))).checked(held),
                item("Sign them out", "logout", Box::new(move |p| p.send(put_out.clone()))).danger(),
            ]);
        }
        out
    }

    /// The others' pointers, over the board.
    pub(super) fn pointers(&self, c: &ColorRoles) -> Vec<impl IntoElement + use<>> {
        let (w, h) = self.size();
        let edge = c.surface_container_lowest;
        let on_screen = |p: &&Person| {
            let s = self.view.to_screen(p.shown);
            p.seen() > 0.0 && (-POINTER..w + POINTER).contains(&s.0) && (-POINTER..h + POINTER).contains(&s.1)
        };
        let one = |p: &Person| {
            let s = self.view.to_screen(p.shown);
            // (where the symbol's tip is, of its 24)
            let (icon, tip) = if p.touch { ("pan_tool_alt", (8.0, 2.0)) } else { ("arrow_selector_tool", (6.0, 3.0)) };
            let draw = |x: f32, y: f32, color: Hsla| {
                div().absolute().left(px(x)).top(px(y)).child(Icon::new(icon).size(px(POINTER)).color(color))
            };
            div()
                .absolute()
                .left(px(s.0 - tip.0))
                .top(px(s.1 - tip.1))
                // (room for the tag, which is cut to its parent's width)
                .w(px(200.))
                .opacity(p.seen())
                // (set off from blocks of its own colour)
                .children([(-1.5, 0.0), (1.5, 0.0), (0.0, -1.5), (0.0, 1.5)].map(|(x, y)| draw(x, y, edge)))
                .child(draw(0.0, 0.0, p.color))
                .child(
                    div()
                        .absolute()
                        .left(px(18.))
                        .top(px(22.))
                        .max_w(px(160.))
                        .px(px(6.))
                        .py(px(1.))
                        .rounded(shape::SMALL)
                        .bg(p.color)
                        .text_color(p.on_color())
                        .type_style(typescale::LABEL_SMALL)
                        .whitespace_nowrap()
                        .truncate()
                        .child(p.name.clone()),
                )
        };
        self.people.others.iter().filter(on_screen).map(one).collect()
    }

    /// The circles, under the canvas's size.
    pub(super) fn people_bar(
        &self,
        c: &ColorRoles,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let people = &self.people;
        if people.others.is_empty() {
            return None;
        }
        let c = *c;
        let many = if people.open { people.others.len() } else { SHOWN };
        let gap = motion::length("people-gap", px(if people.open { 8. } else { OVERLAP }), window, cx);
        let behind = c.surface_container_lowest;
        let circle = |i: usize| {
            div()
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(CIRCLE))
                .rounded_full()
                .type_style(typescale::LABEL_LARGE)
                .when(i > 0, |d| d.ml(gap))
        };
        // (not a border: GPUI draws that over what is inside, the lock mark too)
        let disc = |ring: Hsla, fill: Hsla| {
            let inner = div().size_full().rounded_full().bg(fill);
            div().absolute().top_0().left_0().size_full().p(px(2.)).rounded_full().bg(ring).child(inner)
        };
        let row = people.others.iter().take(many).enumerate().map(|(i, p)| {
            let (id, on) = (p.id, p.on_color());
            let mut said = p.name.clone();
            if p.held {
                said = format!("{said} · {}", tr("Editing locked"));
            }
            let first: String = p.name.chars().next().into_iter().flat_map(char::to_uppercase).collect();
            circle(i)
                .id(SharedString::from(format!("person-{id}")))
                .debug_selector(|| format!("person-{i}"))
                .role(Role::Button)
                .aria_label(said.clone())
                .aria_description(tr("Go to the pointer"))
                .focusable()
                .tab_stop(true)
                .focus_visible(move |s| s.shadow(focus_ring(&c, behind)))
                .cursor_pointer()
                .text_color(on)
                .child(disc(if people.follow == Some(id) { c.primary } else { behind }, p.color))
                .map(|d| if p.pc { d.child(Icon::new("devices").size(px(18.)).color(on)) } else { d.child(first) })
                .when(p.held, |d| {
                    d.child(
                        div()
                            .absolute()
                            // (in the middle of what the next circle leaves open)
                            .left(px((CIRCLE + OVERLAP - MARK) / 2.))
                            .bottom(px(-6.))
                            .size(px(MARK))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(disc(behind, c.error))
                            .child(Icon::new("lock_filled").size(px(10.)).color(c.on_error)),
                    )
                })
                .when(people.open && people.over == Some(id), |d| {
                    let tag = div()
                        .absolute()
                        .top(px(CIRCLE + 8.))
                        .left(px(-2.))
                        .px(px(8.))
                        .py(px(4.))
                        .rounded(shape::EXTRA_SMALL)
                        .bg(c.inverse_surface)
                        .text_color(c.inverse_on_surface)
                        .type_style(typescale::BODY_SMALL)
                        .whitespace_nowrap()
                        .child(said);
                    d.child(deferred(tag))
                })
                .on_hover(cx.listener(move |t, on: &bool, _, cx| {
                    match on {
                        true => t.people.over = Some(id),
                        false if t.people.over == Some(id) => t.people.over = None,
                        false => {}
                    }
                    cx.notify();
                }))
                .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                    t.go_to_person(id);
                    cx.notify();
                }))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |t, e: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        t.person_menu(id, e.position, window, cx);
                    }),
                )
                .on_action(cx.listener(move |t, _: &BlockMenu, window, cx| {
                    let o = t.bounds.map_or(gpui::Point::default(), |b| b.origin);
                    t.person_menu(id, gpui::point(o.x + px(12.), o.y + px(52. + CIRCLE + 8.)), window, cx);
                }))
        });
        let more = people.others.len().saturating_sub(many);
        let circles = div()
            .id("canvas-people")
            .debug_selector(|| "canvas-people".into())
            .role(Role::Group)
            .aria_label(tr("On this canvas"))
            .occlude()
            .flex()
            .flex_wrap()
            .gap_y(px(8.))
            .children(row)
            .when(more > 0, |d| {
                d.child(
                    circle(SHOWN)
                        .text_color(c.on_surface)
                        .child(disc(behind, c.surface_container_highest))
                        .child(format!("+{more}")),
                )
            })
            .on_hover(cx.listener(|t, on: &bool, _, cx| {
                t.people.open = *on;
                cx.notify();
            }));
        let followed = people.others.iter().find(|p| Some(p.id) == people.follow).map(|p| {
            let said = tr("Following {name}").replace("{name}", &p.name);
            div().occlude().child(FilterChip::new("people-follow", said, true).on_click(cx.listener(
                |t, _: &ClickEvent, _, cx| {
                    t.follow_none();
                    cx.notify();
                },
            )))
        });
        Some(
            div()
                .absolute()
                .top(px(52.))
                .left(px(12.))
                .max_w(px(self.size().0 - 24.0))
                .flex()
                .flex_wrap()
                .items_start()
                .gap(px(12.))
                .child(circles)
                .children(followed),
        )
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Modifiers, TestAppContext, point, size};

    use super::*;
    use crate::theme::Theme;

    type Heard = Box<dyn FnMut() -> Vec<Value>>;

    /// A canvas 1000×800 with mina (a browser) and the PC on it, and what the core is told.
    fn page(cx: &mut TestAppContext) -> (gpui::Entity<CanvasPage>, &mut gpui::VisualTestContext, Heard) {
        cx.update(|cx| {
            let t = Theme::build(Default::default(), cx.window_appearance());
            cx.set_global(t);
            cx.set_reduce_motion(true);
            super::super::bind_keys(cx);
            crate::ui::menu::bind_keys(cx);
        });
        let (page, cx) = cx.add_window_view(|_, cx| CanvasPage::new(cx));
        cx.simulate_resize(size(px(1000.), px(800.)));
        let (core, mut heard) = crate::panel::link::Sender::heard();
        heard.set_read_timeout(Some(Duration::from_millis(200))).unwrap();
        let said = move || {
            let (mut all, mut buf) = (vec![], [0; 4096]);
            while let Ok(n @ 1..) = std::io::Read::read(&mut heard, &mut buf) {
                all.extend_from_slice(&buf[..n]);
            }
            let said = String::from_utf8(all).unwrap();
            said.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
        };
        page.update(cx, |p, cx| {
            p.attach_core(core);
            p.core_canvas(&json!({"nodes": [{"key": "a", "kind": 1, "title": "a", "x": 0, "y": 0}], "links": []}), cx);
            p.be_here(true);
        });
        cx.run_until_parked();
        (page, cx, Box::new(said))
    }

    fn people(ids: &[u64]) -> Value {
        let one = |id: &u64| json!({"id": id, "color": id, "name": format!("p{id}"), "pc": *id == 2, "held": false});
        json!({"ev": "people", "me": 1, "may": true, "list": ids.iter().map(one).collect::<Vec<_>>()})
    }

    #[gpui::test]
    fn this_pointer_is_told_only_to_somebody(cx: &mut TestAppContext) {
        let (page, cx, mut said) = page(cx);
        let off = json!({"cmd": "pointer", "canvas": false});
        assert_eq!(said(), [off.clone(), json!({"cmd": "pointer", "canvas": true, "at": null, "touch": false})]);
        let to = |x: f32| point(px(x), px(700.));
        cx.simulate_mouse_move(to(300.), None, Modifiers::default());
        page.update(cx, |p, cx| p.core_people(&people(&[1]), cx));
        assert!(said().is_empty(), "nobody else is there");
        // somebody comes: at once, then no more often than `EVERY`, and the last place in the end
        page.update(cx, |p, cx| p.core_people(&people(&[1, 3]), cx));
        for x in [310., 320., 330.] {
            cx.simulate_mouse_move(to(x), None, Modifiers::default());
        }
        cx.executor().advance_clock(EVERY * 3);
        cx.run_until_parked();
        let all = said();
        assert_eq!(all.len(), 2, "{all:?}");
        let world = page.read_with(cx, |p, _| p.view.to_world((330., 700.)));
        assert!((all[1]["at"][0].as_f64().unwrap() - f64::from(world.0)).abs() < 0.1, "{all:?}");
        // out of the window
        cx.simulate_event(gpui::MouseExitEvent { position: to(330.), ..Default::default() });
        cx.executor().advance_clock(EVERY * 2);
        cx.run_until_parked();
        assert!(said().last().unwrap()["at"].is_null());
        page.update(cx, |p, _| p.be_here(false));
        assert_eq!(said(), [off]);
        page.read_with(cx, |p, _| assert!(p.people.others.is_empty()));
    }

    #[gpui::test]
    fn a_circle_goes_to_its_pointer_and_its_menu_follows_it(cx: &mut TestAppContext) {
        let (page, cx, mut said) = page(cx);
        let moved = |at: Value| json!({"ev": "pointer", "id": 3, "at": at, "touch": false});
        page.update(cx, |p, cx| {
            p.core_people(&people(&[1, 3, 2]), cx);
            p.core_pointer(&moved(json!([5000, 4000])), cx);
        });
        cx.run_until_parked();
        let seen = |cx: &mut gpui::VisualTestContext| {
            cx.run_until_parked();
            page.read_with(cx, |p, _| p.view.to_screen(p.people.others[0].at.unwrap()))
        };
        // (the PC's lies on a part of the first)
        let (a, b) = (cx.debug_bounds("person-0").unwrap(), cx.debug_bounds("person-1").unwrap());
        assert!(b.left() < a.right(), "{a:?} {b:?}");
        let at = point(a.left() + px(6.), a.center().y);
        cx.simulate_click(at, Modifiers::default());
        let s = seen(cx);
        assert!((s.0 - 500.).abs() < 1. && (s.1 - 400.).abs() < 1., "{s:?}");
        page.read_with(cx, |p, _| assert!(p.people.open && p.people.over == Some(3)));
        cx.run_until_parked();
        let (a, b) = (cx.debug_bounds("person-0").unwrap(), cx.debug_bounds("person-1").unwrap());
        assert!(b.left() > a.right(), "apart under the pointer: {a:?} {b:?}");

        // followed: the view goes along until it is moved here
        page.update(cx, |p, cx| {
            p.follow(3);
            p.core_pointer(&moved(json!([-900, 70])), cx);
        });
        let s = seen(cx);
        assert!((s.0 - 500.).abs() < 1. && (s.1 - 400.).abs() < 1., "{s:?}");
        cx.simulate_click(point(px(700.), px(600.)), Modifiers::default());
        page.read_with(cx, |p, _| assert_eq!(p.people.follow, None));
        // (also by the minimap, and by the keys that bring a block in)
        page.update(cx, |p, _| p.set_minimap(true));
        cx.run_until_parked();
        page.update(cx, |p, _| p.follow(3));
        cx.simulate_click(point(px(1000. - 30.), px(800. - 30.)), Modifiers::default());
        page.read_with(cx, |p, _| assert_eq!(p.people.follow, None));
        page.update(cx, |p, _| {
            p.follow(3);
            p.view.pan = (-9000., -9000.);
        });
        cx.simulate_keystrokes("pagedown");
        page.read_with(cx, |p, _| assert_eq!(p.people.follow, None));

        // the menu: about the PC nothing but to look; about a browser what this PC may do
        said();
        page.update_in(cx, |p, window, cx| {
            assert_eq!((p.person_entries(2, cx).len(), p.person_entries(3, cx).len()), (3, 6));
            p.person_menu(3, at, window, cx);
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("up up enter");
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        let held: Vec<_> = said().into_iter().filter(|v| v["cmd"] == "person_hold").collect();
        assert_eq!(held, [json!({"cmd": "person_hold", "id": 3, "on": true})]);
        // gone: neither followed nor drawn
        page.update(cx, |p, cx| {
            p.follow(3);
            p.core_people(&people(&[1, 2]), cx);
            assert!(p.people.follow.is_none() && p.people.others.len() == 1);
        });
    }
}
