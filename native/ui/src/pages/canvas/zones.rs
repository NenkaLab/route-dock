//! The zones on the canvas page: painted chunk by chunk in a mode of its own (its dock is where the toolbar was), their
//! names on the canvas and beside the coordinates, and the list that goes to them.

use std::{collections::HashMap, time::Duration};

use gpui::{
    Anchor, AppContext, ClickEvent, Context, Entity, Hsla, IntoElement, MouseButton, ParentElement, Role, SharedString,
    Styled, Subscription, WeakEntity, Window, div, point, prelude::*, px,
};
use routedock_core::i18n::tr;
use serde_json::json;

use super::{CanvasPage, PALETTE, act};
use crate::{
    canvas::{
        board::{Gesture, Hit},
        chunk::CHUNK,
        geom::{P, Rect, View},
        zones::{Chunk, Chunks, Zone, Zones, between, of, runs, way},
    },
    theme::{ColorRoles, Theme, color::Custom, shape, typescale},
    ui::{
        Button, ButtonGroup, ButtonSize, ButtonStyle, IconButton, StyledExt, TextField, elevation,
        icon_button::IconButtonStyle, menu::MenuEntry, motion, text_field::TextChanged,
    },
};

const WIDTH: f32 = 440.0;
/// the dock's upper edge, from the canvas's lower one
const TOP: f32 = 164.0;
/// A new name is sent once typing pauses.
const PAUSE: Duration = Duration::from_millis(600);
/// a dash and the gap after it (px)
const DASH: f32 = 14.0;

pub(super) struct Zoning {
    /// (its chunks are those on the canvas)
    zone: Zone,
    field: Entity<TextField>,
    _typed: Subscription,
    typed: u64,
    unsent: bool,
    erase: bool,
    stroke: Option<Stroke>,
    closing: bool,
}

struct Stroke {
    before: Zones,
    from: Chunk,
    last: Chunk,
    over: Chunks,
}

/// What is painted of the zones: their chunks, and the dashes where one ends.
#[derive(Default)]
pub(super) struct Areas {
    pub fills: Vec<(Rect, Hsla)>,
    pub dashes: Vec<(Rect, Hsla)>,
}

pub(super) fn css(rgb: u32) -> String {
    format!("#{rgb:06x}")
}

impl CanvasPage {
    pub(super) fn zoning(&self) -> bool {
        self.zoning.as_ref().is_some_and(|z| !z.closing)
    }

    pub(super) fn stroking(&self) -> bool {
        self.zoning.as_ref().is_some_and(|z| z.stroke.is_some())
    }

    pub(super) fn zone_color(&self, z: &Zone, c: &ColorRoles, tints: &HashMap<u32, Custom>) -> Hsla {
        z.color.and_then(|k| tints.get(&k)).map_or(c.outline, |t| t.accent)
    }

    /// The zones where the view shows them.
    pub(super) fn areas(&self, c: &ColorRoles, tints: &HashMap<u32, Custom>) -> Areas {
        let mut out = Areas::default();
        if self.zones.list.is_empty() {
            return out;
        }
        let v = self.view;
        let seen = v.visible(self.size());
        let (first, last) = (of((seen.x, seen.y)), of((seen.x + seen.w, seen.y + seen.h)));
        let side = CHUNK * v.zoom;
        let step = side / (side / DASH).round().max(1.0);
        let colors: Vec<Hsla> = self.zones.list.iter().map(|z| self.zone_color(z, c, tints)).collect();
        for y in first.1..=last.1 {
            let mut run: Option<(usize, Rect)> = None;
            for x in first.0..=last.0 {
                let zone = self.zones.at((x, y));
                let Some(i) = zone else {
                    out.fills.extend(run.take().map(|(i, r)| (r, colors[i])));
                    continue;
                };
                let r = v.rect_to_screen(&crate::canvas::zones::rect((x, y)));
                run = match run.take() {
                    Some((was, all)) if was == i => Some((i, all.union(&r))),
                    was => {
                        out.fills.extend(was.map(|(i, r)| (r, colors[i])));
                        Some((i, r))
                    }
                };
                // (inside its own edge: two zones side by side show both)
                let line = 1.5;
                let level = |at: f32| (r.x, at, true);
                let upright = |at: f32| (at, r.y, false);
                let sides = [
                    ((x, y - 1), level(r.y)),
                    ((x, y + 1), level(r.y + r.h - line)),
                    ((x - 1, y), upright(r.x)),
                    ((x + 1, y), upright(r.x + r.w - line)),
                ];
                for (_, (x, y, level)) in sides.into_iter().filter(|(c, _)| self.zones.at(*c) != zone) {
                    // (half a dash at each end: they meet at the corners)
                    for k in 0..=(side / step).round() as i32 {
                        let from = (k as f32 * step - step / 4.0).max(0.0);
                        let len = (k as f32 * step + step / 4.0).min(side) - from;
                        let dash =
                            if level { Rect::new(x + from, y, len, line) } else { Rect::new(x, y + from, line, len) };
                        out.dashes.push((dash, colors[i]));
                    }
                }
            }
            out.fills.extend(run.take().map(|(i, r)| (r, colors[i])));
        }
        out
    }

    /// Each zone's name in its first corner.
    pub(super) fn zone_names(&self, c: &ColorRoles, tints: &HashMap<u32, Custom>) -> Vec<impl IntoElement + use<>> {
        let (w, h) = self.size();
        let screen = Rect::new(0.0, 0.0, w, h);
        let one = |z: &Zone| {
            let (at, len) = z.head()?;
            let r = self.view.rect_to_screen(&crate::canvas::zones::rect(at));
            let r = Rect::new(r.x, r.y, r.w * len as f32, r.h);
            if r.w < 64.0 || !r.intersects(&screen) {
                return None;
            }
            Some(
                div()
                    .absolute()
                    .left(px(r.x + 10.0))
                    .top(px(r.y + 6.0))
                    .max_w(px(r.w - 20.0))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .type_style(typescale::TITLE_SMALL)
                    .text_color(self.zone_color(z, c, tints))
                    .child(SharedString::from(z.name.clone())),
            )
        };
        self.zones.list.iter().filter_map(one).collect()
    }

    /// The zone the middle of the view is in, beside its coordinates.
    pub(super) fn zone_here(&self, c: &ColorRoles, tints: &HashMap<u32, Custom>) -> Option<impl IntoElement + use<>> {
        let z = &self.zones.list[self.zones.at(of(self.middle()))?];
        Some(
            div()
                .id("canvas-zone")
                .debug_selector(|| "canvas-zone".into())
                .role(Role::Status)
                .aria_label(format!("{}: {}", tr("Zone"), z.name))
                .h(px(32.))
                .max_w(px(super::place::ZONE))
                .px(px(12.))
                .flex()
                .items_center()
                .gap(px(8.))
                .rounded_full()
                .bg(c.surface_container_high)
                .type_style(typescale::LABEL_MEDIUM)
                .text_color(c.on_surface)
                .child(div().flex_none().size(px(8.)).rounded_full().bg(self.zone_color(z, c, tints)))
                .child(div().min_w(px(0.)).child(crate::ui::cut("canvas-zone-name", z.name.clone()))),
        )
    }

    // making and changing them

    /// Starts a new zone with the chunk at `w`, if no other has that.
    pub(super) fn new_zone(&mut self, w: P, window: &mut Window, cx: &mut Context<Self>) {
        let mut id = [0; 8];
        routedock_core::random::fill(&mut id);
        let id = id.iter().map(|b| format!("{b:02x}")).collect();
        let name = |n: usize| tr("Zone {n}").replace("{n}", &n.to_string());
        let n = (1..).find(|&n| self.zones.list.iter().all(|z| z.name != name(n))).unwrap_or(1);
        let used = |rgb: u32| self.zones.list.iter().filter(|z| z.color == Some(rgb)).count();
        // (the first of the least used; gray says "none")
        let color = PALETTE[..PALETTE.len() - 1].iter().map(|p| p.0).min_by_key(|&rgb| used(rgb));
        let zone = Zone { id, name: name(n), color, kept: color.map(css).unwrap_or_default(), chunks: Chunks::new() };
        self.open_zoning(zone, window, cx);
        if self.zones.at(of(w)).is_none() {
            self.start_stroke(w);
            self.end_stroke(cx);
        }
    }

    fn open_zoning(&mut self, zone: Zone, window: &mut Window, cx: &mut Context<Self>) {
        self.close_find(window, cx);
        self.close_inspect(window, cx);
        self.end_way(cx);
        self.board.selected.clear();
        self.board.selected_links.clear();
        self.hover = Hit::Empty;
        let field = cx.new(|cx| {
            let mut f = TextField::new(tr("Name"), cx);
            f.set_text(&zone.name, cx);
            f
        });
        let _typed = cx.subscribe(&field, |t, _, e: &TextChanged, cx| t.zone_typed(&e.0, cx));
        self.zoning =
            Some(Zoning { zone, field, _typed, typed: 0, unsent: false, erase: false, stroke: None, closing: false });
        cx.notify();
    }

    fn zone_typed(&mut self, text: &str, cx: &mut Context<Self>) {
        let Some(z) = &mut self.zoning else { return };
        let name = text.trim();
        if name.is_empty() || name == z.zone.name {
            return;
        }
        z.zone.name = name.into();
        (z.unsent, z.typed) = (true, z.typed + 1);
        let round = z.typed;
        if let Some(on) = self.zones.get_mut(&z.zone.id) {
            on.name = name.into();
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PAUSE).await;
            let _ = this.update(cx, |t, _| {
                if t.zoning.as_ref().is_some_and(|z| z.typed == round) {
                    t.send_zone_name();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn send_zone_name(&mut self) {
        let Some(z) = self.zoning.as_mut().filter(|z| z.unsent) else { return };
        z.unsent = false;
        let msg = json!({"cmd": "zone", "op": "name", "id": z.zone.id, "name": z.zone.name});
        // (one with no chunks yet is told by its name when it gets some)
        if self.zones.get(&z.zone.id).is_some() {
            self.send_edit(msg);
        }
    }

    pub(super) fn close_zoning(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.zoning() {
            return;
        }
        self.end_stroke(cx);
        self.send_zone_name();
        if let Some(z) = &mut self.zoning {
            z.closing = true;
        }
        window.focus(&self.focus, cx);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(motion::EXIT).await;
            let _ = this.update(cx, |t, cx| {
                if t.zoning.as_ref().is_some_and(|z| z.closing) {
                    t.zoning = None;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn delete_zone(&mut self, id: &str) {
        self.zones = self.zones.without(id);
        self.send_edit(json!({"cmd": "zone", "op": "delete", "id": id}));
    }

    fn start_stroke(&mut self, w: P) {
        let before = self.zones.clone();
        let Some(z) = &mut self.zoning else { return };
        let at = of(w);
        z.stroke = Some(Stroke { before, from: at, last: at, over: Chunks::new() });
        self.stroke_to(at, false);
    }

    fn stroke_to(&mut self, at: Chunk, whole: bool) {
        let Some(z) = &mut self.zoning else { return };
        let Some(s) = &mut z.stroke else { return };
        if whole {
            s.over = between(s.from, at);
        } else {
            s.over.extend(way(s.last, at));
        }
        s.last = at;
        self.zones = s.before.painted(&z.zone, &s.over, z.erase);
    }

    fn end_stroke(&mut self, cx: &mut Context<Self>) {
        let Some(z) = &mut self.zoning else { return };
        let Some(s) = z.stroke.take() else { return };
        let msg = json!({
            "cmd": "zone", "op": if z.erase { "erase" } else { "paint" }, "id": z.zone.id, "name": z.zone.name,
            "color": z.zone.kept, "chunks": runs(&s.over),
        });
        self.send_edit(msg);
        self.catch_up(cx);
    }

    /// Takes back the stroke that is being made. Whether there was one.
    pub(super) fn cancel_stroke(&mut self) -> bool {
        let Some(s) = self.zoning.as_mut().and_then(|z| z.stroke.take()) else { return false };
        self.zones = s.before;
        true
    }

    /// A press while zones are painted: the left button paints, the middle one moves the view.
    pub(super) fn zone_press(&mut self, s: P, button: MouseButton) {
        match button {
            MouseButton::Left => self.start_stroke(self.view.to_world(s)),
            MouseButton::Middle => self.board.gesture = Gesture::Pan { last: s },
            _ => {}
        }
    }

    /// Whether the pointer's move was a stroke's (`held`: the button still is; `whole`: the box from where it began).
    pub(super) fn zone_drag(&mut self, s: P, held: bool, whole: bool, cx: &mut Context<Self>) -> bool {
        let Some(last) = self.zoning.as_ref().and_then(|z| z.stroke.as_ref()).map(|s| s.last) else { return false };
        let at = of(self.view.to_world(s));
        if !held {
            self.end_stroke(cx);
            cx.notify();
        } else if at != last {
            self.stroke_to(at, whole);
            cx.notify();
        }
        true
    }

    pub(super) fn zone_release(&mut self, cx: &mut Context<Self>) -> bool {
        let was = self.stroking();
        self.end_stroke(cx);
        was
    }

    /// The rows of the canvas's menu for the zone at `w`.
    pub(super) fn zone_entries(&self, w: P, page: &WeakEntity<Self>) -> Vec<MenuEntry> {
        let Some(z) = self.zones.at(of(w)).filter(|_| self.on_core()).map(|i| self.zones.list[i].clone()) else {
            return vec![];
        };
        let (id, name) = (z.id.clone(), z.name.clone());
        let page_ = page.clone();
        let edit = move |window: &mut Window, cx: &mut gpui::App| {
            let _ = page_.update(cx, |p, cx| p.open_zoning(z.clone(), window, cx));
        };
        let delete = act(page.clone(), move |p| {
            p.delete_zone(&id);
            false
        });
        let rows = vec![
            MenuEntry::item(tr("Edit"), edit).icon("edit"),
            MenuEntry::item(tr("Delete"), delete).icon("delete").danger(),
        ];
        let label = tr("Zone: {name}").replace("{name}", &name);
        vec![MenuEntry::submenu(label, rows).icon("select"), MenuEntry::Separator]
    }

    pub(super) fn new_zone_entry(&self, w: P, page: &WeakEntity<Self>) -> MenuEntry {
        let page = page.clone();
        MenuEntry::item(tr("Zone"), move |window: &mut Window, cx: &mut gpui::App| {
            let _ = page.update(cx, |p, cx| p.new_zone(w, window, cx));
        })
        .icon("select")
    }

    // the dock

    pub(super) fn zone_dock(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let z = self.zoning.as_ref()?;
        let c = *Theme::colors(cx);
        let color = self.zone_color(&z.zone, &c, &self.tints(cx));
        let palette = IconButton::new("zone-color", "palette", tr("Colour"))
            .on(c.surface_container_high, color)
            .on_click(cx.listener(|t, e: &ClickEvent, window, cx| {
                let page = cx.entity().downgrade();
                let own = t.zoning.as_ref().and_then(|z| z.zone.color);
                let of = page.clone();
                let pick = move |rgb: Option<u32>| {
                    let color = rgb.map(css).unwrap_or_default();
                    act(of.clone(), move |p| p.color_zone(&color))
                };
                let custom = move |window: &mut Window, cx: &mut gpui::App| {
                    let _ = page.update(cx, |p, cx| {
                        let Some(now) = p.zoning.as_ref().map(|z| z.zone.kept.clone()) else { return };
                        let pick = |p: &mut CanvasPage, color: String| {
                            p.color_zone(&color);
                        };
                        p.pick_color("Zone colour", &now, pick, window, cx);
                    });
                };
                // (one always has a colour: no row for none)
                let rows = super::lines::choices("", own, pick, Some(custom)).split_off(1);
                let at = point(e.position().x + px(28.), e.position().y - px(28.));
                t.show_menu(rows, at, Anchor::BottomRight, window, cx);
            }));
        let there = self.zones.get(&z.zone.id).is_some();
        let delete = IconButton::new("zone-delete", "delete", tr("Delete")).disabled(!there).on_click(cx.listener(
            |t, _: &ClickEvent, window, cx| {
                if let Some(id) = t.zoning.as_ref().map(|z| z.zone.id.clone()) {
                    t.close_zoning(window, cx);
                    t.delete_zone(&id);
                }
            },
        ));
        let page = cx.entity().downgrade();
        let tool = ButtonGroup::new("zone-tool", tr("Zone"), usize::from(z.erase))
            .item(tr("Paint"), None)
            .item(tr("Erase"), None)
            .on_select(move |&i, _, cx| {
                let _ = page.update(cx, |t, cx| {
                    if let Some(z) = &mut t.zoning {
                        z.erase = i == 1;
                        cx.notify();
                    }
                });
            });
        let done = Button::new("zone-done", tr("Done"))
            .style(ButtonStyle::Filled)
            .on_click(cx.listener(|t, _: &ClickEvent, window, cx| t.close_zoning(window, cx)));
        let row = || div().flex().items_center().gap(px(8.));
        let dock = div()
            .id("zone-dock")
            .debug_selector(|| "zone-dock".into())
            .role(Role::Toolbar)
            .aria_label(tr("Zone"))
            .aria_description(tr("Drag over the canvas to paint chunks; with Shift, a box of them"))
            .occlude()
            .w_full()
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .rounded(shape::EXTRA_LARGE)
            .bg(c.surface_container_high)
            .shadow(elevation(&c, 3))
            .on_key_down(cx.listener(|t, e: &gpui::KeyDownEvent, window, cx| {
                let typing = t.zoning.as_ref().is_some_and(|z| z.field.read(cx).is_focused(window));
                match e.keystroke.key.as_str() {
                    "enter" if typing => t.close_zoning(window, cx),
                    "escape" => {
                        cx.stop_propagation();
                        t.close_zoning(window, cx)
                    }
                    _ => {}
                }
            }))
            .child(row().child(div().flex_1().min_w(px(0.)).child(z.field.clone())).child(palette).child(delete))
            .child(row().child(div().flex_1().min_w(px(0.)).child(tool)).child(done));
        let w = WIDTH.min(self.size().0 - 32.0);
        let dock = motion::appear(dock, "zone-in", !z.closing, motion::From::Below(16.0));
        Some(
            div()
                .absolute()
                .bottom(px(16.))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(div().w(px(w)).child(dock)),
        )
    }

    /// How high the dock reaches from the canvas's lower edge.
    pub(super) fn zone_bar(&self) -> Option<f32> {
        self.zoning().then_some(TOP)
    }

    /// The canvas came anew: the dock shows what somebody else made of its zone.
    pub(super) fn zoning_anew(&mut self, cx: &mut Context<Self>) {
        let Some(z) = self.zoning.as_mut().filter(|z| z.stroke.is_none()) else { return };
        let Some(now) = self.zones.get(&z.zone.id) else { return };
        z.zone.paint(&now.kept);
        if !z.unsent && z.zone.name != now.name {
            z.zone.name.clone_from(&now.name);
            z.field.update(cx, |f, cx| f.set_text(&now.name, cx));
        }
    }

    fn color_zone(&mut self, color: &str) -> bool {
        let Some(z) = &mut self.zoning else { return false };
        z.zone.paint(color);
        let id = z.zone.id.clone();
        if let Some(on) = self.zones.get_mut(&id) {
            on.paint(color);
            self.send_edit(json!({"cmd": "zone", "op": "color", "id": id, "color": color}));
        }
        true
    }

    // going to them

    pub(super) fn go_to_zone(&mut self, id: &str) {
        let Some(r) = self.zones.get(id).and_then(Zone::rect) else { return };
        self.follow_none();
        self.view = View::fit(&r, self.open_part(), 48.0);
    }

    /// The button with the list of them, once there are two: left of the toolbar, as big as its FAB, or a small one in
    /// the corner where that has no room (`beside`).
    pub(super) fn zones_button(&self, beside: bool, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        if self.zones.list.len() < 2 || beside != super::toolbar::zones_beside(self.size().0) {
            return None;
        }
        let (size, anchor) = match beside {
            true => (ButtonSize::Medium, Anchor::BottomLeft),
            false => (ButtonSize::Small, Anchor::BottomRight),
        };
        let button = IconButton::new("zones-list", "list", tr("Zones"))
            .style(IconButtonStyle::Tonal)
            .size(size)
            .on_click(cx.listener(move |t, e: &ClickEvent, window, cx| {
                let e = e.clone();
                t.after_unsaved(window, cx, move |t, window, cx| {
                    let entries = t.zone_rows(cx);
                    t.show_above(entries, &e, anchor, window, cx);
                });
            }));
        Some(div().debug_selector(|| "zones-list".into()).child(button))
    }

    fn zone_rows(&self, cx: &mut Context<Self>) -> Vec<MenuEntry> {
        let page = cx.entity().downgrade();
        let mut all = self.zones.list.clone();
        all.sort_by_key(|z| z.name.to_lowercase());
        let here = self.zones.at(of(self.middle())).map(|i| self.zones.list[i].id.clone());
        let row = |z: Zone| {
            let (id, on) = (z.id.clone(), Some(&z.id) == here.as_ref());
            let go = act(page.clone(), move |p| {
                p.go_to_zone(&id);
                true
            });
            let row = MenuEntry::item(z.name, go).checked(on);
            match z.color {
                Some(rgb) => row.swatch(gpui::rgb(rgb).into()),
                None => row,
            }
        };
        all.into_iter().map(row).collect()
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Modifiers, TestAppContext};
    use serde_json::Value;

    use super::*;

    #[gpui::test]
    fn a_zone_is_painted_and_gone_to(cx: &mut TestAppContext) {
        let (page, cx, mut told) = super::super::people::tests::page(cx);
        page.update_in(cx, |p, window, cx| {
            p.core_canvas(&json!({"nodes": [], "links": []}), cx);
            p.fitted = true;
            p.view = View { pan: (500.0, 400.0), zoom: 0.5 };
            p.new_zone((0.0, 0.0), window, cx);
        });
        cx.run_until_parked();
        let mut sent = move || told().into_iter().filter(|v| v["cmd"] == "zone").collect::<Vec<Value>>();
        let first = sent();
        assert_eq!((first.len(), &first[0]["op"], &first[0]["chunks"]), (1, &json!("paint"), &json!([[0, 0, 1]])));
        let id = first[0]["id"].clone();
        // a chunk is 192 px here: two on, as one stroke
        let at = |x: f32, y: f32| point(px(x), px(y));
        cx.simulate_mouse_down(at(500., 400.), MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(at(700., 400.), MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(at(880., 400.), MouseButton::Left, Modifiers::default());
        assert!(sent().is_empty());
        cx.simulate_mouse_up(at(880., 400.), MouseButton::Left, Modifiers::default());
        let all = sent();
        assert_eq!((all.len(), &all[0]["id"], &all[0]["chunks"]), (1, &id, &json!([[0, 0, 3]])));
        // the box with Shift; Escape takes the stroke back
        cx.simulate_mouse_down(at(500., 200.), MouseButton::Left, Modifiers::shift());
        cx.simulate_mouse_move(at(700., 400.), MouseButton::Left, Modifiers::shift());
        page.read_with(cx, |p, _| assert_eq!(p.zones.list[0].chunks.len(), 5));
        page.update(cx, |p, _| assert!(p.cancel_stroke() && p.zones.list[0].chunks.len() == 3));
        cx.simulate_mouse_up(at(700., 400.), MouseButton::Left, Modifiers::shift());
        assert!(sent().is_empty());
        page.update_in(cx, |p, window, cx| {
            assert!(p.zones_button(true, cx).is_none(), "one zone");
            // (one bar at a time)
            p.search(window, cx);
            assert!(!p.zoning() && p.finder.is_some());
            p.close_find(window, cx);
        });
        cx.executor().advance_clock(motion::EXIT * 2);
        cx.run_until_parked();
        let zone = |id: &str, x: i32| json!({"id": id, "name": id, "color": "#57ab5a", "chunks": [[x, 0, 2]]});
        page.update(cx, |p, cx| {
            assert!(p.zoning.is_none());
            p.core_seen(&json!({"seq": u64::MAX}), cx);
            p.core_canvas(&json!({"nodes": [], "links": [], "zones": [zone("far", 1000), zone("near", 0)]}), cx);
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("canvas-zone").is_some());
        // left of the toolbar, and at the right over it on a small screen
        let (list, tools) = (cx.debug_bounds("zones-list").unwrap(), cx.debug_bounds("canvas-tools").unwrap());
        assert!(list.right() < tools.left() && list.center().y == tools.center().y, "{list:?} {tools:?}");
        cx.simulate_resize(gpui::size(px(400.), px(800.)));
        cx.run_until_parked();
        // (a frame later, as in the window)
        page.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        let (list, tools) = (cx.debug_bounds("zones-list").unwrap(), cx.debug_bounds("canvas-tools").unwrap());
        assert!(list.right() == px(384.) && list.bottom() < tools.top(), "{list:?} {tools:?}");
        page.update(cx, |p, cx| {
            p.go_to_zone("far");
            assert_eq!(p.zones.at(of(p.middle())), Some(0));
            assert!(p.areas(Theme::colors(cx), &p.tints(cx)).fills.len() == 1);
        });
    }
}
