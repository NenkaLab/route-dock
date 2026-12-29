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

    pub fn devices(&self) -> &[Value] {
        self.core["values"]["web_app_device_list"].as_array().map_or(&[], Vec::as_slice)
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
            if a["code"] == json!(true) {
                parts.push(tr("Two-step code"));
            }
            if let Some(n) = a["keys"].as_u64().filter(|n| *n > 0) {
                parts.push(tr("Passkeys: {n}").replace("{n}", &n.to_string()));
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
        out.push(row(
            "web_app_otp",
            "Two-step code for every account",
            "Whoever has none sets one up at the next sign-in. A passkey needs no code",
            Kind::Switch,
        ));
        let ways = ["Password only", "Password or passkey", "Passkey only"].map(tr).to_vec();
        let mut keys = row("web_app_passkeys", "Passkeys", "", Kind::Choice(ways));
        let now = self.value("web_app_passkeys").as_u64().unwrap_or(0);
        let can = |k: &str| self.core["values"][k] == json!(true);
        keys.desc = if !can("web_app_passkeys_can") {
            tr(
                "Needs a domain and a certificate that browsers trust, such as Let's Encrypt's, with the web app open to other devices",
            )
        } else if !can("web_app_passkeys_admin") {
            tr(
                "Each account adds its own under My account in the browser. Passkeys alone can be chosen once an account that may approve has one",
            )
        } else if now == 2 {
            tr("Accounts without a passkey cannot sign in. To add one, allow passwords for a while")
        } else {
            tr("Each account adds its own under My account in the browser")
        };
        keys.enabled = can("web_app_passkeys_can") || now > 0;
        out.push(keys);
        out
    }

    /// What a device is called: by its owner, else as its browser says.
    pub fn device_name(d: &Value) -> String {
        let text = |k: &str| d[k].as_str().filter(|t| !t.is_empty()).map(String::from);
        text("name").or_else(|| text("agent")).unwrap_or_else(|| tr("Browser"))
    }

    pub(super) fn device_rows(&self) -> Vec<Row> {
        let on = self.core["values"]["web_app_devices"] == json!(true);
        let mut out = vec![row(
            "web_app_devices",
            "Only registered devices",
            "A new device asks first, and you let it in here: for good, or for a while without an account",
            Kind::Now(on),
        )];
        if on {
            let times = [tr("30 minutes"), tr("1 hour"), tr("4 hours")];
            out.push(row(
                "web_app_temp",
                "Let in for a while means",
                "Such a device sees the cards and the canvas; each change it makes asks for approval",
                Kind::Choice(times.to_vec()),
            ));
        }
        for d in self.devices() {
            let text = |k: &str| d[k].as_str().unwrap_or("").to_string();
            let mut parts = vec![];
            if let Some(left) = d["temp"].as_i64() {
                parts.push(tr("{n} more minutes").replace("{n}", &left.to_string()));
            }
            if d["on"] == json!(false) {
                parts.push(tr("Turned off"));
            }
            parts.push(text("user"));
            parts.push(d["from"][0].as_str().unwrap_or("").to_string());
            parts.push(match d["last"].as_i64().unwrap_or(0) {
                _ if d["here"] == json!(true) => tr("Connected now"),
                0 => String::new(),
                t => local_minute(t),
            });
            parts.retain(|p| !p.is_empty());
            let desc = parts.join(" · ");
            out.push(Row {
                label: Self::device_name(d),
                desc,
                ..row("web_app_device", "", "", Kind::Device(text("id")))
            });
        }
        out.extend(self.cert_rows());
        out
    }

    pub fn certs(&self) -> &[Value] {
        self.core["values"]["web_app_cert_list"].as_array().map_or(&[], Vec::as_slice)
    }

    pub(super) fn cert_rows(&self) -> Vec<Row> {
        let on = self.core["values"]["web_app_certs"] == json!(true);
        let mut need = row(
            "web_app_certs",
            "Certificate for other devices",
            "Other devices get in only with a certificate made here; this PC needs none at http://127.0.0.1. It does not work where HTTPS is inspected, and may not work in Safari on iPhone. HTTP/3 is off meanwhile",
            Kind::Now(on),
        );
        need.enabled = on || self.certs().iter().any(|c| c["over"] != json!(true));
        let mut out = vec![need];
        for c in self.certs() {
            let day = local_minute(c["until"].as_i64().unwrap_or(0));
            let day = day.split(' ').next().unwrap_or("").to_string();
            let said = match (c["over"] == json!(true), c["soon"] == json!(true)) {
                (true, _) => "Has run out: make another",
                (_, true) => "Runs out on {day}: make another",
                _ => "Until {day}",
            };
            let id = c["id"].as_str().unwrap_or("").to_string();
            out.push(Row {
                label: c["name"].as_str().unwrap_or("").to_string(),
                desc: tr(said).replace("{day}", &day),
                ..row("web_app_cert", "", "", Kind::Cert(id))
            });
        }
        out.push(row(
            "web_app_cert_make",
            "Make a certificate",
            "A .p12 file to install on one device. It lasts a year",
            Kind::Do(Do::MakeCert),
        ));
        out
    }

    /// All that is known of a device: what it is called, and what it is.
    pub fn device_facts(d: &Value) -> Vec<(String, String)> {
        let text = |k: &str| d[k].as_str().unwrap_or("").to_string();
        let when = |k: &str| d[k].as_i64().filter(|t| *t > 0).map(local_minute).unwrap_or_default();
        let way = match d["way"].as_str().unwrap_or("") {
            "here" => tr("This PC"),
            "card" => tr("Through a card on this PC"),
            "near" => tr("The local network"),
            "far" => tr("The internet"),
            _ => String::new(),
        };
        let from =
            (d["from"].as_array().into_iter().flatten()).filter_map(Value::as_str).collect::<Vec<_>>().join(", ");
        let by = if d["made"].is_i64() && text("by").is_empty() { tr("This PC") } else { text("by") };
        let all = [
            ("Last account", text("user")),
            ("Browser", text("agent")),
            ("System", text("system")),
            ("Model", text("model")),
            ("Processor", text("cpu")),
            ("Name on the network", text("host")),
            ("Addresses, the latest first", from),
            ("Comes from", way),
            ("Connection", text("tls")),
            ("Last seen", when("last")),
            ("Registered", when("made")),
            ("Registered by", by),
        ];
        all.into_iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| (tr(k), v)).collect()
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
        let all = [
            "web_app_join_row",
            "web_app_account",
            "web_app_account_add",
            "web_app_join",
            "web_app_join_day",
            "web_app_otp",
            "web_app_passkeys",
        ];
        assert!(!s.wants_first() && keys == all);
        assert!(rows[1].label == "mina (Mina)" && rows[1].desc.matches('·').count() == 3, "{}", rows[1].desc);
    }

    #[test]
    fn a_device_shows_what_is_known_of_it() {
        let mut s = Settings::default();
        s.read(&json!({"values": {"web_app_devices": true, "web_app_temp": 1, "web_app_device_list": [
            {"id": "t", "temp": 12, "name": "", "agent": "Chrome", "from": ["192.0.2.7"], "on": true, "here": true},
            {"id": "d", "name": "Phone", "user": "mina", "from": [], "on": false, "last": 0, "made": 5, "by": ""}]}}));
        let rows = s.device_rows();
        assert_eq!(
            rows.iter().map(|r| r.key).collect::<Vec<_>>(),
            [
                "web_app_devices",
                "web_app_temp",
                "web_app_device",
                "web_app_device",
                "web_app_certs",
                "web_app_cert_make"
            ]
        );
        assert!(rows[2].label == "Chrome" && rows[2].desc.contains("12") && rows[3].desc.contains("mina"));
        assert_eq!(Settings::device_facts(&s.devices()[1]).len(), 3);
        assert!(!rows[4].enabled, "nobody could come in");
        s.read(&json!({"values": {"web_app_cert_list": [
            {"id": "c", "name": "Phone", "until": 1_700_000_000, "over": true, "soon": true},
            {"id": "e", "name": "Tablet", "until": 1_800_000_000, "over": false, "soon": false}]}}));
        let rows = s.cert_rows();
        assert!(rows[0].enabled && rows[1].label == "Phone" && rows[2].desc.contains("2027"), "{}", rows[2].desc);
    }
}
