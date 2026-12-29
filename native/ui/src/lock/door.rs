//! A browser's lock screen: an account signs in (`LockForm`), chooses a password of its own in place of one it was
//! given, asks for an account, or says that it forgot its password.

use gpui::{
    AppContext, Context, Entity, Focusable, IntoElement, ParentElement, Render, Role, SharedString, Styled,
    Subscription, Window, div, prelude::*, px,
};
use routedock_core::{i18n::tr, pake, wipe::Wiped};
use serde_json::{Value, json};

use super::{
    form::{LockForm, Send, Step},
    state::error_text,
};
use crate::{
    theme::{Theme, typescale},
    ui::{Button, ButtonStyle, StyledExt, motion, text_field::TextChanged, text_field::TextField},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Enter,
    /// the password was right, but somebody else chose it
    Renew,
    Join,
    Forgot,
    /// asked for an account, or told of a forgotten password: what now
    Joined,
    Told,
    /// a two-step code is needed and there is none yet
    Code,
    /// this browser is not known: it may ask to be let in, waits, was refused, or was turned off
    Device,
    Waiting,
    Refused,
    Off,
}

const USER: usize = 0;
const NEW: usize = 1;
const AGAIN: usize = 2;
const NAME: usize = 3;
const NOTE: usize = 4;
const CODE: usize = 5;

impl Page {
    fn fields(self) -> &'static [usize] {
        match self {
            Page::Renew => &[NEW, AGAIN],
            Page::Join => &[USER, NEW, AGAIN, NAME, NOTE],
            Page::Forgot => &[USER],
            Page::Device => &[NAME],
            Page::Code => &[CODE],
            _ => &[],
        }
    }

    /// The page for what the core says of this browser.
    fn of_device(state: &str) -> Self {
        match state {
            "" => Page::Enter,
            "waiting" => Page::Waiting,
            "refused" => Page::Refused,
            "off" => Page::Off,
            _ => Page::Device,
        }
    }

    fn at_the_door(self) -> bool {
        matches!(self, Page::Device | Page::Waiting | Page::Refused | Page::Off)
    }

    fn words(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Page::Enter => ("RouteDock", "Sign in with your web account", ""),
            Page::Renew => (
                "Choose your own password",
                "The password you typed was chosen by the admin. Use another one from now on",
                "Change and sign in",
            ),
            Page::Join => (
                "Request an account",
                "The admin of this RouteDock looks at it and decides what you may do. The password is not shown to them",
                "Send the request",
            ),
            Page::Forgot => (
                "Forgot your password?",
                "The admin is told, and can give you a new one. Nothing about your account changes until then",
                "Tell the admin",
            ),
            Page::Joined => {
                ("The request was sent", "You can sign in once the admin has approved it", "Back to sign in")
            }
            Page::Told => (
                "The admin was told",
                "If there is an account with that ID, ask the admin for its new password",
                "Back to sign in",
            ),
            Page::Code => ("Set up the two-step code", "The admin requires one for every account", "Check and sign in"),
            Page::Device => (
                "This device is not registered",
                "Only registered devices can sign in here. The admin sees your request and decides",
                "Ask to be let in",
            ),
            Page::Waiting => (
                "Waiting for approval",
                "The admin sees the same number. This page goes on by itself once you are let in",
                "",
            ),
            Page::Refused => ("The request was refused", "You can ask again in 10 minutes", ""),
            Page::Off => ("This device was turned off", "Ask the admin to turn it on again", ""),
        }
    }
}

pub struct Door {
    send: Send,
    pub page: Page,
    form: Entity<LockForm>,
    fields: [Entity<TextField>; 6],
    /// new accounts can be asked for
    join: bool,
    /// what this browser is to the core, and the number that shows it is this one that asks
    device: String,
    code: String,
    /// the two-step code's secret: as a link, and in letters
    secret: (Wiped, Wiped),
    /// who chooses a password, as the core says: a page that was loaded anew has no name typed
    renews: Option<String>,
    sent: bool,
    refused: usize,
    /// the keys go to the page's first field when next drawn
    to_field: Option<usize>,
    _typed: Vec<Subscription>,
}

impl Door {
    pub fn new(send: Send, form: Entity<LockForm>, cx: &mut Context<Self>) -> Self {
        let fields = [(); 6].map(|_| cx.new(|cx| TextField::new("", cx)));
        let mut typed: Vec<_> = fields
            .iter()
            .map(|f| {
                cx.subscribe(f, |this, _, _: &TextChanged, cx| {
                    this.say(None, None, cx);
                    cx.notify();
                })
            })
            .collect();
        typed.push(cx.observe(&form, |_, _, cx| cx.notify()));
        Self {
            send,
            page: Page::Enter,
            form,
            fields,
            join: false,
            device: String::new(),
            code: String::new(),
            secret: Default::default(),
            renews: None,
            sent: false,
            refused: 0,
            to_field: None,
            _typed: typed,
        }
    }

    /// The core's words for the lock screen; whether they were for a page of this one's.
    pub fn core_event(&mut self, v: &Value, cx: &mut Context<Self>) -> bool {
        if let Some(on) = v["lock"]["join"].as_bool() {
            self.join = on;
        }
        if let Some(device) = v["lock"]["device"].as_str() {
            self.device = device.into();
            self.code = v["lock"]["code"].as_str().unwrap_or("").into();
            let to = Page::of_device(device);
            // (an account is asked for from a browser that is not known too)
            let stays = matches!(self.page, Page::Join | Page::Joined) || !to.at_the_door() && !self.page.at_the_door();
            if !stays && to != self.page {
                self.show(to, cx);
                return true;
            }
        }
        cx.notify();
        match v["ev"].as_str().unwrap_or("") {
            "lock_new" => {
                self.renews = v["user"].as_str().map(Into::into);
                self.show(Page::Renew, cx);
            }
            "web_code_new" => {
                let text = |k: &str| Wiped::from(v[k].as_str().unwrap_or(""));
                self.secret = (text("uri"), text("secret"));
                self.show(Page::Code, cx);
            }
            "lock_told" => self.show(if v["what"] == "join" { Page::Joined } else { Page::Told }, cx),
            "lock_error" if self.page != Page::Enter => {
                (self.sent, self.refused) = (false, self.refused + 1);
                let code = v["code"].as_str().unwrap_or("");
                let at = if code == "user" { USER } else { *self.page.fields().last().unwrap_or(&USER) };
                self.say(Some(at), Some(error_text(code, v["wait"].as_i64().unwrap_or(0), None).into()), cx);
            }
            // (given up there, or the core let go of it)
            "lock" if matches!(self.page, Page::Renew | Page::Code) => {
                self.show(Page::Enter, cx);
                return false;
            }
            _ => return false,
        }
        true
    }

    pub fn show(&mut self, page: Page, cx: &mut Context<Self>) {
        // (nobody signs in from a browser that is not known)
        let page = if page == Page::Enter { Page::of_device(&self.device) } else { page };
        let user = self.form.read(cx).user_typed(cx);
        self.page = page;
        self.sent = false;
        if page != Page::Code {
            self.secret = Default::default();
        }
        for (i, f) in self.fields.iter().enumerate() {
            let label = match i {
                USER => tr("ID"),
                NEW => tr("New password"),
                AGAIN => tr("New password again"),
                NAME if page == Page::Device => tr("What is this device called?"),
                NAME => tr("Your name"),
                CODE => tr("Code"),
                _ => tr("A message for the admin (optional)"),
            };
            f.update(cx, |f, cx| {
                f.set_label(label);
                f.set_secret(matches!(i, NEW | AGAIN));
                f.set_digits(i == CODE);
                f.set_text(if i == USER { &user } else { "" }, cx);
                f.conceal();
            });
        }
        self.say(None, None, cx);
        let empty = |i: &&usize| self.fields[**i].read(cx).text().is_empty();
        self.to_field = page.fields().iter().find(empty).copied();
        cx.notify();
    }

    /// `error` under field `at`; the others say what they take.
    fn say(&mut self, at: Option<usize>, error: Option<SharedString>, cx: &mut Context<Self>) {
        for (i, f) in self.fields.iter().enumerate() {
            let wrong = at == Some(i) && error.is_some();
            let help = (i == NEW).then(|| tr("8 characters or more").into());
            let text = if wrong { error.clone() } else { help };
            f.update(cx, |f, cx| {
                f.set_supporting(text, wrong);
                cx.notify();
            });
        }
    }

    fn text(&self, i: usize, cx: &Context<Self>) -> Wiped {
        self.fields[i].read(cx).typed()
    }

    fn no(&mut self, at: usize, code: &str, cx: &mut Context<Self>) {
        self.refused += 1;
        self.to_field = Some(at);
        self.say(Some(at), Some(error_text(code, 0, None).into()), cx);
        cx.notify();
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        if self.sent {
            return;
        }
        let page = self.page;
        if let Some(i) =
            page.fields().iter().find(|i| (**i < NAME || **i == CODE) && self.text(**i, cx).trim().is_empty())
        {
            self.to_field = Some(*i);
            return cx.notify();
        }
        // (the core never sees the password, so its length is looked at here)
        let new = self.text(NEW, cx);
        if page.fields().contains(&USER) && pake::clean_user(&self.text(USER, cx)).is_none() {
            return self.no(USER, "user", cx);
        }
        if page.fields().contains(&NEW) {
            if !(pake::MIN..=pake::MAX).contains(&new.chars().count()) {
                return self.no(NEW, "password_short", cx);
            }
            if new != self.text(AGAIN, cx) {
                return self.no(AGAIN, "mismatch", cx);
            }
        }
        let user = self.text(USER, cx);
        let command = match page {
            Page::Renew => {
                let user = self.renews.clone().unwrap_or_else(|| self.form.read(cx).user_typed(cx));
                json!({"cmd": "web_renew", "user": user, "text": new})
            }
            Page::Join => json!({"cmd": "web_join", "user": user, "text": new, "name": self.text(NAME, cx),
                "note": self.text(NOTE, cx)}),
            Page::Forgot => json!({"cmd": "web_forgot", "user": user}),
            Page::Code => json!({"cmd": "web_code_set", "text": self.text(CODE, cx).trim()}),
            Page::Device => json!({"cmd": "web_ask", "name": self.text(NAME, cx)}),
            _ => return self.show(Page::Enter, cx),
        };
        self.sent = true;
        (self.send)(command);
        cx.notify();
    }

    fn back(&mut self, cx: &mut Context<Self>) {
        if matches!(self.page, Page::Renew | Page::Code) {
            (self.send)(json!({"cmd": "lock_cancel"}));
        }
        self.show(Page::Enter, cx);
    }

    /// The keys go to where something is typed.
    pub fn focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.page == Page::Enter {
            self.form.update(cx, |f, cx| f.focus(window, cx));
        } else {
            self.to_field = self.page.fields().first().copied();
        }
    }

    fn link(&self, id: &'static str, label: String, to: Page, cx: &Context<Self>) -> Button {
        Button::new(id, label).style(ButtonStyle::Text).on_click(cx.listener(move |this, _, _, cx| this.show(to, cx)))
    }
}

impl Render for Door {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(i) = self.to_field.take() {
            let keys = self.fields[i].read(cx).focus_handle(cx);
            window.focus(&keys, cx);
        }
        let c = *Theme::colors(cx);
        let page = self.page;
        let (title, why, button) = page.words();
        let title = if title == "RouteDock" { title.to_string() } else { tr(title) };
        let entering = page == Page::Enter;
        let two = entering && self.form.read(cx).step == Step::Code;
        let badge = if window.viewport_size().height < px(600.) || page == Page::Join { 56. } else { 96. };
        let head = [
            crate::ui::badge(if entering { "login" } else { "person" }, badge, &c).into_any_element(),
            div()
                .id("door-title")
                .role(Role::Heading)
                .aria_level(1)
                .aria_label(title.clone())
                .type_style(typescale::HEADLINE_SMALL)
                .text_color(c.on_surface)
                .text_center()
                .child(title)
                .into_any_element(),
            div()
                .type_style(typescale::BODY_MEDIUM)
                .text_color(c.on_surface_variant)
                .text_center()
                .child(tr(why))
                .into_any_element(),
        ];
        let code = (page == Page::Waiting && !self.code.is_empty()).then(|| {
            let (a, b) = self.code.split_at(self.code.len() / 2);
            div()
                .type_style(typescale::DISPLAY_SMALL.emphasized())
                .figures()
                .text_color(c.primary)
                .debug_selector(|| "door-code".into())
                .child(format!("{a} {b}"))
        });
        let body = if entering {
            let more = [
                (!two).then(|| self.link("door-forgot", tr("Forgot your password?"), Page::Forgot, cx)),
                (!two && self.join).then(|| self.link("door-join", tr("Request an account"), Page::Join, cx)),
            ];
            div()
                .flex()
                .flex_col()
                .gap(px(16.))
                .child(self.form.clone())
                .child(div().flex().flex_wrap().justify_center().gap(px(8.)).children(more.into_iter().flatten()))
        } else {
            let form = if page == Page::Code {
                crate::myaccount::code_setup(&self.secret.0, &self.secret.1, &self.fields[CODE], cx)
            } else {
                let fields = page.fields().iter().map(|i| self.fields[*i].clone());
                div().flex().flex_col().gap(px(20.)).children(fields)
            };
            let done = page.fields().is_empty();
            div()
                .flex()
                .flex_col()
                .gap(px(24.))
                .on_key_down(cx.listener(|this, e: &gpui::KeyDownEvent, window, cx| match e.keystroke.key.as_str() {
                    "enter" if this.fields.iter().any(|f| f.read(cx).is_focused(window)) => {
                        cx.stop_propagation();
                        this.submit(cx);
                    }
                    "escape" => {
                        cx.stop_propagation();
                        this.back(cx);
                    }
                    _ => {}
                }))
                .child(motion::shake(form, "door-form", self.refused))
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(8.))
                        .when(!done && page != Page::Device, |d| {
                            d.child(
                                Button::new("door-back", tr("Cancel"))
                                    .style(ButtonStyle::Text)
                                    .on_click(cx.listener(|this, _, _, cx| this.back(cx))),
                            )
                        })
                        .when(page.at_the_door() && self.join, |d| {
                            d.child(self.link("door-join", tr("Request an account"), Page::Join, cx))
                        })
                        .when(!button.is_empty(), |d| {
                            d.child(
                                Button::new("door-submit", tr(button))
                                    .disabled(self.sent)
                                    .on_click(cx.listener(|this, _, _, cx| this.submit(cx))),
                            )
                        }),
                )
        };
        div()
            .w_full()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(16.))
            .children(head)
            .children(code)
            .child(div().w_full().pt(px(8.)).child(body))
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc};

    use gpui::{TestAppContext, WindowAppearance};

    use super::*;
    use crate::{
        lock::state::{LockState, Place},
        theme::ThemeSettings,
    };

    #[gpui::test]
    fn an_account_signs_in_or_asks_for_one(cx: &mut TestAppContext) {
        routedock_core::i18n::apply(&json!({"language": "ko"}));
        cx.update(|cx| {
            cx.set_global(Theme::build(ThemeSettings::default(), WindowAppearance::Dark));
            crate::ui::text_field::bind_keys(cx);
        });
        let sent = Rc::new(RefCell::new(Vec::<Value>::new()));
        let send: Send = {
            let to = sent.clone();
            Rc::new(move |v| to.borrow_mut().push(v))
        };
        let form = cx.new(|cx| LockForm::new(send.clone(), cx));
        let lock = json!({"enabled": true, "locked": true, "sign_in": true, "user": "", "join": true,
            "slots": [{"id": "password", "kind": "password", "label": ""}]});
        form.update(cx, |f, cx| f.set_state(LockState::parse(&lock, Place::Window), cx));
        let (door, cx) = cx.add_window_view(move |_, cx| Door::new(send, form, cx));
        let tell = |v: Value, cx: &mut gpui::VisualTestContext| {
            let mine = door.update(cx, |d, cx| d.core_event(&v, cx));
            cx.run_until_parked();
            mine
        };
        tell(json!({"ev": "lock", "lock": lock}), cx);
        cx.update(|window, cx| door.update(cx, |d, cx| d.focus(window, cx)));
        // the name, Enter, the password, Enter
        cx.simulate_input("mina");
        cx.simulate_keystrokes("enter");
        cx.simulate_input("secret one");
        cx.simulate_keystrokes("enter");
        let v = json!({"cmd": "lock_unlock", "kind": "password", "user": "mina", "text": "secret one"});
        assert_eq!(sent.borrow_mut().split_off(0), [v]);
        // it was somebody else's choice: a new one, twice the same
        assert!(tell(json!({"ev": "lock_new", "lock": lock}), cx));
        cx.simulate_input("mine alone");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        cx.simulate_input("mine alane");
        cx.simulate_keystrokes("enter");
        assert!(sent.borrow().is_empty());
        cx.run_until_parked();
        cx.simulate_keystrokes("backspace backspace backspace backspace");
        cx.simulate_input("lone");
        cx.simulate_keystrokes("enter");
        assert_eq!(sent.borrow_mut().split_off(0), [json!({"cmd": "web_renew", "user": "mina", "text": "mine alone"})]);
        // refused, it says so here; the lock again goes back to the start
        assert!(tell(json!({"ev": "lock_error", "code": "accounts_file", "lock": lock}), cx));
        assert!(!tell(json!({"ev": "lock", "lock": lock}), cx));
        assert_eq!(door.read_with(cx, |d, _| d.page), Page::Enter);
        // a forgotten password: the name typed before is there already
        door.update(cx, |d, cx| {
            d.show(Page::Forgot, cx);
            d.submit(cx);
        });
        assert_eq!(sent.borrow_mut().split_off(0), [json!({"cmd": "web_forgot", "user": "mina"})]);
        assert!(tell(json!({"ev": "lock_told", "what": "forgot"}), cx));
        assert_eq!(door.read_with(cx, |d, _| d.page), Page::Told);
        // only known devices: it asks, waits with its number, and signs in once it is known
        let with = |device: &str| {
            let mut lock = lock.clone();
            (lock["device"], lock["code"]) = (json!(device), json!("123456"));
            json!({"ev": "lock", "lock": lock})
        };
        tell(with("new"), cx);
        assert_eq!(door.read_with(cx, |d, _| d.page), Page::Device);
        door.update(cx, |d, cx| d.submit(cx));
        assert_eq!(sent.borrow_mut().split_off(0), [json!({"cmd": "web_ask", "name": ""})]);
        for (device, page) in [("waiting", Page::Waiting), ("refused", Page::Refused), ("off", Page::Off)] {
            tell(with(device), cx);
            assert_eq!(door.read_with(cx, |d, _| d.page), page);
            assert_eq!(cx.debug_bounds("door-code").is_some(), page == Page::Waiting);
        }
        tell(with(""), cx);
        assert_eq!(door.read_with(cx, |d, _| d.page), Page::Enter);
        // the code's secret is gone with its page
        let new = json!({"ev": "web_code_new", "uri": "otpauth://totp/a?secret=AAAA", "secret": "AAAA"});
        tell(new, cx);
        assert!(door.read_with(cx, |d, _| d.page == Page::Code && d.secret.1 == "AAAA"));
        tell(json!({"ev": "lock", "lock": lock}), cx);
        assert!(door.read_with(cx, |d, _| d.page == Page::Enter && d.secret == Default::default()));
    }
}
