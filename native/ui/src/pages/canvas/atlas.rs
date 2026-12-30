//! The board drawn small: what the minimap shows, and the map that opens from it over the whole canvas, moved and
//! zoomed on its own. A click on it goes there.

use std::collections::HashMap;

use gpui::{
    Bounds, Context, CursorStyle, FocusHandle, Hsla, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement, PathBuilder, Pixels, Role, ScrollEvent, SharedString, Styled, Window, canvas, div,
    point, prelude::*, px, size,
};
use routedock_core::i18n::tr;

use super::{CanvasPage, groups, map_color};
use crate::{
    canvas::{
        chunk,
        geom::{P, Rect, View},
        zones::{self, Zone, of, runs},
    },
    theme::{ColorRoles, color::Custom, shape, typescale},
    ui::{IconButton, StyledExt, elevation, focus, icon_button::IconButtonStyle, motion},
};

const MARGIN: f32 = 72.0;
/// closer than this the canvas itself is better
const NEAREST: f32 = 0.6;
const STEP: f32 = 1.4;
/// a zone smaller than this (px) is a pin
const PIN: f32 = 28.0;
/// how near to a pin a press is still on it
const REACH: f32 = 18.0;
/// a press that moves less than this is a click
const CLICK: f32 = 4.0;

pub(super) struct Atlas {
    view: View,
    /// where all of it shows
    whole: View,
    focus: FocusHandle,
    /// where it is held, the pan it had there, and whether it has moved
    held: Option<(P, P, bool)>,
}

/// The board's shapes, already where they are drawn.
pub(super) struct Shapes {
    zones: Vec<(Rect, Hsla)>,
    edges: Vec<(Rect, Hsla)>,
    groups: Vec<(Rect, Hsla, Hsla)>,
    links: Vec<Vec<P>>,
    blocks: Vec<(Rect, Hsla)>,
    notes: Vec<Rect>,
    view: Rect,
    link: Hsla,
    note: Hsla,
    here: Hsla,
}

impl Shapes {
    pub fn paint(&self, b: Bounds<Pixels>, window: &mut Window) {
        let o = b.origin;
        let at = |r: &Rect| Bounds::new(o + point(px(r.x), px(r.y)), size(px(r.w.max(1.5)), px(r.h.max(1.5))));
        for (r, color) in &self.zones {
            // (on whole pixels: rows side by side show no seam)
            let (x, y) = (r.x.round(), r.y.round());
            let r = Rect::new(x, y, ((r.x + r.w).round() - x).max(2.0), ((r.y + r.h).round() - y).max(2.0));
            window.paint_quad(gpui::fill(at(&r), color.opacity(0.22)));
        }
        for (r, color) in &self.edges {
            window.paint_quad(gpui::fill(at(r), color.opacity(0.7)));
        }
        for (r, fill, outline) in &self.groups {
            window.paint_quad(gpui::quad(at(r), px(2.), *fill, px(1.), *outline, Default::default()));
        }
        // (all in one path)
        let mut wires = PathBuilder::stroke(px(1.));
        for line in &self.links {
            wires.move_to(o + point(px(line[0].0), px(line[0].1)));
            line[1..].iter().for_each(|p| wires.line_to(o + point(px(p.0), px(p.1))));
        }
        if let Some(p) = (!self.links.is_empty()).then(|| wires.build().ok()).flatten() {
            window.paint_path(p, self.link.opacity(0.6));
        }
        for (r, color) in &self.blocks {
            window.paint_quad(gpui::fill(at(r), *color).corner_radii(px(1.5)));
        }
        for r in &self.notes {
            window.paint_quad(gpui::fill(at(r), self.note).corner_radii(px(1.5)));
        }
        // the part in view: an outline over a faint fill
        let v = at(&self.view);
        window.paint_quad(gpui::fill(v, self.here.opacity(0.1)));
        let mut path = PathBuilder::stroke(px(1.5));
        path.move_to(v.origin);
        path.line_to(point(v.right(), v.top()));
        path.line_to(point(v.right(), v.bottom()));
        path.line_to(point(v.left(), v.bottom()));
        path.close();
        if let Ok(p) = path.build() {
            window.paint_path(p, self.here);
        }
    }
}

/// The lines around zone `z` where it ends; none where its chunks are too small on the map to have any.
fn edges(z: &Zone, to: &impl Fn(&Rect) -> Rect, screen: &Rect) -> Vec<Rect> {
    let mut out = vec![];
    for &(x, y) in &z.chunks {
        let r = to(&zones::rect((x, y)));
        if r.w < 4.0 || !r.intersects(screen) {
            continue;
        }
        let line = 1.5;
        let sides = [
            ((x, y - 1), Rect::new(r.x, r.y, r.w, line)),
            ((x, y + 1), Rect::new(r.x, r.y + r.h - line, r.w, line)),
            ((x - 1, y), Rect::new(r.x, r.y, line, r.h)),
            ((x + 1, y), Rect::new(r.x + r.w - line, r.y, line, r.h)),
        ];
        out.extend(sides.into_iter().filter(|(c, _)| !z.chunks.contains(c)).map(|s| s.1));
    }
    out
}

/// Lines between chunks, or between ever more of them the smaller they are; none past the canvas's border.
fn grid(view: View, screen: &Rect) -> Vec<Rect> {
    let mut step = chunk::CHUNK;
    while step * view.zoom < 40.0 {
        step *= 2.0;
    }
    let b = chunk::BORDER;
    let all = view.rect_to_screen(&Rect::new(-b, -b, 2.0 * b, 2.0 * b));
    let (x0, y0) = (all.x.max(0.0), all.y.max(0.0));
    let (x1, y1) = ((all.x + all.w).min(screen.w), (all.y + all.h).min(screen.h));
    // (half a chunk off: 0 / 0 is around the middle)
    let half = chunk::CHUNK / 2.0;
    let lines = |pan: f32, from: f32, to: f32| {
        let first = ((from - pan) / view.zoom / step - half / step).ceil();
        let at = move |i: usize| ((first + i as f32) * step + half) * view.zoom + pan;
        (0..).map(at).take_while(move |v| *v <= to)
    };
    let upright = lines(view.pan.0, x0, x1).map(|x| Rect::new(x, y0, 1.0, y1 - y0));
    let level = lines(view.pan.1, y0, y1).map(|y| Rect::new(x0, y, x1 - x0, 1.0));
    upright.chain(level).collect()
}

impl CanvasPage {
    /// Everything on the board, zones too, as boxes.
    pub(super) fn all_boxes(&self) -> Vec<Rect> {
        let mut out: Vec<Rect> = self.board.nodes.iter().map(|n| n.rect()).collect();
        out.extend(self.notes.list.iter().map(|n| self.note_rect(n)));
        out.extend(self.zones.list.iter().filter_map(Zone::rect));
        out
    }

    /// The board where `to` puts it. `screen`: what of that shows, if its zones are outlined.
    pub(super) fn drawn(
        &self,
        to: impl Fn(&Rect) -> Rect,
        screen: Option<Rect>,
        c: &ColorRoles,
        tints: &HashMap<u32, Custom>,
    ) -> Shapes {
        let spot = |p: P| {
            let r = to(&Rect::new(p.0, p.1, 0.0, 0.0));
            (r.x, r.y)
        };
        let mut out = Shapes {
            zones: vec![],
            edges: vec![],
            groups: vec![],
            links: vec![],
            blocks: vec![],
            notes: self.notes.list.iter().map(|n| to(&self.note_rect(n))).collect(),
            view: to(&self.view.visible(self.size())),
            link: c.outline,
            note: c.tertiary_container,
            here: c.primary,
        };
        for z in &self.zones.list {
            let color = self.zone_color(z, c, tints);
            for row in runs(&z.chunks).as_array().into_iter().flatten() {
                let n = |i: usize| row[i].as_i64().unwrap_or(0) as i32;
                let (first, last) = ((n(0), n(1)), (n(0) + n(2) - 1, n(1)));
                out.zones.push((to(&zones::rect(first).union(&zones::rect(last))), color));
            }
            if let Some(screen) = &screen {
                out.edges.extend(edges(z, &to, screen).into_iter().map(|r| (r, color)));
            }
        }
        for g in self.board.stack().iter().filter_map(|l| l.group) {
            let (fill, outline, _) = groups::colors(self.board.groups[g].color, false, c, tints);
            out.groups.extend(self.board.group_rect(g).map(|r| (to(&r), fill, outline)));
        }
        // (from corner to corner: this small a curve is not seen)
        for line in self.board.links.iter().filter_map(|l| self.board.line(l)) {
            let ends = line.pieces().iter().map(|b| spot(b.p3));
            out.links.push([spot(line.pieces()[0].p0)].into_iter().chain(ends).collect());
        }
        let block = |n: &crate::canvas::board::Node| (to(&n.rect()), map_color(n, c, tints).opacity(self.seen(n.id)));
        out.blocks = self.board.nodes.iter().map(block).collect();
        out
    }

    /// Opens the map with everything on it, and the place the canvas shows.
    pub(super) fn open_atlas(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let here = self.view.visible(self.size());
        let all = self.all_boxes().iter().fold(here, |a, r| a.union(r));
        let (w, h) = self.size();
        let room = |v: f32| (v - 2.0 * MARGIN).max(v / 2.0);
        let zoom = (room(w) / all.w).min(room(h) / all.h).min(NEAREST);
        let mid = (all.x + all.w / 2.0, all.y + all.h / 2.0);
        let view = View { pan: (w / 2.0 - mid.0 * zoom, h / 2.0 - mid.1 * zoom), zoom };
        self.notes.map_held = None;
        // (the pointer is on the map from now on, not at a place of the canvas)
        self.pointer_out(cx);
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        self.atlas = Some(Atlas { view, whole: view, focus, held: None });
        cx.notify();
    }

    pub(super) fn close_atlas(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.atlas.take().is_some() {
            window.focus(&self.focus, cx);
            cx.notify();
        }
    }

    fn atlas_zoom(&mut self, factor: f32, at: P) {
        let Some(a) = &mut self.atlas else { return };
        let w = a.view.to_world(at);
        let zoom = (a.view.zoom * factor).clamp(a.whole.zoom / 2.0, NEAREST);
        a.view = View { zoom, pan: (at.0 - w.0 * zoom, at.1 - w.1 * zoom) };
        self.atlas_pan(self.atlas.as_ref().map_or((0.0, 0.0), |a| a.view.pan));
    }

    /// Moves the map to `pan`, its middle staying on the canvas.
    fn atlas_pan(&mut self, pan: P) {
        let (w, h) = self.size();
        let Some(a) = &mut self.atlas else { return };
        a.view.pan = pan;
        let mid = chunk::inside(a.view.to_world((w / 2.0, h / 2.0)));
        a.view.pan = (w / 2.0 - mid.0 * a.view.zoom, h / 2.0 - mid.1 * a.view.zoom);
    }

    /// The canvas goes to what was clicked: a zone that shows whole on the map, or else the place itself.
    fn atlas_go(&mut self, s: P, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.atlas.as_ref().map(|a| a.view) else { return };
        let (w, h) = self.size();
        let at = chunk::inside(view.to_world(s));
        let on = |z: &&Zone| z.rect().map(|r| view.rect_to_screen(&r));
        let near = |r: &Rect| {
            let (dx, dy) = (r.x + r.w / 2.0 - s.0, r.y + r.h / 2.0 - s.1);
            (dx * dx + dy * dy).sqrt()
        };
        let pins = self.zones.list.iter().filter_map(|z| Some((z, on(&z)?))).filter(|(_, r)| small(r));
        let pin = pins.map(|(z, r)| (z, near(&r))).filter(|p| p.1 <= REACH).min_by(|a, b| a.1.total_cmp(&b.1));
        let under = || self.zones.at(of(at)).map(|i| &self.zones.list[i]);
        let whole = |z: &&Zone| on(z).is_some_and(|r| r.x >= 0.0 && r.y >= 0.0 && r.x + r.w <= w && r.y + r.h <= h);
        let zone = pin.map(|p| p.0).or_else(under).filter(whole).map(|z| z.id.clone());
        self.close_atlas(window, cx);
        self.follow_none();
        match zone {
            Some(id) => self.go_to_zone(&id),
            None => self.aim(at),
        }
    }

    fn atlas_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(a) = &self.atlas else { return false };
        let ((w, h), pan) = (self.size(), a.view.pan);
        let mid = (w / 2.0, h / 2.0);
        match key {
            "escape" => self.close_atlas(window, cx),
            "=" | "+" => self.atlas_zoom(STEP, mid),
            "-" => self.atlas_zoom(1.0 / STEP, mid),
            "0" => self.atlas_whole(),
            "left" => self.atlas_pan((pan.0 + 80.0, pan.1)),
            "right" => self.atlas_pan((pan.0 - 80.0, pan.1)),
            "up" => self.atlas_pan((pan.0, pan.1 + 80.0)),
            "down" => self.atlas_pan((pan.0, pan.1 - 80.0)),
            _ => return false,
        }
        cx.notify();
        true
    }

    fn atlas_whole(&mut self) {
        if let Some(a) = &mut self.atlas {
            a.view = a.whole;
        }
    }

    pub(super) fn atlas_view(
        &self,
        c: &ColorRoles,
        tints: &HashMap<u32, Custom>,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let a = self.atlas.as_ref()?;
        let (view, (w, h)) = (a.view, self.size());
        let screen = Rect::new(0.0, 0.0, w, h);
        let shapes = self.drawn(|r| view.rect_to_screen(r), Some(screen), c, tints);
        let (grid, line) = (grid(view, &screen), c.outline_variant.opacity(0.5));
        let button = |id: &'static str, icon: &'static str, label: &str| {
            IconButton::new(id, icon, tr(label)).style(IconButtonStyle::Tonal)
        };
        let does = |f: fn(&mut Self)| {
            cx.listener(move |t: &mut Self, _: &gpui::ClickEvent, _, cx| {
                f(t);
                cx.notify();
            })
        };
        let zooms = div()
            .absolute()
            .right(px(16.))
            .bottom(px(16.))
            .occlude()
            .flex()
            .flex_col()
            .gap(px(4.))
            .p(px(4.))
            .rounded_full()
            .bg(c.surface_container)
            .shadow(elevation(c, 3))
            .child(IconButton::new("atlas-in", "add", tr("Zoom in")).on_click(does(|t| {
                let (w, h) = t.size();
                t.atlas_zoom(STEP, (w / 2.0, h / 2.0));
            })))
            .child(IconButton::new("atlas-out", "remove", tr("Zoom out")).on_click(does(|t| {
                let (w, h) = t.size();
                t.atlas_zoom(1.0 / STEP, (w / 2.0, h / 2.0));
            })))
            .child(IconButton::new("atlas-fit", "unfold_more", tr("Fit")).on_click(does(Self::atlas_whole)));
        let close = div()
            .debug_selector(|| "atlas-close".into())
            .absolute()
            .top(px(12.))
            .right(px(16.))
            .occlude()
            .rounded_full()
            .shadow(elevation(c, 3))
            .child(button("atlas-close", "close", "Close").on_click(cx.listener(
                |t, _: &gpui::ClickEvent, window, cx| {
                    t.close_atlas(window, cx);
                },
            )));
        let body = div()
            .id("canvas-atlas")
            .debug_selector(|| "canvas-atlas".into())
            .role(Role::Group)
            .aria_label(tr("Map"))
            .size_full()
            .overflow_hidden()
            .occlude()
            .bg(c.surface_container_lowest)
            .cursor(if a.held.is_some_and(|h| h.2) { CursorStyle::ClosedHand } else { CursorStyle::PointingHand })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|t, e: &MouseDownEvent, window, cx| {
                    let s = t.local(e.position);
                    if let Some(a) = &mut t.atlas {
                        a.held = Some((s, a.view.pan, false));
                        window.focus(&a.focus, cx);
                    }
                    window.prevent_default();
                    cx.stop_propagation();
                }),
            )
            .on_mouse_move(cx.listener(|t, e: &MouseMoveEvent, _, cx| {
                let s = t.local(e.position);
                let Some((from, pan, moved)) = t.atlas.as_ref().and_then(|a| a.held) else { return };
                if e.pressed_button != Some(MouseButton::Left) {
                    // (it came up where the map did not see it)
                    t.atlas.iter_mut().for_each(|a| a.held = None);
                    return;
                }
                let by = (s.0 - from.0, s.1 - from.1);
                if moved || by.0.abs() + by.1.abs() >= CLICK {
                    t.atlas.iter_mut().for_each(|a| a.held = Some((from, pan, true)));
                    t.atlas_pan((pan.0 + by.0, pan.1 + by.1));
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|t, e: &MouseUpEvent, window, cx| {
                    let held = t.atlas.as_mut().and_then(|a| a.held.take());
                    if held.is_some_and(|h| !h.2) {
                        t.atlas_go(t.local(e.position), window, cx);
                    }
                    cx.notify();
                }),
            )
            .on_scroll(cx.listener(|t, e: &ScrollEvent, _, cx| {
                let dy = f32::from(e.delta.pixel_delta(px(20.)).y);
                t.atlas_zoom((dy * 0.0025).exp(), t.local(e.position));
                cx.stop_propagation();
                cx.notify();
            }))
            .on_key_down(cx.listener(|t, e: &gpui::KeyDownEvent, window, cx| {
                if t.atlas_key(e.keystroke.key.as_str(), window, cx) {
                    cx.stop_propagation();
                }
            }))
            .child(
                canvas(
                    |_, _, _| (),
                    move |b, (), window, _| {
                        for r in &grid {
                            let at = Bounds::new(b.origin + point(px(r.x), px(r.y)), size(px(r.w), px(r.h)));
                            window.paint_quad(gpui::fill(at, line));
                        }
                        shapes.paint(b, window);
                    },
                )
                .absolute()
                .inset_0()
                .size_full(),
            )
            .children(self.atlas_marks(view, c, tints))
            .child(close)
            .child(zooms);
        let body = motion::appear(focus::trap(body, &a.focus), "atlas-in-view", true, motion::From::Fade);
        Some(div().absolute().inset_0().child(body))
    }

    /// The zones' names, in the middle of each or under its pin, and the others who are here; a name that would lie on
    /// another is left out.
    fn atlas_marks(&self, view: View, c: &ColorRoles, tints: &HashMap<u32, Custom>) -> Vec<impl IntoElement + use<>> {
        let (w, h) = self.size();
        let screen = Rect::new(0.0, 0.0, w, h);
        let mut all: Vec<(&Zone, Rect)> =
            self.zones.list.iter().filter_map(|z| Some((z, view.rect_to_screen(&z.rect()?)))).collect();
        all.retain(|(_, r)| r.inflate(REACH).intersects(&screen));
        all.sort_by(|a, b| (b.1.w * b.1.h).total_cmp(&(a.1.w * a.1.h)));
        let mut taken: Vec<Rect> = vec![];
        // (the names go over everybody's dots)
        let (mut out, mut names) = (vec![], vec![]);
        for (z, r) in all {
            let (mx, my, pin) = (r.x + r.w / 2.0, r.y + r.h / 2.0, small(&r));
            let color = self.zone_color(z, c, tints);
            let long = wide(&z.name, 180.0);
            let place = Rect::new(mx - long / 2.0 - 8.0, if pin { my + 9.0 } else { my - 13.0 }, long + 16.0, 26.0);
            let free = !taken.iter().any(|t| t.intersects(&place));
            if free {
                taken.push(place);
            }
            if pin {
                out.push(
                    div()
                        .absolute()
                        .left(px(mx - 7.0))
                        .top(px(my - 7.0))
                        .size(px(14.))
                        .rounded_full()
                        .bg(color)
                        .border_2()
                        .border_color(c.surface_container_lowest),
                );
            }
            if free {
                names.push(
                    div().absolute().left(px(mx - 110.0)).top(px(place.y)).w(px(220.)).flex().justify_center().child(
                        div()
                            .max_w_full()
                            .px(px(8.))
                            .py(px(2.))
                            .rounded(shape::SMALL)
                            .bg(c.surface_container_lowest.opacity(0.75))
                            .type_style(typescale::LABEL_LARGE)
                            .text_color(color)
                            .truncate()
                            .child(SharedString::from(z.name.clone())),
                    ),
                );
            }
        }
        let around = |at: P| Rect::new(at.0 - 7.0, at.1 - 7.0, 14.0, 14.0);
        let others = self.people.others.iter().filter_map(|p| Some((p, view.to_screen(p.place()?))));
        let others: Vec<_> = others.filter(|(_, at)| around(*at).intersects(&screen)).collect();
        taken.extend(others.iter().map(|(_, at)| around(*at)));
        for (p, at) in others {
            let place = Rect::new(at.0 + 9.0, at.1 - 9.0, wide(&p.name, 140.0) + 12.0, 18.0);
            let free = !taken.iter().any(|t| t.intersects(&place));
            if free {
                taken.push(place);
            }
            let dot = div()
                .absolute()
                .left(px(at.0 - 7.0))
                .top(px(at.1 - 7.0))
                .size(px(14.))
                .rounded_full()
                .bg(p.color)
                .border_2()
                .border_color(c.surface_container_lowest);
            let name = div()
                .absolute()
                .left(px(place.x))
                .top(px(place.y))
                .max_w(px(152.))
                .px(px(6.))
                .rounded(shape::SMALL)
                .bg(p.color)
                .text_color(p.on_color())
                .type_style(typescale::LABEL_SMALL)
                .truncate()
                .child(p.name.clone());
            out.push(dot);
            names.extend(free.then_some(name));
        }
        out.extend(names);
        out
    }
}

/// About how wide `name` gets, at most `most`: Hangul and Chinese characters are twice as wide as Latin ones.
fn wide(name: &str, most: f32) -> f32 {
    name.chars().map(|ch| if ch.is_ascii() { 8.0 } else { 14.0 }).sum::<f32>().min(most)
}

fn small(r: &Rect) -> bool {
    r.w < PIN && r.h < PIN
}

#[cfg(test)]
mod tests {
    use gpui::{Modifiers, TestAppContext};
    use serde_json::json;

    use super::*;

    #[gpui::test]
    fn the_minimap_stays_while_it_is_held(cx: &mut TestAppContext) {
        let (page, cx, _told) = super::super::people::tests::page(cx);
        let zone = |id: &str, x: i32| json!({"id": id, "name": id, "color": "#57ab5a", "chunks": [[x, 0, 2]]});
        page.update(cx, |p, cx| {
            p.core_canvas(&json!({"nodes": [], "links": [], "zones": [zone("far", 900), zone("near", 0)]}), cx);
            p.set_minimap(true);
            p.go_to_zone("near");
            cx.notify();
        });
        cx.run_until_parked();
        let map = |cx: &mut gpui::VisualTestContext| page.read_with(cx, |p, _| (p.map().unwrap(), p.middle().0));
        let at = |x: f32| point(px(1000. - 16. - 200. + x), px(56. + 70.));
        let before = map(cx);
        cx.simulate_mouse_down(at(150.), MouseButton::Left, Modifiers::default());
        let mut far = map(cx).1;
        assert!(far > before.1);
        for x in [160., 170., 170., 180.] {
            cx.simulate_mouse_move(at(x), MouseButton::Left, Modifiers::default());
            let now = map(cx);
            assert_eq!(now.0, before.0);
            assert!(now.1 >= far && (now.1 - before.0.to_world((x, 70.)).0).abs() < 1.0);
            far = now.1;
        }
        cx.simulate_mouse_up(at(180.), MouseButton::Left, Modifiers::default());
        assert_ne!(map(cx).0, before.0);
    }

    #[gpui::test]
    fn the_map_shows_every_zone_and_a_click_goes_there(cx: &mut TestAppContext) {
        let (page, cx, _told) = super::super::people::tests::page(cx);
        let zone = |id: &str, x: i32| json!({"id": id, "name": id, "color": "#57ab5a", "chunks": [[x, 0, 2]]});
        page.update(cx, |p, cx| {
            p.core_canvas(&json!({"nodes": [], "links": [], "zones": [zone("far", 900), zone("near", 0)]}), cx);
            p.set_minimap(true);
            cx.notify();
        });
        cx.run_until_parked();
        // (the minimap is there for zones alone, and its button does not move the view)
        let button = cx.debug_bounds("atlas-open").expect("the minimap's button").center();
        let view = page.read_with(cx, |p, _| p.view);
        cx.simulate_click(button, Modifiers::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("canvas-atlas").is_some());
        let far = page.read_with(cx, |p, _| {
            assert_eq!(p.view, view);
            let a = p.atlas.as_ref().unwrap();
            let on = |id: &str| a.view.rect_to_screen(&p.zones.get(id).unwrap().rect().unwrap());
            let (far, near) = (on("far"), on("near"));
            let (w, h) = p.size();
            for r in [far, near] {
                assert!(small(&r) && r.x > 0.0 && r.x + r.w < w && r.y > 0.0 && r.y + r.h < h, "{r:?}");
            }
            (far.x + far.w / 2.0 + 10.0, far.y + far.h / 2.0)
        });
        // a drag moves the map only
        let at = |p: P| point(px(p.0), px(p.1));
        cx.simulate_mouse_down(at((500., 300.)), MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(at((540., 300.)), MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(at((540., 300.)), MouseButton::Left, Modifiers::default());
        page.read_with(cx, |p, _| {
            assert!(p.view == view && p.atlas.as_ref().is_some_and(|a| a.view.pan.0 > a.whole.pan.0 + 39.0));
        });
        // (the canvas's keys are not the map's)
        cx.simulate_keystrokes("delete 0");
        // beside a pin: its zone
        cx.simulate_click(at(far), Modifiers::default());
        page.read_with(cx, |p, _| {
            assert!(p.atlas.is_none());
            assert_eq!(p.zones.at(of(p.middle())), Some(0));
        });
        page.update_in(cx, |p, window, cx| p.open_atlas(window, cx));
        cx.run_until_parked();
        cx.simulate_keystrokes("escape");
        page.read_with(cx, |p, _| assert!(p.atlas.is_none()));
    }
}
