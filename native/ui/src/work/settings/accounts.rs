//! Settings > Remote access: who may sign in to the web app, as rows, and what an account's rights are called.

use routedock_core::{i18n::tr, log::local_minute};
use serde_json::{Value, json};

use super::{Do, Kind, Row, Settings, remote::row};

/// Each right an account can have besides seeing: as the core knows it, its name and what it lets one do.
pub const RIGHTS: [(&str, &str, &str); 8] = [
    ("run", "Run", "Start and stop cards, flip switches and pick group members"),
    ("test", "Test", "Latency, speed and connection tests"),
    ("profile", "Profiles", "Load a saved profile"),
    ("edit", "Edit", "Change the canvas, blocks and cards, and save or delete profiles"),
    ("log", "Logs", "Read the log"),
    ("conns", "Connections", "See who connects where, and cut connections"),
    ("settings", "Settings", "Change the settings a browser can change"),
    ("approve", "Approve", "Let devices in for a while and allow their changes"),
];

/// The usual sets of them, by name.
pub const SETS: [(&str, &[&str]); 4] = [
    ("View", &[]),
    ("Operate", &["run", "test", "profile"]),
    ("Edit", &["run", "test", "profile", "edit", "log"]),
    ("Manage", &["run", "test", "profile", "edit", "log", "conns", "settings", "approve"]),
];
pub const MANAGE: usize = 3;

/// Which of `SETS` these are.
pub fn set_of(rights: &[String]) -> Option<usize> {
    let has = |r: &str| rights.iter().any(|x| x == r);
    SETS.iter().position(|(_, set)| RIGHTS.iter().all(|(r, ..)| has(r) == set.contains(r)))
}

pub fn rights_of(v: &Value) -> Vec<String> {
    v["rights"].as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect()
}

fn summary(rights: &[String]) -> String {
    match set_of(rights) {
        Some(i) => tr(SETS[i].0),
        None => {
            let names = RIGHTS.iter().filter(|(r, ..)| rights.iter().any(|x| x == r)).map(|r| tr(r.1));
            names.collect::<Vec<_>>().join(", ")
        }
    }
}

/// "mina (Mina K)"
pub fn called(v: &Value) -> String {
    let (user, name) = (v["user"].as_str().unwrap_or(""), v["name"].as_str().unwrap_or(""));
    if name.is_empty() { user.to_string() } else { format!("{user} ({name})") }
}

impl Settings {
    pub fn accounts(&self) -> &[Value] {
        self.core["values"]["web_app_accounts"].as_array().map_or(&[], Vec::as_slice)
    }

    pub fn joins(&self) -> &[Value] {
        self.core["values"]["web_app_joins"].as_array().map_or(&[], Vec::as_slice)
    }

    /// The web app is on and nobody can sign in to it.
    pub fn wants_first(&self) -> bool {
        self.core["values"]["web_app"] == json!("on") && self.core["values"]["web_app_first"] == json!(true)
    }

    pub(super) fn account_rows(&self) -> Vec<Row> {
        let told = |k: &str| self.core["values"][k].as_str().unwrap_or("").to_string();
        let first = self.accounts().is_empty();
        let mut add = row(
            "web_app_account_add",
            "Add an account",
            if first {
                "Whoever uses the web app signs in with one. The app lock's password does not work there"
            } else {
                ""
            },
            Kind::Do(Do::AddAccount),
        );
        add.enabled = self.core["values"]["web_app_can_accounts"] != json!(false);
        let mut out = vec![];
        for j in self.joins() {
            let at = local_minute(j["at"].as_i64().unwrap_or(0));
            let mut desc = format!("{} · {at}", tr("Requests an account"));
            if j["taken"] == json!(true) {
                desc += &format!(" · {}", tr("There is an account with that ID"));
            }
            let id = j["id"].as_str().unwrap_or("").to_string();
            out.push(Row { label: called(j), desc, ..row("web_app_join_row", "", "", Kind::Join(id)) });
        }
        for a in self.accounts() {
            let mut parts = vec![summary(&rights_of(a))];
            if a["on"] != json!(true) {
                parts.push(tr("Turned off"));
            }
            if a["forgot"].as_i64().unwrap_or(0) > 0 {
                parts.push(tr("Says the password is forgotten"));
            }
            parts.push(match a["last"].as_i64().unwrap_or(0) {
                0 => tr("Never signed in"),
                t => tr("Last sign-in: {when}").replace("{when}", &local_minute(t)),
            });
            let id = a["id"].as_str().unwrap_or("").to_string();
            out.push(Row {
                label: called(a),
                desc: parts.join(" · "),
                ..row("web_app_account", "", "", Kind::Account(id))
            });
        }
        out.push(add);
        let mut join = row(
            "web_app_join",
            "Take requests for accounts",
            "The sign-in page then has \"Request an account\". You decide here who gets one",
            Kind::Switch,
        );
        let until = told("web_app_join_ends");
        if !until.is_empty() {
            join.desc += &format!("\n{}", tr("On until {when}").replace("{when}", &until));
        }
        out.push(join);
        if self.value("web_app_join") == &json!(true) {
            out.push(row("web_app_join_day", "Stop by itself after 24 hours", "", Kind::Switch));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sets_have_names_and_the_rest_is_listed() {
        let of = |r: &[&str]| r.iter().map(|r| r.to_string()).collect::<Vec<_>>();
        assert_eq!(set_of(&of(&["see"])), Some(0));
        assert_eq!(set_of(&of(&["see", "profile", "test", "run"])), Some(1));
        assert_eq!(set_of(&of(&["see", "run"])), None);
        assert!(SETS.iter().all(|(_, set)| set_of(&of(set)).is_some_and(|i| SETS[i].1 == *set)));
        assert!(SETS.iter().flat_map(|s| s.1).all(|r| RIGHTS.iter().any(|x| x.0 == *r)));
        assert!(!summary(&of(&["see", "run", "log"])).is_empty());
    }

    #[test]
    fn the_first_account_is_asked_for_once_it_is_on() {
        let mut s = Settings::default();
        s.read(&json!({"values": {"web_app": "off", "web_app_first": true}}));
        assert!(!s.wants_first());
        s.read(&json!({"values": {"web_app": "on", "web_app_first": true}}));
        assert!(s.wants_first());
        s.read(&json!({"values": {"web_app": "on", "web_app_first": false, "web_app_join": true, "web_app_joins":
            [{"id": "j", "user": "kim", "name": "", "at": 1_700_000_000, "taken": true}], "web_app_accounts":
            [{"id": "a", "user": "mina", "name": "Mina", "rights": ["see"], "on": false, "forgot": 5, "last": 0}]}}));
        let rows = s.account_rows();
        let keys: Vec<_> = rows.iter().map(|r| r.key).collect();
        let all = ["web_app_join_row", "web_app_account", "web_app_account_add", "web_app_join", "web_app_join_day"];
        assert!(!s.wants_first() && keys == all);
        assert!(rows[1].label == "mina (Mina)" && rows[1].desc.matches('·').count() == 3, "{}", rows[1].desc);
    }
}
