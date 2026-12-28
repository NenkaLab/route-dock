//! "My account", in a browser: what somebody signed in to the web app changes of their own (their password, two-step
//! code and passkeys) and the browsers they are signed in with. The core asks who it is before each change.

use gpui::{
    AnyElement, AppContext, Context, Entity, FocusHandle, Focusable, IntoElement, ParentElement, SharedString, Styled,
    Subscription, Window, div, prelude::*, px,
};
use routedock_core::{i18n::tr, pake};
use serde_json::{Value, json};

use crate::{
    lock::{form::Send, state::error_text},
    theme::{Theme, typescale},
    ui::{
        IconButton, ListItem, StyledExt,
        dialog::{Dialog, qr_code},
        list, motion,
        text_field::{TextChanged, TextField},
    },
};

#[derive(Clone, Debug, PartialEq)]
enum Page {
    Main,
    Password,
    /// the secret for the authenticator app, until a code of it comes back
    Code {
        uri: String,
        secret: String,
    },
    Key,
}

const NEW: usize = 0;
const AGAIN: usize = 1;
const CODE: usize = 2;
const NAME: usize = 3;

impl Page {
    fn number(&self) -> usize {
        match self {
            Page::Main => 0,
            Page::Password => 1,
            Page::Code { .. } => 2,
            Page::Key => 3,
        }
    }

    fn fields(&self) -> &'static [usize] {
        match self {
            Page::Main => &[],
            Page::Password => &[NEW, AGAIN],
            Page::Code { .. } => &[CODE],
            Page::Key => &[NAME],
        }
    }
}

pub struct MyAccount {
    send: Send,
    /// what the core says of the account
    me: Value,
    page: Option<Page>,
    closing: bool,
    before: Option<FocusHandle>,
    to_field: Option<usize>,
    fields: [Entity<TextField>; 4],
    error: Option<SharedString>,
    refused: usize,
    _typed: [Subscription; 4],
}

impl MyAccount {
    pub fn new(send: Send, cx: &mut Context<Self>) -> Self {
        let fields = [(); 4].map(|_| cx.new(|cx| TextField::new("", cx)));
        let typed = [0, 1, 2, 3].map(|i| {
            cx.subscribe(&fields[i], |this, _, _: &TextChanged, cx| {
                this.error = None;
                cx.notify();
            })
        });
        Self {
            send,
            me: Value::Null,
            page: None,
            closing: false,
            before: None,
            to_field: None,
            fields,
            error: None,
            refused: 0,
            _typed: typed,
        }
    }

    pub fn open(&mut self, before: Option<FocusHandle>, cx: &mut Context<Self>) {
        (self.send)(json!({"cmd": "web_me"}));
        (self.before, self.closing) = (before, false);
        self.show(Page::Main, cx);
    }

    pub fn asks(&self) -> bool {
        self.page.is_some() && !self.closing
    }

    /// It waits for a code: a wrong one is told here.
    pub fn takes_code(&self) -> bool {
        self.asks() && matches!(self.page, Some(Page::Code { .. }))
    }

    fn show(&mut self, page: Page, cx: &mut Context<Self>) {
        for (i, f) in self.fields.iter().enumerate() {
            let label = match i {
                NEW => tr("New password"),
                AGAIN => tr("New password again"),
                CODE => tr("Code"),
                _ => tr("Name of the passkey (optional)"),
            };
            f.update(cx, |f, cx| {
                f.set_label(label);
                f.set_secret(matches!(i, NEW | AGAIN));
                f.set_digits(i == CODE);
                f.set_supporting((i == NEW).then(|| tr("8 characters or more").into()), false);
                f.set_text("", cx);
                f.conceal();
            });
        }
        self.to_field = page.fields().first().copied();
        (self.page, self.error) = (Some(page), None);
        cx.notify();
    }

    /// "web_me", "web_me_done", "web_me_error", "web_code_new" and a refused code.
    pub fn core_event(&mut self, v: &Value, cx: &mut Context<Self>) {
        match v["ev"].as_str().unwrap_or("") {
            "web_me" => self.me = v.clone(),
            "web_me_done" if self.asks() => self.show(Page::Main, cx),
            "web_code_new" if self.asks() => {
                let text = |k: &str| v[k].as_str().unwrap_or("").to_string();
                self.show(Page::Code { uri: text("uri"), secret: text("secret") }, cx);
            }
            "web_me_error" | "lock_error" => {
                self.refuse(v["code"].as_str().unwrap_or(""), v["wait"].as_i64().unwrap_or(0), cx);
            }
            _ => {}
        }
        cx.notify();
    }

    fn refuse(&mut self, code: &str, wait: i64, cx: &mut Context<Self>) {
        self.error = Some(error_text(code, wait, None).into());
        self.refused += 1;
        cx.notify();
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        if !self.asks() {
            return;
        }
        self.closing = true;
        for i in [NEW, AGAIN, CODE] {
            self.fields[i].update(cx, |f, cx| f.set_text("", cx));
        }
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(motion::EXIT).await;
            let _ = this.update(cx, |this, cx| {
                if this.closing {
                    (this.closing, this.page) = (false, None);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Cancel and Escape: back to the account, then away.
    fn back(&mut self, cx: &mut Context<Self>) {
        match self.page {
            None | Some(Page::Main) => self.close(cx),
            _ => {
                (self.send)(json!({"cmd": "lock_cancel"}));
                self.show(Page::Main, cx);
            }
        }
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let Some(page) = self.page.clone().filter(|_| !self.closing) else { return };
        let text = |i: usize| self.fields[i].read(cx).text().to_string();
        match page {
            Page::Main => self.close(cx),
            Page::Password => {
                let new = text(NEW);
                if !(pake::MIN..=pake::MAX).contains(&new.chars().count()) {
                    self.to_field = Some(NEW);
                    return self.refuse("password_short", 0, cx);
                }
                if text(AGAIN).is_empty() {
                    self.to_field = Some(AGAIN);
                    return cx.notify();
                }
                if new != text(AGAIN) {
                    self.to_field = Some(AGAIN);
                    return self.refuse("mismatch", 0, cx);
                }
                (self.send)(json!({"cmd": "web_me_password", "user": self.me["user"], "text": new}));
            }
            Page::Code { .. } if !text(CODE).is_empty() => {
                (self.send)(json!({"cmd": "web_code_set", "text": text(CODE).trim()}));
            }
            Page::Code { .. } => {}
            Page::Key => (self.send)(json!({"cmd": "web_me_key", "name": text(NAME)})),
        }
    }

    fn main(&self, cx: &Context<Self>) -> gpui::Div {
        let c = *Theme::colors(cx);
        let on = |k: &str| self.me[k] == json!(true);
        let press = |id: String, icon, label: String, then: Result<Page, Value>| {
            IconButton::new(id, icon, label).on_click(cx.listener(move |this, _, _, cx| match &then {
                Ok(page) => this.show(page.clone(), cx),
                Err(v) => (this.send)(v.clone()),
            }))
        };
        let mut own = vec![];
        if on("password_can") {
            let change = press("me-password".into(), "edit", tr("Change the password"), Ok(Page::Password));
            own.push(ListItem::new("me-password-row", tr("Password")).leading("password").actions([change]));
        }
        let (code, must) = (on("code"), on("code_must"));
        let mut row = ListItem::new("me-code-row", tr("Two-step code")).leading("pin").wrap();
        row =
            row.supporting(if code { tr("On") } else { tr("Off. An app on your phone makes a code for each sign-in") });
        if !code {
            let set =
                press("me-code".into(), "add", tr("Set up the two-step code"), Err(json!({"cmd": "web_me_code"})));
            row = row.actions([set]);
        } else if !must {
            let off = json!({"cmd": "web_me_code_off"});
            row = row.actions([press("me-code-off".into(), "delete", tr("Remove the two-step code"), Err(off))]);
        }
        own.push(row);
        let keys = self.me["keys"].as_array().into_iter().flatten();
        let text = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
        for k in keys {
            let name = Some(text(k, "name")).filter(|n| !n.is_empty()).unwrap_or_else(|| tr("Passkey"));
            let last = text(k, "last");
            let mut said =
                if last.is_empty() { tr("Not used yet") } else { tr("Last used: {when}").replace("{when}", &last) };
            if k["here"] != json!(true) {
                said = tr("Made at another address of RouteDock");
            }
            let id = text(k, "id");
            let label = format!("{}: {name}", tr("Remove"));
            let gone = Err(json!({"cmd": "web_me_key_remove", "id": id}));
            let remove = press(format!("me-key-{id}"), "delete", label, gone);
            let row = ListItem::new(format!("me-key-row-{id}"), name).leading("passkey").wrap();
            own.push(row.supporting(said).actions([remove]));
        }
        if on("key_can") {
            let add = press("me-key".into(), "add", tr("Add a passkey"), Ok(Page::Key));
            own.push(
                ListItem::new("me-key-row", tr("Add a passkey"))
                    .leading("passkey")
                    .wrap()
                    .supporting(tr("Sign in with your fingerprint, face or device PIN instead of the password"))
                    .actions([add]),
            );
        }
        let sessions = (self.me["sessions"].as_array().into_iter().flatten()).map(|s| {
            let name = Some(text(s, "name")).filter(|n| !n.is_empty()).unwrap_or_else(|| tr("Browser"));
            let this = s["this"] == json!(true);
            let from = if this { tr("This browser") } else { text(s, "from") };
            let id = text(s, "id");
            let label = format!("{}: {name}", tr("Sign out"));
            let out = press(format!("me-out-{id}"), "logout", label, Err(json!({"cmd": "web_me_out", "id": id})));
            ListItem::new(format!("me-session-{id}"), name)
                .leading("devices")
                .supporting([from, text(s, "since")].join(" · "))
                .actions([out])
        });
        let sessions: Vec<_> = sessions.collect();
        let title = |t: &str| div().type_style(typescale::TITLE_SMALL).text_color(c.on_surface_variant).child(tr(t));
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(title("Signing in"))
            .child(list(c.surface_container_highest, own))
            .child(title("Signed in with"))
            .child(list(c.surface_container_highest, sessions))
    }

    fn body(&self, page: &Page, cx: &Context<Self>) -> gpui::Div {
        let c = *Theme::colors(cx);
        let note = |t: String| div().type_style(typescale::BODY_MEDIUM).text_color(c.on_surface_variant).child(t);
        let body = div().w_full().flex().flex_col().gap(px(16.));
        let body = match page {
            Page::Main => return self.main(cx),
            Page::Password => body.child(note(tr("Your other browsers are signed out"))),
            Page::Key => {
                body.child(note(tr("Your browser asks where to keep it: this device, a phone or a security key")))
            }
            Page::Code { uri, secret } => return body.child(code_setup(uri, secret, &self.fields[CODE], cx)),
        };
        body.children(page.fields().iter().map(|i| self.fields[*i].clone()))
    }

    pub fn dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if let Some(i) = self.to_field.take() {
            let keys = self.fields[i].read(cx).focus_handle(cx);
            window.focus(&keys, cx);
        }
        if self.closing
            && let Some(before) = self.before.take()
        {
            window.focus(&before, cx);
        }
        let page = self.page.clone()?;
        let c = *Theme::colors(cx);
        let (title, main) = match page {
            Page::Main => {
                (tr("Account: {user}").replace("{user}", self.me["user"].as_str().unwrap_or("")), tr("Close"))
            }
            Page::Password => (tr("Change the password"), tr("Change")),
            Page::Code { .. } => (tr("Set up the two-step code"), tr("Check")),
            Page::Key => (tr("Add a passkey"), tr("Continue")),
        };
        let this = cx.entity().downgrade();
        let press = move |f: fn(&mut Self, &mut Context<Self>)| {
            let this = this.clone();
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut gpui::App| {
                let _ = this.update(cx, |p, cx| f(p, cx));
            }
        };
        let body = self.body(&page, cx);
        let dialog = Dialog::new("my-account", title)
            .page(page.number())
            .shown(!self.closing)
            .on_dismiss(press(|p, cx| p.close(cx)))
            .child(
                div()
                    .w(px(480.))
                    .max_w_full()
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(motion::shake(body, "me-form", self.refused))
                    .when_some(self.error.clone(), |d, t| {
                        d.child(div().type_style(typescale::BODY_MEDIUM).text_color(c.error).child(t))
                    }),
            );
        let dialog = if page == Page::Main { dialog } else { dialog.action(tr("Cancel"), press(Self::back)) };
        let layer = div()
            .absolute()
            .inset_0()
            .on_key_down(cx.listener(|this, e: &gpui::KeyDownEvent, window, cx| {
                match e.keystroke.key.as_str() {
                    "enter" if this.fields.iter().any(|f| f.read(cx).is_focused(window)) => this.submit(cx),
                    "escape" => this.back(cx),
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .child(dialog.action(main, press(Self::submit)));
        Some(layer.into_any_element())
    }
}

/// The secret as a QR code and in letters, and where the first code goes.
pub fn code_setup(uri: &str, secret: &str, field: &Entity<TextField>, cx: &gpui::App) -> gpui::Div {
    let c = *Theme::colors(cx);
    let letters: Vec<String> = secret.as_bytes().chunks(4).map(|p| String::from_utf8_lossy(p).into_owned()).collect();
    let note = |t: String| div().type_style(typescale::BODY_MEDIUM).text_color(c.on_surface_variant).child(t);
    div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(note(tr("Scan this with an authenticator app, then type the 6-digit code it shows")))
        .children(qr_code(uri, 180.).map(|q| div().flex().justify_center().child(q)))
        .child(note(tr("Or type this in the app: {secret}").replace("{secret}", &letters.join(" "))))
        .child(field.clone())
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc};

    use gpui::{Render, TestAppContext};

    use super::*;

    struct Host(Entity<MyAccount>);

    impl Render for Host {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let dialog = self.0.update(cx, |a, cx| a.dialog(window, cx));
            div().size_full().children(dialog)
        }
    }

    #[gpui::test]
    fn it_changes_the_password_and_sets_up_a_code(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let t = Theme::build(Default::default(), cx.window_appearance());
            cx.set_global(t);
            crate::ui::text_field::bind_keys(cx);
        });
        let sent = Rc::new(RefCell::new(Vec::<Value>::new()));
        let to = sent.clone();
        let (host, cx) = cx.add_window_view(|_, cx| {
            let of = cx.new(|cx| MyAccount::new(Rc::new(move |v| to.borrow_mut().push(v)), cx));
            cx.observe(&of, |_, _, cx| cx.notify()).detach();
            Host(of)
        });
        let of = host.read_with(cx, |h, _| h.0.clone());
        of.update(cx, |a, cx| a.open(None, cx));
        assert_eq!(sent.borrow_mut().split_off(0), [json!({"cmd": "web_me"})]);
        let me = json!({"ev": "web_me", "user": "mina", "code": false, "keys": [{"id": "k", "name": "Phone"}],
            "key_can": true, "password_can": true, "sessions": [{"id": "s", "this": true}]});
        of.update(cx, |a, cx| a.core_event(&me, cx));
        cx.run_until_parked();
        of.update(cx, |a, cx| a.show(Page::Password, cx));
        cx.run_until_parked();
        cx.simulate_input("mine alone");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        cx.simulate_input("mine alone");
        cx.simulate_keystrokes("enter");
        let v = json!({"cmd": "web_me_password", "user": "mina", "text": "mine alone"});
        assert_eq!(sent.borrow_mut().split_off(0), [v]);
        of.update(cx, |a, cx| a.core_event(&json!({"ev": "web_me_done", "what": "password"}), cx));
        assert!(of.read_with(cx, |a, _| a.page == Some(Page::Main)));
        // the code's secret, a wrong code, and given up
        let new = json!({"ev": "web_code_new", "uri": "otpauth://totp/a?secret=AAAA", "secret": "AAAABBBB"});
        of.update(cx, |a, cx| a.core_event(&new, cx));
        cx.run_until_parked();
        cx.simulate_input("123456");
        cx.simulate_keystrokes("enter");
        assert_eq!(sent.borrow_mut().split_off(0), [json!({"cmd": "web_code_set", "text": "123456"})]);
        of.update(cx, |a, cx| a.core_event(&json!({"ev": "lock_error", "code": "otp_wrong"}), cx));
        assert!(of.read_with(cx, |a, _| a.takes_code() && a.error.is_some()));
        cx.simulate_keystrokes("escape");
        assert_eq!(sent.borrow_mut().split_off(0), [json!({"cmd": "lock_cancel"})]);
        cx.run_until_parked();
        cx.update(|window, cx| window.simulate_next_frame(cx));
        cx.run_until_parked();
        cx.simulate_keystrokes("escape");
        assert!(!of.read_with(cx, |a, _| a.asks()));
    }
}
