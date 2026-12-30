//! What a browser keeps for itself: how the app looks and the language it speaks there. The core tells this PC's
//! own; what was chosen here goes over it, and is never sent as a setting.

use routedock_core::i18n::LANGUAGES;
use serde_json::{Map, Value, json};

pub const KEYS: [&str; 8] =
    ["language", "tech_terms", "theme", "theme_color", "flow_fins", "log_font_size", "canvas_minimap", "canvas_snap"];

#[derive(Default)]
pub struct Own {
    chosen: Map<String, Value>,
    /// the settings as the core told them last
    core: Value,
}

/// What a command of the app comes to.
#[derive(Default, Debug, PartialEq)]
pub struct Done {
    pub send: Vec<Value>,
    /// for the app, as if the core had said it
    pub show: Vec<Value>,
    pub keep: bool,
}

fn code(index: &Value) -> Option<&'static str> {
    LANGUAGES.get(index.as_u64()? as usize).map(|(c, _)| *c)
}

impl Own {
    pub fn read(kept: &str) -> Self {
        let mut chosen: Map<String, Value> = serde_json::from_str(kept).unwrap_or_default();
        chosen.retain(|k, v| {
            KEYS.contains(&k.as_str())
                && match k.as_str() {
                    "language" => code(v).is_some(),
                    "theme" | "log_font_size" => v.is_u64(),
                    "theme_color" => v.is_string(),
                    _ => v.is_boolean(),
                }
        });
        Self { chosen, core: Value::Null }
    }

    pub fn kept(&self) -> String {
        Value::from(self.chosen.clone()).to_string()
    }

    /// Another tab changed what the browser keeps.
    pub fn again(&mut self, kept: &str) -> Done {
        let words = self.ask(json!({"cmd": "web_words"}));
        let chosen = Self::read(kept).chosen;
        if chosen == std::mem::replace(&mut self.chosen, chosen.clone()) {
            return Done::default();
        }
        let now = self.ask(json!({"cmd": "web_words"}));
        Done {
            send: if now != words { vec![now] } else { vec![] },
            show: if self.core.is_object() { vec![self.settings()] } else { vec![] },
            keep: false,
        }
    }

    /// `v`, a "hello" or "web_words", with the words the core is to use for this browser.
    pub fn ask(&self, mut v: Value) -> Value {
        if let Some(c) = self.chosen.get("language").and_then(code) {
            v["language"] = json!(c);
        }
        if let Some(t) = self.chosen.get("tech_terms") {
            v["tech_terms"] = t.clone();
        }
        v
    }

    /// What the core says, as it is here.
    pub fn dress(&mut self, v: &mut Value) {
        if v["settings"].is_object() {
            self.core = v["settings"].clone();
            self.over(&mut v["settings"]);
        }
        if v["language"].is_string() {
            *v = self.ask(v.take());
        }
    }

    fn over(&self, settings: &mut Value) {
        if let Some(values) = settings["values"].as_object_mut() {
            values.extend(self.chosen.clone());
        }
    }

    fn settings(&self) -> Value {
        let mut settings = self.core.clone();
        self.over(&mut settings);
        json!({"ev": "settings", "settings": settings})
    }

    /// A command of the app: what of it is the core's.
    pub fn take(&mut self, cmd: &Value) -> Done {
        match cmd["cmd"].as_str() {
            Some(key @ ("canvas_minimap" | "canvas_snap")) => {
                self.chosen.insert(key.into(), cmd["on"].clone());
                Done { keep: true, ..Default::default() }
            }
            Some("settings_save") => self.save(&cmd["values"]),
            _ => Done { send: vec![cmd.clone()], ..Default::default() },
        }
    }

    fn save(&mut self, values: &Value) -> Done {
        let mut done = Done::default();
        let was = self.settings()["settings"]["values"].take();
        let words = self.ask(json!({"cmd": "web_words"}));
        for k in KEYS {
            if let Some(new) = values.get(k).filter(|new| **new != was[k]) {
                self.chosen.insert(k.into(), new.clone());
                done.keep = true;
            }
        }
        if done.keep {
            done.show.push(self.settings());
        }
        let now = self.ask(json!({"cmd": "web_words"}));
        if now != words {
            done.send.push(now);
        }
        let may = self.core["web"].as_array().cloned().unwrap_or_default();
        let theirs: Map<String, Value> = (values.as_object().into_iter().flatten())
            .filter(|(k, _)| may.iter().any(|m| m == k.as_str()))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        if theirs.iter().any(|(k, v)| self.core["values"][k] != *v) {
            done.send.push(json!({"cmd": "settings_save", "values": theirs}));
        }
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(own: &mut Own) -> Value {
        let mut v = json!({"ev": "hello", "language": "en", "tech_terms": false, "settings":
            {"web": ["timeout"], "values": {"language": 0, "tech_terms": false, "theme": 0, "timeout": 60}}});
        own.dress(&mut v);
        v
    }

    #[test]
    fn looks_and_language_stay_in_the_browser() {
        let mut own = Own::read("");
        let mut values = told(&mut own)["settings"]["values"].clone();
        values["theme"] = json!(2);
        let done = own.take(&json!({"cmd": "settings_save", "values": values}));
        assert!(done.send.is_empty() && done.keep, "{done:?}");
        assert_eq!(done.show[0]["settings"]["values"]["theme"], 2);

        // with a setting of the PC: only that goes to it
        (values["language"], values["timeout"]) = (json!(1), json!(5));
        let done = own.take(&json!({"cmd": "settings_save", "values": values}));
        let sent =
            [json!({"cmd": "web_words", "language": "ko"}), json!({"cmd": "settings_save", "values": {"timeout": 5}})];
        assert_eq!(done.send, sent);

        // the page loaded again, and the PC's changed since
        let mut again = Own::read(&own.kept());
        let v = told(&mut again);
        assert_eq!((&v["language"], &v["settings"]["values"]["language"]), (&json!("ko"), &json!(1)));
        assert_eq!((&v["settings"]["values"]["theme"], &v["tech_terms"]), (&json!(2), &json!(false)));
        assert_eq!(again.ask(json!({"cmd": "hello"})), json!({"cmd": "hello", "language": "ko"}));
    }

    #[test]
    fn the_other_tabs_follow() {
        let mut own = Own::read("");
        told(&mut own);
        let done = own.again(r#"{"language":1,"theme":2}"#);
        assert_eq!(done.send, [json!({"cmd": "web_words", "language": "ko"})]);
        let values = &done.show[0]["settings"]["values"];
        assert_eq!((&values["theme"], &values["timeout"]), (&json!(2), &json!(60)));
        assert_eq!(own.again(r#"{"language":1,"theme":2}"#), Done::default());
        // (the browser's data was cleared: the PC's again)
        let done = own.again("");
        assert_eq!(
            (&done.send[0], &done.show[0]["settings"]["values"]["theme"]),
            (&json!({"cmd": "web_words"}), &json!(0))
        );
    }

    #[test]
    fn what_nobody_chose_follows_the_pc() {
        let mut own = Own::read("");
        let values = told(&mut own)["settings"]["values"].clone();
        assert_eq!(own.take(&json!({"cmd": "settings_save", "values": values})), Done::default());
        assert_eq!(own.ask(json!({"cmd": "hello"})), json!({"cmd": "hello"}));
        // (what the browser keeps can be anything)
        let own = Own::read(r#"{"language": 99, "theme": "x", "flow_fins": false, "web_app": true}"#);
        assert_eq!(own.kept(), r#"{"flow_fins":false}"#);
        assert_eq!(Own::read("{").kept(), "{}");
    }

    #[test]
    fn the_rest_goes_as_it_is() {
        let mut own = Own::read("");
        assert!(own.take(&json!({"cmd": "canvas_minimap", "on": true})).send.is_empty());
        assert_eq!(own.kept(), r#"{"canvas_minimap":true}"#);
        assert!(own.take(&json!({"cmd": "canvas_snap", "on": true})).send.is_empty());
        assert_eq!(own.kept(), r#"{"canvas_minimap":true,"canvas_snap":true}"#);
        let start = json!({"cmd": "start", "id": "a"});
        assert_eq!(own.take(&start).send, [start]);
    }
}
