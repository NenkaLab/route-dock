//! The web app's accounts on the settings page: their rows, and the dialogs that make, change and approve one.
//! The core asks for the app lock's confirmation itself; a dialog closes once it says that it is done.

use gpui::{
    AnyElement, AppContext, Context, Entity, FocusHandle, Focusable, IntoElement, ParentElement, SharedString, Styled,
    Subscription, Window, div, prelude::*, px,
};
use routedock_core::{
    i18n::tr,
    wipe::{Message, Wiped},
};
use serde_json::{Value, json};

use super::SettingsPage;
use crate::{
    lock::{form::Send, state::error_text},
    theme::{ColorRoles, Theme, typescale},
    ui::{
        Button, ButtonGroup, ButtonStyle, FilterChip, IconButton, ListItem, StyledExt,
        checkbox::Checkbox,
        dialog::Dialog,
        motion,
        text_field::{TextChanged, TextField},
    },
    work::settings::{
        Row, Settings,
        accounts::{MANAGE, RIGHTS, SETS, called, rights_of, set_of},
    },
};

#[derive(Clone, Debug, PartialEq)]
enum Open {
    /// `first`: nobody can sign in yet
    New {
        first: bool,
    },
    /// the account as it is
    Edit(Value),
    Password(Value),
    /// somebody who asked for an account
    Join(Value),
    /// what is known of a device
    Device(Value),
    /// only registered devices from now on: the browsers signed in are registered, or not
    Devices(usize),
    /// a certificate for a device: its name is asked, then where the file goes
    Cert,
    /// it was made: the file's password, this once
    Made(Message),
}

const USER: usize = 0;
const PASSWORD: usize = 1;
const NAME: usize = 2;
const NOTE: usize = 3;

impl Open {
    fn fields(&self) -> &'static [usize] {
        match self {
            Open::New { .. } => &[USER, PASSWORD, NAME, NOTE],
            Open::Edit(_) | Open::Join(_) => &[NAME, NOTE],
            Open::Password(_) => &[PASSWORD],
            Open::Device(_) | Open::Cert => &[NAME],
            Open::Devices(_) | Open::Made(_) => &[],
        }
    }

    fn of(&self) -> &Value {
        match self {
            Open::New { .. } | Open::Devices(_) | Open::Cert | Open::Made(_) => &Value::Null,
            Open::Edit(v) | Open::Password(v) | Open::Join(v) | Open::Device(v) => v,
        }
    }
}

pub struct Accounts {
    send: Option<Send>,
    open: Option<Open>,
    closing: bool,
    before: Option<FocusHandle>,
    to_field: Option<usize>,
    fields: [Entity<TextField>; 4],
    rights: Vec<String>,
    on: bool,
    renew: bool,
    keep: bool,
    /// a code or passkeys are being taken away: the dialog stays, with what was changed in it
    taking: Option<&'static str>,
    error: Option<SharedString>,
    refused: usize,
    /// the first account was asked for already
    asked: bool,
    _typed: [Subscription; 4],
}

fn note(text: impl Into<SharedString>, c: &ColorRoles) -> gpui::Div {
    div().type_style(typescale::BODY_MEDIUM).text_color(c.on_surface_variant).child(text.into())
}

impl Accounts {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let fields = [(); 4].map(|_| cx.new(|cx| TextField::new("", cx)));
        let typed = [0, 1, 2, 3].map(|i| {
            cx.subscribe(&fields[i], |this, _, _: &TextChanged, cx| {
                this.error = None;
                cx.notify();
            })
        });
        Self {
            send: None,
            open: None,
            closing: false,
            before: None,
            to_field: None,
            fields,
            rights: vec![],
            on: true,
            renew: true,
            keep: true,
            taking: None,
            error: None,
            refused: 0,
            asked: false,
            _typed: typed,
        }
    }

    pub fn attach(&mut self, send: Send) {
        self.send = Some(send);
    }

    pub fn asks(&self) -> bool {
        self.open.is_some() && !self.closing
    }

    /// Nobody can sign in to the web app, which is on: the first account is asked for, once.
    pub fn first(&mut self, wanted: bool, cx: &mut Context<Self>) {
        if wanted && !self.asked && !self.asks() {
            self.show(Open::New { first: true }, None, cx);
        }
        self.asked = wanted;
    }

    pub fn add(&mut self, first: bool, before: Option<FocusHandle>, cx: &mut Context<Self>) {
        self.show(Open::New { first }, before, cx);
    }

    fn show(&mut self, open: Open, before: Option<FocusHandle>, cx: &mut Context<Self>) {
        let of = open.of().clone();
        self.rights = match &open {
            Open::New { first: true } => SETS[MANAGE].1.iter().map(|r| r.to_string()).collect(),
            _ => rights_of(&of),
        };
        self.on = of["on"] != json!(false);
        self.renew = open != Open::New { first: true };
        self.keep = true;
        self.taking = None;
        for (i, f) in self.fields.iter().enumerate() {
            let (label, key) = match i {
                USER => (tr("ID"), ""),
                PASSWORD if matches!(open, Open::Password(_)) => (tr("New password"), ""),
                PASSWORD => (tr("Password"), ""),
                NAME if open == Open::Cert => (tr("Name of the device"), ""),
                NAME => (tr("Name (optional)"), "name"),
                _ => (tr("Note (optional)"), "note"),
            };
            let help = match i {
                USER => tr("Lowercase letters, digits, and . _ - @. It cannot be changed later"),
                PASSWORD => tr("8 characters or more"),
                _ => String::new(),
            };
            f.update(cx, |f, cx| {
                f.set_label(label);
                f.set_secret(i == PASSWORD);
                f.set_supporting(Some(SharedString::from(help)).filter(|h| !h.is_empty()), false);
                f.set_text(of[key].as_str().unwrap_or(""), cx);
                f.conceal();
            });
        }
        // (a device is looked at more than it is renamed)
        self.to_field = open.fields().first().copied().filter(|_| !matches!(open, Open::Device(_)));
        self.before = before;
        (self.open, self.closing, self.error) = (Some(open), false, None);
        cx.notify();
    }

    /// "web_account_done", "web_account_error", "web_cert_made".
    pub fn core_event(&mut self, v: &Value, cx: &mut Context<Self>) {
        if v["ev"] == "web_cert_made" {
            let before = self.before.take();
            return self.show(Open::Made(v.clone().into()), before, cx);
        }
        let taken = self.taking.take();
        if v["ev"] == "web_account_done" {
            let (Some(what), Some(Open::Edit(a))) = (taken, &mut self.open) else { return self.close(cx) };
            if what == "web_app_account_code_off" {
                a["code"] = json!(false);
            } else {
                a["keys"] = json!(0);
            }
            return cx.notify();
        }
        let code = v["code"].as_str().unwrap_or("");
        self.refuse(code, cx);
        // (what the core says itself)
        if let Some(said) = v["message"].as_str().filter(|_| code == "cert") {
            self.error = Some(said.to_string().into());
        }
        if self.asks() && matches!(code, "user" | "taken") {
            self.to_field = Some(USER);
        }
    }

    fn refuse(&mut self, code: &str, cx: &mut Context<Self>) {
        self.error = Some(error_text(code, 0, None).into());
        self.refused += 1;
        cx.notify();
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        if !self.asks() {
            return;
        }
        self.closing = true;
        self.fields[PASSWORD].update(cx, |f, cx| f.set_text("", cx));
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(motion::EXIT).await;
            let _ = this.update(cx, |this, cx| {
                if this.closing {
                    (this.closing, this.open) = (false, None);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn text(&self, i: usize, cx: &Context<Self>) -> Wiped {
        self.fields[i].read(cx).typed()
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let Some(open) = self.open.clone().filter(|_| !self.closing) else { return };
        if let Some(i) = open.fields().iter().find(|i| **i < NAME && self.text(**i, cx).is_empty()) {
            self.to_field = Some(*i);
            return cx.notify();
        }
        match open {
            Open::Cert => return self.make_cert(cx),
            Open::Made(_) => return self.close(cx),
            _ => {}
        }
        self.taking = None;
        let (name, note) = (self.text(NAME, cx), self.text(NOTE, cx));
        let id = &open.of()["id"];
        let v = match &open {
            Open::New { .. } => json!({"cmd": "web_app_account_add", "user": self.text(USER, cx), "name": name,
                "note": note, "text": self.text(PASSWORD, cx), "renew": self.renew, "rights": self.rights}),
            Open::Edit(_) => json!({"cmd": "web_app_account_edit", "id": id, "name": name, "note": note,
                "rights": self.rights, "on": self.on}),
            Open::Password(_) => json!({"cmd": "web_app_account_password", "id": id,
                "text": self.text(PASSWORD, cx), "renew": self.renew}),
            Open::Join(_) => json!({"cmd": "web_app_join_yes", "id": id, "name": name, "note": note,
                "rights": self.rights}),
            Open::Device(_) => json!({"cmd": "web_app_device_edit", "id": id, "name": name, "on": self.on}),
            Open::Devices(_) => json!({"cmd": "web_app_devices", "on": true, "keep": self.keep}),
            Open::Cert | Open::Made(_) => return,
        };
        if let Some(send) = &self.send {
            send(v);
        }
    }

    /// The file goes where the user says; what became of it comes back from the core.
    fn make_cert(&mut self, cx: &mut Context<Self>) {
        let name = self.text(NAME, cx).trim().to_string();
        if name.is_empty() {
            self.to_field = Some(NAME);
            return cx.notify();
        }
        let file: String = name.chars().map(|c| if c.is_alphanumeric() || c == '-' { c } else { '_' }).collect();
        let start = std::env::home_dir().unwrap_or_default();
        let path = cx.prompt_for_new_path(&start, Some(&format!("RouteDock-{file}.p12")));
        cx.spawn(async move |this, cx| {
            let Some(path) = path.await.ok().and_then(Result::ok).flatten() else { return };
            let _ = this.update(cx, |this, _| {
                let v = json!({"cmd": "web_app_cert_make", "name": name, "path": path.to_string_lossy()});
                this.send.iter().for_each(|send| send(v.clone()));
            });
        })
        .detach();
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
        let open = self.open.clone()?;
        let c = *Theme::colors(cx);
        let user = called(open.of());
        let (title, main) = match &open {
            Open::New { first: true } => (tr("Make the first web account"), tr("Add")),
            Open::New { .. } => (tr("Add an account"), tr("Add")),
            Open::Edit(_) => (tr("Account: {user}").replace("{user}", &user), tr("Save")),
            Open::Password(_) => (tr("New password: {user}").replace("{user}", &user), tr("Change")),
            Open::Join(_) => (tr("Request: {user}").replace("{user}", &user), tr("Approve")),
            Open::Device(d) => (Settings::device_name(d), tr("Save")),
            Open::Devices(_) => (tr("Only registered devices"), tr("Turn on")),
            Open::Cert => (tr("Make a certificate"), tr("Save")),
            Open::Made(_) => (tr("The certificate was made"), tr("Close")),
        };
        let page = cx.entity().downgrade();
        let press = move |f: fn(&mut Self, &mut Context<Self>)| {
            let page = page.clone();
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut gpui::App| {
                let _ = page.update(cx, f);
            }
        };
        let body = self.body(&open, &c, cx);
        let dialog = Dialog::new(format!("account-{title}"), title)
            .shown(!self.closing)
            .on_dismiss(press(|p, cx| p.close(cx)))
            .child(
                div()
                    .w(px(480.))
                    .max_w_full()
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(motion::shake(body, "account-form", self.refused))
                    .when_some(self.error.clone(), |d, t| {
                        d.child(div().type_style(typescale::BODY_MEDIUM).text_color(c.error).child(t))
                    }),
            )
            .when(!matches!(open, Open::Made(_)), |d| d.action(tr("Cancel"), press(|p, cx| p.close(cx))))
            .action(main, press(Self::submit));
        let layer = div()
            .absolute()
            .inset_0()
            .on_key_down(cx.listener(|this, e: &gpui::KeyDownEvent, window, cx| {
                match e.keystroke.key.as_str() {
                    "enter" if this.fields.iter().any(|f| f.read(cx).is_focused(window)) => this.submit(cx),
                    "escape" => this.close(cx),
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .child(dialog);
        Some(layer.into_any_element())
    }

    fn body(&mut self, open: &Open, c: &ColorRoles, cx: &mut Context<Self>) -> gpui::Div {
        let why = match open {
            Open::New { first: true } => tr(
                "The web app is on, but nobody can sign in yet. This account can do everything a browser can; the app lock's password does not work there",
            ),
            Open::Join(j) => {
                let said = j["note"].as_str().unwrap_or("");
                let from = tr("From {address}").replace("{address}", j["from"].as_str().unwrap_or(""));
                let taken = (j["taken"] == json!(true)).then(|| tr("There is an account with that ID"));
                [Some(said.to_string()).filter(|s| !s.is_empty()), Some(from), taken]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join("\n")
            }
            Open::Password(_) => tr("The account's browsers are signed out"),
            Open::Devices(0) => {
                tr("No browser is signed in now. Each one asks for approval the next time it opens the page")
            }
            Open::Cert => tr(
                "Move the file to the device and install it there. Then open the web app's address in the browser and pick the certificate",
            ),
            Open::Made(_) => tr("The device asks for this password when the file is installed. It is not shown again"),
            Open::Devices(_) => tr("Browsers that are not registered are signed out and ask for approval"),
            _ => String::new(),
        };
        let page = cx.entity().downgrade();
        let toggle = move |f: fn(&mut Self, bool)| {
            let page = page.clone();
            move |on: &bool, _: &mut Window, cx: &mut gpui::App| {
                let on = *on;
                let _ = page.update(cx, |p, cx| {
                    f(p, on);
                    cx.notify();
                });
            }
        };
        let renews = matches!(open, Open::New { first: false } | Open::Password(_));
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(16.))
            .when(!why.is_empty(), |d| d.child(note(why, c)))
            .children(open.fields().iter().map(|i| self.fields[*i].clone()))
            .when(renews, |d| {
                d.child(
                    Checkbox::new("account-renew", tr("Choose another password at the first sign-in"), self.renew)
                        .on_toggle(toggle(|p, on| p.renew = on)),
                )
            })
            .when(matches!(open, Open::New { .. } | Open::Edit(_) | Open::Join(_)), |d| {
                d.child(self.rights_picker(c, cx))
            })
            .when_some(if let Open::Device(d) = open { Some(d) } else { None }, |d, device| {
                let line = |(k, v): (String, String)| {
                    let k = div().type_style(typescale::LABEL_MEDIUM).text_color(c.on_surface_variant).child(k);
                    let v = div().type_style(typescale::BODY_MEDIUM).text_color(c.on_surface).child(v);
                    div().flex().flex_col().child(k).child(v)
                };
                let facts = Settings::device_facts(device).into_iter().map(line);
                d.child(div().flex().flex_col().gap(px(12.)).children(facts))
                    .child(note(tr("The browser says itself what it is; only its key tells it from others"), c))
            })
            .when_some(if let Open::Edit(a) = open { Some(a) } else { None }, |d, a| {
                let off = |what: &'static str, label: &str| {
                    let v = json!({"cmd": what, "id": a["id"]});
                    Button::new(what, tr(label)).style(ButtonStyle::Text).on_click(cx.listener(move |this, _, _, _| {
                        this.taking = Some(what);
                        this.send.iter().for_each(|send| send(v.clone()));
                    }))
                };
                let code = a["code"] == json!(true);
                let keys = a["keys"].as_u64().is_some_and(|n| n > 0);
                let both = [
                    code.then(|| off("web_app_account_code_off", "Remove the two-step code")),
                    keys.then(|| off("web_app_account_keys_off", "Remove the passkeys")),
                ];
                d.when(code || keys, |d| {
                    d.child(div().flex().flex_wrap().gap(px(8.)).children(both.into_iter().flatten()))
                })
            })
            .when_some(
                if let Open::Made(v) = open { v["password"].as_str().map(String::from) } else { None },
                |d, t| {
                    let copied = t.clone();
                    let copy = IconButton::new("cert-copy", "content_copy", tr("Copy")).on_click(move |_, _, cx| {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(copied.clone()));
                    });
                    let shown = div().type_style(typescale::TITLE_LARGE).text_color(c.on_surface).child(t);
                    d.child(div().flex().items_center().gap(px(8.)).child(shown).child(copy))
                },
            )
            .when(matches!(open, Open::Devices(1..)), |d| {
                let Open::Devices(n) = open else { return d };
                let label = tr("Register the {n} signed in now").replace("{n}", &n.to_string());
                d.child(Checkbox::new("devices-keep", label, self.keep).on_toggle(toggle(|p, on| p.keep = on)))
            })
            .when(matches!(open, Open::Edit(_) | Open::Device(_)), |d| {
                d.child(Checkbox::new("account-on", tr("Can sign in"), self.on).on_toggle(toggle(|p, on| p.on = on)))
            })
    }

    fn rights_picker(&self, c: &ColorRoles, cx: &mut Context<Self>) -> gpui::Div {
        let page = cx.entity().downgrade();
        let now = set_of(&self.rights);
        let mut sets = ButtonGroup::new("account-set", tr("What it may do"), now.unwrap_or(usize::MAX));
        for (name, _) in SETS {
            sets = sets.item(tr(name), None);
        }
        let sets = sets.on_select(move |i, _, cx| {
            let set = SETS[*i].1;
            let _ = page.update(cx, |p, cx| {
                p.rights = set.iter().map(|r| r.to_string()).collect();
                cx.notify();
            });
        });
        let has = |r: &str| self.rights.iter().any(|x| x == r);
        let chips = RIGHTS.map(|(right, name, _)| {
            FilterChip::new(format!("right-{right}"), tr(name), has(right)).on_click(cx.listener(
                move |this, _, _, cx| {
                    match this.rights.iter().position(|r| r == right) {
                        Some(i) => drop(this.rights.remove(i)),
                        None => this.rights.push(right.into()),
                    }
                    cx.notify();
                },
            ))
        });
        let mut can = vec![tr("See the cards, the canvas and the statistics")];
        can.extend(RIGHTS.iter().filter(|(r, ..)| has(r)).map(|r| tr(r.2)));
        let warn = has("edit").then(|| {
            tr("Whoever edits can send a block's saved password to a server of their own. Give this only to people you trust")
        });
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(note(tr("What it may do"), c))
            .child(sets)
            .child(crate::ui::chips(chips))
            .child(note(can.join("\n"), c))
            .when_some(warn, |d, t| d.child(note(t, c)))
    }
}

impl SettingsPage {
    pub fn account_event(&mut self, v: &Value, cx: &mut Context<Self>) {
        self.accounts.update(cx, |a, cx| a.core_event(v, cx));
    }

    pub(super) fn account(&self, row: Row, id: String, cx: &Context<Self>) -> ListItem {
        let account = self.settings.accounts().iter().find(|a| a["id"] == *id).cloned().unwrap_or_default();
        let button = |what: &str, icon, label: &str| {
            IconButton::new(format!("account-{what}-{id}"), icon, format!("{}: {}", tr(label), row.label))
        };
        let opens = |open: Open| {
            cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, window, cx| {
                let (open, before) = (open.clone(), window.focused(cx));
                this.accounts.update(cx, |a, cx| a.show(open, before, cx));
            })
        };
        let heard = (account["forgot"].as_i64().unwrap_or(0) > 0).then(|| {
            let v = json!({"cmd": "web_app_account_heard", "id": id});
            button("heard", "check", "Clear the forgotten mark").on_click(cx.listener(move |this, _, _, _| {
                this.send(v.clone());
            }))
        });
        let (gone, of) = (json!({"cmd": "web_app_account_remove", "id": id}), row.label.clone());
        let remove = button("remove", "delete", "Remove").on_click(cx.listener(move |this, _, window, cx| {
            let text = tr("Remove account '{user}'? Its browsers are signed out at once.").replace("{user}", &of);
            this.ask(text, tr("Remove"), gone.clone(), window.focused(cx), cx);
        }));
        let actions = [
            heard,
            Some(button("password", "password", "New password").on_click(opens(Open::Password(account.clone())))),
            Some(button("edit", "edit", "Edit").on_click(opens(Open::Edit(account)))),
            Some(remove),
        ];
        ListItem::new(format!("account-{id}"), row.label.clone())
            .leading("person")
            .mark(self.find.mark(row.key))
            .wrap()
            .supporting(row.desc.clone())
            .actions(actions.into_iter().flatten())
    }

    /// Only registered devices from now on: what becomes of the browsers signed in is asked first.
    pub(super) fn devices_on(&mut self, before: Option<FocusHandle>, cx: &mut Context<Self>) {
        let n = self.settings.browsers_to_keep();
        self.accounts.update(cx, |a, cx| a.show(Open::Devices(n), before, cx));
    }

    pub(super) fn make_cert(&mut self, before: Option<FocusHandle>, cx: &mut Context<Self>) {
        self.accounts.update(cx, |a, cx| a.show(Open::Cert, before, cx));
    }

    pub(super) fn cert(&self, row: Row, id: String, cx: &Context<Self>) -> ListItem {
        let (gone, of) = (json!({"cmd": "web_app_cert_remove", "id": id}), row.label.clone());
        let label = format!("{}: {}", tr("Remove"), row.label);
        let remove = IconButton::new(format!("cert-remove-{id}"), "delete", label).on_click(cx.listener(
            move |this, _, window, cx| {
                let text =
                    tr("Take back the certificate of '{name}'? It stops working at once.").replace("{name}", &of);
                this.ask(text, tr("Remove"), gone.clone(), window.focused(cx), cx);
            },
        ));
        ListItem::new(format!("cert-{id}"), row.label)
            .leading("key")
            .mark(self.find.mark(row.key))
            .wrap()
            .supporting(row.desc)
            .actions([remove])
    }

    pub(super) fn device(&self, row: Row, id: String, cx: &Context<Self>) -> ListItem {
        let device = self.settings.devices().iter().find(|a| a["id"] == *id).cloned().unwrap_or_default();
        let temp = device["temp"].is_i64();
        let button = |what: &str, icon, label: &str| {
            IconButton::new(format!("device-{what}-{id}"), icon, format!("{}: {}", tr(label), row.label))
        };
        let sends = |v: Value| cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, _, _| this.send(v.clone()));
        let actions = if temp {
            [
                button("keep", "check", "Register").on_click(sends(json!({"cmd": "web_app_device_keep", "id": id}))),
                button("end", "logout", "End").on_click(sends(json!({"cmd": "web_app_temp_end", "id": id}))),
            ]
        } else {
            let (gone, of) = (json!({"cmd": "web_app_device_remove", "id": id}), row.label.clone());
            [
                button("look", "info", "Details").on_click(cx.listener(move |this, _, window, cx| {
                    let (open, before) = (Open::Device(device.clone()), window.focused(cx));
                    this.accounts.update(cx, |a, cx| a.show(open, before, cx));
                })),
                button("remove", "delete", "Remove").on_click(cx.listener(move |this, _, window, cx| {
                    let text =
                        tr("Remove '{name}'? It is signed out at once and must ask again.").replace("{name}", &of);
                    this.ask(text, tr("Remove"), gone.clone(), window.focused(cx), cx);
                })),
            ]
        };
        ListItem::new(format!("device-{id}"), row.label.clone())
            .leading("devices")
            .mark(self.find.mark(row.key))
            .wrap()
            .supporting(row.desc.clone())
            .actions(actions)
    }

    pub(super) fn refuse_join(&mut self, id: &str, user: &str, before: Option<FocusHandle>, cx: &mut Context<Self>) {
        let text = tr("Refuse the request of '{user}'? It is deleted.").replace("{user}", user);
        self.ask(text, tr("Refuse"), json!({"cmd": "web_app_join_no", "id": id}), before, cx);
    }

    pub(super) fn join(&self, row: Row, id: String, cx: &Context<Self>) -> ListItem {
        let join = self.settings.joins().iter().find(|a| a["id"] == *id).cloned().unwrap_or_default();
        let (of, user) = (id.clone(), row.label.clone());
        let look = IconButton::new(format!("join-yes-{id}"), "check", format!("{}: {}", tr("Approve"), row.label))
            .on_click(cx.listener(move |this, _, window, cx| {
                let (open, before) = (Open::Join(join.clone()), window.focused(cx));
                this.accounts.update(cx, |a, cx| a.show(open, before, cx));
            }));
        let refuse = IconButton::new(format!("join-no-{id}"), "close", format!("{}: {}", tr("Refuse"), row.label))
            .on_click(cx.listener(move |this, _, window, cx| this.refuse_join(&of, &user, window.focused(cx), cx)));
        ListItem::new(format!("join-{id}"), row.label)
            .leading("person")
            .mark(self.find.mark(row.key))
            .wrap()
            .supporting(row.desc)
            .actions([look, refuse])
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc};

    use gpui::{Render, TestAppContext, VisualTestContext};

    use super::*;

    struct Host(Entity<Accounts>);

    impl Render for Host {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let dialog = self.0.update(cx, |a, cx| a.dialog(window, cx));
            div().size_full().children(dialog)
        }
    }

    type Sent = Rc<RefCell<Vec<Value>>>;

    fn open(cx: &mut TestAppContext) -> (Entity<Accounts>, Sent, &mut VisualTestContext) {
        cx.update(|cx| {
            let t = Theme::build(Default::default(), cx.window_appearance());
            cx.set_global(t);
            crate::ui::text_field::bind_keys(cx);
        });
        let (host, cx) = cx.add_window_view(|_, cx| {
            let of = cx.new(Accounts::new);
            cx.observe(&of, |_, _, cx| cx.notify()).detach();
            Host(of)
        });
        let of = host.read_with(cx, |h, _| h.0.clone());
        let sent = Sent::default();
        let to = sent.clone();
        of.update(cx, |a, _| a.attach(Rc::new(move |v| to.borrow_mut().push(v))));
        (of, sent, cx)
    }

    #[gpui::test]
    fn the_first_account_manages_and_is_asked_for_once(cx: &mut TestAppContext) {
        let (of, sent, cx) = open(cx);
        of.update(cx, |a, cx| a.first(true, cx));
        cx.run_until_parked();
        cx.simulate_input("boss");
        cx.simulate_keystrokes("enter");
        assert!(sent.borrow().is_empty(), "its password is asked first");
        cx.run_until_parked();
        cx.simulate_input("long enough");
        cx.simulate_keystrokes("enter");
        let v = sent.borrow_mut().pop().unwrap();
        assert_eq!((&v["user"], &v["text"], &v["renew"]), (&json!("boss"), &json!("long enough"), &json!(false)));
        assert_eq!(set_of(&rights_of(&v)), Some(MANAGE));
        // a certificate's password shows once, in the dialog that asked for it
        let made = json!({"ev": "web_cert_made", "password": "abcd-efgh"});
        of.update(cx, |a, cx| a.show(Open::Cert, None, cx));
        of.update(cx, |a, cx| a.core_event(&made, cx));
        cx.run_until_parked();
        assert!(of.read_with(cx, |a, _| a.open == Some(Open::Made(made.clone().into())) && a.error.is_none()));
        of.update(cx, |a, cx| a.show(Open::New { first: true }, None, cx));
        cx.run_until_parked();
        // refused it stays; done it goes, and does not come again by itself
        of.update(cx, |a, cx| a.core_event(&json!({"ev": "web_account_error", "code": "taken"}), cx));
        cx.run_until_parked();
        assert!(of.read_with(cx, |a, _| a.asks() && a.error.is_some()));
        cx.simulate_keystrokes("escape");
        of.update(cx, |a, cx| a.first(true, cx));
        assert!(!of.read_with(cx, |a, _| a.asks()));
    }

    #[gpui::test]
    fn taking_a_code_away_keeps_what_was_typed(cx: &mut TestAppContext) {
        let (of, sent, cx) = open(cx);
        let account =
            json!({"id": "a", "user": "mina", "name": "", "rights": ["see"], "on": true, "code": true, "keys": 2});
        of.update(cx, |a, cx| a.show(Open::Edit(account), None, cx));
        cx.run_until_parked();
        cx.simulate_input("Mina");
        let done = json!({"ev": "web_account_done"});
        for (what, key, left) in
            [("web_app_account_code_off", "code", json!(false)), ("web_app_account_keys_off", "keys", json!(0))]
        {
            of.update(cx, |a, cx| {
                a.taking = Some(what);
                a.core_event(&done, cx);
            });
            cx.run_until_parked();
            assert!(of.read_with(cx, |a, _| a.asks() && a.open.as_ref().unwrap().of()[key] == left));
        }
        of.update(cx, |a, cx| a.submit(cx));
        assert_eq!(sent.borrow_mut().pop().unwrap()["name"], "Mina");
        of.update(cx, |a, cx| a.core_event(&done, cx));
        assert!(!of.read_with(cx, |a, _| a.asks()));
    }

    #[gpui::test]
    fn an_account_is_changed_and_a_request_approved(cx: &mut TestAppContext) {
        let (of, sent, cx) = open(cx);
        let account =
            json!({"id": "a", "user": "mina", "name": "Mina", "note": "", "rights": ["see", "run"], "on": true});
        for (open, cmd) in [
            (Open::Edit(account.clone()), "web_app_account_edit"),
            (Open::Join(account.clone()), "web_app_join_yes"),
            (Open::Password(account.clone()), "web_app_account_password"),
            (Open::Device(account), "web_app_device_edit"),
        ] {
            of.update(cx, |a, cx| a.show(open, None, cx));
            cx.run_until_parked();
            if cmd == "web_app_account_password" {
                cx.simulate_input("another one");
            }
            of.update(cx, |a, cx| a.submit(cx));
            let v = sent.borrow_mut().pop().unwrap();
            assert_eq!((&v["cmd"], &v["id"]), (&json!(cmd), &json!("a")));
            if v["rights"].is_array() {
                assert_eq!((&v["name"], &v["rights"]), (&json!("Mina"), &json!(["see", "run"])));
            }
        }
    }
}
