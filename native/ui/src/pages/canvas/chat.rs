//! Chat between those on the canvas now (app/src/controller/people.rs passes it on and keeps none of it): the lines
//! lie on the canvas at the right without a container and let presses through; Enter opens the box under them.

use std::{collections::VecDeque, time::Duration};

use gpui::{
    AppContext, ClickEvent, Context, Entity, Focusable, FontWeight, HighlightStyle, Hsla, IntoElement, KeyDownEvent,
    ParentElement, Role, SharedString, Styled, StyledText, Subscription, Window, div, prelude::*, px,
};
use routedock_core::i18n::tr;
use serde_json::{Value, json};

use super::{CanvasPage, people};
use crate::{
    theme::{ColorRoles, Theme, color, typescale},
    ui::{IconButton, StyledExt, TextField, elevation, icon_button::IconButtonStyle, motion, text_field::TextChanged},
};

/// how long a line stays while the box is closed, and then takes to go
pub(super) const STAY: Duration = Duration::from_secs(10);
const FADE: f32 = 0.6;
const KEPT: usize = 60;
/// characters in one message, as in the core
const LONGEST: usize = 200;
/// the core drops more than one over this in `FLOOD` seconds
const OFTEN: usize = 5;
const FLOOD: f64 = 5.5;
const WIDTH: f32 = 340.0;
const BOX: f32 = 48.0;

struct Line {
    name: String,
    color: u32,
    text: String,
    /// when it came (`CanvasPage::now`)
    at: f64,
}

#[derive(Default)]
pub(super) struct Chat {
    lines: VecDeque<Line>,
    /// (kept while closed: what was typed is still there)
    field: Option<(Entity<TextField>, Subscription)>,
    pub open: bool,
    sent: Vec<f64>,
    /// the last one was too soon after the others
    flooded: bool,
}

impl CanvasPage {
    pub(super) fn open_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.told_to_somebody() {
            return;
        }
        self.close_find(window, cx);
        if self.chat.field.is_none() {
            let field = cx.new(|cx| TextField::new(tr("Message"), cx).search());
            let typed = cx.subscribe(&field, |t, _, _: &TextChanged, cx| {
                t.chat.flooded = false;
                cx.notify();
            });
            self.chat.field = Some((field, typed));
        }
        self.chat.open = true;
        if let Some((field, _)) = &self.chat.field {
            window.focus(&field.focus_handle(cx), cx);
        }
        cx.notify();
    }

    fn close_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.chat.open = false;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Sends what is typed. `stay`: the box stays open for more (a finger has no Enter to open it again).
    fn say(&mut self, stay: bool, window: &mut Window, cx: &mut Context<Self>) {
        let now = self.now(cx);
        let Some((field, _)) = &self.chat.field else { return };
        let field = field.clone();
        let text = field.read(cx).text().trim().to_string();
        if !text.is_empty() {
            self.chat.sent.retain(|t| now - t < FLOOD);
            self.chat.flooded = self.chat.sent.len() >= OFTEN;
            if self.chat.flooded || text.chars().count() > LONGEST {
                return cx.notify();
            }
            self.chat.sent.push(now);
            self.send(json!({"cmd": "chat", "text": text}));
            field.update(cx, |f, cx| f.set_text("", cx));
        }
        if stay {
            window.focus(&field.focus_handle(cx), cx);
            cx.notify();
        } else {
            self.close_chat(window, cx);
        }
    }

    /// Somebody said something, maybe this one (ev "chat").
    pub fn core_chat(&mut self, v: &Value, cx: &mut Context<Self>) {
        let at = self.now(cx);
        let name = v["name"].as_str().filter(|n| !n.is_empty()).map(String::from);
        let name = name.unwrap_or_else(|| if v["pc"] == true { "PC".into() } else { tr("Guest") });
        let color = people::COLORS[v["color"].as_u64().unwrap_or(0) as usize % people::COLORS.len()];
        let text = v["text"].as_str().unwrap_or("").to_string();
        self.chat.lines.push_back(Line { name, color, text, at });
        if self.chat.lines.len() > KEPT {
            self.chat.lines.pop_front();
        }
    }

    /// How far from the canvas's lower edge the chat starts: over the bars and the buttons in the corner.
    fn chat_bottom(&self) -> f32 {
        let corner = if self.cornered() { self.corner_bottom() + 40.0 } else { 0.0 };
        self.bars().max(corner) + 8.0
    }

    fn chat_width(&self) -> f32 {
        WIDTH.min(self.size().0 - 32.0)
    }

    /// The lines that show, and whether one of them is going.
    pub(super) fn chat_lines(
        &self,
        c: &ColorRoles,
        now: f64,
        still: bool,
        cx: &gpui::App,
    ) -> (bool, Option<impl IntoElement + use<>>) {
        let open = self.chat.open;
        let left = |l: &Line| match (now - l.at - STAY.as_secs_f64()) as f32 {
            _ if open => 1.0,
            over if still => f32::from(u8::from(over < 0.0)),
            over => (1.0 - over / FADE).clamp(0.0, 1.0),
        };
        let all = self.chat.lines.iter().enumerate();
        let shown: Vec<(usize, &Line, f32)> = all.map(|(i, l)| (i, l, left(l))).filter(|l| l.2 > 0.0).collect();
        if shown.is_empty() {
            return (false, None);
        }
        let fading = shown.iter().any(|l| l.2 < 1.0);
        let t = Theme::get(cx);
        let (halo, ink) = (c.surface_container_lowest, c.on_surface);
        let line = |(i, l, seen): (usize, &Line, f32)| {
            // (as a zone's name is: the pointer's own colour is too light to read on a light canvas)
            let name = color::custom(l.color, t.seed, t.dark, t.settings.contrast).accent;
            let said = SharedString::from(format!("{}  {}", l.name, l.text));
            let text = |name: Hsla| {
                let bold =
                    HighlightStyle { color: Some(name), font_weight: Some(FontWeight::SEMIBOLD), ..Default::default() };
                StyledText::new(said.clone()).with_highlights([(0..l.name.len(), bold)])
            };
            let around = [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0), (-0.7, -0.7), (0.7, 0.7)];
            div()
                .id(("chat-line", i))
                .role(Role::ListItem)
                .aria_label(said.clone())
                .relative()
                .flex_none()
                .opacity(seen)
                // (no container behind it: this sets it off from the blocks and links it lies on)
                .children(
                    around.map(|(x, y)| {
                        div().absolute().left(px(x)).top(px(y)).w_full().text_color(halo).child(text(halo))
                    }),
                )
                .child(div().relative().w_full().text_color(ink).child(text(name)))
        };
        let (_, h) = self.size();
        let bottom = self.chat_bottom() + if open { BOX + 12.0 } else { 0.0 };
        let el = div()
            .id("chat-lines")
            .role(Role::Log)
            .aria_label(tr("Chat"))
            .absolute()
            .right(px(16.))
            .bottom(px(bottom))
            .w(px(self.chat_width()))
            .max_h(px((h * if open { 0.5 } else { 0.35 }).min(h - bottom - 100.0).max(40.0)))
            .p(px(2.))
            .overflow_hidden()
            .flex()
            .flex_col()
            .justify_end()
            .gap(px(4.))
            .type_style(typescale::BODY_MEDIUM)
            .children(shown.into_iter().map(line));
        (fading, Some(el))
    }

    pub(super) fn chat_box(&self, c: &ColorRoles, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let (field, _) = self.chat.field.as_ref().filter(|_| self.chat.open)?;
        let long = field.read(cx).text().trim().chars().count();
        let wrong = match (self.chat.flooded, long > LONGEST) {
            (true, _) => Some(tr("Too many messages. Try again in a moment.")),
            (_, true) => Some(format!("{long}/{LONGEST}")),
            _ => None,
        };
        let send = IconButton::new("chat-send", "send", tr("Send"))
            .disabled(long == 0 || long > LONGEST)
            .on_click(cx.listener(|t, _: &ClickEvent, window, cx| t.say(true, window, cx)));
        let bar = div()
            .id("chat-box")
            .debug_selector(|| "chat-box".into())
            .occlude()
            .h(px(BOX))
            .pl(px(16.))
            .pr(px(4.))
            .flex()
            .items_center()
            .gap(px(4.))
            .rounded_full()
            .bg(c.surface_container_high)
            .shadow(elevation(c, 2))
            .on_key_down(cx.listener(|t, e: &KeyDownEvent, window, cx| {
                let typing = t.chat.field.as_ref().is_some_and(|f| f.0.read(cx).is_focused(window));
                match e.keystroke.key.as_str() {
                    "enter" if typing => {
                        cx.stop_propagation();
                        t.say(false, window, cx)
                    }
                    "escape" => {
                        cx.stop_propagation();
                        t.close_chat(window, cx)
                    }
                    _ => {}
                }
            }))
            .child(div().flex_1().min_w(px(0.)).child(field.clone()))
            .child(send);
        let wrong = wrong.map(|text| {
            div()
                .id("chat-wrong")
                .role(Role::Status)
                .aria_label(text.clone())
                .absolute()
                .top(px(BOX + 2.0))
                .left(px(16.))
                .type_style(typescale::BODY_SMALL)
                .text_color(c.error)
                .child(text)
        });
        Some(
            div()
                .absolute()
                .right(px(16.))
                .bottom(px(self.chat_bottom() + if wrong.is_some() { 12.0 } else { 0.0 }))
                .w(px(self.chat_width()))
                .child(motion::appear(bar, "chat-in", true, motion::From::Below(8.0)))
                .children(wrong),
        )
    }

    /// Whether the corner has a button.
    fn cornered(&self) -> bool {
        let free = !self.inspecting() && self.zoning.is_none() && self.finder.is_none();
        let zones = self.zones.list.len() > 1 && !super::toolbar::zones_beside(self.size().0);
        free && (zones || self.told_to_somebody())
    }

    /// (over the toolbar where that leaves no room beside it)
    fn corner_bottom(&self) -> f32 {
        if super::toolbar::room_beside(self.size().0, self.zones.list.len() > 1) { 28.0 } else { 88.0 }
    }

    /// The buttons at the lower right: the zones where they are not beside the toolbar, and the chat.
    pub(super) fn corner(&self, c: &ColorRoles, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        if !self.cornered() {
            return None;
        }
        let lift = |el| div().rounded_full().shadow(elevation(c, 3)).child(el);
        let chat = self.told_to_somebody().then(|| {
            let button = IconButton::new("chat-open", "chat", tr("Chat")).style(IconButtonStyle::Tonal).on_click(
                cx.listener(|t, _: &ClickEvent, window, cx| match t.chat.open {
                    true => t.close_chat(window, cx),
                    false => t.open_chat(window, cx),
                }),
            );
            div().debug_selector(|| "chat-open".into()).child(button)
        });
        let zones = self.zones_button(false, cx).map(IntoElement::into_any_element);
        Some(
            div()
                .absolute()
                .right(px(16.))
                .bottom(px(self.corner_bottom()))
                .occlude()
                .flex()
                .gap(px(8.))
                .children(chat.map(IntoElement::into_any_element).into_iter().chain(zones).map(lift)),
        )
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Modifiers, TestAppContext, point};

    use super::*;

    #[gpui::test]
    fn enter_opens_it_and_sends(cx: &mut TestAppContext) {
        let (page, cx, mut told) = super::super::people::tests::page(cx);
        cx.update(|_, cx| crate::ui::text_field::bind_keys(cx));
        let mut said = move || told().into_iter().filter(|v| v["cmd"] == "chat").collect::<Vec<Value>>();
        let open = |page: &Entity<CanvasPage>, cx: &mut gpui::VisualTestContext| {
            cx.run_until_parked();
            page.read_with(cx, |p, _| p.chat.open)
        };
        page.update_in(cx, |p, window, cx| window.focus(&p.focus, cx));
        cx.simulate_keystrokes("enter");
        assert!(!open(&page, cx), "nobody is there");
        let one = |id: u64| json!({"id": id, "color": id, "name": format!("p{id}"), "pc": false, "held": false});
        page.update(cx, |p, cx| p.core_people(&json!({"me": 1, "may": true, "list": [one(1), one(3)]}), cx));
        // (a block: Enter is its editor's)
        page.update(cx, |p, _| p.board.selected = [p.board.nodes[0].id].into());
        cx.simulate_keystrokes("enter");
        assert!(!open(&page, cx));
        page.update(cx, |p, _| p.board.selected.clear());
        cx.simulate_keystrokes("enter");
        assert!(open(&page, cx) && cx.debug_bounds("chat-box").is_some());
        // (letters and Delete stay in the box)
        cx.simulate_input("hi there");
        cx.simulate_keystrokes("enter");
        assert_eq!(said(), [json!({"cmd": "chat", "text": "hi there"})]);
        assert!(!open(&page, cx));
        // empty: only closed; Escape keeps what was typed
        cx.simulate_keystrokes("enter enter");
        assert!(!open(&page, cx) && said().is_empty());
        cx.simulate_keystrokes("enter");
        cx.simulate_input("wait");
        cx.simulate_keystrokes("escape enter");
        assert!(open(&page, cx));
        page.read_with(cx, |p, cx| assert_eq!(p.chat.field.as_ref().unwrap().0.read(cx).text(), "wait"));
        cx.simulate_keystrokes("enter");
        // too long, and too many at once: not sent, and still there
        cx.simulate_keystrokes("enter");
        cx.simulate_input(&"a".repeat(201));
        cx.simulate_keystrokes("enter");
        assert!(open(&page, cx));
        cx.simulate_keystrokes("backspace enter");
        for text in ["3", "4", "5"] {
            cx.simulate_keystrokes("enter");
            cx.simulate_input(text);
            cx.simulate_keystrokes("enter");
        }
        assert_eq!(said().len(), 4);
        page.read_with(cx, |p, cx| {
            assert!(p.chat.open && p.chat.flooded && p.chat.field.as_ref().unwrap().0.read(cx).text() == "5");
        });
        // a press on the canvas closes it
        cx.simulate_click(point(px(400.), px(300.)), Modifiers::default());
        assert!(!open(&page, cx));
    }

    #[gpui::test]
    fn lines_go_after_a_while_and_come_back_with_the_box(cx: &mut TestAppContext) {
        let (page, cx, _told) = super::super::people::tests::page(cx);
        let shown = |cx: &mut gpui::VisualTestContext| {
            page.update(cx, |p, cx| {
                let (c, now) = (*Theme::colors(cx), p.now(cx));
                p.chat_lines(&c, now, true, cx).1.is_some()
            })
        };
        assert!(!shown(cx));
        page.update(cx, |p, cx| p.core_chat(&json!({"name": "mina", "color": 1, "text": "hello"}), cx));
        assert!(shown(cx));
        cx.executor().advance_clock(STAY + Duration::from_secs(1));
        assert!(!shown(cx));
        page.update(cx, |p, _| p.chat.open = true);
        assert!(shown(cx));
        // (the core starts over: maybe for somebody else)
        page.update(cx, |p, _| p.people_again());
        assert!(!shown(cx));
    }
}
