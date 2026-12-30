//! The canvas page's notes and minimap. Notes (the core keeps them) are moved by their top strip, typed into in place,
//! and sent after a pause in typing. A press or drag on the minimap brings that part into view.

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    rc::Rc,
    time::Duration,
};

use gpui::{
    AnyElement, AppContext, ClickEvent, Context, CursorStyle, Entity, IntoElement, MouseButton, MouseDownEvent,
    ParentElement, Role, SharedString, Styled, Subscription, Window, canvas, div, prelude::*, px,
};
use routedock_core::i18n::tr;
use serde_json::json;

use super::{CanvasPage, FAR};
use crate::{
    canvas::{
        board::on_grid,
        chunk,
        geom::{P, Rect},
        notes::{self, MAP_EDGE, MAP_H, MAP_W, Map, NOTE_H, NOTE_W, Note},
        stack::Layer,
    },
    theme::{ColorRoles, color::Custom, typescale},
    ui::{
        ButtonSize, IconButton, StyledExt, TextArea, elevation, focus_shown_inside,
        icon::Icon,
        icon_button::IconButtonStyle,
        ripple::{self, Ripple, RippleExt},
        text_field::TextChanged,
    },
};

/// where the minimap's shapes are cut off (a line on its edge still shows)
const MASK: f32 = MAP_EDGE - 1.0;

/// How long typing pauses before a note's text goes to the core.
const TYPING_PAUSE: Duration = Duration::from_millis(600);

/// The notes' state on the page: what the core sent, each one's text box, the one being moved.
#[derive(Default)]
pub(super) struct Notes {
    pub list: Vec<Note>,
    fields: HashMap<String, (Entity<TextArea>, Subscription)>,
    /// the note held by its strip: its id, where the press was (screen px) and how far it has moved
    drag: Option<(String, P, P)>,
    /// bumped by each keystroke, so only the last pause sends
    typing: u64,
    /// notes typed into whose text has not gone to the core yet (a board it sends meanwhile keeps what is typed)
    unsent: HashSet<String>,
    /// each one's text as the core has it, for when somebody who was typing in it leaves
    kept: HashMap<String, String>,
    /// how high each is drawn (world px): its text makes it higher. None: not drawn yet
    heights: Rc<RefCell<HashMap<String, f32>>>,
    pub minimap: bool,
    /// The minimap while it is held (the view follows the pointer): it stays as it was then, or it would run away.
    pub map_held: Option<Map>,
}

impl Notes {
    fn height(&self, id: &str) -> Option<f32> {
        self.heights.borrow().get(id).copied()
    }

    pub(super) fn field(&self, id: &str) -> Option<&Entity<TextArea>> {
        self.fields.get(id).map(|f| &f.0)
    }

    /// The text typed here that the core does not have yet: the note and its text.
    pub(super) fn unsent_text(&self) -> Option<(&str, &str)> {
        let n = self.list.iter().find(|n| self.unsent.contains(&n.id))?;
        Some((&n.id, &n.text))
    }

    /// Puts another text in note `id`'s box; its height is not known until it is drawn. Not under a letter that is being
    /// composed: that is typed when it ends, and sent.
    fn put(&self, id: &str, f: &Entity<TextArea>, text: &str, cx: &mut Context<CanvasPage>) {
        if f.read(cx).text() != text && !f.read(cx).composing() {
            self.heights.borrow_mut().remove(id);
            f.update(cx, |f, cx| f.change_text(text, cx));
        }
    }
}

impl CanvasPage {
    /// The notes in the core's canvas, with a text box each (one being typed into keeps what is typed).
    pub(super) fn set_notes(&mut self, canvas: &serde_json::Value, cx: &mut Context<Self>) {
        self.notes.list = notes::from_json(canvas);
        self.notes.kept = self.notes.list.iter().map(|n| (n.id.clone(), n.text.clone())).collect();
        for (id, text) in self.texts() {
            self.notes.list.iter_mut().filter(|n| n.id == id).for_each(|n| n.text.clone_from(&text));
        }
        for n in self.notes.list.iter_mut().filter(|n| self.notes.unsent.contains(&n.id)) {
            if let Some((f, _)) = self.notes.fields.get(&n.id) {
                n.text = f.read(cx).text().to_string();
            }
        }
        let ids: Vec<String> = self.notes.list.iter().map(|n| n.id.clone()).collect();
        self.notes.fields.retain(|id, _| ids.contains(id));
        self.notes.heights.borrow_mut().retain(|id, _| ids.contains(id));
        for n in self.notes.list.clone() {
            match self.notes.fields.get(&n.id) {
                Some((f, _)) => {
                    if !self.notes.unsent.contains(&n.id) {
                        self.notes.put(&n.id, f, &n.text, cx);
                    }
                }
                None => {
                    let f = cx.new(|cx| {
                        let mut f = TextArea::new(cx).placeholder(tr("Note")).label(tr("Note"));
                        f.set_text(&n.text, cx);
                        f
                    });
                    let id = n.id.clone();
                    let sub = cx.subscribe(&f, move |this, _, e: &TextChanged, cx| this.note_typed(&id, &e.0, cx));
                    self.notes.fields.insert(n.id, (f, sub));
                }
            }
        }
    }

    /// A note's text changed: kept here now, sent once typing pauses.
    fn note_typed(&mut self, id: &str, text: &str, cx: &mut Context<Self>) {
        if let Some(n) = self.notes.list.iter_mut().find(|n| n.id == id) {
            n.text = text.to_string();
        }
        self.notes.typing += 1;
        self.notes.unsent.insert(id.to_string());
        let round = self.notes.typing;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TYPING_PAUSE).await;
            let _ = this.update(cx, |this, cx| {
                if this.notes.typing != round {
                    return;
                }
                // (another note may have been typed in just before)
                for id in std::mem::take(&mut this.notes.unsent) {
                    if let Some(text) = this.notes.list.iter().find(|n| n.id == id).map(|n| n.text.clone()) {
                        this.send_edit(json!({"cmd": "note", "op": "text", "id": id, "text": text}));
                    }
                }
                // (the others are told that it is typed)
                cx.notify();
            });
        })
        .detach();
        // (the others see it as it is typed)
        cx.notify();
    }

    /// The texts of notes `ids`, which others were typing in, and of those they are typing in.
    pub(super) fn show_texts(&mut self, ids: impl IntoIterator<Item = String>, cx: &mut Context<Self>) {
        let live = self.texts();
        let kept = ids.into_iter().filter(|id| live.iter().all(|t| t.0 != *id));
        let kept: Vec<_> = kept.filter_map(|id| Some((id.clone(), self.notes.kept.get(&id)?.clone()))).collect();
        for (id, text) in live.into_iter().chain(kept).filter(|t| !self.notes.unsent.contains(&t.0)) {
            let Some(n) = self.notes.list.iter_mut().find(|n| n.id == id) else { continue };
            n.text.clone_from(&text);
            if let Some((f, _)) = self.notes.fields.get(&id) {
                self.notes.put(&id, f, &text, cx);
            }
        }
    }

    /// The note that is dragged here and has moved: its id, and where it is now.
    pub(super) fn note_dragged(&self) -> Option<(String, P)> {
        let (id, _, by) = self.notes.drag.as_ref().filter(|d| d.2 != (0.0, 0.0))?;
        let n = self.notes.list.iter().find(|n| n.id == *id)?;
        let by = self.note_by(n, *by);
        Some((id.clone(), (n.x + by.0, n.y + by.1)))
    }

    /// The box of a note where it is drawn, as high as its text makes it.
    pub(super) fn note_rect(&self, n: &Note) -> Rect {
        let (x, y) = self.note_dragged().filter(|d| d.0 == n.id).map_or_else(|| self.note_at(n), |d| d.1);
        Rect::new(x, y, NOTE_W, self.notes.height(&n.id).unwrap_or(NOTE_H))
    }

    fn delete_note(&mut self, id: &str) {
        self.notes.list.retain(|n| n.id != id);
        self.notes.fields.remove(id);
        self.send_edit(json!({"cmd": "note", "op": "delete", "id": id, "x": 0, "y": 0}));
    }

    pub(super) fn send(&self, v: serde_json::Value) {
        if self.on_core() {
            self.core.as_ref().inspect(|c| c.send(&v));
        }
    }

    /// The pointer moved: a note held by its strip follows, or the view follows the held minimap. Whether it was
    /// one of those.
    pub(super) fn notes_pointer_moved(&mut self, s: P, held: bool) -> bool {
        if !held {
            return self.notes_pointer_up(s);
        }
        if let Some((_, from, by)) = &mut self.notes.drag {
            *by = (s.0 - from.0, s.1 - from.1);
            return true;
        }
        if self.notes.map_held.is_some() {
            self.map_look(s);
            return true;
        }
        false
    }

    /// How far (world px) note `n` goes when it is dragged by `by` on screen.
    fn note_by(&self, n: &Note, by: P) -> P {
        let at = (n.x, n.y);
        let mut by = (by.0 / self.view.zoom, by.1 / self.view.zoom);
        if self.snap {
            let to = on_grid((at.0 + by.0, at.1 + by.1));
            by = (to.0 - at.0, to.1 - at.1);
        }
        chunk::held(&Rect::new(at.0, at.1, NOTE_W, self.notes.height(&n.id).unwrap_or(NOTE_H)), by)
    }

    /// The button came up: a moved note goes where it was let go. Whether a note or the minimap was held.
    pub(super) fn notes_pointer_up(&mut self, s: P) -> bool {
        let held = self.notes.map_held.take().is_some();
        let Some((id, from, _)) = self.notes.drag.take() else { return held };
        let by = (s.0 - from.0, s.1 - from.1);
        if by.0.abs() + by.1.abs() < self.view.zoom {
            return true;
        }
        let Some(by) = self.notes.list.iter().find(|n| n.id == id).map(|n| self.note_by(n, by)) else { return true };
        if let Some(n) = self.notes.list.iter_mut().find(|n| n.id == id) {
            n.x += by.0;
            n.y += by.1;
            let (x, y) = (n.x, n.y);
            self.send_edit(json!({"cmd": "note", "op": "move", "id": id, "x": x, "y": y}));
        }
        true
    }

    /// Each with the open group whose box it lies on.
    pub(super) fn note_views(
        &self,
        c: &ColorRoles,
        stack: &[Layer],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<(Option<usize>, AnyElement)> {
        let z = self.view.zoom;
        let (w, h) = self.size();
        let screen = Rect::new(0.0, 0.0, w, h);
        let on = c.on_tertiary_container;
        let mut out = Vec::new();
        for n in &self.notes.list {
            let r = self.note_rect(n);
            let (x, y) = (r.x + NOTE_W / 2.0, r.y + NOTE_H / 2.0);
            let mut open = stack.iter().rev().filter_map(|l| l.group);
            let on_group = open.find(|&g| self.board.group_rect(g).is_some_and(|r| r.contains((x, y))));
            let r = self.view.rect_to_screen(&r);
            // (one not drawn yet may be higher than it is known to be)
            if self.notes.height(&n.id).is_some() && !r.inflate(16.0).intersects(&screen) {
                continue;
            }
            let id = n.id.clone();
            let roles = *c;
            let close_id = SharedString::from(format!("note-x-{id}"));
            let press = ripple::state(&close_id, window, cx);
            let ripple = Ripple::new(&close_id, &press, on, cx).radius(px(13.0 * z));
            let close = ripple::track(
                div()
                    .id(close_id)
                    .role(Role::Button)
                    .aria_label(tr("Delete the note"))
                    .focusable()
                    .tab_stop(true)
                    .focus_visible(move |s| focus_shown_inside(s, &roles, on.opacity(0.0), on))
                    .size(px(26.0 * z))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .cursor_pointer()
                    .hover(|d| d.bg(on.opacity(0.08)))
                    .child(Icon::new("close").size(px(16.0 * z)).color(on))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener({
                        let id = id.clone();
                        move |this, _, _, cx| {
                            this.delete_note(&id);
                            cx.notify();
                        }
                    })),
                press,
            )
            .ripple(ripple);
            let held = self.notes.drag.as_ref().is_some_and(|d| d.0 == n.id);
            let strip = div()
                .id(SharedString::from(format!("note-strip-{id}")))
                .flex()
                .items_center()
                .justify_between()
                .h(px(28.0 * z))
                .pl(px(12.0 * z))
                .pr(px(2.0 * z))
                .cursor(if held { CursorStyle::ClosedHand } else { CursorStyle::OpenHand })
                .zoomed_type(typescale::LABEL_SMALL, z)
                .text_color(on.opacity(crate::theme::tokens::state::QUIET))
                .child(tr("Note"))
                .child(close)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener({
                        let id = id.clone();
                        move |this, e: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.notes.drag = Some((id.clone(), this.local(e.position), (0.0, 0.0)));
                            cx.notify();
                        }
                    }),
                );
            let body = self.notes.fields.get(&n.id).filter(|_| z >= FAR).map(|(f, _)| {
                div()
                    .px(px(12.0 * z))
                    .pb(px(12.0 * z))
                    .zoomed_type(typescale::BODY_MEDIUM, z)
                    .text_color(on)
                    .child(f.clone())
            });
            out.push((
                on_group,
                div()
                    .id(SharedString::from(format!("note-{id}")))
                    .role(Role::Note)
                    .aria_label(SharedString::from(format!("{}: {}", tr("Note"), n.text)))
                    .absolute()
                    .left(px(r.x))
                    .top(px(r.y))
                    .w(px(NOTE_W * z))
                    // (from afar its text is not there to make it higher)
                    .min_h(px(if body.is_some() { NOTE_H * z } else { r.h }))
                    .flex()
                    .flex_col()
                    .rounded(px(12.0 * z))
                    .bg(c.tertiary_container)
                    .shadow(elevation(c, if held { 3 } else { 1 }))
                    // (the board under it takes no presses; the wheel still zooms it)
                    .block_mouse_except_scroll()
                    .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                    .child(strip)
                    .when(body.is_some(), |d| {
                        let (heights, id) = (self.notes.heights.clone(), n.id.clone());
                        let page = cx.entity().downgrade();
                        let measure = canvas(
                            move |b, _, cx| {
                                let now = f32::from(b.size.height) / z;
                                let was = heights.borrow_mut().insert(id, now);
                                if was.is_none_or(|was| (was - now).abs() > 0.5) {
                                    // (the minimap and the others' marks go by it)
                                    cx.defer(move |cx| {
                                        let _ = page.update(cx, |_, cx| cx.notify());
                                    });
                                }
                            },
                            |_, _, _, _| (),
                        );
                        d.child(measure.absolute().inset_0())
                    })
                    .children(body)
                    .into_any_element(),
            ));
        }
        out
    }

    /// the minimap's map of the board now (None with nothing on it)
    pub(super) fn map(&self) -> Option<Map> {
        self.notes.map_held.or_else(|| Map::new(&self.all_boxes(), self.view.visible(self.size())))
    }

    /// the minimap's top-left corner in the canvas (screen px)
    fn map_corner(&self) -> P {
        let (w, _) = self.size();
        (w - MAP_W - 16.0, 56.0)
    }

    /// Brings the world point under screen point `s` on the minimap to the middle of the view.
    fn map_look(&mut self, s: P) {
        let Some(m) = self.map() else { return };
        self.follow_none();
        let o = self.map_corner();
        let p = (s.0 - o.0, s.1 - o.1);
        let p = (p.0.clamp(0.0, MAP_W), p.1.clamp(0.0, MAP_H));
        self.aim(m.to_world(p));
    }

    pub fn set_minimap(&mut self, on: bool) {
        self.notes.minimap = on;
    }

    pub(super) fn toggle_minimap(&mut self) {
        self.notes.minimap = !self.notes.minimap;
        let on = self.notes.minimap;
        if self.core.is_some() && self.from_core {
            self.core.as_ref().inspect(|c| c.send(&json!({"cmd": "canvas_minimap", "on": on})));
        }
    }

    pub fn set_snap(&mut self, on: bool) {
        self.snap = on;
    }

    pub(super) fn toggle_snap(&mut self) {
        self.snap = !self.snap;
        if self.core.is_some() && self.from_core {
            let on = self.snap;
            self.core.as_ref().inspect(|c| c.send(&json!({"cmd": "canvas_snap", "on": on})));
        }
    }

    /// The minimap, when it is on and the board has something.
    pub(super) fn minimap_view(
        &self,
        c: &ColorRoles,
        tints: &HashMap<u32, Custom>,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.notes.minimap {
            return None;
        }
        let m = self.map()?;
        let shapes = self.drawn(|r| m.to_map(r), None, c, tints);
        let corner = self.map_corner();
        Some(
            div()
                .id("canvas-minimap")
                .role(Role::Figure)
                .aria_label(tr("Minimap"))
                .absolute()
                .left(px(corner.0))
                .top(px(corner.1))
                .w(px(MAP_W))
                .h(px(MAP_H))
                .rounded(px(12.))
                .overflow_hidden()
                .bg(c.surface_container_high.opacity(0.92))
                .shadow(elevation(c, 2))
                .block_mouse_except_scroll()
                .cursor(CursorStyle::Crosshair)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, e: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.notes.map_held = this.map();
                        this.map_look(this.local(e.position));
                        cx.notify();
                    }),
                )
                .child(
                    div().absolute().inset(px(MASK)).overflow_hidden().child(
                        canvas(|_, _, _| (), move |b, (), window, _| shapes.paint(b, window))
                            .absolute()
                            .left(px(-MASK))
                            .top(px(-MASK))
                            .w(px(MAP_W))
                            .h(px(MAP_H)),
                    ),
                )
                .child(
                    div()
                        .debug_selector(|| "atlas-open".into())
                        .absolute()
                        .right(px(4.))
                        .bottom(px(4.))
                        .occlude()
                        .child(
                            IconButton::new("atlas-open", "open_in_full", tr("Open the map"))
                                .style(IconButtonStyle::Tonal)
                                .size(ButtonSize::ExtraSmall)
                                .on_click(cx.listener(|t, _: &ClickEvent, window, cx| t.open_atlas(window, cx))),
                        ),
                )
                .into_any_element(),
        )
    }
}
