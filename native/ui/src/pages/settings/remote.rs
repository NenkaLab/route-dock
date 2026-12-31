//! The rows only Remote access has: an address with its buttons, a token's box, a file's box.

use std::path::PathBuf;

use gpui::{AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, div, px};
use routedock_core::i18n::tr;
use serde_json::{Value, json};

use super::{SettingsPage, Tell, actions::one_path};
use crate::{
    ui::{FilterChip, IconButton, ListItem, field},
    work::settings::{Row, remote::Address},
};

impl SettingsPage {
    /// "web_cert", "web_acme".
    pub fn remote_event(&mut self, v: &Value, cx: &mut Context<Self>) {
        self.settings.remote_event(v);
        cx.notify();
    }

    /// An address to copy, to show as a QR code, or to replace.
    pub(super) fn address(&self, row: Row, which: Address, cx: &Context<Self>) -> ListItem {
        let button = |what: &str, icon, label: &str| {
            IconButton::new(format!("{what}-{}", row.key), icon, format!("{}: {}", tr(label), which.title()))
        };
        let (copied, shown) = (row.desc.clone(), row.desc.clone());
        let copy = button("copy", "content_copy", "Copy").on_click(cx.listener(move |_, _, _, cx| {
            cx.emit(Tell(json!({"ev": "show_text", "text": copied})));
        }));
        // (a phone has no use for this PC's own address)
        let qr = matches!(row.key, "web_app_url_far" | "web_app_url_out").then(|| {
            button("qr", "qr_code", "QR code").on_click(cx.listener(move |_, _, _, cx| {
                cx.emit(Tell(json!({"ev": "show_qr", "title": which.title(), "text": shown})));
            }))
        });
        let new = button("new", "sync", "New address").on_click(cx.listener(move |this, _, window, cx| {
            let (text, command) = which.renew();
            this.ask(text, tr("New address"), command, window.focused(cx), cx);
        }));
        ListItem::new(format!("set-{}", row.key), row.label.clone())
            .mark(self.find.mark(row.key))
            .wrap()
            .supporting(row.desc.clone())
            .actions([Some(copy), qr, Some(new)].into_iter().flatten())
    }

    pub(super) fn copied(&self, row: Row, n: usize, cx: &Context<Self>) -> ListItem {
        let label = format!("{}: {}", tr("Copy"), row.label);
        let text = row.desc.clone();
        let copy = IconButton::new(format!("copy-{}-{n}", row.key), "content_copy", label).on_click(cx.listener(
            move |_, _, _, cx| {
                cx.emit(Tell(json!({"ev": "show_text", "text": text})));
            },
        ));
        ListItem::new(format!("set-{}-{n}", row.key), row.label)
            .mark(self.find.mark(row.key))
            .wrap()
            .supporting(row.desc)
            .actions([copy])
    }

    /// A browser that is signed in to the web app.
    pub(super) fn browser(&self, row: Row, id: String, cx: &Context<Self>) -> ListItem {
        let out = IconButton::new(format!("out-{id}"), "logout", format!("{}: {}", tr("Sign out"), row.label));
        ListItem::new(format!("browser-{id}"), row.label).mark(self.find.mark(row.key)).supporting(row.desc).actions([
            out.on_click(cx.listener(move |this, _, _, _| {
                this.send(json!({"cmd": "web_app_sign_out", "id": id}));
            })),
        ])
    }

    /// A box for something never shown again.
    pub(super) fn secret(&mut self, row: &Row, cx: &mut Context<Self>) -> AnyElement {
        let field = self.field(row, cx);
        field.update(cx, |f, _| {
            f.set_secret(true);
            f.set_label(row.label.clone());
            f.set_supporting(Some(SharedString::from(row.desc.clone())).filter(|h| !h.is_empty()), false);
        });
        field.into_any_element()
    }

    /// A file's path, typed or chosen.
    pub(super) fn file(&mut self, row: &Row, cx: &mut Context<Self>) -> AnyElement {
        let field = self.field(row, cx);
        field.update(cx, |f, _| f.set_label(row.label.clone()));
        let key = row.key;
        let to = field.clone();
        let browse =
            IconButton::new(format!("browse-{key}"), "folder_open", format!("{}: {}", tr("Browse"), row.label))
                .on_click(cx.listener(move |_, _, _, cx| {
                    let options = gpui::PathPromptOptions {
                        files: true,
                        directories: false,
                        multiple: false,
                        prompt: Some(tr("Choose a file").into()),
                    };
                    let (path, to) = (one_path(options, cx), to.clone());
                    cx.spawn(async move |this, cx| {
                        let Some(path) = path.await.map(|p: PathBuf| p.to_string_lossy().into_owned()) else { return };
                        let _ = this.update(cx, |this, cx| {
                            to.update(cx, |f, cx| f.set_text(&path, cx));
                            this.settings.set(key, json!(path));
                            this.edited(cx);
                        });
                    })
                    .detach();
                }));
        beside(field, Some(browse))
    }

    /// A box with the usual values beside it to pick.
    pub(super) fn picks(&mut self, row: &Row, picks: &[(String, &'static str)], cx: &mut Context<Self>) -> AnyElement {
        let field = self.field(row, cx);
        field.update(cx, |f, _| {
            f.set_label(row.label.clone());
            f.set_supporting(Some(row.desc.clone().into()), false);
        });
        let (key, now) = (row.key, self.settings.text(row.key).unwrap_or_default());
        let chips = picks.iter().map(|(name, value)| {
            let (value, to) = (*value, field.clone());
            FilterChip::new(format!("set-{key}-{value}"), name.clone(), now.trim() == value).on_click(cx.listener(
                move |this, _, _, cx| {
                    to.update(cx, |f, cx| f.set_text(value, cx));
                    this.settings.set(key, json!(value));
                    this.edited(cx);
                },
            ))
        });
        let chips = crate::ui::chips(chips);
        div().flex().flex_col().gap(px(8.)).child(chips).child(field).into_any_element()
    }

    /// The core refused something: a save may be it (what was typed as a secret stays).
    pub fn save_refused(&mut self) {
        self.settings.saving(false);
    }
}

/// A box and the button at its end.
fn beside(field: impl IntoElement, button: Option<IconButton>) -> AnyElement {
    let button = button.map(|b| div().flex_none().h(field::height()).flex().items_center().child(b));
    div()
        .flex()
        .items_start()
        .gap(px(8.))
        .child(div().flex_1().min_w(px(0.)).child(field))
        .children(button)
        .into_any_element()
}
