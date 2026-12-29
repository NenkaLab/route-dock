//! The PC's window that tells of what the web app's browsers ask for: small, in the display's corner, on top of the
//! rest without taking the keys from it. Letting somebody in takes what a change of the settings takes; that is asked
//! for here.

use std::time::Duration;

use gpui::{
    App, AppContext, Bounds, Context, Entity, FocusHandle, IntoElement, KeyBinding, ParentElement, Render, Role,
    Styled, Task, TitlebarOptions, Window, WindowBounds, WindowKind, WindowOptions, actions, div, point, prelude::*,
    px, size,
};
use routedock_core::i18n::tr;
use serde_json::Value;

use crate::{
    asks::Asks,
    lock::{
        form::{Cancelled, LockForm, Send},
        state::{LockState, Place, error_text},
    },
    panel::link::{Link, Role as As},
    theme::{
        Theme,
        look::{self, Look},
        typescale,
    },
    ui::{Icon, IconButton, StyledExt, focus, scrollbar},
};

actions!(notice, [Back]);

const ENV: &str = "ROUTEDOCK_NOTICE";
const SIZE: (f32, f32) = (400., 440.);
/// room for a bar at the screen's lower edge
const EDGE: f32 = 64.;

/// Whether this process was started to tell of something.
pub fn wanted() -> bool {
    std::env::var_os(ENV).is_some()
}

pub struct NoticeView {
    link: Option<Link>,
    asks: Entity<Asks>,
    form: Entity<LockForm>,
    /// an answer waits for the lock's way
    confirming: bool,
    error: Option<String>,
    focus: FocusHandle,
    move_focus: bool,
    _pump: Task<()>,
}

impl NoticeView {
    fn new(link: Option<Link>, cx: &mut Context<Self>) -> Self {
        let sender = link.as_ref().map(Link::sender);
        Self::with(link, std::rc::Rc::new(move |v| sender.iter().for_each(|s| s.send(&v))), cx)
    }

    fn with(link: Option<Link>, send: Send, cx: &mut Context<Self>) -> Self {
        let form = cx.new(|cx| LockForm::new(send.clone(), cx));
        form.update(cx, |f, _| f.confirming = true);
        cx.subscribe(&form, |this, _, _: &Cancelled, cx| this.confirmed(cx)).detach();
        let asks = cx.new(|_| Asks::new(send, true));
        cx.observe(&asks, |_, _, cx| cx.notify()).detach();
        let pump = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(30)).await;
                let drained = this.update(cx, |this, cx| {
                    let events: Vec<Value> = this.link.iter().flat_map(|l| l.events.try_iter()).collect();
                    events.iter().for_each(|v| this.apply(v, cx));
                });
                if drained.is_err() {
                    break;
                }
            }
        });
        Self {
            link,
            asks,
            form,
            confirming: false,
            error: None,
            focus: cx.focus_handle(),
            move_focus: false,
            _pump: pump,
        }
    }

    /// The form goes: confirmed, or given up.
    fn confirmed(&mut self, cx: &mut Context<Self>) {
        self.confirming = false;
        self.form.update(cx, |f, cx| f.reset(cx));
        self.asks.update(cx, |a, cx| a.again(cx));
        cx.notify();
    }

    fn apply(&mut self, v: &Value, cx: &mut Context<Self>) {
        match v["ev"].as_str().unwrap_or("") {
            "hello" => {
                routedock_core::i18n::apply(v);
                Theme::from_core(&v["settings"]["values"], cx);
                Look::from_core(&v["settings"]["values"], cx);
                self.lock_state(v, cx);
                if v["asks"].is_array() {
                    self.told(&v["asks"], cx);
                }
            }
            "asks" => {
                if self.confirming {
                    self.confirmed(cx);
                }
                self.told(&v["list"], cx);
            }
            "settings" => {
                Theme::from_core(&v["settings"]["values"], cx);
                Look::from_core(&v["settings"]["values"], cx);
            }
            "language" => routedock_core::i18n::apply(v),
            "web_account_error" => {
                self.error = v["message"].as_str().map(String::from);
                self.asks.update(cx, |a, cx| a.again(cx));
            }
            "lock_confirm" => {
                self.lock_state(v, cx);
                (self.confirming, self.move_focus) = (true, true);
                self.form.update(cx, |f, cx| f.reset(cx));
            }
            "lock_otp" | "lock_error" if self.confirming => {
                self.lock_state(v, cx);
                self.form.update(cx, |f, cx| f.answer(v, cx));
                self.move_focus = true;
            }
            "lock_error" => {
                let code = v["code"].as_str().unwrap_or("");
                self.error = Some(error_text(code, v["wait"].as_i64().unwrap_or(0), v["left"].as_u64()));
            }
            "lock" => self.lock_state(v, cx),
            "close_window" => cx.quit(),
            _ => {}
        }
        cx.notify();
    }

    fn told(&mut self, list: &Value, cx: &mut Context<Self>) {
        self.error = None;
        self.asks.update(cx, |a, cx| a.set(list, cx));
        if self.asks.read(cx).is_empty() {
            cx.quit();
        }
    }

    fn lock_state(&mut self, v: &Value, cx: &mut Context<Self>) {
        // (the window's place: whoever changes the settings, not the tray's user)
        let state = LockState::parse(&v["lock"], Place::Window);
        self.form.update(cx, |f, cx| f.set_state(state, cx));
    }
}

impl Render for NoticeView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let font = look::frame(window, cx);
        if std::mem::take(&mut self.move_focus) {
            // (the answer was pressed here, so the keys are wanted here now)
            window.activate_window();
            self.form.update(cx, |f, cx| f.focus(window, cx));
        }
        let c = *Theme::colors(cx);
        let head = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(16.))
            .pt(px(8.))
            .child(Icon::new("dns").size(px(20.)).color(c.primary))
            .child(div().flex_1().type_style(typescale::TITLE_SMALL).text_color(c.on_surface).child(tr("Web app")))
            .child(IconButton::new("notice-close", "close", tr("Close")).on_click(|_, _, cx| cx.quit()));
        let body = if self.confirming {
            div()
                .flex()
                .flex_col()
                .gap(px(16.))
                .child(
                    div()
                        .type_style(typescale::BODY_MEDIUM)
                        .text_color(c.on_surface_variant)
                        .child(tr("Confirm that you may decide this")),
                )
                .child(self.form.clone())
        } else {
            let cards = self.asks.update(cx, |a, cx| a.cards(cx));
            div().flex().flex_col().gap(px(8.)).children(cards)
        };
        let scroll = focus::scroll("notice-body", window, cx);
        let error = self.error.clone().filter(|_| !self.confirming);
        div()
            .id("notice-window")
            .role(Role::Window)
            .aria_label(tr("Web app"))
            .key_context("Notice")
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &Back, _, cx| {
                if this.confirming {
                    this.form.update(cx, |f, cx| f.cancel(cx));
                } else {
                    cx.quit();
                }
            }))
            .on_action(cx.listener(|_, _: &crate::FocusNext, window, cx| window.focus_next(cx)))
            .on_action(cx.listener(|_, _: &crate::FocusPrev, window, cx| window.focus_prev(cx)))
            .size_full()
            .flex()
            .flex_col()
            .font_family(font)
            .text_color(c.on_surface)
            .type_style(typescale::BODY_MEDIUM)
            .bg(c.surface_container_low)
            .child(head)
            .child(
                div()
                    .id("notice-body")
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_y_scroll()
                    .track_scroll(&scroll)
                    .p(px(12.))
                    .child(body)
                    .when_some(error, |d, t| {
                        d.child(div().p(px(8.)).type_style(typescale::BODY_MEDIUM).text_color(c.error).child(t))
                    }),
            )
            .child(scrollbar::over("notice-body", &scroll).behind(c.surface_container_low))
    }
}

/// Opens the window in the lower right corner of the main display.
pub fn open(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("escape", Back, Some("Notice"))]);
    let link = match Link::connect_as(As::Notice) {
        Ok(l) => Some(l),
        Err(e) => {
            eprintln!("notice: no core ({e})");
            return cx.quit();
        }
    };
    let Some(display) = cx.primary_display() else { return cx.quit() };
    let all = display.bounds();
    let at = point(all.right() - px(SIZE.0 + 16.), all.bottom() - px(SIZE.1 + EDGE));
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(at, size(px(SIZE.0), px(SIZE.1))))),
        titlebar: Some(TitlebarOptions {
            title: Some("RouteDock".into()),
            appears_transparent: true,
            traffic_light_position: None,
        }),
        window_decorations: Some(gpui::WindowDecorations::Client),
        app_id: Some("routedock".into()),
        kind: WindowKind::PopUp,
        is_resizable: false,
        is_minimizable: false,
        focus: false,
        ..Default::default()
    };
    cx.open_window(options, move |window, cx| {
        crate::panel::round_corners(window);
        cx.new(|cx| NoticeView::new(link, cx))
    })
    .detach_and_log_err(cx);
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc};

    use gpui::{TestAppContext, WindowAppearance};
    use serde_json::json;

    use super::*;
    use crate::theme::ThemeSettings;

    #[gpui::test]
    fn an_answer_takes_the_lock_and_no_press_too_early(cx: &mut TestAppContext) {
        cx.update(|cx| {
            cx.set_global(Theme::build(ThemeSettings::default(), WindowAppearance::Dark));
            crate::ui::text_field::bind_keys(cx);
        });
        let sent = Rc::new(RefCell::new(Vec::<Value>::new()));
        let to = sent.clone();
        let (view, cx) =
            cx.add_window_view(|_, cx| NoticeView::with(None, Rc::new(move |v| to.borrow_mut().push(v)), cx));
        let tell = |v: Value, cx: &mut gpui::VisualTestContext| {
            view.update(cx, |a, cx| a.apply(&v, cx));
            cx.run_until_parked();
        };
        let lock = json!({"enabled": true, "locked": false, "slots": [{"id": "a", "kind": "password", "label": ""}]});
        let ask = json!([{"id": "q", "kind": "device", "code": "123456", "lines": ["Phone"], "from": ""}]);
        tell(json!({"ev": "hello", "asks": ask, "lock": lock}), cx);
        assert!(cx.debug_bounds("ask-code").is_some());
        let press = |cx: &mut gpui::VisualTestContext| {
            view.update(cx, |v, cx| v.asks.update(cx, |a, cx| a.press("q", "register", cx)));
            cx.run_until_parked();
        };
        press(cx);
        assert!(sent.borrow().is_empty(), "it has only just come");
        std::thread::sleep(Duration::from_millis(850));
        press(cx);
        let v = json!({"cmd": "web_ask_answer", "id": "q", "answer": "register"});
        assert_eq!(sent.borrow_mut().split_off(0), [v]);
        tell(json!({"ev": "lock_confirm", "lock": lock}), cx);
        cx.simulate_input("pw");
        cx.simulate_keystrokes("enter");
        assert_eq!(sent.borrow_mut().split_off(0), [json!({"cmd": "lock_unlock", "kind": "password", "text": "pw"})]);
        // another came meanwhile: the form is gone and both can be answered
        let two = json!([{"id": "q", "kind": "join", "user": "kim"}, {"id": "r", "kind": "forgot", "user": "mina"}]);
        tell(json!({"ev": "asks", "list": two}), cx);
        assert!(!view.read_with(cx, |v, _| v.confirming));
    }
}
