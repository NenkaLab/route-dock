//! The others on this canvas (app/src/controller/people.rs): a pointer with a name tag for each, and at the top left
//! a circle for each, in the same colour. The circles lie on one another until the pointer is on them.

use std::time::Duration;

use gpui::{
    Anchor, ClickEvent, Context, Entity, Hsla, IntoElement, MouseButton, MouseDownEvent, ParentElement, Render, Role,
    SharedString, Styled, Window, deferred, div, prelude::*, px,
};
use routedock_core::i18n::tr;
use serde_json::{Value, json};

use super::{BlockMenu, CanvasPage, act, live::Doing};
use crate::{
    canvas::{
        geom::P,
        glide::{BATCH, Knot, Player, REST, Recorder},
    },
    theme::{ColorRoles, Theme, color::contrast_ratio, shape, typescale},
    ui::{StyledExt, chip::FilterChip, focus_ring, icon::Icon, menu::MenuEntry, motion},
};

pub(super) const COLORS: [u32; 9] =
    [0x4f8ef7, 0xe8912d, 0x57ab5a, 0xe26ba5, 0x39c5bb, 0xb76de0, 0xd9b92f, 0xe5534b, 0x7c6cf2];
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
pub(super) struct Person {
    pub id: u64,
    pub name: String,
    pc: bool,
    held: bool,
    pub color: Hsla,
    pub doing: Doing,
    way: Player,
    /// when the pointer left (`People::now`)
    left: Option<f64>,
    touch: bool,
}

impl Person {
    /// how much of its pointer is seen
    fn seen(&self, now: f64) -> f32 {
        let over = if self.touch { FADE_TOUCH } else { FADE };
        self.left.map_or(1.0, |t| (1.0 - (now - t) as f32 / over).clamp(0.0, 1.0))
    }

    fn shown(&self, still: bool) -> Option<P> {
        if still { self.way.end() } else { self.way.at() }
    }

    /// Where its pointer was last.
    pub fn place(&self) -> Option<P> {
        self.way.end()
    }

    pub fn on_color(&self) -> Hsla {
        let (dark, light) = (gpui::black(), gpui::white());
        if contrast_ratio(self.color, dark) > contrast_ratio(self.color, light) { dark } else { light }
    }
}

#[derive(Default)]
pub(super) struct People {
    pub others: Vec<Person>,
    /// this is the PC's window: it may hold them off and put them out
    may: bool,
    /// what the core was told last: whether the canvas is open here
    here: Option<bool>,
    /// this pointer's place, whether it is a finger, and whether the core has it on the canvas
    mine: Option<P>,
    touch: bool,
    told: bool,
    way: Recorder,
    /// since when it moves without the core knowing, and when it moved last
    since: Option<f64>,
    moved: f64,
    waiting: bool,
    /// the pointer is on the window
    hovered: bool,
    follow: Option<u64>,
    open: bool,
    over: Option<u64>,
    /// what `now` counts from
    start: Option<web_time::Instant>,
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
            self.send(json!({"cmd": "pointer", "canvas": true, "k": null}));
            self.people.told = false;
            self.doing_anew();
        } else {
            self.send(json!({"cmd": "pointer", "canvas": false}));
            (self.people.others, self.people.follow) = (vec![], None);
            self.chat.open = false;
            self.atlas = None;
            self.aim_moving();
        }
    }

    /// The core starts over with this window: it may not know any more that the canvas is open.
    pub fn people_again(&mut self) {
        self.people.here = None;
        self.people.others.clear();
        // (somebody else may have signed in here)
        self.chat = Default::default();
        self.aim_moving();
    }

    pub(super) fn pointer_out(&mut self, cx: &mut Context<Self>) {
        self.people.mine = None;
        if !self.people.told || !self.told_to_somebody() {
            return;
        }
        // (up to where it went out)
        let now = self.now(cx);
        self.tell_way(now, true);
        self.people.way = Recorder::default();
        self.people.told = false;
        let touch = self.people.touch;
        self.send(json!({"cmd": "pointer", "canvas": true, "k": null, "touch": touch}));
    }

    /// Windows and Linux say that the pointer left the window only by this, not by an event.
    pub(super) fn hovered_window(&mut self, on: bool, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.people.hovered, on) && !on {
            self.pointer_out(cx);
        }
    }

    /// The time by which pointers are told and shown (the executor's: a test turns it on).
    pub(super) fn now(&mut self, cx: &Context<Self>) -> f64 {
        let now = cx.background_executor().now();
        now.duration_since(*self.people.start.get_or_insert(now)).as_secs_f64()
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
        if !inside {
            return self.pointer_out(cx);
        }
        let at = self.view.to_world(s);
        if self.people.mine == Some(at) && self.people.touch == touch {
            return;
        }
        (self.people.mine, self.people.touch) = (Some(at), touch);
        if !self.told_to_somebody() {
            return;
        }
        let now = self.now(cx);
        let p = &mut self.people;
        p.way.add(now, at);
        p.moved = now;
        p.since.get_or_insert(now);
        if p.told {
            self.tell_later(cx);
        } else {
            // (where it comes in is shown at once)
            self.tell_way(now, false);
        }
    }

    pub(super) fn told_to_somebody(&self) -> bool {
        self.people.here == Some(true) && !self.people.others.is_empty()
    }

    /// Sends how it moved since the last time. `still`: it rests.
    fn tell_way(&mut self, now: f64, still: bool) {
        let tol = 1.0 / self.view.zoom;
        let p = &mut self.people;
        p.since = None;
        let knots = p.way.take(still, tol);
        if knots.is_empty() {
            return;
        }
        p.told = true;
        let ms = |t: f64| (t * 1000.0).round();
        let tenth = |v: f32| (f64::from(v) * 10.0).round() / 10.0;
        let one = |k: &Knot| {
            json!([ms(now) - ms(k.t), tenth(k.at.0), tenth(k.at.1), f64::from(k.v.0).round(), f64::from(k.v.1).round()])
        };
        let k: Vec<Value> = knots.iter().map(one).collect();
        let touch = p.touch;
        self.send(json!({"cmd": "pointer", "canvas": true, "t": ms(now) as u64, "k": k, "touch": touch}));
    }

    /// While it moves, every `BATCH`; once it rests, right away.
    fn tell_later(&mut self, cx: &mut Context<Self>) {
        let p = &self.people;
        if p.waiting || !p.way.waits() && !p.way.moves() {
            return;
        }
        let rests = p.moved + REST;
        let due = p.since.map_or(rests, |s| rests.min(s + BATCH));
        let wait = Duration::from_secs_f64((due - self.now(cx)).max(0.001));
        self.people.waiting = true;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, |t, cx| {
                t.people.waiting = false;
                if !t.told_to_somebody() {
                    return;
                }
                let now = t.now(cx);
                let still = now >= t.people.moved + REST;
                if still || t.people.since.is_some_and(|s| now >= s + BATCH) {
                    t.tell_way(now, still);
                }
                t.tell_later(cx);
            });
        })
        .detach();
    }

    /// Starts over with where this pointer is now.
    fn tell_place(&mut self, cx: &mut Context<Self>) {
        self.people.way = Recorder::default();
        if let Some(at) = self.people.mine.filter(|_| self.told_to_somebody()) {
            let now = self.now(cx);
            self.people.way.add(now, at);
            self.tell_way(now, true);
        }
    }

    /// Who is here (ev "people").
    pub fn core_people(&mut self, v: &Value, cx: &mut Context<Self>) {
        if self.people.here != Some(true) {
            return;
        }
        let mut old = std::mem::take(&mut self.people.others);
        let alone = old.is_empty();
        let list = v["list"].as_array().into_iter().flatten().filter(|p| p["id"] != v["me"]);
        self.people.others = list
            .filter_map(|p| {
                let id = p["id"].as_u64()?;
                let was = old.iter().position(|o| o.id == id).map(|i| old.swap_remove(i));
                let (left, touch) = was.as_ref().map_or((None, false), |w| (w.left, w.touch));
                let (way, doing) = was.map(|w| (w.way, w.doing)).unwrap_or_default();
                let color = COLORS[p["color"].as_u64().unwrap_or(0) as usize % COLORS.len()];
                let pc = p["pc"] == true;
                let name = p["name"].as_str().filter(|n| !n.is_empty()).map(String::from);
                Some(Person {
                    id,
                    name: name.unwrap_or_else(|| if pc { "PC".into() } else { tr("Guest") }),
                    pc,
                    held: p["held"] == true,
                    color: gpui::rgb(color).into(),
                    doing,
                    way,
                    left,
                    touch,
                })
            })
            .collect();
        self.people.may = v["may"] == true;
        // (what those who left were at)
        let typed: Vec<String> = old.into_iter().filter_map(|p| p.doing.text).map(|t| t.0).collect();
        self.show_texts(typed, cx);
        self.aim_moving();
        let here = |id: &u64| self.people.others.iter().any(|p| p.id == *id);
        (self.people.follow, self.people.over) =
            (self.people.follow.filter(|id| here(id)), self.people.over.filter(|id| here(id)));
        if self.people.others.is_empty() {
            self.people.open = false;
        }
        // (nobody was there to be told where this pointer is)
        if alone {
            self.tell_place(cx);
        }
        cx.notify();
    }

    /// Somebody's pointer moved, or left (ev "pointer").
    pub fn core_pointer(&mut self, v: &Value, cx: &mut Context<Self>) {
        let now = self.now(cx);
        let Some(p) = self.people.others.iter_mut().find(|p| Some(p.id) == v["id"].as_u64()) else { return };
        let sent = v["t"].as_f64().unwrap_or(0.0);
        let knot = |k: &Value| {
            let n = |i: usize| k[i].as_f64().unwrap_or(0.0);
            Knot { t: (sent - n(0)) / 1000.0, at: (n(1) as f32, n(2) as f32), v: (n(3) as f32, n(4) as f32) }
        };
        let knots: Vec<Knot> = v["k"].as_array().into_iter().flatten().map(knot).collect();
        if knots.is_empty() {
            // (what is still to be shown of it first)
            p.way.step(now);
            p.left = p.left.or(Some(now + p.way.left()));
        } else {
            // (one that comes back is there at once)
            if p.left.take().is_some() {
                p.way = Player::default();
            }
            p.touch = v["touch"] == true;
            p.way.hear(now, sent / 1000.0, &knots);
        }
        if self.people.follow.is_some() || self.atlas.is_some() {
            cx.notify();
        }
    }

    /// Moves the pointers on to now. Whether any still moves.
    fn step_people(&mut self, cx: &Context<Self>) -> bool {
        let (now, small) = (self.now(cx), 0.3 / self.view.zoom);
        let mut moving = false;
        for p in &mut self.people.others {
            p.way.step(now);
            moving |= p.way.moves(small) || p.left.is_some() && p.way.at().is_some() && p.seen(now) > 0.0;
        }
        moving
    }

    /// Moves the view with the pointer it follows. Whether that still moves.
    pub(super) fn step_followed(&mut self, cx: &Context<Self>) -> bool {
        let Some(id) = self.people.follow else { return false };
        let moving = self.step_people(cx);
        let still = cx.reduce_motion();
        let at = self.people.others.iter().find(|p| p.id == id).and_then(|p| p.shown(still));
        if let Some(at) = at {
            self.bring_to(at);
        }
        moving && !still
    }

    fn bring_to(&mut self, (x, y): P) {
        self.aim((x, y));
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
        if let Some(at) = self.people.others.iter().find(|p| p.id == id).and_then(|p| p.way.end()) {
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
        let (nowhere, held) = (p.way.end().is_none(), p.held);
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

    fn pointers(&self, c: &ColorRoles, now: f64, still: bool) -> Vec<impl IntoElement + use<>> {
        let (w, h) = self.size();
        let edge = c.surface_container_lowest;
        let on_screen = |p: &Person| {
            let s = self.view.to_screen(p.shown(still)?);
            let on = (-POINTER..w + POINTER).contains(&s.0) && (-POINTER..h + POINTER).contains(&s.1);
            (on && p.seen(now) > 0.0).then_some(s)
        };
        let one = |p: &Person, s: P| {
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
                .opacity(p.seen(now))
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
        self.people.others.iter().filter_map(|p| Some(one(p, on_screen(p)?))).collect()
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

/// The others' pointers over the canvas, and its middle while the view moves. A view of its own: while they move, the
/// board is not drawn again.
pub struct Pointers {
    canvas: Entity<CanvasPage>,
    /// the middle of the view, and when it last was another
    middle: Option<P>,
    moved: f64,
}

/// The middle shows this long after the view stops, then fades.
const STAY: f64 = 0.6;

impl Pointers {
    pub fn new(canvas: Entity<CanvasPage>) -> Self {
        Self { canvas, middle: None, moved: f64::NEG_INFINITY }
    }

    /// A chat message came: it shows now, and is looked at again when it starts to go.
    pub fn chat_came(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(super::chat::STAY + Duration::from_millis(20)).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    /// How much of the middle's mark shows.
    fn mark(&mut self, middle: P, now: f64) -> f32 {
        if self.middle.replace(middle).is_some_and(|was| was != middle) {
            self.moved = now;
        }
        (1.0 - (now - self.moved - STAY) as f32 / FADE).clamp(0.0, 1.0)
    }
}

impl Render for Pointers {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (c, still) = (*Theme::colors(cx), cx.reduce_motion());
        let (moving, all, now, middle, (w, h), (fading, chat)) = self.canvas.clone().update(cx, |p, cx| {
            let moving = p.step_people(cx);
            let now = p.now(cx);
            // (this view is over the dialogs too)
            let shown = if p.asks() { vec![] } else { p.pointers(&c, now, still) };
            let chat = if p.asks() { (false, None) } else { p.chat_lines(&c, now, still, cx) };
            (moving, shown, now, p.middle(), p.size(), chat)
        });
        let mark = self.mark(middle, now);
        if moving || fading || mark > 0.0 {
            window.request_animation_frame();
        }
        let ring = (mark > 0.0).then(|| {
            div()
                .absolute()
                .left(px(w / 2. - 5.))
                .top(px(h / 2. - 5.))
                .size(px(10.))
                .rounded_full()
                .border_2()
                .border_color(c.primary)
                .opacity(mark)
        });
        div().absolute().inset_0().overflow_hidden().children(ring).children(chat).children(all)
    }
}

#[cfg(test)]
pub(super) mod tests {
    use gpui::{Modifiers, TestAppContext, point, size};

    use super::*;

    pub type Heard = Box<dyn FnMut() -> Vec<Value>>;

    /// A canvas 1000×800 with mina (a browser) and the PC on it, and what the core is told.
    pub fn page(cx: &mut TestAppContext) -> (gpui::Entity<CanvasPage>, &mut gpui::VisualTestContext, Heard) {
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
        assert_eq!(said(), [off.clone(), json!({"cmd": "pointer", "canvas": true, "k": null})]);
        let to = |x: f32| point(px(x), px(700.));
        cx.simulate_mouse_move(to(300.), None, Modifiers::default());
        page.update(cx, |p, cx| p.core_people(&people(&[1]), cx));
        assert!(said().is_empty(), "nobody else is there");
        // somebody comes: at once, then together every `BATCH`, and the last place as soon as it rests
        page.update(cx, |p, cx| p.core_people(&people(&[1, 3]), cx));
        let wait = |cx: &mut gpui::VisualTestContext, ms: u64| {
            cx.executor().advance_clock(Duration::from_millis(ms));
            cx.run_until_parked();
        };
        assert_eq!(said().len(), 1);
        for i in 1..=30 {
            wait(cx, 8);
            cx.simulate_mouse_move(to(300. + 4. * i as f32), None, Modifiers::default());
        }
        assert_eq!(said().len(), 2, "240 ms of moving");
        wait(cx, 45);
        let last = said();
        assert_eq!(last.len(), 1);
        let k = last[0]["k"].as_array().unwrap().last().unwrap().clone();
        let world = page.read_with(cx, |p, _| p.view.to_world((420., 700.)));
        assert!((k[1].as_f64().unwrap() - f64::from(world.0)).abs() < 0.1, "{k}");
        assert_eq!((&k[3], &k[4]), (&json!(0.0), &json!(0.0)), "at rest");
        wait(cx, 1000);
        assert!(said().is_empty());
        // out of the window
        cx.simulate_event(gpui::MouseExitEvent { position: to(330.), ..Default::default() });
        assert!(said().last().unwrap()["k"].is_null());
        page.update(cx, |p, _| p.be_here(false));
        assert_eq!(said(), [off]);
        page.read_with(cx, |p, _| assert!(p.people.others.is_empty()));
    }

    #[gpui::test]
    fn a_circle_goes_to_its_pointer_and_its_menu_follows_it(cx: &mut TestAppContext) {
        let (page, cx, mut said) = page(cx);
        let moved =
            |t: u64, x: f32, y: f32| json!({"ev": "pointer", "id": 3, "t": t, "k": [[0, x, y, 0, 0]], "touch": false});
        page.update(cx, |p, cx| {
            p.core_people(&people(&[1, 3, 2]), cx);
            p.core_pointer(&moved(1000, 5000., 4000.), cx);
        });
        cx.run_until_parked();
        let seen = |cx: &mut gpui::VisualTestContext| {
            cx.run_until_parked();
            page.read_with(cx, |p, _| p.view.to_screen(p.people.others[0].way.end().unwrap()))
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
            p.core_pointer(&moved(2000, -900., 70.), cx);
        });
        let s = seen(cx);
        assert!((s.0 - 500.).abs() < 1. && (s.1 - 400.).abs() < 1., "{s:?}");
        cx.simulate_click(point(px(700.), px(600.)), Modifiers::default());
        page.read_with(cx, |p, _| assert_eq!(p.people.follow, None));
        // (also by the minimap, and by the keys that bring a block in)
        page.update(cx, |p, _| p.set_minimap(true));
        cx.run_until_parked();
        page.update(cx, |p, _| p.follow(3));
        cx.simulate_click(point(px(1000. - 100.), px(120.)), Modifiers::default());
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
