//! Snippets: the selected blocks saved in the core with the links among them, and put on the board again where the
//! menu was opened. The core keeps them and tells their names (hello's "add_menu", then ev "snippets").

use gpui::Context;
use routedock_core::i18n::tr;
use serde_json::{Value, json};

use super::{CanvasPage, act};
use crate::{canvas::geom::P, ui::menu::MenuEntry};

impl CanvasPage {
    /// The saved ones' names, in the core's order.
    pub fn core_snippets(&mut self, list: &Value) {
        if let Some(list) = list.as_array() {
            self.snippets = list.iter().map(|s| s.as_str().unwrap_or("").to_string()).collect();
        }
    }

    /// The selected blocks a snippet can hold (not the PC), those in a collapsed group too.
    fn snippet_keys(&self) -> Vec<String> {
        self.board.selected_keys().into_iter().filter(|k| k != "pc").collect()
    }

    /// "Save as snippet", for the selected blocks.
    pub(super) fn snippet_entry(&self, cx: &mut Context<Self>) -> MenuEntry {
        let keys = self.snippet_keys();
        let none = keys.is_empty() || !self.on_core();
        let save = act(cx.entity().downgrade(), move |p| {
            p.send(json!({"cmd": "snippet_save", "keys": keys}));
            false
        });
        MenuEntry::item(tr("Save as snippet"), save).icon("save").disabled(none)
    }

    /// A row for each saved one, that sends `command` of its index.
    fn snippet_rows(&self, command: impl Fn(usize) -> Value + Clone + 'static, cx: &Context<Self>) -> Vec<MenuEntry> {
        let page = cx.entity().downgrade();
        let rows = self.snippets.iter().enumerate().map(|(i, name)| {
            let command = command.clone();
            let send = act(page.clone(), move |p| {
                p.send(command(i));
                false
            });
            MenuEntry::item(name.clone(), send)
        });
        rows.collect()
    }

    /// The saved ones and the prefabs, each put on the board with its top left corner at world point `w`.
    pub(super) fn kept_menu(&self, w: P, cx: &Context<Self>) -> MenuEntry {
        let mut rows = vec![MenuEntry::caption(tr("Snippets"))];
        rows.extend(self.snippets_to_add(w, cx));
        rows.extend([MenuEntry::Separator, MenuEntry::caption(tr("Prefabs"))]);
        rows.extend(self.prefabs_to_add(w, cx));
        MenuEntry::submenu(tr("Snippets and prefabs"), rows).icon("save")
    }

    fn snippets_to_add(&self, w: P, cx: &Context<Self>) -> Vec<MenuEntry> {
        if self.snippets.is_empty() {
            return vec![MenuEntry::item(tr("Right-click blocks to save them"), |_, _| {}).disabled(true)];
        }
        let put = move |i: usize| json!({"cmd": "add", "what": "snippet", "type": i.to_string(), "x": w.0, "y": w.1});
        self.snippet_rows(put, cx)
    }

    /// Saving a snippet or a prefab to a file, and deleting one: a menu of its own, away from where they are added (a
    /// deleted one does not come back). None: there are none.
    pub(super) fn saved_menu(&self, cx: &Context<Self>) -> Option<MenuEntry> {
        let mut files = self.snippet_rows(|i| json!({"cmd": "file_new", "kind": "snippet", "what": i}), cx);
        files.extend(self.prefab_rows(|id| json!({"cmd": "file_new", "kind": "prefab", "what": id}), cx));
        let snippets = self.snippet_rows(|i| json!({"cmd": "snippet_delete", "index": i}), cx);
        // (its copies stay, as ordinary groups)
        let prefabs = self.prefab_rows(|id| json!({"cmd": "prefab_delete", "prefab": id}), cx);
        if files.is_empty() {
            return None;
        }
        let mut rows = vec![MenuEntry::caption(tr("Save to a file…"))];
        rows.extend(files.into_iter().map(|r| r.icon("download")));
        for (title, list) in [("Delete a snippet", snippets), ("Delete a prefab", prefabs)] {
            if !list.is_empty() {
                rows.extend([MenuEntry::Separator, MenuEntry::caption(tr(title))]);
                rows.extend(list.into_iter().map(|r| r.icon("delete").danger()));
            }
        }
        Some(MenuEntry::submenu(tr("Manage snippets and prefabs"), rows).icon("settings"))
    }
}

#[cfg(test)]
mod tests {
    use gpui::{AppContext, TestAppContext};

    use super::*;

    #[gpui::test]
    fn what_a_snippet_holds_and_what_is_saved(cx: &mut TestAppContext) {
        let page = cx.new(CanvasPage::new);
        page.update(cx, |p, cx| {
            let node = |key: &str, kind: u8| json!({"key": key, "kind": kind, "title": key, "ins": 1, "outs": 1});
            p.core_canvas(&json!({"nodes": [node("a", 0), node("b", 2), node("pc", 4)], "links": []}), cx);
            assert!(p.snippet_keys().is_empty());
            p.board.select_all();
            assert_eq!(p.snippet_keys(), ["a", "b"]);

            assert!(p.saved_menu(cx).is_none(), "nothing to delete");
            p.core_snippets(&json!(["a + b"]));
            p.core_snippets(&Value::Null);
            assert_eq!(p.snippets, ["a + b"]);
            assert!(p.saved_menu(cx).is_some());
        });
    }
}
