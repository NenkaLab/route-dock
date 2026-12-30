//! What a browser may only do once somebody has allowed it: a device that is new here, and each change of one that was
//! let in for a while. It is asked in a window of this PC and in the browsers of the accounts that may approve; what is
//! done is what was shown there, whatever the browser sends meanwhile.

use super::*;
use routedock_core::webaccount::{self, Device, Join};

/// What a window or another browser answers with.
pub(in crate::controller) const COMMANDS: [&str; 8] = [
    "web_ask_answer",
    "web_app_join_yes",
    "web_app_join_no",
    "web_app_devices",
    "web_app_device_edit",
    "web_app_device_remove",
    "web_app_device_keep",
    "web_app_temp_end",
];

/// a question waits this long
const ASK_TIME: Duration = Duration::from_secs(2 * 60);
/// questions at once, and those of one session
const ASKS: usize = 5;
/// a device that was refused is not told about again for this long
const REFUSED_TIME: Duration = Duration::from_secs(10 * 60);
/// one that was let in for a while and has no page open is gone after this (a reload takes a moment)
const TAB_TIME: Duration = Duration::from_secs(60);
/// new devices at one address in `REFUSED_TIME`: a browser that forgets its key is a new one each time. One that was
/// refused counts twice
const ASKED: usize = 6;
const JOINS: usize = 10;
const JOINS_OF_ONE: usize = 2;
const JOIN_TIME: i64 = 7 * 24 * 3600;
const JOIN_OPEN: i64 = 24 * 3600;
const FORGOTS: usize = 3;
const FORGOT_TIME: Duration = Duration::from_secs(10 * 60);
const DEVICES: usize = 200;

pub(super) enum What {
    /// a device that is not known; `called`: what its user named it
    Device { called: String },
    /// a command, exactly as it will be run; `draft`: the block an editor's save is about, as it was shown
    Change { v: Value, right: Right, draft: Option<Value> },
}

pub(super) struct Ask {
    id: String,
    /// the browser that waits, and its key
    n: u64,
    key: String,
    code: String,
    /// who asks, and what will be done, in lines
    from: String,
    lines: Vec<String>,
    at: i64,
    since: Instant,
    what: What,
}

/// Asked for accounts and passwords lately, by address.
#[derive(Default)]
pub(super) struct Asks {
    pub list: Vec<Ask>,
    refused: HashMap<(String, IpAddr), Instant>,
    asked: HashMap<IpAddr, Vec<Instant>>,
    forgot: HashMap<IpAddr, Vec<Instant>>,
    /// what the asking window was last told
    told: Vec<String>,
}

/// Lets a device ask, but not more: what it sees and may ask for besides.
const TEMP_SHOWN: [Right; 4] = [Right::See, Right::Test, Right::Run, Right::Edit];

fn name_or(v: &str, other: &str) -> String {
    if v.is_empty() { other.to_string() } else { v.to_string() }
}

impl Controller {
    /// Only devices that were let in on this PC may try to sign in.
    fn web_devices_on(&self) -> bool {
        self.glob["web_app_devices"] == json!(true)
    }

    /// Why browser `n` may not try to sign in ("": it may).
    pub(super) fn web_door(&self, n: u64) -> &'static str {
        let Some(w) = self.web(n) else { return "new" };
        if !self.web_devices_on() {
            return "";
        }
        let key = w.key.as_deref().unwrap_or("");
        match self.webapp.accounts.device(key) {
            Some(d) if d.on => return "",
            Some(_) => return "off",
            None => {}
        }
        if self.webapp.asks.list.iter().any(|a| a.n == n && matches!(a.what, What::Device { .. })) {
            return "waiting";
        }
        let again = self.webapp.asks.refused.get(&(key.to_string(), w.peer.from));
        if again.is_some_and(|t| t.elapsed() < REFUSED_TIME) { "refused" } else { "new" }
    }

    /// The door as the browser's page shows it.
    pub(super) fn web_door_json(&self, n: u64, lock: &mut Value) {
        lock["device"] = json!(self.web_door(n));
        lock["join"] = json!(self.web_joins_open());
        if let Some(a) = self.webapp.asks.list.iter().find(|a| a.n == n && matches!(a.what, What::Device { .. })) {
            lock["code"] = json!(a.code);
        }
    }

    /// What session `s` sees. One that was let in for a while sees what it can ask for.
    pub(super) fn web_rights_of(&self, s: &Session) -> Option<Vec<Right>> {
        if s.temp.is_some() {
            return Some(TEMP_SHOWN.to_vec());
        }
        self.webapp.accounts.get(&s.account).filter(|a| a.on).map(|a| a.rights.clone())
    }

    pub(in crate::controller) fn web_temp(&self, n: u64) -> bool {
        let key = self.web(n).and_then(|w| w.session.as_ref());
        key.and_then(|k| self.webapp.sessions.get(k)).is_some_and(|s| s.temp.is_some())
    }

    /// "Let me in", from a device that is not known.
    pub(super) fn web_ask(&mut self, n: u64, called: &str) {
        if self.web_door(n) != "new" {
            return self.web_locked(n);
        }
        let Some(w) = self.web(n) else { return };
        let Some(key) = w.key.clone() else { return self.web_error(n, "no_key") };
        let (from, agent) = (w.peer.from, w.peer.name.clone());
        // (the same device in another tab: that question is enough)
        let asked = self.webapp.asks.list.iter().any(|a| a.key == key);
        let devices = self.webapp.asks.list.iter().filter(|a| matches!(a.what, What::Device { .. })).count();
        if asked || devices >= ASKS {
            return self.web_error(n, "ask_full");
        }
        let lately = self.webapp.asks.asked.entry(from).or_default();
        lately.retain(|t| t.elapsed() < REFUSED_TIME);
        if lately.len() >= ASKED {
            return self.web_error(n, "forgot_full");
        }
        lately.push(Instant::now());
        let called = webaccount::clean_line(called, 40);
        let mut lines = vec![];
        if !called.is_empty() {
            lines.push(tr("Calls itself: {name}").replace("{name}", &called));
        }
        lines.push(
            [agent.as_str(), &from.to_string()]
                .iter()
                .filter(|t| !t.is_empty())
                .copied()
                .collect::<Vec<_>>()
                .join(" · "),
        );
        let msg = tr("Web app: a new device asks to be let in ({address})").replace("{address}", &lines.join(", "));
        self.web_note(Level::Info, &msg);
        self.web_ask_add(n, key, String::new(), lines, What::Device { called });
        self.web_locked(n);
    }

    fn web_ask_add(&mut self, n: u64, key: String, from: String, lines: Vec<String>, what: What) {
        let mut code = [0u8; 4];
        routedock_core::random::fill(&mut code);
        let code = format!("{:06}", u32::from_le_bytes(code) % 1_000_000);
        let id = routedock_core::util::random_hex(8);
        // (names are the asker's: none may look like a line of its own)
        let lines = lines.iter().map(|l| webaccount::clean_line(l, usize::MAX)).collect();
        let ask = Ask { id, n, key, code, from, lines, at: lock::now(), since: Instant::now(), what };
        self.webapp.asks.list.push(ask);
        self.web_asks_told();
    }

    /// The questions, for whoever may answer them. `pc`: this PC, which alone lets a device in for good.
    fn web_asks_json(&self, pc: bool, rights: &[Right]) -> Vec<Value> {
        let may = |a: &&Ask| match &a.what {
            What::Device { .. } => true,
            What::Change { right, .. } => pc || rights.contains(right),
        };
        let row = |a: &Ask| {
            let device = matches!(a.what, What::Device { .. });
            json!({"id": a.id, "kind": if device { "device" } else { "change" }, "code": if device { &a.code } else { "" },
                "from": a.from, "lines": a.lines, "at": a.at, "left": ASK_TIME.saturating_sub(a.since.elapsed()).as_secs()})
        };
        self.webapp.asks.list.iter().filter(may).map(row).collect()
    }

    /// What has to be looked at in the window that asks: the questions, then who wants an account or a password.
    pub(in crate::controller) fn web_window_asks(&self) -> Vec<Value> {
        let mut out = self.web_asks_json(true, &[]);
        for j in self.webapp.accounts.joins.iter().filter(|j| self.webapp.news.contains(&j.id)) {
            out.push(
                json!({"id": j.id, "kind": "join", "user": j.user, "from": j.from, "lines": [j.note], "at": j.at}),
            );
        }
        for a in self.webapp.accounts.list.iter().filter(|a| self.webapp.news.contains(&a.id) && a.forgot > 0) {
            out.push(json!({"id": a.id, "kind": "forgot", "user": a.user, "from": "", "lines": [], "at": a.forgot}));
        }
        out
    }

    /// Everybody who can answer has the questions as they are now.
    pub(super) fn web_asks_told(&mut self) {
        let list = self.web_window_asks();
        let asking: Vec<u64> = self.clients.iter().filter(|(_, c)| c.ready && c.notice).map(|(n, _)| *n).collect();
        let ids: Vec<String> = list.iter().map(|a| text(&a["id"]).to_string()).collect();
        let new = ids.iter().any(|i| !self.webapp.asks.told.contains(i));
        self.webapp.asks.told = ids;
        if asking.is_empty() && new && !list.is_empty() {
            (self.hooks.notice)();
        }
        for n in asking {
            self.send_to(n, &json!({"ev": "asks", "list": list}));
        }
        let browsers: Vec<u64> = self.clients.keys().copied().filter(|n| self.web_may(*n, Right::Approve)).collect();
        for n in browsers {
            self.web_asks_to(n);
        }
        self.send_settings();
    }

    pub(super) fn web_asks_to(&self, n: u64) {
        let Some(rights) = self.web_account(n).map(|a| a.rights.clone()) else { return };
        let mut list = self.web_asks_json(false, &rights);
        if let Some(words) = self.web_words(n) {
            for line in list.iter_mut().flat_map(|a| a["lines"].as_array_mut().into_iter().flatten()) {
                *line = json!(words.say(text(line)));
            }
        }
        self.web_tell(n, json!({"ev": "web_asks", "list": list}));
    }

    /// "register", "temp", "once" or "no" to question `id`. `n`: the browser that answers (None: this PC).
    pub(super) fn web_ask_answer(&mut self, id: &str, answer: &str, n: Option<u64>) -> Result<(), &'static str> {
        // (seen in the asking window: they stay on the settings page)
        if self.webapp.news.remove(id) {
            self.web_asks_told();
            return Ok(());
        }
        let Some(i) = self.webapp.asks.list.iter().position(|a| a.id == id) else { return Err("ask_gone") };
        let by = n.and_then(|n| self.web_account(n)).map(|a| a.user.clone());
        let fits = match (&self.webapp.asks.list[i].what, answer) {
            (_, "no") | (What::Device { .. }, "temp") => true,
            (What::Device { .. }, "register") => n.is_none(),
            (What::Change { right, .. }, "once") => n.is_none_or(|n| self.web_may(n, *right)),
            _ => false,
        };
        if !fits {
            return Err("ask_gone");
        }
        let ask = self.webapp.asks.list.remove(i);
        let who = by.clone().unwrap_or_else(|| tr("This PC"));
        let about = ask.lines.join(", ");
        let said = match answer {
            "register" => "Web app: {who} registered a device ({what})",
            "temp" => "Web app: {who} let a device in for a while ({what})",
            "once" => "Web app: {who} allowed a change ({what})",
            _ => "Web app: {who} refused a request ({what})",
        };
        self.web_note(Level::Setting, &tr(said).replace("{who}", &who).replace("{what}", &about));
        match (ask.what, answer) {
            (What::Device { called }, "register") => {
                self.web_device_add(&ask.key, &called, by.as_deref().unwrap_or(""), Some(ask.n));
                self.web_accounts_save();
                self.web_locked(ask.n);
            }
            (What::Device { called }, "temp") => self.web_let_in(ask.n, &ask.key, called),
            (What::Device { .. }, _) => {
                if let Some(from) = self.web(ask.n).map(|w| w.peer.from) {
                    self.webapp.asks.refused.insert((ask.key, from), Instant::now());
                    self.webapp.asks.asked.entry(from).or_default().push(Instant::now());
                }
                self.web_locked(ask.n);
            }
            (What::Change { v, draft, .. }, "once") => self.web_change_allowed(ask.n, &ask.key, &v, draft),
            (What::Change { .. }, _) => self.web_change_refused(ask.n, &tr("The change was refused")),
        }
        self.web_asks_told();
        Ok(())
    }

    /// Into the list of devices that may sign in; `n`: a browser of it.
    fn web_device_add(&mut self, key: &str, called: &str, by: &str, n: Option<u64>) {
        if key.is_empty() || self.webapp.accounts.devices.len() >= DEVICES {
            return;
        }
        if self.webapp.accounts.device(key).is_none() {
            self.webapp.accounts.devices.push(Device {
                id: routedock_core::util::random_hex(6),
                key: key.into(),
                name: called.into(),
                on: true,
                made: lock::now(),
                by: by.into(),
                ..Default::default()
            });
        }
        if let Some(n) = n {
            self.web_device_seen(n);
        }
    }

    /// What browser `n` tells of its device now. Whether that device is known.
    pub(super) fn web_device_seen(&mut self, n: u64) -> bool {
        let user = self.web_account(n).map(|a| a.user.clone());
        let Some(w) = self.web(n) else { return false };
        let (key, from, agent) = (w.key.clone().unwrap_or_default(), w.peer.from, w.peer.name.clone());
        let (tls, hints) = (w.peer.tls, w.hints.clone());
        let way = match from {
            _ if from.is_loopback() => "here",
            _ if w.peer.own => "card",
            IpAddr::V4(a) if a.is_private() || a.is_link_local() => "near",
            IpAddr::V6(a) if a.is_unique_local() || a.is_unicast_link_local() => "near",
            _ => "far",
        };
        let Some(d) = self.webapp.accounts.device_mut(&key) else { return false };
        let moved = d.from.first() != Some(&from.to_string());
        d.came_from(&from.to_string());
        (d.last, d.way, d.tls, d.agent) = (lock::now(), way.into(), tls.into(), agent);
        if let Some(user) = user {
            d.user = user;
        }
        [d.system, d.model, d.cpu] = hints;
        if way == "near" && (moved || d.host.is_empty()) {
            let tx = self.tx.clone();
            std::thread::spawn(move || {
                let Some(name) = routedock_core::netinfo::device_name(from) else { return };
                let _ = tx.send(Msg::Work(Box::new(move |c: &mut Controller| {
                    if let Some(d) = c.webapp.accounts.device_mut(&key) {
                        d.host = name;
                        c.web_accounts_save();
                        c.send_settings();
                    }
                })));
            });
        }
        true
    }

    /// The devices for the settings page, and who is in for a while.
    pub(super) fn web_devices_json(&self) -> Value {
        let on =
            |key: &str| self.webapp.sessions.iter().any(|(k, s)| s.key == key && !self.web_clients_of(k).is_empty());
        let mut out: Vec<Value> = vec![];
        for s in self.webapp.sessions.values() {
            let Some(until) = s.temp else { continue };
            let left = until.saturating_duration_since(Instant::now()).as_secs() / 60 + 1;
            out.push(json!({"id": s.id, "temp": left, "name": s.called, "agent": s.name, "from": [s.from.to_string()],
                "on": true, "here": true}));
        }
        for d in &self.webapp.accounts.devices {
            let mut row = json!(d);
            row.as_object_mut().into_iter().for_each(|r| drop(r.remove("key")));
            row["here"] = json!(on(&d.key));
            out.push(row);
        }
        json!(out)
    }

    /// Everybody whose device is not (or no longer) known is out.
    fn web_devices_look(&mut self) {
        if !self.web_devices_on() {
            return;
        }
        let known = |key: &str| self.webapp.accounts.device(key).is_some_and(|d| d.on);
        let out: Vec<String> = (self.webapp.sessions.iter())
            .filter(|(_, s)| s.temp.is_none() && !known(&s.key))
            .map(|(k, _)| k.clone())
            .collect();
        out.iter().for_each(|k| self.web_app_sign_out(k));
        let waiting: Vec<u64> =
            self.clients.keys().copied().filter(|n| self.web(*n).is_some_and(|w| w.session.is_none())).collect();
        waiting.into_iter().for_each(|n| self.web_locked(n));
    }

    fn web_let_in(&mut self, n: u64, key: &str, called: String) {
        if self.web(n).is_none_or(|w| w.key.as_deref() != Some(key)) {
            return;
        }
        let minutes = self.glob["web_app_temp"].as_u64().unwrap_or(60);
        self.web_app_begin(n, None, Some((Instant::now() + Duration::from_secs(minutes * 60), called)));
    }

    /// A command of one that is in for a while: seeing and testing are done, a change is asked for.
    pub(super) fn web_temp_command(&mut self, n: u64, v: &Value, right: Right) {
        let cmd = text(&v["cmd"]);
        let looks = matches!(cmd, "edit_open" | "edit_preview" | "edit_close" | "wizard_info");
        if matches!(right, Right::See | Right::Test) || looks {
            return self.web_do(n, v);
        }
        let Some((lines, v, draft)) = self.web_change_told(n, v) else {
            let msg = tr("A device let in for a while cannot do this");
            return self.web_change_refused(n, &msg);
        };
        let Some(w) = self.web(n) else { return };
        let key = w.session.clone().unwrap_or_default();
        if self.webapp.asks.list.iter().filter(|a| a.key == key).count() >= ASKS {
            let msg = tr("Too many changes are waiting for approval");
            return self.web_change_refused(n, &msg);
        }
        let from = self.webapp.sessions.get(&key).map(Session::who).unwrap_or_default();
        self.web_ask_add(n, key, from, lines, What::Change { v, right, draft });
        self.web_tell(n, json!({"ev": "info", "message": tr("Waiting for approval")}));
    }

    fn web_change_refused(&mut self, n: u64, why: &str) {
        self.web_tell(n, json!({"ev": "error", "message": why}));
        self.web_refused(n);
    }

    fn web_change_allowed(&mut self, n: u64, key: &str, v: &Value, draft: Option<Value>) {
        // (another by now, or gone)
        if self.web(n).is_none_or(|w| w.session.as_deref() != Some(key)) {
            return;
        }
        self.web_tell(n, json!({"ev": "info", "message": tr("The change was approved")}));
        let Some(draft) = draft else { return self.web_do(n, v) };
        // (the block as it was shown, not as the editor has it now)
        match self.drafts.get_mut(&n).filter(|(_, d)| d["id"] == draft["id"]) {
            Some((_, now)) => *now = draft,
            None => return self.web_change_refused(n, &tr("The editor was closed meanwhile")),
        }
        self.web_do(n, v);
    }

    /// What change `v` does, in words, and what will be run. None: it cannot be told, so it cannot be asked for.
    fn web_change_told(&mut self, n: u64, v: &Value) -> Option<(Vec<String>, Value, Option<Value>)> {
        let cmd = text(&v["cmd"]);
        let block = |id: &str| graph::find(&self.graph, id).map(|(_, b)| name_or(text(&b["name"]), "?"));
        let named = |what: &str, id: &Value| Some(tr(what).replace("{name}", &block(text(id))?));
        let profile = |what: &str| Some(tr(what).replace("{name}", text(&v["name"])));
        let keys = || -> Option<String> {
            let all = v["keys"].as_array()?.iter().map(|k| block(text(k))).collect::<Option<Vec<_>>>()?;
            Some(all.join(", "))
        };
        let on = v["on"] == json!(true);
        let line = match cmd {
            "start" => named("Start '{name}'", &v["id"])?,
            "stop" => named("Stop '{name}'", &v["id"])?,
            "toggle" => {
                let on = matches!(self.manager.state(text(&v["id"])), State::Running | State::Starting);
                // (what was shown, also when it changed meanwhile)
                let cmd = if on { "stop" } else { "start" };
                let line = named(if on { "Stop '{name}'" } else { "Start '{name}'" }, &v["id"])?;
                return Some((vec![line], json!({"cmd": cmd, "id": v["id"]}), None));
            }
            "node_action" if v["action"] == "toggle" => {
                return self.web_change_told(n, &json!({"cmd": "toggle", "id": v["key"]}));
            }
            "node_action" if v["action"] == "restart" => named("Restart '{name}'", &v["key"])?,
            "routine_run" => {
                let list = routedock_core::routines::load(&self.glob);
                let r = list.iter().find(|r| r.id == text(&v["id"]))?;
                tr("Run routine '{name}'").replace("{name}", &routedock_core::routines::title(r))
            }
            "stop_all" => tr("Stop every card"),
            "home_power" => tr(if on { "Turn RouteDock's switch on" } else { "Turn RouteDock's switch off" }),
            "set_switch" => named(if on { "Turn switch '{name}' on" } else { "Turn switch '{name}' off" }, &v["id"])?,
            "select_member" => {
                named("Group '{group}': use '{name}'", &v["member"])?.replace("{group}", &block(text(&v["group"]))?)
            }
            "profile_load" => profile("Load profile '{name}'")?,
            "profile_save" => profile("Save the canvas as profile '{name}'")?,
            "profile_delete" => profile("Delete profile '{name}'")?,
            "duplicate" => tr("Duplicate: {name}").replace("{name}", &keys()?),
            "delete" => {
                let mut said = vec![];
                if v["keys"].as_array().is_some_and(|k| !k.is_empty()) {
                    said.push(tr("Delete: {name}").replace("{name}", &keys()?));
                }
                for l in v["links"].as_array().into_iter().flatten() {
                    let (from, to) = (block(text(&l["from"]))?, block(text(&l["to"]))?);
                    said.push(tr("Disconnect '{from}' from '{to}'").replace("{from}", &from).replace("{to}", &to));
                }
                return (!said.is_empty()).then(|| (said, v.clone(), None));
            }
            "connect" | "disconnect" => {
                let what =
                    if cmd == "connect" { "Connect '{from}' to '{to}'" } else { "Disconnect '{from}' from '{to}'" };
                let (from, to) = (block(text(&v["from"]))?, block(text(&v["to"]))?);
                tr(what).replace("{from}", &from).replace("{to}", &to)
            }
            "rename" => named("Rename '{name}' to '{new}'", &v["key"])?.replace("{new}", text(&v["name"])),
            "edit_save" => return self.web_save_told(n, v),
            _ => return None,
        };
        Some((vec![line], v.clone(), None))
    }

    /// An editor's save: each field that changes, a secret only by its name.
    fn web_save_told(&mut self, n: u64, v: &Value) -> Option<(Vec<String>, Value, Option<Value>)> {
        let typed = self.web_edit(n, v).ok()?;
        self.do_command(n, &json!({"cmd": "edit_preview", "values": typed["values"]}));
        let (kind, draft) = self.drafts.get(&n).cloned()?;
        let base = self.draft_base.get(&n)?.clone();
        let fields = |node: &Value| -> Vec<Value> {
            form::form(&self.graph, &self.glob, kind, node).iter().map(|f| f.to_json()).collect()
        };
        let (old, new) = (fields(&base), fields(&draft));
        let shown = |f: &Value| -> String {
            let v = &f["value"];
            let choice = f["options"].as_array().into_iter().flatten().find(|o| f["kind"] == "choice" && o[0] == *v);
            match (choice, v) {
                (Some(o), _) => text(&o[1]).to_string(),
                (None, Value::Bool(b)) => tr(if *b { "on" } else { "off" }),
                (None, Value::String(s)) => name_or(s, "-"),
                (None, Value::Null) => "-".into(),
                (None, v) => v.to_string(),
            }
        };
        let mut lines = vec![tr("Block '{name}'").replace("{name}", &name_or(text(&base["name"]), "?"))];
        for f in &new {
            let was = old.iter().find(|o| o["key"] == f["key"]);
            if was.is_some_and(|o| o["value"] == f["value"])
                || f["value"].is_null() && was.is_none_or(|o| o["value"].is_null())
                || matches!(text(&f["kind"]), "button" | "info")
            {
                continue;
            }
            let label = text(&f["label"]);
            lines.push(if hidden(f) {
                tr("{field}: changed").replace("{field}", label)
            } else {
                format!("{label}: {} → {}", was.map_or_else(|| "-".into(), shown), shown(f))
            });
        }
        // (changed where no field tells it)
        if lines.len() == 1 && draft != base {
            return None;
        }
        Some((lines, json!({"cmd": "edit_save", "values": {}}), Some(draft)))
    }

    fn web_joins_open(&self) -> bool {
        self.glob["web_app_join"] == json!(true)
    }

    fn web_join_may(&self, n: u64) -> Result<(), &'static str> {
        let Some(from) = self.web(n).map(|w| w.peer.from.to_string()) else { return Err("join_off") };
        let all = &self.webapp.accounts.joins;
        match () {
            _ if !self.web_joins_open() => Err("join_off"),
            _ if all.len() >= JOINS || all.iter().filter(|j| j.from == from).count() >= JOINS_OF_ONE => {
                Err("join_full")
            }
            _ => Ok(()),
        }
    }

    /// Somebody asks for an account: first the exchange for its password.
    pub(super) fn web_join(&mut self, n: u64, user: &str, start: &str) {
        if let Err(e) = self.web_join_may(n) {
            return self.web_error(n, e);
        }
        let Some(user) = pake::clean_user(user) else { return self.web_error(n, "user") };
        let Some(answer) = self.webapp.accounts.server().offer(&user, start) else {
            return self.web_error(n, "bad_input");
        };
        if let Some(w) = self.web_mut(n) {
            w.step = Step::Join { user };
        }
        self.web_tell(n, json!({"ev": "web_offer", "answer": answer}));
    }

    /// That there is an account with that name already is told to the admin alone.
    pub(super) fn web_joined(&mut self, n: u64, v: &Value) {
        let Some(w) = self.web_mut(n) else { return };
        let Step::Join { user } = std::mem::take(&mut w.step) else { return };
        let (from, agent, key) = (w.peer.from.to_string(), w.peer.name.clone(), w.key.clone().unwrap_or_default());
        if let Err(e) = self.web_join_may(n) {
            return self.web_error(n, e);
        }
        if !pake::keepable(text(&v["record"])) {
            return self.web_error(n, "bad_input");
        }
        let join = Join {
            id: routedock_core::util::random_hex(6),
            user,
            name: webaccount::clean_line(text(&v["name"]), accounts::NAME),
            note: webaccount::clean_line(text(&v["note"]), accounts::NOTE),
            kept: text(&v["record"]).into(),
            from,
            agent,
            key,
            at: lock::now(),
        };
        let msg = tr("Web app: '{user}' asks for an account ({address})")
            .replace("{user}", &join.user)
            .replace("{address}", &join.from);
        self.webapp.news.insert(join.id.clone());
        self.webapp.accounts.joins.push(join);
        self.web_accounts_save();
        self.web_note(Level::Warn, &msg);
        self.web_tell(n, json!({"ev": "lock_told", "what": "join"}));
        self.web_approvers_told(&msg);
        self.web_asks_told();
    }

    /// The accounts that may approve hear it in their browsers.
    fn web_approvers_told(&self, msg: &str) {
        for n in self.clients.keys().copied().filter(|n| self.web_may(*n, Right::Approve)) {
            self.web_tell(n, json!({"ev": "info", "message": msg}));
        }
    }

    /// What came while no admin was signed in, to one who is now.
    pub(super) fn web_missed_told(&self, n: u64) {
        let all = &self.webapp.accounts;
        let say = || {
            let forgot =
                all.list.iter().filter(|a| a.on && a.forgot > 0).map(|a| ("'{user}' forgot the password", &a.user));
            let joins = all.joins.iter().map(|j| ("'{user}' requests an account", &j.user));
            forgot.chain(joins).map(|(t, user)| tr(t).replace("{user}", user)).collect::<Vec<_>>().join(" · ")
        };
        let text = self.web_words(n).map_or_else(say, |w| w.speak(say));
        if let Some(w) = self.web(n).filter(|_| !text.is_empty()) {
            let _ = w.tell(json!({"ev": "info", "message": text}));
        }
    }

    /// "I forgot my password": only a mark for the admin. Nothing in the answer tells whether there is such an account.
    pub(super) fn web_forgot(&mut self, n: u64, user: &str) {
        let Some(from) = self.web(n).map(|w| w.peer.from) else { return };
        let all = &mut self.webapp.asks.forgot;
        all.retain(|_, t| {
            t.retain(|t| t.elapsed() < FORGOT_TIME);
            !t.is_empty()
        });
        let tries = all.entry(from).or_default();
        if tries.len() >= FORGOTS {
            return self.web_error(n, "forgot_full");
        }
        tries.push(Instant::now());
        self.web_tell(n, json!({"ev": "lock_told", "what": "forgot"}));
        let Some(id) = self.webapp.accounts.by_user(user).filter(|a| a.on && a.forgot == 0).map(|a| a.id.clone())
        else {
            return;
        };
        let Some(a) = self.webapp.accounts.get_mut(&id) else { return };
        a.forgot = lock::now();
        let msg = tr("Web app: '{user}' forgot the password ({address})")
            .replace("{user}", &a.user)
            .replace("{address}", &from.to_string());
        self.webapp.news.insert(id);
        self.web_accounts_save();
        self.web_note(Level::Warn, &msg);
        self.web_approvers_told(&msg);
        self.web_asks_told();
    }

    pub(super) fn web_joins_json(&self) -> Value {
        let row = |j: &Join| {
            let from = if j.agent.is_empty() { j.from.clone() } else { format!("{} · {}", j.from, j.agent) };
            json!({"id": j.id, "user": j.user, "name": j.name, "note": j.note, "at": j.at, "from": from,
                "taken": self.webapp.accounts.by_user(&j.user).is_some()})
        };
        self.webapp.accounts.joins.iter().map(row).collect()
    }

    /// When requests stop being taken by themselves ("": they do not).
    pub(super) fn web_join_ends(&self) -> String {
        let until = self.glob["web_app_join_until"].as_i64().unwrap_or(0);
        if self.web_joins_open() && until > 0 { routedock_core::log::local_minute(until) } else { String::new() }
    }

    /// The settings are saved: when taking requests stops follows from them. `was`: as they were before.
    pub(in crate::controller) fn web_joins_saved(&mut self, was: &Map<String, Value>) {
        let same = |k: &str| was.get(k) == self.glob.get(k);
        if same("web_app_join") && same("web_app_join_day") {
            return;
        }
        let day = self.web_joins_open() && self.glob["web_app_join_day"] == json!(true);
        self.glob.insert("web_app_join_until".into(), json!(if day { lock::now() + JOIN_OPEN } else { 0 }));
        self.glob_saved();
        let waiting: Vec<u64> =
            self.clients.keys().copied().filter(|n| self.web(*n).is_some_and(|w| w.session.is_none())).collect();
        waiting.into_iter().for_each(|n| self.web_locked(n));
    }

    pub(super) fn web_asks_set(&mut self, cmd: &str, v: &Value) -> Result<(), &'static str> {
        let id = text(&v["id"]);
        if self.webapp.accounts.error.is_some() {
            return Err("accounts_file");
        }
        match cmd {
            "web_ask_answer" => return self.web_ask_answer(id, text(&v["answer"]), None),
            "web_app_join_yes" => {
                let i = self.webapp.accounts.joins.iter().position(|j| j.id == id).ok_or("gone")?;
                let (user, kept) =
                    (self.webapp.accounts.joins[i].user.clone(), self.webapp.accounts.joins[i].kept.clone());
                let a = self.webapp.accounts.add(&user)?;
                (a.kept, a.rights) = (kept, Right::read(&v["rights"]));
                a.name = webaccount::clean_line(text(&v["name"]), accounts::NAME);
                a.note = webaccount::clean_line(text(&v["note"]), accounts::NOTE);
                let j = self.webapp.accounts.joins.remove(i);
                self.webapp.news.remove(id);
                if self.web_devices_on() {
                    self.web_device_add(&j.key, "", "", None);
                }
                let msg = tr("Web app: account '{user}' was made").replace("{user}", &user);
                self.web_note(Level::Setting, &msg);
            }
            "web_app_join_no" => {
                self.webapp.accounts.joins.retain(|j| j.id != id);
                self.webapp.news.remove(id);
            }
            "web_app_devices" => {
                let on = v["on"] == json!(true);
                if on && v["keep"] == json!(true) {
                    // (not one let in for a while: that ends by itself)
                    let kept = self.webapp.sessions.iter().filter(|(_, s)| s.temp.is_none());
                    let all: Vec<(String, String)> = kept.map(|(k, s)| (k.clone(), s.key.clone())).collect();
                    for (session, key) in all {
                        let n = self.web_clients_of(&session).first().copied();
                        self.web_device_add(&key, "", "", n);
                    }
                }
                self.glob.insert("web_app_devices".into(), json!(on));
                self.glob_saved();
                let said = if on {
                    "Web app: only registered devices may sign in now"
                } else {
                    "Web app: any device may sign in now"
                };
                self.web_note(Level::Setting, &tr(said));
                // (nobody waits for what is not asked any more)
                if !on {
                    self.webapp.asks.list.retain(|a| !matches!(a.what, What::Device { .. }));
                    self.web_asks_told();
                }
            }
            "web_app_device_edit" => {
                let d = self.webapp.accounts.devices.iter_mut().find(|d| d.id == id).ok_or("gone")?;
                if v["name"].is_string() {
                    d.name = webaccount::clean_line(text(&v["name"]), 40);
                }
                d.on = v["on"].as_bool().unwrap_or(d.on);
            }
            "web_app_device_remove" => self.webapp.accounts.devices.retain(|d| d.id != id),
            // (one that is in for a while)
            "web_app_device_keep" | "web_app_temp_end" => {
                let of = self.webapp.sessions.iter().find(|(_, s)| s.id == id && s.temp.is_some());
                let (session, key, called) =
                    of.map(|(k, s)| (k.clone(), s.key.clone(), s.called.clone())).ok_or("gone")?;
                if cmd == "web_app_device_keep" {
                    let n = self.web_clients_of(&session).first().copied();
                    self.web_device_add(&key, &called, "", n);
                }
                self.web_app_sign_out(&session);
            }
            _ => return Err("gone"),
        }
        self.web_accounts_save();
        self.web_devices_look();
        Ok(())
    }

    /// Browser `n` is gone: nobody waits for its questions.
    pub(in crate::controller) fn web_gone(&mut self, n: u64) {
        let before = self.webapp.asks.list.len();
        self.webapp.asks.list.retain(|a| a.n != n);
        if self.webapp.asks.list.len() != before {
            self.web_asks_told();
        }
    }

    pub(super) fn web_asks_tick(&mut self) {
        let now = Instant::now();
        let (over, left): (Vec<Ask>, Vec<Ask>) =
            std::mem::take(&mut self.webapp.asks.list).into_iter().partition(|a| a.since.elapsed() >= ASK_TIME);
        self.webapp.asks.list = left;
        self.webapp.asks.refused.retain(|_, t| t.elapsed() < REFUSED_TIME);
        self.webapp.asks.asked.retain(|_, t| t.iter().any(|t| t.elapsed() < REFUSED_TIME));
        let any = !over.is_empty();
        for a in over {
            match a.what {
                What::Device { .. } => self.web_locked(a.n),
                What::Change { .. } => self.web_change_refused(a.n, &tr("Nobody approved the change in time")),
            }
        }
        let mut gone = vec![];
        for (k, s) in &self.webapp.sessions {
            let Some(until) = s.temp else { continue };
            if now >= until || self.web_clients_of(k).is_empty() && s.left.is_some_and(|t| t.elapsed() >= TAB_TIME) {
                gone.push(k.clone());
            }
        }
        let open: Vec<String> =
            self.webapp.sessions.keys().filter(|k| !self.web_clients_of(k).is_empty()).cloned().collect();
        for (k, s) in &mut self.webapp.sessions {
            s.left = if open.contains(k) { None } else { s.left.or(Some(now)) };
        }
        gone.iter().for_each(|k| self.web_app_sign_out(k));
        let (time, joins) = (lock::now(), self.webapp.accounts.joins.len());
        self.webapp.accounts.joins.retain(|j| time - j.at < JOIN_TIME);
        let fewer = self.webapp.accounts.joins.len() != joins;
        if fewer {
            self.web_accounts_save();
        }
        let until = self.glob["web_app_join_until"].as_i64().unwrap_or(0);
        if self.web_joins_open() && until > 0 && time >= until {
            let was = self.glob.clone();
            self.glob.insert("web_app_join".into(), json!(false));
            self.web_joins_saved(&was);
            self.web_note(Level::Setting, &tr("Web app: requests for accounts are no longer taken"));
            self.send_settings();
        }
        if any || fewer {
            self.web_asks_told();
        }
    }
}
