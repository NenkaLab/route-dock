//! What the others on the canvas are at (app/src/controller/people.rs, `doing`): the blocks and links they selected, their
//! selection box, and what they drag or type before it is let go. What this one is at is told the same way, and which of
//! its own edits are in the board the core sent, so that an older board does not put them back.

use std::{collections::HashMap, time::Duration};

use gpui::{Context, Focusable, Hsla, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};
use serde_json::{Value, json};

use super::{CanvasPage, FAR, people::Person};
use crate::{
    canvas::{
        bends::Bent,
        board::{End, Gesture},
        geom::{P, Rect},
        notes,
    },
    theme::{shape, typescale},
    ui::StyledExt,
};

/// how often it is told while it goes on
const EVERY: f64 = 0.08;
/// how soon a block is most of the way to where it was dragged (about as far behind as the pointer that drags it)
const EASE: f32 = 0.05;
/// a selected note among the `keys`
const NOTE: &str = "note:";
/// around what is selected: off its own ring, one person's off another's
const OFF: f32 = 4.0;
const RING: f32 = 2.0;

/// Something others move.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Thing {
    Block(String),
    Note(String),
    /// a point a link bends at
    Bend(End, End, usize),
}

struct Moving {
    at: P,
    /// None: it was let go, and goes to where the core has it
    to: Option<P>,
}

#[derive(Default)]
pub(super) struct Live {
    /// the number of the last edit the core was sent, and of the last one it did
    sent: u64,
    seen: u64,
    /// what the others were told last and when, and whether the next time is set
    told: Value,
    told_at: f64,
    waiting: bool,
    moving: HashMap<Thing, Moving>,
    stepped: f64,
}

/// What somebody is at.
#[derive(Debug, Default)]
pub(super) struct Doing {
    keys: Vec<String>,
    links: Vec<(End, End)>,
    /// their selection box: the corner it began at, the other as it is shown, and where that goes
    area: Option<(P, P, P)>,
    moved: Vec<(Thing, P)>,
    lines: Vec<Bent>,
    pub text: Option<(String, String)>,
}

/// What is painted of the others.
#[derive(Default)]
pub(super) struct Marks {
    /// (box, corner, colour)
    pub rings: Vec<(Rect, f32, Hsla)>,
    pub areas: Vec<(Rect, Hsla)>,
    /// (link, colour)
    pub links: Vec<(u32, Hsla)>,
}

fn point(v: &Value) -> P {
    let n = |i: usize| v[i].as_f64().unwrap_or(0.0) as f32;
    (n(0), n(1))
}

fn list(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

fn end(key: &Value, lane: &Value) -> End {
    (key.as_str().unwrap_or("").into(), lane.as_u64().unwrap_or(0) as usize)
}

impl Doing {
    fn read(v: &Value, before: &Doing) -> Self {
        let text = |v: &Value| v.as_str().unwrap_or("").to_string();
        let placed =
            |v: &Value| (text(&v[0]), (v[1].as_f64().unwrap_or(0.0) as f32, v[2].as_f64().unwrap_or(0.0) as f32));
        let lines: Vec<Bent> = list(&v["lines"])
            .map(|l| (end(&l["from"], &l["out"]), end(&l["to"], &l["in"]), list(&l["points"]).map(point).collect()))
            .collect();
        let bends = lines.iter().flat_map(|(from, to, points)| {
            points.iter().enumerate().map(|(i, p)| (Thing::Bend(from.clone(), to.clone(), i), *p))
        });
        let blocks = list(&v["at"]).map(placed).map(|(k, p)| (Thing::Block(k), p));
        let notes = list(&v["notes"]).map(placed).map(|(k, p)| (Thing::Note(k), p));
        let area = v["box"].as_array().filter(|b| b.len() == 4).map(|b| {
            let n = |i: usize| b[i].as_f64().unwrap_or(0.0) as f32;
            let (from, to) = ((n(0), n(1)), (n(2), n(3)));
            let shown = before.area.filter(|a| a.0 == from).map_or(from, |a| a.1);
            (from, shown, to)
        });
        Self {
            keys: list(&v["keys"]).map(text).collect(),
            links: list(&v["links"]).map(|l| (end(&l[0], &l[1]), end(&l[2], &l[3]))).collect(),
            area,
            moved: blocks.chain(notes).chain(bends).collect(),
            lines,
            text: v["text"].is_array().then(|| (text(&v["text"][0]), text(&v["text"][1]))),
        }
    }
}

/// Some of the way from `a` to `b`; there, once it is nearer than `near`.
fn eased(a: P, b: P, part: f32, near: f32) -> P {
    let at = (a.0 + (b.0 - a.0) * part, a.1 + (b.1 - a.1) * part);
    if (b.0 - at.0).hypot(b.1 - at.1) <= near { b } else { at }
}

impl CanvasPage {
    /// An edit of the board, which shows here already.
    pub(super) fn send_edit(&mut self, mut v: Value) {
        if self.on_core() {
            self.live.sent += 1;
            v["seq"] = json!(self.live.sent);
            self.send(v);
        }
    }

    /// Whether the core has not done all of the edits made here yet: a board it sends now is older than what shows.
    pub(super) fn ahead(&self) -> bool {
        self.live.seen < self.live.sent
    }

    /// The core did the edits up to this one (ev "seen"). The board with them came before.
    pub fn core_seen(&mut self, v: &Value, cx: &mut Context<Self>) {
        self.live.seen = self.live.seen.max(v["seq"].as_u64().unwrap_or(0));
        self.catch_up(cx);
    }

    /// The core starts over with this window: it knows of no edits under way.
    pub fn core_anew(&mut self) {
        self.live.seen = self.live.sent;
    }

    /// Shows the board that waited, if nothing holds it off any more.
    pub(super) fn catch_up(&mut self, cx: &mut Context<Self>) {
        if let Some(c) = self.pending.take() {
            self.core_canvas(&c, cx);
            cx.notify();
        }
    }

    // this one

    fn doing(&self, window: &Window, cx: &Context<Self>) -> Value {
        let b = &self.board;
        let tenth = |v: f32| (f64::from(v) * 10.0).round() / 10.0;
        let place = |key: &str, p: P| json!([key, tenth(p.0), tenth(p.1)]);
        let mut out = json!({});
        let mut put = |k: &str, all: Vec<Value>| {
            if !all.is_empty() {
                out[k] = all.into();
            }
        };
        let typed = self.notes.typed_in(window, cx);
        let keys = b.selected_keys().into_iter().filter(|k| !k.is_empty());
        put("keys", keys.chain(typed.map(|id| format!("{NOTE}{id}"))).map(Value::from).collect());
        let links = b.links.iter().filter(|l| b.selected_links.contains(&l.id)).filter_map(|l| b.ends(l));
        put("links", links.map(|(from, to)| json!([from.0, from.1, to.0, to.1])).collect());
        if let Gesture::Select { start, now, .. } = b.gesture {
            put("box", [start.0, start.1, now.0, now.1].map(|v| json!(tenth(v))).into());
        }
        let (at, lines) = b.dragged();
        put("at", at.iter().map(|(k, x, y)| place(k, (*x, *y))).collect());
        let line = |(from, to, points): &Bent| {
            let points: Vec<_> = points.iter().map(|p| [tenth(p.0), tenth(p.1)]).collect();
            json!({"from": from.0, "out": from.1, "to": to.0, "in": to.1, "points": points})
        };
        put("lines", lines.iter().map(line).collect());
        put("notes", self.note_dragged().iter().map(|(id, p)| place(id, *p)).collect());
        put("text", self.notes.unsent_text().map(|(id, t)| vec![json!(id), json!(t)]).unwrap_or_default());
        out
    }

    /// Tells the others what this one is at, if that changed: at once, but not more often than `EVERY`.
    pub(super) fn tell_doing(&mut self, window: &Window, cx: &mut Context<Self>) {
        if !self.told_to_somebody() || self.live.waiting {
            return;
        }
        let doing = self.doing(window, cx);
        if doing == self.live.told {
            return;
        }
        let now = self.now(cx);
        let wait = self.live.told_at + EVERY - now;
        if wait > 0.0 {
            self.live.waiting = true;
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_secs_f64(wait)).await;
                // (drawing tells it)
                let _ = this.update(cx, |t, cx| {
                    t.live.waiting = false;
                    cx.notify();
                });
            })
            .detach();
            return;
        }
        (self.live.told, self.live.told_at) = (doing.clone(), now);
        let mut msg = doing;
        msg["cmd"] = json!("doing");
        self.send(msg);
    }

    /// The core has this window on the canvas anew: at nothing yet.
    pub(super) fn doing_anew(&mut self) {
        self.live.told = json!({});
    }

    // the others

    /// Somebody is at something else (ev "doing").
    pub fn core_doing(&mut self, v: &Value, cx: &mut Context<Self>) {
        let Some(p) = self.people.others.iter_mut().find(|p| Some(p.id) == v["id"].as_u64()) else { return };
        let was = std::mem::take(&mut p.doing);
        p.doing = Doing::read(&v["doing"], &was);
        if was.text.is_some() || p.doing.text.is_some() {
            self.show_texts(was.text.map(|t| t.0), cx);
        }
        self.aim_moving();
        cx.notify();
    }

    /// What the others move now goes where they have it; what they let go of, where the core has it.
    pub(super) fn aim_moving(&mut self) {
        self.live.moving.values_mut().for_each(|m| m.to = None);
        let moved: Vec<_> = self.people.others.iter().flat_map(|p| p.doing.moved.clone()).collect();
        // (a point added meanwhile is not on this board yet)
        for (from, to, points) in self.people.others.iter().flat_map(|p| &p.doing.lines) {
            self.board.put_bends(from, to, points);
        }
        for (thing, to) in moved {
            let Some(at) = self.live.moving.get(&thing).map(|m| m.at).or_else(|| self.place_of(&thing)) else {
                continue;
            };
            self.live.moving.insert(thing, Moving { at, to: Some(to) });
        }
    }

    /// Where it is on this board.
    fn place_of(&self, thing: &Thing) -> Option<P> {
        match thing {
            Thing::Block(key) => self.board.place_of(key),
            Thing::Note(id) => self.notes.list.iter().find(|n| n.id == *id).map(|n| (n.x, n.y)),
            Thing::Bend(from, to, i) => self.board.bends_of(from, to)?.get(*i).copied(),
        }
    }

    /// Where the core has it (also on a board that waits to be shown).
    fn kept(&self, thing: &Thing) -> Option<P> {
        let waits = |list: &str, name: &str, id: &str| {
            let n = self.pending.as_ref()?[list].as_array()?.iter().find(|n| n[name] == *id)?;
            Some((n["x"].as_f64()? as f32, n["y"].as_f64()? as f32))
        };
        match thing {
            Thing::Block(key) => waits("nodes", "key", key).or_else(|| self.mine.place_of(key)),
            Thing::Note(id) => waits("notes", "id", id).or_else(|| self.place_of(thing)),
            Thing::Bend(from, to, i) => self.mine.bends_of(from, to)?.get(*i).copied(),
        }
    }

    /// It is being dragged here too: that is what shows.
    fn drags_here(&self, thing: &Thing) -> bool {
        match (thing, &self.board.gesture) {
            (Thing::Block(key), Gesture::Move { .. }) => {
                self.board.shown_as(key).is_some_and(|n| self.board.selected.contains(&n.id))
            }
            (Thing::Bend(..), Gesture::Move { .. } | Gesture::Bend { .. }) => true,
            _ => false,
        }
    }

    /// Moves what the others drag on to now. Whether any of it still goes on.
    pub(super) fn step_live(&mut self, cx: &Context<Self>) -> bool {
        let now = self.now(cx);
        let dt = (now - self.live.stepped).clamp(0.0, 0.1) as f32;
        self.live.stepped = now;
        let part = if cx.reduce_motion() { 1.0 } else { 1.0 - (-dt / EASE).exp() };
        let near = 0.3 / self.view.zoom;
        let mut goes = false;
        for p in &mut self.people.others {
            if let Some((_, shown, to)) = &mut p.doing.area {
                *shown = eased(*shown, *to, part, near);
                goes |= shown != to;
            }
        }
        let things: Vec<Thing> = self.live.moving.keys().cloned().collect();
        for thing in things {
            let m = &self.live.moving[&thing];
            let (at, aim) = (m.at, m.to);
            let Some(to) = aim.or_else(|| self.kept(&thing)) else {
                self.live.moving.remove(&thing);
                self.bends_back(&thing);
                continue;
            };
            let at = eased(at, to, part, near);
            goes |= at != to;
            if !self.drags_here(&thing) {
                self.put(&thing, at);
            }
            if aim.is_none() && at == to {
                self.live.moving.remove(&thing);
                self.bends_back(&thing);
            } else if let Some(m) = self.live.moving.get_mut(&thing) {
                m.at = at;
            }
        }
        goes
    }

    fn put(&mut self, thing: &Thing, at: P) {
        match thing {
            Thing::Block(key) => self.board.place(key, at),
            // (drawn where it moves: `note_at`)
            Thing::Note(_) => {}
            Thing::Bend(from, to, i) => self.board.put_bend(from, to, *i, at),
        }
    }

    /// A link with as many points as the core has for it.
    fn bends_back(&mut self, thing: &Thing) {
        let Thing::Bend(from, to, _) = thing else { return };
        let moved = |t: &Thing| matches!(t, Thing::Bend(f, t, _) if f == from && t == to);
        if self.drags_here(thing) || self.live.moving.keys().any(moved) {
            return;
        }
        if let Some(points) = self.mine.bends_of(from, to).map(<[P]>::to_vec) {
            self.board.put_bends(from, to, &points);
        }
    }

    /// On a board that just came: what the others drag is where it was shown.
    pub(super) fn live_on_board(&mut self) {
        for (from, to, points) in self.people.others.iter().flat_map(|p| &p.doing.lines) {
            self.board.put_bends(from, to, points);
        }
        let all: Vec<(Thing, P)> = self.live.moving.iter().map(|(t, m)| (t.clone(), m.at)).collect();
        all.iter().for_each(|(t, at)| self.put(t, *at));
    }

    /// Where a note is drawn.
    pub(super) fn note_at(&self, n: &notes::Note) -> P {
        if self.live.moving.is_empty() {
            return (n.x, n.y);
        }
        self.live.moving.get(&Thing::Note(n.id.clone())).map_or((n.x, n.y), |m| m.at)
    }

    /// What the others are typing (id, text).
    pub(super) fn texts(&self) -> Vec<(String, String)> {
        self.people.others.iter().filter_map(|p| p.doing.text.clone()).collect()
    }

    /// What is painted of the others.
    pub(super) fn marks(&self) -> Marks {
        let (mut out, z) = (Marks::default(), self.view.zoom);
        let mut rings: HashMap<(i32, i32), u32> = HashMap::new();
        for p in &self.people.others {
            for (r, corner) in self.held_by(p) {
                let r = self.view.rect_to_screen(&r);
                // (more than one person has it: one ring around another)
                let n = rings.entry((r.x as i32, r.y as i32)).or_default();
                let off = OFF * (*n + 1) as f32 + RING * *n as f32;
                *n += 1;
                out.rings.push((r.inflate(off), corner * z + off, p.color));
            }
            for (from, to) in &p.doing.links {
                out.links.extend(self.board.link_by(from, to).map(|l| (l.id, p.color)));
            }
            if let Some((from, now, _)) = p.doing.area {
                out.areas.push((self.view.rect_to_screen(&Rect::span(from, now)), p.color));
            }
        }
        out
    }

    /// The blocks and notes `p` has selected: their boxes and corners.
    fn held_by(&self, p: &Person) -> Vec<(Rect, f32)> {
        let mut seen = Vec::new();
        let notes = p.doing.keys.iter().filter_map(|k| k.strip_prefix(NOTE));
        let notes: Vec<_> = notes.filter_map(|id| self.notes.list.iter().find(|n| n.id == id)).collect();
        for n in p.doing.keys.iter().filter_map(|k| self.board.shown_as(k)) {
            // (a collapsed group's blocks are one)
            if !seen.contains(&n.id) {
                seen.push(n.id);
            }
        }
        let blocks = seen.into_iter().filter_map(|id| self.board.node(id));
        let blocks = blocks.map(|n| (n.rect(), if n.port.is_some() { n.rect().h / 2.0 } else { 16.0 }));
        blocks.chain(notes.into_iter().map(|n| (self.note_rect(n), 12.0))).collect()
    }

    /// Whose selection it is, by the first of it: a colour alone does not say.
    pub(super) fn held_names(&self) -> Vec<impl IntoElement + use<>> {
        let (w, h) = self.size();
        let screen = Rect::new(0.0, 0.0, w, h);
        let mut tags: Vec<(i32, i32)> = Vec::new();
        let mut out = Vec::new();
        for p in self.people.others.iter().filter(|_| self.view.zoom >= FAR) {
            let boxes = self.held_by(p).into_iter().map(|(r, _)| self.view.rect_to_screen(&r));
            let Some(r) = boxes.filter(|r| r.intersects(&screen)).min_by(|a, b| a.y.total_cmp(&b.y)) else { continue };
            // (one over another where several have the same)
            let place = (r.x as i32, r.y as i32);
            let up = tags.iter().filter(|t| **t == place).count() as f32;
            tags.push(place);
            out.push(
                div()
                    .absolute()
                    .right(px(w - r.x - r.w - OFF))
                    .top(px(r.y - 26.0 - 20.0 * up))
                    .max_w(px(r.w.max(96.0)))
                    .px(px(6.))
                    .py(px(1.))
                    .rounded(shape::SMALL)
                    .bg(p.color)
                    .text_color(p.on_color())
                    .type_style(typescale::LABEL_SMALL)
                    .whitespace_nowrap()
                    .truncate()
                    .debug_selector(|| format!("held-by-{}", p.id))
                    .child(p.name.clone()),
            );
        }
        out
    }
}

impl super::notes::Notes {
    /// The note whose text has the keyboard.
    fn typed_in(&self, window: &Window, cx: &Context<CanvasPage>) -> Option<String> {
        self.list
            .iter()
            .find(|n| self.field(&n.id).is_some_and(|f| f.focus_handle(cx).is_focused(window)))
            .map(|n| n.id.clone())
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, point as at_px};

    use super::*;
    use crate::pages::canvas::people::tests::Heard;

    fn board(a: P) -> Value {
        json!({"nodes": [
            {"key": "a", "kind": 0, "title": "a", "x": a.0, "y": a.1, "ins": 0, "outs": 1},
            {"key": "b", "kind": 2, "title": "b", "x": 400, "y": 0, "ins": 1, "outs": 0},
        ], "links": [{"from": "a", "out": 0, "to": "b", "in": 0, "points": [[300, 40]]}],
        "notes": [{"id": "n", "x": 0, "y": 300, "color": 0, "text": "one"}]})
    }

    /// The canvas with that board and somebody else on it, and what it says to the core.
    fn page(cx: &mut TestAppContext) -> (Entity<CanvasPage>, &mut VisualTestContext, Heard) {
        let (page, cx, mut said) = super::super::people::tests::page(cx);
        page.update(cx, |p, cx| {
            p.core_canvas(&board((0.0, 0.0)), cx);
            p.core_people(
                &json!({"me": 1, "may": true, "list": [{"id": 2, "color": 0, "name": "mina", "pc": false, "held": false}]}),
                cx,
            );
            p.view = crate::canvas::geom::View { pan: (100.0, 100.0), zoom: 1.0 };
            cx.notify();
        });
        cx.run_until_parked();
        said();
        (page, cx, said)
    }

    fn doing(page: &Entity<CanvasPage>, cx: &mut VisualTestContext, v: Value) {
        page.update(cx, |p, cx| p.core_doing(&json!({"id": 2, "doing": v}), cx));
        settle(page, cx);
    }

    fn settle(page: &Entity<CanvasPage>, cx: &mut VisualTestContext) {
        for _ in 0..40 {
            cx.executor().advance_clock(Duration::from_millis(16));
            page.update(cx, |_, cx| cx.notify());
            cx.run_until_parked();
        }
    }

    fn place(page: &Entity<CanvasPage>, cx: &mut VisualTestContext, key: &str) -> P {
        page.read_with(cx, |p, _| p.board.place_of(key).unwrap())
    }

    #[gpui::test]
    fn what_another_selects_and_drags_shows_here(cx: &mut TestAppContext) {
        let (page, cx, _) = page(cx);
        doing(&page, cx, json!({"keys": ["a", "note:n"], "links": [["a", 0, "b", 0]], "box": [0, 0, 200, 100]}));
        page.read_with(cx, |p, _| {
            let m = p.marks();
            assert_eq!((m.rings.len(), m.links.len(), m.areas.len()), (2, 1, 1));
            assert_eq!((m.areas[0].0.w, m.areas[0].0.h), (200.0, 100.0));
            assert!(p.board.selected.is_empty());
        });
        assert!(cx.debug_bounds("held-by-2").is_some());
        // a block, a bend and a note on their way
        doing(
            &page,
            cx,
            json!({"at": [["a", 50, 60]], "lines": [{"from": "a", "out": 0, "to": "b", "in": 0, "points": [[310, 90]]}],
                "notes": [["n", 20, 330]]}),
        );
        assert_eq!(place(&page, cx, "a"), (50.0, 60.0));
        page.read_with(cx, |p, _| {
            assert_eq!(p.board.links[0].points, [(310.0, 90.0)]);
            assert_eq!(p.note_at(&p.notes.list[0]), (20.0, 330.0));
        });
        // a board that comes meanwhile does not put it back
        page.update(cx, |p, cx| p.core_canvas(&board((0.0, 0.0)), cx));
        assert_eq!(place(&page, cx, "a"), (50.0, 60.0));
        // given up: all of it goes back
        doing(&page, cx, json!({}));
        assert_eq!(place(&page, cx, "a"), (0.0, 0.0));
        page.read_with(cx, |p, _| {
            assert_eq!(p.board.links[0].points, [(300.0, 40.0)]);
            assert_eq!(p.note_at(&p.notes.list[0]), (0.0, 300.0));
            assert!(p.live.moving.is_empty());
        });
    }

    #[gpui::test]
    fn typing_shows_and_goes_with_who_typed(cx: &mut TestAppContext) {
        let (page, cx, _) = page(cx);
        let text = |cx: &mut VisualTestContext| {
            page.read_with(cx, |p, cx| {
                let f = p.notes.field("n").map(|f| f.read(cx).text().to_string());
                (p.notes.list[0].text.clone(), f)
            })
        };
        doing(&page, cx, json!({"text": ["n", "one two"]}));
        assert_eq!(text(cx), ("one two".into(), Some("one two".into())));
        page.update(cx, |p, cx| p.core_people(&json!({"me": 1, "may": true, "list": []}), cx));
        settle(&page, cx);
        assert_eq!(text(cx), ("one".into(), Some("one".into())));
    }

    #[gpui::test]
    fn a_letter_being_composed_is_not_written_over(cx: &mut TestAppContext) {
        use gpui::EntityInputHandler as _;
        let (page, cx, _told) = page(cx);
        let field = page.read_with(cx, |p, _| p.notes.field("n").unwrap().clone());
        let text = |cx: &mut VisualTestContext| field.read_with(cx, |f, _| f.text().to_string());
        field.update_in(cx, |f, window, cx| f.replace_and_mark_text_in_range(None, "하", None, window, cx));
        // (sent while it is still composed)
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        doing(&page, cx, json!({"text": ["n", "one하 two"]}));
        assert_eq!(text(cx), "one하");
        field.update_in(cx, |f, window, cx| f.replace_and_mark_text_in_range(None, "한", None, window, cx));
        field.update_in(cx, |f, window, cx| f.replace_text_in_range(None, "한", window, cx));
        assert_eq!(text(cx), "one한");
    }

    #[gpui::test]
    fn an_older_board_does_not_put_an_edit_back(cx: &mut TestAppContext) {
        let (page, cx, mut said) = page(cx);
        let from = page.read_with(cx, |p, _| {
            let r = p.view.rect_to_screen(&p.board.nodes[0].rect());
            p.bounds.unwrap().origin + at_px(px(r.x + 40.0), px(r.y + r.h / 2.0))
        });
        let to = from + at_px(px(0.0), px(160.0));
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(from + at_px(px(0.0), px(80.0)), MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
        settle(&page, cx);
        // the others see it on its way
        let now = said();
        assert!(now.iter().any(|v| v["cmd"] == "doing" && v["at"][0][0] == "a"), "{now:?}");
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        settle(&page, cx);
        let there = place(&page, cx, "a");
        assert!(there.1 > 100.0);
        let now = said();
        let seq = now.iter().find(|v| v["cmd"] == "move").unwrap()["seq"].clone();
        assert!(now.iter().rfind(|v| v["cmd"] == "doing").unwrap()["at"].is_null());
        page.update(cx, |p, cx| {
            // (sent before the core had the move)
            p.core_canvas(&board((0.0, 0.0)), cx);
            assert_eq!(p.board.place_of("a"), Some(there));
            p.core_canvas(&board((7.0, 7.0)), cx);
            p.core_seen(&json!({"seq": seq}), cx);
            assert_eq!(p.board.place_of("a"), Some((7.0, 7.0)));
        });
    }
}
