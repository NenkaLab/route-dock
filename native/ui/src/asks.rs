//! What the web app's browsers ask for, as cards to answer: a new device, a change of one that is in for a while, an
//! account, a new password. They are shown in a window of their own on the PC (`notice.rs`) and over the page of a
//! browser that may approve.

use std::{collections::HashMap, time::Duration};

use gpui::{Context, IntoElement, ParentElement, Render, Role, Styled, Task, Window, div, prelude::*, px};
use routedock_core::i18n::tr;
use serde_json::{Value, json};
use web_time::Instant;

use crate::{
    lock::form::Send,
    theme::{Theme, shape, typescale},
    ui::{Button, ButtonStyle, StyledExt, elevation, focus, scrollbar},
};

/// A card that has just come takes no press: it may have been meant for what was there before.
const CALM: Duration = Duration::from_millis(800);

pub struct Asks {
    send: Send,
    /// on the PC, which alone lets a device in for good
    pc: bool,
    list: Vec<Value>,
    /// when each came, by its id
    came: HashMap<String, Instant>,
    /// answered, until the core says so
    answered: Option<String>,
    _calm: Option<Task<()>>,
}

fn id(ask: &Value) -> &str {
    ask["id"].as_str().unwrap_or("")
}

impl Asks {
    pub fn new(send: Send, pc: bool) -> Self {
        Self { send, pc, list: vec![], came: HashMap::new(), answered: None, _calm: None }
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub fn set(&mut self, list: &Value, cx: &mut Context<Self>) {
        self.list = list.as_array().cloned().unwrap_or_default();
        self.came.retain(|k, _| self.list.iter().any(|a| id(a) == k));
        for a in &self.list {
            self.came.entry(id(a).into()).or_insert_with(Instant::now);
        }
        self.answered = None;
        self._calm = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(CALM).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        }));
        cx.notify();
    }

    /// The answer was not taken (not confirmed, say): it can be given again.
    pub fn again(&mut self, cx: &mut Context<Self>) {
        self.answered = None;
        cx.notify();
    }

    fn calm(&self, id: &str) -> bool {
        self.came.get(id).is_some_and(|t| t.elapsed() < CALM)
    }

    pub fn press(&mut self, id: &str, answer: &str, cx: &mut Context<Self>) {
        if self.calm(id) || self.answered.is_some() {
            return;
        }
        if answer == "open" {
            (self.send)(json!({"cmd": "open_window", "page": crate::app_view::SETTINGS_PAGE}));
        }
        let answer = if answer == "open" { "seen" } else { answer };
        self.answered = Some(id.into());
        (self.send)(json!({"cmd": "web_ask_answer", "id": id, "answer": answer}));
        cx.notify();
    }

    fn words(ask: &Value) -> (String, Option<String>) {
        let user = |t: &str| tr(t).replace("{user}", ask["user"].as_str().unwrap_or(""));
        match ask["kind"].as_str().unwrap_or("") {
            "device" => {
                (tr("A new device asks to be let in"), Some(tr("Let it in only if its screen shows this number")))
            }
            "join" => (user("'{user}' requests an account"), None),
            "forgot" => (user("'{user}' forgot the password"), Some(tr("You can give them a new one in Settings"))),
            _ => (tr("A change waits for approval"), None),
        }
    }

    /// (the answer, its button, how it looks), the last one the most usual
    fn answers(&self, kind: &str) -> Vec<(&'static str, String, ButtonStyle)> {
        let no = ("no", tr("Refuse"), ButtonStyle::Text);
        match kind {
            "device" if self.pc => vec![
                no,
                ("temp", tr("Only for a while"), ButtonStyle::Text),
                ("register", tr("Register"), ButtonStyle::Tonal),
            ],
            "device" => vec![no, ("temp", tr("Let in for a while"), ButtonStyle::Tonal)],
            "change" => vec![no, ("once", tr("Allow"), ButtonStyle::Tonal)],
            _ => vec![("seen", tr("Later"), ButtonStyle::Text), ("open", tr("Open Settings"), ButtonStyle::Tonal)],
        }
    }

    fn card(&self, ask: &Value, cx: &Context<Self>) -> gpui::Stateful<gpui::Div> {
        let c = *Theme::colors(cx);
        let key = id(ask).to_string();
        let kind = ask["kind"].as_str().unwrap_or("");
        let (title, why) = Self::words(ask);
        let waits = self.calm(&key) || self.answered.is_some();
        let lines: Vec<String> = (ask["lines"].as_array().into_iter().flatten())
            .filter_map(Value::as_str)
            .filter(|l| !l.is_empty())
            .map(String::from)
            .collect();
        let text = |t: String| div().type_style(typescale::BODY_MEDIUM).text_color(c.on_surface_variant).child(t);
        let code = ask["code"].as_str().filter(|t| !t.is_empty()).map(|t| {
            div()
                .type_style(typescale::HEADLINE_MEDIUM.emphasized())
                .figures()
                .text_color(c.primary)
                .debug_selector(|| "ask-code".into())
                .child(format!("{} {}", &t[..t.len() / 2], &t[t.len() / 2..]))
        });
        let buttons = self.answers(kind).into_iter().map(|(answer, label, style)| {
            let key = key.clone();
            Button::new(format!("ask-{answer}-{key}"), label)
                .style(style)
                .disabled(waits)
                .on_click(cx.listener(move |this, _, _, cx| this.press(&key, answer, cx)))
        });
        div()
            .id(format!("ask-{key}"))
            .role(Role::Alert)
            .aria_label(title.clone())
            .w_full()
            .flex()
            .flex_col()
            .gap(px(12.))
            .p(px(16.))
            .rounded(shape::LARGE)
            .bg(c.surface_container_high)
            .child(div().type_style(typescale::TITLE_MEDIUM).text_color(c.on_surface).child(title))
            .children(ask["from"].as_str().filter(|t| !t.is_empty()).map(|t| text(t.into())))
            .children(code)
            .children(why.map(text))
            // (all of them, however many: what is allowed is what was seen)
            .children(
                lines
                    .into_iter()
                    .map(|l| div().min_w(px(0.)).type_style(typescale::BODY_MEDIUM).text_color(c.on_surface).child(l)),
            )
            .child(div().flex().flex_wrap().justify_end().gap(px(8.)).children(buttons))
    }

    pub fn cards(&self, cx: &Context<Self>) -> Vec<gpui::Stateful<gpui::Div>> {
        self.list.iter().map(|a| self.card(a, cx)).collect()
    }
}

impl Render for Asks {
    /// Over a page, in its corner.
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = *Theme::colors(cx);
        let cards = self.cards(cx).into_iter().map(|d| d.shadow(elevation(&c, 3)).occlude());
        let scroll = focus::scroll("asks", window, cx);
        div().absolute().inset_0().p(px(16.)).flex().items_start().justify_end().child(
            div()
                .relative()
                .w_full()
                .max_w(px(400.))
                .max_h_full()
                .flex()
                .flex_col()
                .child(
                    div()
                        .id("asks")
                        .min_h(px(0.))
                        .overflow_y_scroll()
                        .track_scroll(&scroll)
                        .child(div().flex().flex_col().gap(px(8.)).children(cards)),
                )
                .child(scrollbar::over("asks", &scroll)),
        )
    }
}
