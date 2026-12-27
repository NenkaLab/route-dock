//! The web app's side of the controller: when its server may run, and what each browser may see and do. A browser
//! signs in with the app lock's password, for itself alone: this PC's lock, its grace and its count of wrong tries are
//! neither used nor changed. Everything to a browser goes through `WebClient::send` and everything from it through
//! `web_app_command`, and what neither names is left out.

use super::*;
use routedock_core::dashcert::{self, CertInfo, Pem};
use routedock_core::i18n;
use routedock_core::lock::{self, Keys, Kind, Secret, UnlockError, Vault};
use routedock_core::webapp::{Event, Peer, Server};
use std::net::IpAddr;

/// the dashboard's port too: one of them at a time, unless this one is given its own
pub(super) const PORT: u16 = 8892;
/// browsers that have not signed in: all of them, and at one address
const STRANGERS: usize = 32;
const STRANGERS_OF_ONE: usize = 8;
const STRANGER_TIME: Duration = Duration::from_secs(10 * 60);
/// a session ends then even if it is used, and after this long unused if the app lock says nothing
const SESSION: Duration = Duration::from_secs(12 * 3600);
const IDLE_MINUTES: u32 = 30;
/// a right password waits this long for its code
const CODE_TIME: Duration = Duration::from_secs(120);
const MOST_WAIT: u64 = 60;
const PORT_AGAIN: Duration = Duration::from_secs(5);
/// addresses whose wrong tries are remembered, and for how long
const TRIERS: usize = 1000;
const TRIER_TIME: Duration = Duration::from_secs(3600);
/// changes that wait for one confirmation
const WAITING: usize = 32;

/// What a browser that signed in may send at once.
const FREE: [&str; 28] = [
    "start",
    "stop",
    "toggle",
    "stop_all",
    "set_switch",
    "set_flag",
    "select_member",
    "home_power",
    "latency",
    "conn_test",
    "conn_pings",
    "speed_test",
    "speed_settings",
    "close_connections",
    "connections",
    "usage_series",
    "route_of",
    "rule_test",
    "link_check",
    "move",
    "group_collapse",
    "edit_open",
    "edit_preview",
    "edit_close",
    "wizard_info",
    // (nothing to do for them here, and the window sends them by itself)
    "log_clear",
    "file_close",
    "bypass_refresh",
];
const UNHEARD: [&str; 3] = ["log_clear", "file_close", "bypass_refresh"];

/// What it may send once the password is confirmed.
const CHANGES: [&str; 36] = [
    "profile_save",
    "profile_load",
    "profile_delete",
    "undo",
    "redo",
    "add",
    "connect",
    "disconnect",
    "lane_map",
    "line",
    "line_shape",
    "delete",
    "duplicate",
    "rename",
    "color",
    "fill",
    "note",
    "group",
    "ungroup",
    "group_delete",
    "group_color",
    "group_add",
    "group_remove",
    "group_port_add",
    "conn_method",
    "test_site_add",
    "test_site_remove",
    "speed_server_add",
    "speed_server_remove",
    "node_action",
    "edit_action",
    "edit_save",
    "wizard_make",
    "settings_save",
    "backup_now",
    "lock_settings_open",
];

/// A block's menu: what runs, and what changes the board.
const RUNS: [&str; 6] = ["edit", "toggle", "latency", "speed", "exit_ip", "fill"];
const EDITS: [&str; 8] =
    ["duplicate", "delete", "disconnect", "cut", "wireless.repair", "relay.fold", "relay.open", "rename"];
const EDITS_OF: [&str; 4] = ["lane.add.", "lane.del.", "lane.mode.", "member."];

/// What is sent to a browser that signed in; what is not here is not sent.
const SENT: [&str; 35] = [
    "hello",
    "graph",
    "card",
    "stats",
    "log",
    "profiles",
    "connections",
    "usage_series",
    "flow",
    "latency",
    "undo",
    "route",
    "rule_test",
    "link_check",
    "info",
    "error",
    "warn",
    "notice",
    "language",
    "settings",
    "conn_sites",
    "conn_start",
    "conn_result",
    "conn_done",
    "speed_info",
    "speed_start",
    "speed_progress",
    "speed_result",
    "form",
    "form_errors",
    "form_saved",
    "form_gone",
    "wizard",
    "wizard_info",
    "about",
];

/// Fields of the editor a browser does not have: files of this PC.
const FILES: [&str; 2] = ["tls_cert", "tls_key"];
/// Conditions of a rule that may name files of this PC: such a one is only looked at.
const MAY_NAME_FILES: [&str; 2] = ["rule_list", "process_name"];
/// The editor's buttons that need this PC's screen or give out a device's keys.
const EDITOR_NOT: [&str; 6] = ["ui.", "wgdev.conf.", "wgdev.qr.", "wgdev.save.", "ovdev.conf.", "ovdev.save."];

/// Of "hello" and "graph", these parts.
const PARTS: [&str; 16] = [
    "ev",
    "language",
    "tech_terms",
    "cards",
    "logs",
    "stats",
    "stat_meta",
    "canvas",
    "undo",
    "redo",
    "add_menu",
    "profiles",
    "latency",
    "history",
    "conn",
    "settings",
];

/// Settings a page is drawn with: anybody who signed in has them.
const LOOKS: [&str; 7] =
    ["language", "theme", "theme_color", "canvas_minimap", "flow_fins", "log_font_size", "tech_terms"];

/// Settings the admin sees and changes in a browser. No folders, programs, addresses, passwords, nor anything of the
/// lock, the web app or the dashboard.
const SETTINGS: [&str; 22] = [
    "close_exits",
    "check_updates",
    "allowed_domains",
    "timeout",
    "block_private",
    "log_connections",
    "log_close",
    "dns_server",
    "dns_via_outbound",
    "watch_exits",
    "watch_minutes",
    "log_to_file",
    "log_mask",
    "log_backup",
    "log_backup_keep",
    "log_backup_unit",
    "log_backup_prune",
    "settings_backup",
    "settings_backup_every",
    "settings_backup_keep",
    "settings_backup_unit",
    "settings_backup_prune",
];

/// One browser.
pub(super) struct WebClient {
    peer: Peer,
    since: Instant,
    /// signed in: the SHA-256 of its token
    session: Option<String>,
    /// the language and the terms it chose for itself (None: as on this PC)
    language: Option<String>,
    terms: Option<bool>,
    /// this PC's folders, longest first: what is said to it does not name them
    folders: Vec<String>,
    /// the settings are open in it
    admin: bool,
    /// the last command was its own (what is said to everybody about it is said to it too)
    acting: bool,
    /// what it asked for and has not confirmed
    waiting: Vec<Value>,
    /// the password was right, the code is asked: since when
    code: Option<(Keys, Instant)>,
}

impl WebClient {
    /// `v` as this browser may have it; nothing before it signed in.
    pub fn send(&self, v: &Value) -> std::io::Result<()> {
        self.pass(v, self.acting)
    }

    /// The same of what is for it alone (also when it comes later, from work it asked for).
    pub fn answer(&self, v: &Value) -> std::io::Result<()> {
        self.pass(v, true)
    }

    fn pass(&self, v: &Value, own: bool) -> std::io::Result<()> {
        match self.session.as_ref().and_then(|_| shown(v, self.admin, own)) {
            Some(v) => self.tell(v),
            None => Ok(()),
        }
    }

    fn tell(&self, mut v: Value) -> std::io::Result<()> {
        let lists = if v["ev"] == "hello" { "logs" } else { "entries" };
        for said in v[lists].as_array_mut().into_iter().flatten() {
            self.unplaced(&mut said["message"]);
        }
        for k in ["message", "title", "text"] {
            if let Some(said) = v.get_mut(k) {
                self.unplaced(said);
            }
        }
        self.peer.send(&v)
    }

    /// The names of files stay, not where they are: a folder names this PC's user.
    fn unplaced(&self, said: &mut Value) {
        if let Some(s) = said.as_str().filter(|s| self.folders.iter().any(|f| s.contains(f.as_str()))) {
            *said = json!(self.folders.iter().fold(s.to_string(), |s, f| s.replace(f.as_str(), "\u{2026}")));
        }
    }
}

struct Session {
    /// (told to the settings page: neither its token nor made from it)
    id: String,
    from: IpAddr,
    name: String,
    /// when it signed in, as a clock shows it
    at: i64,
    since: Instant,
    used: Instant,
    /// changes pass until then
    grace: Option<Instant>,
    /// the settings are open, and were last used then
    admin: Option<Instant>,
}

#[derive(Default)]
pub(super) struct WebApp {
    server: Option<Server>,
    sessions: HashMap<String, Session>,
    /// a password is being tried (it takes a while and much memory: one at a time)
    trying: bool,
    /// wrong tries by address: how many in a row, and when the next may be
    fails: HashMap<IpAddr, (u32, Instant)>,
    /// what the lock was when the sessions began: another password or code ends them
    lock_was: String,
    /// every password is the admin's: the sign-in page says so, as those who open the PC with a PIN have none
    admin_password: bool,
    /// why the port could not be opened
    failed: String,
    /// another program had it: when to look again
    retry: Option<Instant>,
    /// the cards were not all told how to treat it: again at the next tick
    ways_failed: bool,
    /// the certificate other devices get, as it is and what it says
    pem: Option<Pem>,
    cert: Option<CertInfo>,
    /// why other devices are not let in, though the settings say so
    shut: String,
    /// what the settings page was last told: (can be on, state, who is signed in)
    told: (bool, String, Vec<String>),
}

pub(super) fn port_in(glob: &Map<String, Value>) -> u16 {
    let own = glob["web_app_port_own"] == json!(true);
    glob["web_app_port"].as_u64().filter(|_| own).map_or(PORT, |p| p as u16)
}

fn hash(token: &str) -> String {
    routedock_core::util::sha256_hex(token.as_bytes())
}

fn pick(v: &Value, keys: &[&str]) -> Value {
    let all = v.as_object().into_iter().flatten();
    Value::Object(all.filter(|(k, _)| keys.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect())
}

/// Of the settings beside their values: the choices, and what the page shows of this PC to the admin.
const BESIDE: [&str; 3] = ["app_on", "themes", "languages"];
const BESIDE_ADMIN: [&str; 5] =
    ["backup_busy", "log_backup_last", "settings_backup_last", "windows", "startup_supported"];

fn web_settings(v: &Value, admin: bool) -> Value {
    let closed = !admin;
    let mut beside = BESIDE.to_vec();
    if admin {
        beside.extend(BESIDE_ADMIN);
    }
    let mut out = pick(v, &beside);
    let mut keys = LOOKS.to_vec();
    if admin {
        keys.extend(SETTINGS);
    }
    out["values"] = pick(&v["values"], &keys);
    (out["closed"], out["web"]) = (json!(closed), json!(SETTINGS));
    out
}

/// The versions, without where anything is.
fn web_about(v: &Value) -> Value {
    let mut out = pick(v, &["version", "engines"]);
    for e in out["engines"].as_array_mut().into_iter().flatten() {
        if e[1].is_string() {
            e[1] = json!("");
        }
    }
    out
}

/// A browser's own language, and whether it wants the technical terms.
#[derive(Clone, PartialEq)]
pub(super) struct Words {
    code: String,
    terms: bool,
}

impl Words {
    fn speak<R>(&self, f: impl FnOnce() -> R) -> R {
        i18n::in_words(&self.code, self.terms, f)
    }

    /// `text`, made just now in this PC's language.
    fn say(&self, text: &str) -> String {
        let keys = i18n::recent_for(text);
        self.speak(|| i18n::retranslate(text, &keys, &i18n::current()))
    }

    pub fn entry(&self, e: &Entry) -> Entry {
        let message = self.speak(|| i18n::retranslate(&e.message, &e.keys, &i18n::current()));
        Entry { message, ..e.clone() }
    }

    /// The sentences of a message; names and what was typed are others' own.
    fn say_all(&self, v: &mut Value) {
        const SAID: [&str; 7] = ["message", "title", "text", "error", "errors", "summary", "tip"];
        for (_, v) in v.as_object_mut().into_iter().flatten().filter(|(k, _)| SAID.contains(&k.as_str())) {
            match v {
                Value::String(s) => *s = self.say(s),
                Value::Array(all) => all.iter_mut().for_each(|v| {
                    if let Some(s) = v.as_str() {
                        *v = json!(self.say(s));
                    }
                }),
                _ => {}
            }
        }
    }
}

fn menu_allows(action: &str) -> bool {
    RUNS.contains(&action) || EDITS.contains(&action) || EDITS_OF.iter().any(|p| action.starts_with(p))
}

fn web_canvas(v: &Value) -> Value {
    let mut out = v.clone();
    for n in out["nodes"].as_array_mut().into_iter().flatten() {
        for part in ["head", "sub"] {
            if let Some(items) = n["menu"][part].as_array_mut() {
                items.retain(|i| menu_allows(i[0].as_str().or(i["key"].as_str()).unwrap_or("")));
            }
        }
    }
    out
}

/// What of `v` a browser gets (None: nothing).
fn shown(v: &Value, admin: bool, acting: bool) -> Option<Value> {
    let ev = v["ev"].as_str().filter(|e| SENT.contains(e))?;
    Some(match ev {
        "hello" | "graph" => {
            let mut out = pick(v, &PARTS);
            if v["settings"].is_object() {
                out["settings"] = web_settings(&v["settings"], admin);
            }
            if admin && v["about"].is_object() {
                out["about"] = web_about(&v["about"]);
            }
            if v["canvas"].is_object() {
                out["canvas"] = web_canvas(&v["canvas"]);
            }
            // (blocks kept for later can hold servers; they are made and used on the PC)
            for k in ["snippets", "prefabs"] {
                if out["add_menu"][k].is_array() {
                    out["add_menu"][k] = json!([]);
                }
            }
            if ev == "hello" {
                out["web"] = json!({});
            }
            out
        }
        "settings" => json!({"ev": "settings", "settings": web_settings(&v["settings"], admin)}),
        "form" => web_form(v),
        "about" if !admin => return None,
        "about" => json!({"ev": "about", "about": web_about(&v["about"])}),
        // (the system proxy hangs on the PC block)
        "wizard_info" => {
            let mut out = v.clone();
            (out["pc"], out["pc_can"]) = (json!(""), json!(false));
            out
        }
        // (a program's folder names this PC's user)
        "connections" => {
            let mut out = v.clone();
            for c in out["list"].as_array_mut().into_iter().flatten() {
                if let Some(path) = c["process"].as_str() {
                    c["process"] = json!(path.rsplit(['\\', '/']).next().unwrap_or(""));
                }
            }
            out
        }
        // (told to every window about what another did: it can name files of this PC)
        "info" | "error" | "warn" | "notice" if !acting => return None,
        _ => v.clone(),
    })
}

/// "pc" anywhere in a command but in a text of the user's: the system proxy hangs on that block.
fn names_pc(v: &Value) -> bool {
    const TEXTS: [&str; 6] = ["name", "text", "values", "username", "password", "exit"];
    match v {
        Value::String(s) => s == "pc" || s.starts_with("pc/"),
        Value::Array(a) => a.iter().any(names_pc),
        Value::Object(o) => o.iter().any(|(k, v)| !TEXTS.contains(&k.as_str()) && names_pc(v)),
        _ => false,
    }
}

fn editor_allows(action: &str) -> bool {
    !EDITOR_NOT.iter().any(|p| action.starts_with(p))
}

/// a field's own name: "inbound.ss_password" -> "ss_password"
fn field_name(key: &str) -> &str {
    key.rsplit('.').next().unwrap_or(key)
}

fn hidden(field: &Value) -> bool {
    field["kind"] == "secret" || routedock_core::secret::SECRET_FIELDS.contains(&field_name(text(&field["key"])))
}

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

/// The editor's form for a browser: of a password only that there is one, and nothing of this PC's files.
fn web_form(v: &Value) -> Value {
    let mut out = v.clone();
    let Some(fields) = out["fields"].as_array_mut() else { return out };
    fields.retain(|f| !FILES.contains(&field_name(text(&f["key"]))) && editor_allows(text(&f["key"])));
    for f in fields {
        let saved = !f["value"].is_null() && f["value"] != "";
        if hidden(f) {
            (f["kind"], f["value"], f["saved"]) = (json!("secret"), json!(""), json!(saved));
            continue;
        }
        if MAY_NAME_FILES.contains(&field_name(text(&f["key"]))) && names_file(text(&f["value"])) {
            let names = text(&f["value"]).split(',').map(|p| if names_file(p) { file_name(p) } else { p.trim() });
            (f["value"], f["kind"], f["options"]) =
                (json!(names.collect::<Vec<_>>().join(", ")), json!("info"), Value::Null);
            continue;
        }
        if let Some(options) = f["options"].as_array_mut() {
            options.retain(|o| o[0].as_str().is_none_or(editor_allows));
        }
    }
    out
}

/// Whether one of a list's entries is a path, not an address or a bare name.
fn names_file(list: &str) -> bool {
    list.split(',').map(str::trim).any(|p| !is_url(p) && p.contains(['\\', '/']))
}

fn is_url(s: &str) -> bool {
    let s = s.trim().to_ascii_lowercase();
    s.starts_with("https://") || s.starts_with("http://")
}

fn file_name(path: &str) -> &str {
    path.trim().rsplit(['\\', '/']).next().unwrap_or("")
}

/// What a browser typed into `form` (as `web_form` made it) that may go into the draft, or what is wrong with it.
fn web_typed(form: &Value, typed: &Value) -> Result<Map<String, Value>, String> {
    let mut out = Map::new();
    for f in form["fields"].as_array().into_iter().flatten() {
        let key = text(&f["key"]);
        // (a password left empty is one left alone)
        let Some(new) = typed.get(key).filter(|v| !(f["kind"] == "secret" && **v == "")) else { continue };
        let refused = || Err(format!("{}: {}", text(&f["label"]), pc_only()));
        match f["kind"].as_str().unwrap_or("") {
            "secret" if field_name(key) == "ssh_private_key" && !text(new).contains("-----BEGIN") => return refused(),
            "text"
                if field_name(key) == "rule_list"
                    && text(new).split(',').any(|p| !p.trim().is_empty() && !is_url(p)) =>
            {
                return refused();
            }
            "choice" if !f["options"].as_array().is_some_and(|o| o.iter().any(|o| o[0] == *new)) => continue,
            "text" | "secret" | "int" | "bool" | "choice" => {}
            _ => continue,
        }
        out.insert(key.to_string(), new.clone());
    }
    Ok(out)
}

/// Whether `form` has a button, a menu entry or a row's button that does `action`.
fn offers(form: &Value, action: &str) -> bool {
    form["fields"].as_array().into_iter().flatten().any(|f| match f["kind"].as_str().unwrap_or("") {
        "button" => f["key"] == action,
        "menu" | "item" | "text" => f["options"].as_array().into_iter().flatten().any(|o| o[0] == action),
        _ => false,
    })
}

fn pc_only() -> String {
    tr("This can only be done in RouteDock on the PC")
}

/// What the ways to sign in are made of, without their names and order.
fn lock_mark(vault: &Vault) -> String {
    let mut slots: Vec<String> = (serde_json::to_value(&vault.slots).unwrap_or_default().as_array_mut())
        .into_iter()
        .flatten()
        .map(|s| {
            if let Some(s) = s.as_object_mut() {
                s.remove("label");
            }
            s.to_string()
        })
        .collect();
    slots.sort();
    hash(&format!("{slots:?}{}{}", vault.admin_separate, vault.otp))
}

fn admin_password(vault: &Vault) -> bool {
    vault.admin_separate && vault.slots.iter().all(|s| s.kind() != Some(Kind::Password) || s.is_admin())
}

impl Controller {
    fn web_app_state(&self) -> &str {
        self.glob["web_app"].as_str().unwrap_or("off")
    }

    pub(super) fn web_app_port(&self) -> u16 {
        port_in(&self.glob)
    }

    /// The web app has `port`, or will when the settings open. (Its notice needs it too.)
    pub(super) fn web_app_holds(&self, port: u16) -> bool {
        self.web_app_state() != "off" && self.web_app_port() == port
    }

    /// What is missing for anybody to sign in: "lock", "password".
    fn web_app_lacks(&self) -> Option<&'static str> {
        if !self.lock.enabled || !lock::enabled_in(&self.lock_dir()) {
            return Some("lock");
        }
        let password = Vault::load(&self.lock_dir()).is_ok_and(|v| v.has(Kind::Password));
        (!password).then_some("password")
    }

    /// The server as the settings say. Called before the dashboard's, which gives way on the same port.
    pub(super) fn apply_webapp(&mut self) {
        self.webapp.failed.clear();
        self.webapp.retry = None;
        if self.web_app_state() == "off" || !self.lock.data_open {
            self.web_app_sign_out_all();
            self.webapp.server = None;
            self.web_app_ways();
            return;
        }
        let port = self.web_app_port();
        if self.glob["web_ui"] == json!(true)
            && self.glob["web_ui_port"].as_u64() == Some(u64::from(port))
            && self.glob["web_ui_port_auto"] != json!(true)
        {
            self.glob.insert("web_ui".into(), json!(false));
            self.glob_saved();
            self.web_note(Level::Warn, &tr("The web dashboard was turned off: the web app uses its port"));
        }
        // (also one turned off just now: it lets go of the port here, not after)
        if self.webui.as_ref().is_some_and(|s| s.port == port) {
            self.webui = None;
        }
        if self.glob["web_app_secret"].as_str().unwrap_or("").is_empty() {
            self.glob.insert("web_app_secret".into(), json!(routedock_core::util::random_hex(16)));
            self.glob_saved();
        }
        let secret = self.glob["web_app_secret"].as_str().unwrap_or("").to_string();
        let pem = self.web_app_cert();
        let cards_only = self.glob["web_app_cards_only"] == json!(true);
        let same = |s: &Server| {
            s.port == port
                && s.secret() == secret
                && s.open_to_others() == pem.is_some()
                && s.cards_only() == cards_only
        };
        if !self.webapp.server.as_ref().is_some_and(same) {
            self.web_app_sign_out_all();
            self.webapp.server = None;
            let tx = std::sync::Mutex::new(self.tx.clone());
            let on = Arc::new(move |e: Event| {
                let _ = tx.locked().send(match e {
                    Event::Open(n, peer) => Msg::Work(Box::new(move |c: &mut Controller| c.web_app_open(n, peer))),
                    Event::Text(n, v) => Msg::Command(n, v),
                    Event::Closed(n) => Msg::ClientGone(n),
                    Event::Refused(from) => Msg::Work(Box::new(move |c: &mut Controller| {
                        let msg = tr("Web app: {address} was refused, as it did not come through a card");
                        c.web_note(Level::Blocked, &msg.replace("{address}", &from.to_string()));
                    })),
                });
            });
            match Server::start(port, &secret, &web_folder(), pem.as_ref(), cards_only, on) {
                Ok(s) => {
                    s.set_robots(self.config_path.with_file_name("robots.txt"));
                    if let Some(e) = &s.v6_error {
                        let why = routedock_core::probe::describe_error(e);
                        self.web_note(Level::Warn, &format!("{}: {why}", tr("Web app: IPv6 is off")));
                    }
                    if let Some(e) = &s.h3_error {
                        self.web_note(Level::Warn, &format!("{}: {e}", tr("Web app: HTTP/3 is off")));
                    }
                    self.webapp.server = Some(s);
                    let far = Some(self.web_app_url_far()).filter(|u| !u.is_empty());
                    let url = far.unwrap_or_else(|| self.web_app_url());
                    let url = self.address_for_log(&url, "web_app_secret");
                    self.web_note(Level::Setting, &tr("Web app: {url}").replace("{url}", &url));
                }
                Err(e) => {
                    if routedock_core::webapp::port_taken(port, pem.is_some()) {
                        self.webapp.retry = Some(Instant::now() + PORT_AGAIN);
                    }
                    let why = routedock_core::probe::describe_error(&e);
                    self.webapp.failed = format!("{}: {why}", tr("The web app could not start"));
                    let msg = self.webapp.failed.clone();
                    self.web_note(Level::Warn, &msg);
                }
            }
        } else if let (Some(s), Some(p)) = (&self.webapp.server, pem.as_ref().filter(|_| pem != self.webapp.pem)) {
            match s.set_cert(p) {
                Ok(()) => self.web_note(Level::Setting, &tr("Web app: a new certificate is in use")),
                Err(e) => self.web_note(Level::Warn, &format!("{}: {e}", tr("Web app"))),
            }
        }
        self.webapp.pem = pem;
        self.web_app_ways();
        self.web_app_look();
    }

    /// Tells the cards what to do with a client that asks for the web app. Called when it, or the network, changes.
    pub(super) fn web_app_ways(&mut self) {
        let port = self.webapp.server.as_ref().map_or(0, |s| s.port);
        let far = self.webapp.server.as_ref().is_some_and(|s| s.open_to_others() && s.cards_only());
        let (mut addresses, mut names) = (vec![], vec![]);
        if far {
            let own = routedock_core::netinfo::interfaces().into_iter().map(|i| i.ip);
            addresses = own
                .chain([routedock_core::wg::local_lan_ip()])
                .filter_map(|ip| ip.parse::<IpAddr>().ok().filter(|a| !a.is_loopback()))
                .collect();
            addresses.sort();
            addresses.dedup();
            let named = self.webapp.cert.iter().flat_map(|c| &c.names);
            names = named.filter(|n| *n != "localhost" && n.parse::<IpAddr>().is_err()).cloned().collect();
        }
        self.webapp.ways_failed = routedock_core::singbox::guard::set_web_app(port, &addresses, &names).is_err();
    }

    /// Whether HTTP/3 is up for other devices (None: they are not taken).
    pub(super) fn web_app_h3(&self) -> Option<bool> {
        self.webapp.server.as_ref().filter(|s| s.open_to_others()).map(|s| s.h3_on())
    }

    /// The certificate for other devices, the dashboard's too (None: this PC only). When it cannot be read they are
    /// shut out: a self-signed one in its place would teach to click through the warning that tells of an attack.
    fn web_app_cert(&mut self) -> Option<Pem> {
        let before = std::mem::take(&mut self.webapp.shut);
        self.webapp.cert = None;
        if self.glob["web_app_remote"] != json!(true) {
            return None;
        }
        let read = match dashcert::load(&self.glob, &self.certs()) {
            Ok(None) => Err(tr("choose a certificate under HTTPS")),
            Ok(Some(p)) => {
                let alpn: &[&[u8]] = &[b"http/1.1"];
                dashcert::server_config(&p, alpn, false).and_then(|_| dashcert::info_pem(&p.cert)).map(|i| (p, i))
            }
            Err(e) => Err(e),
        };
        match read {
            Ok((p, info)) => {
                self.webapp.cert = Some(info);
                Some(p)
            }
            Err(e) => {
                self.webapp.shut = format!("{}: {e}", tr("Other devices cannot connect"));
                if self.webapp.shut != before {
                    let msg = format!("{}: {}", tr("Web app"), self.webapp.shut);
                    self.web_note(Level::Warn, &msg);
                }
                None
            }
        }
    }

    pub(super) fn web_app_cert_info(&self) -> Option<&CertInfo> {
        self.webapp.cert.as_ref()
    }

    fn web_app_url(&self) -> String {
        self.webapp.server.as_ref().map(Server::url).unwrap_or_default()
    }

    /// The address for other devices: one the certificate is for.
    fn web_app_url_far(&self) -> String {
        let (Some(s), Some(cert)) = (self.webapp.server.as_ref().filter(|s| s.open_to_others()), &self.webapp.cert)
        else {
            return String::new();
        };
        let host = far_host(&cert.names, &routedock_core::wg::local_lan_ip());
        format!("https://{}/{}/", routedock_core::net::host_port(&host, s.port.into()), s.secret())
    }

    /// Whether anybody may still sign in, and whether those who did still may. Asked each second and whenever the lock
    /// changes: a notice that got lost must not leave the door open.
    pub(super) fn web_app_look(&mut self) {
        if !self.lock.data_open {
            if self.webapp.server.is_some() {
                self.web_app_sign_out_all();
                self.webapp.server = None;
            }
            return;
        }
        let lacks = self.web_app_lacks();
        if self.web_app_state() == "on" {
            if lacks.is_some() {
                self.glob.insert("web_app".into(), json!("stopped"));
                self.glob_saved();
                self.web_note(Level::Warn, &tr("The web app stopped: the app lock was turned off or has no password"));
            } else if let Ok(vault) = Vault::load(&self.lock_dir()) {
                self.webapp.admin_password = admin_password(&vault);
                let mark = lock_mark(&vault);
                if mark != self.webapp.lock_was {
                    self.webapp.lock_was = mark;
                    if !self.webapp.sessions.is_empty() {
                        self.web_app_sign_out_all();
                        self.web_note(Level::Info, &tr("Web app: everyone was signed out, as the app lock changed"));
                    }
                }
            }
        }
        if self.web_app_state() == "stopped" {
            self.web_app_close_all();
            let title = tr("The web app is stopped");
            // (put back since: it still takes this PC to turn it on)
            let text = match lacks {
                Some("lock") => tr(
                    "The app lock is off, so nobody can sign in. Turn on the app lock in RouteDock on the PC, then turn the web app on again.",
                ),
                Some(_) => tr(
                    "The app lock has no password, so nobody can sign in. Add one in RouteDock on the PC, then turn the web app on again.",
                ),
                None => tr("Turn the web app on again in RouteDock on the PC."),
            };
            if let Some(s) = &self.webapp.server {
                s.set_notice(Some((title, text)));
            }
        } else if let Some(s) = &self.webapp.server {
            s.set_notice(None);
        }
        let mut ids: Vec<String> = self.webapp.sessions.values().map(|s| s.id.clone()).collect();
        ids.sort();
        let told = (lacks.is_none(), self.web_app_state().to_string(), ids);
        if told != self.webapp.told {
            self.webapp.told = told;
            self.send_settings();
        }
    }

    pub(super) fn web_app_tick(&mut self) {
        // (a change of the lock is told by itself)
        if self.web_app_state() == "off" && self.webapp.server.is_none() {
            return;
        }
        if self.webapp.ways_failed {
            self.webapp.ways_failed = routedock_core::singbox::guard::write_web_app().is_err();
        }
        self.web_app_look();
        let folders = self.web_folders();
        for c in self.clients.values_mut() {
            if let Line::Web(w) = &mut c.line {
                w.folders.clone_from(&folders);
            }
        }
        if self.webapp.retry.is_some_and(|t| t <= Instant::now()) {
            let others = self.webapp.pem.is_some();
            if routedock_core::webapp::port_taken(self.web_app_port(), others) {
                self.webapp.retry = Some(Instant::now() + PORT_AGAIN);
            } else {
                self.apply_webui();
                self.send_settings();
            }
        }
        let minutes = self.lock.policy.settings_minutes;
        let settings = Duration::from_secs(u64::from(minutes) * 60);
        let (now, idle) = (Instant::now(), self.web_app_idle());
        let over: Vec<String> = (self.webapp.sessions.iter())
            .filter(|(_, s)| now - s.since >= SESSION || now - s.used >= idle)
            .map(|(k, _)| k.clone())
            .collect();
        for k in over {
            self.web_app_sign_out(&k);
        }
        let mut shut = vec![];
        for (k, s) in &mut self.webapp.sessions {
            if minutes > 0 && s.admin.is_some_and(|t| now - t >= settings) {
                s.admin = None;
                shut.push(k.clone());
            }
        }
        for k in shut {
            self.web_app_settings_to(&k);
        }
        self.clients.retain(|_, c| match &c.line {
            Line::Web(w) => w.session.is_some() || now - w.since < STRANGER_TIME,
            Line::Window(_) => true,
        });
    }

    fn web_app_idle(&self) -> Duration {
        let minutes = Some(self.lock.policy.idle_minutes).filter(|m| *m > 0).unwrap_or(IDLE_MINUTES);
        Duration::from_secs(u64::from(minutes) * 60)
    }

    fn web_app_grace(&self) -> Duration {
        Duration::from_secs(u64::from(self.lock.policy.grace_minutes) * 60)
    }

    fn web(&self, n: u64) -> Option<&WebClient> {
        match &self.clients.get(&n)?.line {
            Line::Web(w) => Some(w),
            Line::Window(_) => None,
        }
    }

    fn web_mut(&mut self, n: u64) -> Option<&mut WebClient> {
        match &mut self.clients.get_mut(&n)?.line {
            Line::Web(w) => Some(w),
            Line::Window(_) => None,
        }
    }

    pub(super) fn is_web(&self, n: u64) -> bool {
        self.web(n).is_some()
    }

    fn web_session(&mut self, n: u64) -> Option<&mut Session> {
        let key = self.web(n)?.session.clone()?;
        self.webapp.sessions.get_mut(&key)
    }

    /// Straight to the browser, past the filter: only what this file makes for it.
    fn web_tell(&self, n: u64, mut v: Value) {
        if let Some(words) = self.web_words(n) {
            words.say_all(&mut v);
        }
        if let Some(w) = self.web(n) {
            let _ = w.tell(v);
        }
    }

    fn web_folders(&self) -> Vec<String> {
        let mut all = vec![self.log_dir(), self.log_backup_dir(), self.settings_backup_dir(), self.data_dir()];
        all.extend(std::env::home_dir());
        all.extend(std::env::current_exe().ok().and_then(|e| e.parent().map(Into::into)));
        let mut all: Vec<String> = all.iter().map(|d| d.display().to_string()).filter(|d| d.len() > 3).collect();
        all.sort_by_key(|d| std::cmp::Reverse(d.len()));
        all.dedup();
        all
    }

    /// The words of browser `n`, where they are not this PC's.
    pub(super) fn web_words(&self, n: u64) -> Option<Words> {
        let w = self.web(n)?;
        let (code, terms) = (i18n::current(), i18n::technical_terms());
        let own = Words { code: w.language.clone().unwrap_or(code.clone()), terms: w.terms.unwrap_or(terms) };
        (own != Words { code, terms }).then_some(own)
    }

    /// `v` in other words: what is made of the board anew, the rest sentence by sentence. `n`: it is for that one.
    pub(super) fn web_spoken(&self, words: &Words, v: &Value, n: Option<u64>) -> Value {
        let ev = v["ev"].as_str().unwrap_or("");
        let mut out = match (ev, n) {
            ("graph", _) => words.speak(|| self.graph_json_of(&self.view_now())),
            ("hello", _) => {
                let logs = v["logs"].as_array().is_some_and(|l| !l.is_empty());
                words.speak(|| self.window_hello_of(logs, &self.view_now(), |e| entry_json(&words.entry(e))))
            }
            ("latency", _) => words.speak(|| json!({"ev": ev, "latency": self.latency_json()})),
            ("conn_sites", _) => words.speak(|| json!({"ev": ev, "conn": self.conn_sites_json()})),
            ("speed_info", _) => words.speak(|| json!({"ev": ev, "speed": self.speed_json()})),
            ("form", Some(n)) => words.speak(|| self.form_json(n)).unwrap_or_default(),
            _ => v.clone(),
        };
        match ev {
            "form" => out["board"] = v["board"].clone(),
            "settings" => out["settings"]["themes"] = words.speak(|| json!(themes())),
            "graph" | "hello" | "latency" | "conn_sites" | "speed_info" | "log" => {}
            _ => words.say_all(&mut out),
        }
        out
    }

    /// The language and the terms a browser asks for; what is not one of ours is not taken.
    fn web_speaks(&mut self, n: u64, v: &Value) {
        let known = |c: &&str| i18n::LANGUAGES.iter().any(|(l, _)| l == c);
        let language = v["language"].as_str().filter(known).map(String::from);
        if let Some(w) = self.web_mut(n) {
            (w.language, w.terms) = (language, v["tech_terms"].as_bool());
        }
    }

    fn web_app_open(&mut self, n: u64, peer: Peer) {
        let strangers = self.clients.values().filter_map(|c| match &c.line {
            Line::Web(w) if w.session.is_none() => Some(w.peer.from),
            _ => None,
        });
        let all: Vec<IpAddr> = strangers.collect();
        let here = all.iter().filter(|a| **a == peer.from).count();
        // (this PC is not kept out by the others)
        let full = all.len() >= STRANGERS && !peer.from.is_loopback();
        if here >= STRANGERS_OF_ONE || full || self.web_app_state() != "on" {
            return;
        }
        let web = WebClient {
            peer,
            since: Instant::now(),
            session: None,
            language: None,
            terms: None,
            folders: self.web_folders(),
            admin: false,
            acting: false,
            waiting: vec![],
            code: None,
        };
        self.clients.insert(n, Client { line: Line::Web(Box::new(web)), ready: false, panel: false, ask: false });
    }

    /// The lock as this browser is told: its own, and the one way it can be opened from here.
    fn web_lock(&self, n: u64, locked: bool) -> Value {
        json!({"enabled": true, "locked": locked, "wait": self.web_wait(n), "admin_password": self.webapp.admin_password,
            "slots": [{"id": "password", "kind": "password", "label": ""}]})
    }

    fn web_wait(&self, n: u64) -> u64 {
        let until = self.web(n).and_then(|w| self.webapp.fails.get(&w.peer.from)).map(|(_, t)| *t);
        let left = until.map(|t| t.saturating_duration_since(Instant::now())).unwrap_or_default();
        left.as_secs() + u64::from(left.subsec_nanos() > 0)
    }

    fn web_locked(&self, n: u64) {
        self.web_tell(n, json!({"ev": "lock", "lock": self.web_lock(n, true)}));
    }

    fn web_error(&self, n: u64, code: &str) {
        let locked = self.web(n).is_some_and(|w| w.session.is_none());
        // (another browser's try is still being checked: nothing counts down, but there is something to wait for)
        let wait = self.web_wait(n).max(u64::from(code == "wait"));
        let msg =
            json!({"ev": "lock_error", "code": code, "wait": wait, "left": null, "lock": self.web_lock(n, locked)});
        self.web_tell(n, msg);
    }

    /// The settings tab: "off" (no admin lock: no tab), "locked", "open".
    fn web_admin(&self, n: u64) -> &'static str {
        match self.web(n) {
            _ if !self.lock.admin_separate => "off",
            Some(w) if w.admin => "open",
            _ => "locked",
        }
    }

    /// The settings as every browser of session `key` may have them now.
    fn web_app_settings_to(&mut self, key: &str) {
        let open = self.lock.admin_separate && self.webapp.sessions.get(key).is_some_and(|s| s.admin.is_some());
        let of = |c: &Client| matches!(&c.line, Line::Web(w) if w.session.as_deref() == Some(key));
        let all: Vec<u64> = self.clients.iter().filter(|(_, c)| of(c)).map(|(n, _)| *n).collect();
        for n in all {
            if let Some(w) = self.web_mut(n) {
                w.admin = open;
            }
            self.web_tell(n, json!({"ev": "web", "admin": self.web_admin(n)}));
            let settings = json!({"ev": "settings", "settings": self.settings_json()});
            self.send_to(n, &settings);
            let about = json!({"ev": "about", "about": self.about_json()});
            self.send_to(n, &about);
        }
    }

    /// `n` belongs to session `key` from now on, and gets everything.
    fn web_app_enter(&mut self, n: u64, key: String) {
        let admin = self.lock.admin_separate && self.webapp.sessions.get(&key).is_some_and(|s| s.admin.is_some());
        if let Some(c) = self.clients.get_mut(&n) {
            c.ready = true;
            if let Line::Web(w) = &mut c.line {
                w.session = Some(key);
                w.admin = admin;
                w.peer.known(true);
            }
        }
        let hello = self.window_hello(true);
        let hello = self.web_words(n).map_or_else(|| hello.clone(), |w| self.web_spoken(&w, &hello, Some(n)));
        let Some(w) = self.web(n) else { return };
        let Some(mut hello) = shown(&hello, admin, false) else { return };
        hello["web"] = json!({"admin": self.web_admin(n), "build": self.web_build()});
        hello["lock"] = self.web_lock(n, false);
        let _ = w.tell(hello);
    }

    fn web_app_sign_out(&mut self, key: &str) {
        if let Some(s) = self.webapp.sessions.remove(key) {
            let msg = tr("Web app: a browser was signed out ({address})").replace("{address}", &s.who());
            self.web_note(Level::Info, &msg);
        }
        let of = |c: &Client| matches!(&c.line, Line::Web(w) if w.session.as_deref() == Some(key));
        let all: Vec<u64> = self.clients.iter().filter(|(_, c)| of(c)).map(|(n, _)| *n).collect();
        for n in all {
            self.drop_draft(n);
            if let Some(c) = self.clients.get_mut(&n) {
                c.ready = false;
                if let Line::Web(w) = &mut c.line {
                    w.peer.known(false);
                    (w.session, w.admin, w.code, w.since) = (None, false, None, Instant::now());
                    w.waiting.clear();
                }
            }
            self.web_tell(n, json!({"ev": "web_session", "session": ""}));
            self.web_locked(n);
        }
    }

    pub(super) fn web_app_sign_out_all(&mut self) {
        for k in self.webapp.sessions.keys().cloned().collect::<Vec<_>>() {
            self.web_app_sign_out(&k);
        }
        // (a password that was right a moment ago, with its code still to come)
        for c in self.clients.values_mut() {
            if let Line::Web(w) = &mut c.line {
                w.code = None;
            }
        }
    }

    /// Every browser is let go: its page asks again and gets the notice.
    fn web_app_close_all(&mut self) {
        self.web_app_sign_out_all();
        self.clients.retain(|_, c| match &c.line {
            Line::Web(w) => {
                let _ = w.peer.send(&json!({"ev": "web_closed"}));
                false
            }
            Line::Window(_) => true,
        });
    }

    /// Everything a browser sends.
    pub(super) fn web_app_command(&mut self, n: u64, v: &Value) {
        let cmd = v["cmd"].as_str().unwrap_or("");
        if self.web_app_state() != "on" || !self.lock.enabled {
            self.web_app_look();
            return;
        }
        let signed_in = self.web(n).is_some_and(|w| w.session.is_some());
        if matches!(cmd, "hello" | "web_words") {
            self.web_speaks(n, v);
        }
        match cmd {
            "hello" | "web_words" if !signed_in => return self.web_hello(n, v["session"].as_str().unwrap_or("")),
            "lock_unlock" => {
                return if v["kind"] == "password" {
                    self.web_password(n, v["text"].as_str().unwrap_or(""));
                } else {
                    self.web_error(n, "no_slot");
                };
            }
            "lock_otp" => return self.web_code(n, v["text"].as_str().unwrap_or("")),
            "lock_cancel" => return self.web_cancel(n),
            _ if !signed_in => return self.web_locked(n),
            // (everything again, in them)
            "web_words" => {
                if let Some(key) = self.web(n).and_then(|w| w.session.clone()) {
                    self.web_app_enter(n, key);
                }
                return;
            }
            "lock_now" => {
                if let Some(key) = self.web(n).and_then(|w| w.session.clone()) {
                    self.web_app_sign_out(&key);
                }
                return;
            }
            "web_touch" => {
                if let Some(s) = self.web_session(n) {
                    s.used = Instant::now();
                }
                return;
            }
            "lock_settings_used" => {
                if let Some(s) = self.web_session(n) {
                    (s.used, s.admin) = (Instant::now(), s.admin.map(|_| Instant::now()));
                }
                return;
            }
            _ => {}
        }
        if UNHEARD.contains(&cmd) {
            return;
        }
        let action = v["action"].as_str().unwrap_or("");
        let free = FREE.contains(&cmd) || cmd == "node_action" && RUNS.contains(&action);
        let change = CHANGES.contains(&cmd) && (cmd != "node_action" || menu_allows(action));
        if !(free || change) || names_pc(v) || matches!(cmd, "undo" | "redo") && self.undo_moves_pc(cmd == "redo") {
            // (what was drawn already is taken back)
            self.web_tell(n, json!({"ev": "error", "message": pc_only()}));
            return self.web_refused(n);
        }
        if cmd.starts_with("edit_") && cmd != "edit_open" && cmd != "edit_close" {
            if !self.drafts.contains_key(&n) {
                return self.web_tell(n, json!({"ev": "form_gone", "id": v["id"]}));
            }
            if let Err(e) = self.web_edit(n, v) {
                self.web_tell(n, json!({"ev": "form_errors", "errors": [e]}));
                return self.web_refused(n);
            }
        }
        let open = self.web(n).is_some_and(|w| w.admin);
        let only_open = matches!(cmd, "settings_save" | "backup_now");
        if only_open && !open || cmd == "lock_settings_open" && !self.lock.admin_separate {
            return self.web_refused(n);
        }
        // (the page sends only what it may set: anything else was not sent by it)
        let others = v["values"].as_object().into_iter().flatten().any(|(k, _)| !SETTINGS.contains(&k.as_str()));
        if cmd == "settings_save" && others {
            self.web_tell(n, json!({"ev": "error", "message": pc_only()}));
            return self.web_refused(n);
        }
        // (the settings page is always asked for, also right after another confirmation)
        let may = if cmd == "lock_settings_open" { open } else { free || self.web_grace(n) };
        if !may {
            let Some(w) = self.web_mut(n) else { return };
            if w.waiting.len() < WAITING {
                w.waiting.push(v.clone());
            }
            let admin = self.lock.admin_separate;
            let page = cmd == "lock_settings_open";
            let msg = json!({"ev": "lock_confirm", "admin": admin, "page": page, "lock": self.web_lock(n, false)});
            self.web_tell(n, msg);
            return;
        }
        self.web_do(n, v);
    }

    fn web_grace(&mut self, n: u64) -> bool {
        self.web_session(n).and_then(|s| s.grace).is_some_and(|t| Instant::now() < t)
    }

    /// Runs what was allowed.
    fn web_do(&mut self, n: u64, v: &Value) {
        if let Some(w) = self.web_mut(n) {
            w.acting = true;
        }
        match v["cmd"].as_str().unwrap_or("") {
            "lock_settings_open" => {
                if let Some(key) = self.web(n).and_then(|w| w.session.clone()) {
                    self.web_app_settings_to(&key);
                }
            }
            // (it only has some of them: the others stay as they are)
            "settings_save" => {
                let mut all = self.settings_json()["values"].take();
                for k in SETTINGS {
                    if let Some(new) = v["values"].get(k) {
                        all[k] = new.clone();
                    }
                }
                self.save_settings(&json!({"cmd": "settings_save", "values": all}));
            }
            // (its block may be another by now: looked at again)
            "edit_preview" | "edit_action" | "edit_save" => match self.web_edit(n, v) {
                Ok(v) => self.do_command(n, &v),
                Err(e) => self.web_tell(n, json!({"ev": "form_errors", "errors": [e]})),
            },
            "edit_open" => self.do_command(n, &json!({"cmd": "edit_open", "id": v["id"]})),
            _ => self.do_command(n, v),
        }
        if let Some(w) = self.web_mut(n) {
            w.acting = false;
        }
    }

    /// An editor's command with only what this browser's form has.
    fn web_edit(&self, n: u64, v: &Value) -> Result<Value, String> {
        let Some(form) = self.form_json(n).map(|f| web_form(&f)) else { return Ok(json!({"cmd": "edit_close"})) };
        let mut values = web_typed(&form, &v["values"])?;
        let action = text(&v["action"]);
        if v["cmd"] == "edit_action" {
            if !offers(&form, action) {
                return Err(pc_only());
            }
            if action == "link.paste" {
                values.insert("clipboard".into(), json!(text(&v["values"]["clipboard"])));
            }
        }
        Ok(json!({"cmd": v["cmd"], "action": action, "values": values}))
    }

    /// `msg` about its own editor for a browser: errors can quote what is in a field.
    pub(super) fn web_quotes(&self, n: u64, msg: &Value) -> Option<Value> {
        if !self.is_web(n) {
            return None;
        }
        let form = self.form_json(n)?;
        let mut hide: Vec<String> = form["fields"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|f| hidden(f) || FILES.contains(&field_name(text(&f["key"]))))
            .map(|f| text(&f["value"]).trim().to_string())
            .filter(|s| s.chars().count() >= 4)
            .collect();
        hide.sort_by_key(|s| std::cmp::Reverse(s.len()));
        let clean = |s: &mut Value| {
            if let Some(t) = s.as_str() {
                *s = json!(hide.iter().fold(t.to_string(), |t, h| t.replace(h.as_str(), "\u{2026}")));
            }
        };
        let mut out = msg.clone();
        match msg["ev"].as_str()? {
            "form_errors" => out["errors"].as_array_mut()?.iter_mut().for_each(clean),
            "notice" => ["title", "text"].into_iter().for_each(|k| clean(&mut out[k])),
            "form" => out["fields"].as_array_mut()?.iter_mut().for_each(|f| clean(&mut f["desc"])),
            _ => return None,
        }
        Some(out)
    }

    fn undo_moves_pc(&self, redo: bool) -> bool {
        let step = if redo { self.redo.last() } else { self.undo.last() };
        step.is_some_and(|s| s.graph["pc"]["inbound"] != self.graph["pc"]["inbound"])
    }

    /// What it showed already is not so: everything as it is.
    fn web_refused(&mut self, n: u64) {
        self.web_tell(n, json!({"ev": "lock_refused"}));
        let graph = self.graph_json();
        self.send_to(n, &graph);
        let settings = json!({"ev": "settings", "settings": self.settings_json()});
        self.send_to(n, &settings);
    }

    fn web_hello(&mut self, n: u64, token: &str) {
        let key = hash(token);
        if !token.is_empty()
            && let Some(s) = self.webapp.sessions.get(&key)
            && s.used.elapsed() < self.web_app_idle()
            && s.since.elapsed() < SESSION
        {
            return self.web_app_enter(n, key);
        }
        let looks = pick(&self.settings_json()["values"], &["theme", "theme_color"]);
        let hello = json!({"ev": "hello", "language": self.glob["language"], "tech_terms": self.glob["tech_terms"],
            "settings": {"values": looks}, "web": {"admin": "off", "build": self.web_build()}, "lock": self.web_lock(n, true)});
        self.web_tell(n, hello);
    }

    fn web_build(&self) -> &str {
        self.webapp.server.as_ref().map_or("", Server::build)
    }

    fn web_failed(&mut self, n: u64) {
        let Some(from) = self.web(n).map(|w| w.peer.from) else { return };
        failed(&mut self.webapp.fails, from, Instant::now());
        let msg = tr("Web app: a wrong password or code ({address})").replace("{address}", &from.to_string());
        self.web_note(Level::Warn, &msg);
        self.web_error(n, "wrong");
    }

    /// Off this thread: a try takes a while on purpose.
    fn web_password(&mut self, n: u64, text: &str) {
        if self.webapp.trying || self.web_wait(n) > 0 {
            return self.web_error(n, "wait");
        }
        let Some(secret) = Secret::of("password", text).filter(|_| text.len() <= 1024) else {
            return self.web_error(n, "bad_input");
        };
        if let Some(w) = self.web_mut(n) {
            w.code = None;
        }
        self.webapp.trying = true;
        let (dir, tx) = (self.lock_dir(), self.tx.clone());
        std::thread::spawn(move || {
            // (`lock::attempt` counts this PC's wrong tries, which can lock its user out and wipe the settings)
            let r = Vault::load(&dir).map_err(UnlockError::File).and_then(|v| v.open(&secret).map(|k| (v, k)));
            let _ = tx.send(Msg::Work(Box::new(move |c: &mut Controller| {
                c.webapp.trying = false;
                if c.web_app_state() != "on" || !c.is_web(n) {
                    return;
                }
                match r {
                    // (the lock was changed while it was tried)
                    Ok((v, _)) if lock_mark(&v) != c.webapp.lock_was => c.web_error(n, "wrong"),
                    Ok((v, keys)) => c.web_opened(n, &v, keys),
                    Err(UnlockError::File(_)) => c.web_error(n, "file"),
                    Err(_) => c.web_failed(n),
                }
            })));
        });
    }

    fn web_opened(&mut self, n: u64, vault: &Vault, keys: Keys) {
        let Some(w) = self.web_mut(n) else { return };
        // (to sign in, the code is always asked where there is one, whatever this PC asks)
        let asked = if w.session.is_some() { vault.otp_needed(&keys, true) } else { !vault.otp.is_empty() };
        if asked || vault.otp_needed(&keys, false) {
            w.code = Some((keys, Instant::now()));
            let lock = self.web_lock(n, self.web(n).is_some_and(|w| w.session.is_none()));
            return self.web_tell(n, json!({"ev": "lock_otp", "lock": lock}));
        }
        self.web_allowed(n, vault.may_change(&keys));
    }

    fn web_code(&mut self, n: u64, text: &str) {
        if self.web_wait(n) > 0 {
            return self.web_error(n, "wait");
        }
        let Some((keys, since)) = self.web_mut(n).and_then(|w| w.code.take()) else { return };
        let Ok(mut vault) = Vault::load(&self.lock_dir()) else { return self.web_error(n, "file") };
        if since.elapsed() > CODE_TIME {
            return self.web_cancel(n);
        }
        let Some(secret) = vault.otp_secret(&keys) else { return self.web_error(n, "otp_missing") };
        match routedock_core::totp::verify(&secret, text, lock::now(), vault.otp_last) {
            Some(step) => {
                // (a code is good once, here and on this PC)
                vault.otp_last = step;
                if vault.save(&self.lock_dir()).is_err() {
                    return self.web_error(n, "file");
                }
                self.web_allowed(n, vault.may_change(&keys));
            }
            None => {
                if let Some(w) = self.web_mut(n) {
                    w.code = Some((keys, since));
                }
                self.web_failed(n);
                let lock = self.web_lock(n, self.web(n).is_some_and(|w| w.session.is_none()));
                self.web_tell(n, json!({"ev": "lock_otp", "lock": lock}));
            }
        }
    }

    /// A browser gave up: what waited is not done.
    fn web_cancel(&mut self, n: u64) {
        let Some(w) = self.web_mut(n) else { return };
        w.code = None;
        let waited = !std::mem::take(&mut w.waiting).is_empty();
        if w.session.is_none() {
            self.web_locked(n);
        } else if waited {
            self.web_refused(n);
        }
    }

    /// The password (and code) was right: it is signed in, or what waited is done.
    fn web_allowed(&mut self, n: u64, may_change: bool) {
        let now = Instant::now();
        let grace = may_change.then(|| now + self.web_app_grace());
        let Some(w) = self.web(n) else { return };
        let (from, name, stranger) = (w.peer.from, w.peer.name.clone(), w.session.is_none());
        self.webapp.fails.remove(&from);
        if stranger {
            let token = routedock_core::util::random_hex(32);
            let key = hash(&token);
            let (id, at) = (routedock_core::util::random_hex(4), lock::now());
            let session = Session { id, from, name, at, since: now, used: now, grace, admin: None };
            let who = session.who();
            self.webapp.sessions.insert(key.clone(), session);
            let msg = tr("Web app: a browser signed in ({address})").replace("{address}", &who);
            self.web_note(Level::Info, &msg);
            self.web_tell(n, json!({"ev": "web_session", "session": token}));
            return self.web_app_enter(n, key);
        }
        if !may_change {
            let page = self.web(n).is_some_and(|w| w.waiting.iter().any(|v| v["cmd"] == "lock_settings_open"));
            let msg = json!({"ev": "lock_confirm", "admin": true, "page": page, "lock": self.web_lock(n, false)});
            self.web_tell(n, msg);
            return self.web_error(n, "admin_needed");
        }
        let separate = self.lock.admin_separate;
        let Some(s) = self.web_session(n) else { return };
        (s.used, s.grace) = (now, grace);
        let waited = self.web_mut(n).map(|w| std::mem::take(&mut w.waiting)).unwrap_or_default();
        if separate
            && waited.iter().any(|v| v["cmd"] == "lock_settings_open")
            && let Some(s) = self.web_session(n)
        {
            s.admin = Some(now);
            let msg = tr("Web app: a browser opened the settings ({address})").replace("{address}", &s.who());
            self.web_note(Level::Info, &msg);
        }
        self.web_tell(n, json!({"ev": "lock", "lock": self.web_lock(n, false)}));
        for v in &waited {
            self.web_do(n, v);
        }
    }

    /// The settings page of this PC's window: "web_app" {on}, "web_app_instead" (of the dashboard), a new address,
    /// everybody signed out.
    pub(super) fn web_app_set(&mut self, n: u64, cmd: &str, v: &Value) {
        match cmd {
            "web_app" | "web_app_instead" => {
                if v["on"] == json!(false) && cmd == "web_app" {
                    self.glob.insert("web_app".into(), json!("off"));
                } else if let Err(e) = self.web_app_can(cmd == "web_app_instead") {
                    self.send_to(n, &json!({"ev": "error", "message": e}));
                    return self.send_settings();
                } else {
                    if cmd == "web_app_instead" {
                        self.glob.insert("web_ui".into(), json!(false));
                    }
                    self.glob.insert("web_app".into(), json!("on"));
                }
                self.glob_saved();
                let on = self.web_app_state() == "on";
                self.web_note(Level::Setting, &tr(if on { "Web app turned on" } else { "Web app turned off" }));
            }
            "web_app_rotate" => {
                self.glob.insert("web_app_secret".into(), json!(""));
                self.web_note(Level::Setting, &tr("Web app: a new address was made; the old one no longer works"));
            }
            "web_app_sign_out" => match v["id"].as_str() {
                Some(id) => {
                    let key = self.webapp.sessions.iter().find(|(_, s)| s.id == id).map(|(k, _)| k.clone());
                    key.into_iter().for_each(|k| self.web_app_sign_out(&k));
                }
                None => self.web_app_sign_out_all(),
            },
            _ => return,
        }
        self.apply_webui();
        self.send_settings();
    }

    /// Why it cannot be turned on now.
    fn web_app_can(&self, instead: bool) -> Result<(), String> {
        let port = self.web_app_port();
        if let Some(what) = self.web_app_lacks() {
            return Err(web_app_needs(what));
        }
        if !instead && self.webui.as_ref().is_some_and(|s| s.port == port) {
            return Err(tr("The web dashboard is using that port"));
        }
        self.web_app_port_free(port, self.glob["web_app_remote"] == json!(true))
    }

    pub(super) fn web_app_port_free(&self, port: u16, others: bool) -> Result<(), String> {
        let ours = self.webapp.server.as_ref().is_some_and(|s| s.port == port)
            || self.webui.as_ref().is_some_and(|s| s.port == port);
        if let Some(card) = self.card_on_port(port) {
            let msg = tr("The card '{name}' uses port {port}");
            return Err(msg.replace("{name}", &card).replace("{port}", &port.to_string()));
        }
        if !ours && routedock_core::webapp::port_taken(port, others) {
            return Err(tr("Another program uses port {port}").replace("{port}", &port.to_string()));
        }
        Ok(())
    }

    fn web_app_browsers(&self) -> Vec<Value> {
        let mut all: Vec<&Session> = self.webapp.sessions.values().collect();
        all.sort_by_key(|s| s.since);
        let row = |s: &Session| {
            json!({"id": s.id, "name": s.name, "from": s.from.to_string(), "here": s.from.is_loopback(),
                "since": s.at})
        };
        all.into_iter().map(row).collect()
    }

    /// What this PC's settings page shows of it.
    pub(super) fn web_app_values(&self) -> Map<String, Value> {
        let lacks = self.web_app_lacks();
        let port = self.web_app_port();
        let busy = self.webapp.server.is_none() && self.webui.as_ref().is_some_and(|s| s.port == port);
        let note = match (self.web_app_state(), lacks) {
            ("stopped", None) => {
                tr("Stopped, as the app lock was turned off or had no password. Turn it on again to use it")
            }
            (_, Some(what)) => web_app_needs(what),
            _ => self.webapp.failed.clone(),
        };
        let on = self.web_app_state() == "on";
        let (url, far) = if on { (self.web_app_url(), self.web_app_url_far()) } else { Default::default() };
        let v = json!({
            "web_app": self.web_app_state(), "web_app_can": lacks.is_none(), "web_app_note": note,
            "web_app_url": url, "web_app_url_far": far, "web_app_dashboard": busy,
            "web_app_remote": self.glob["web_app_remote"], "web_app_cards_only": self.glob["web_app_cards_only"],
            "web_app_shut": self.webapp.shut,
            "web_app_browsers": self.web_app_browsers(),
            "web_app_port_own": self.glob["web_app_port_own"], "web_app_port": self.glob["web_app_port"],
        });
        v.as_object().cloned().unwrap_or_default()
    }
}

/// A wrong try: the next from there waits 1, 2, 4... seconds.
fn failed(all: &mut HashMap<IpAddr, (u32, Instant)>, from: IpAddr, now: Instant) {
    all.retain(|_, (_, next)| now.saturating_duration_since(*next) < TRIER_TIME);
    if all.len() >= TRIERS
        && !all.contains_key(&from)
        && let Some(oldest) = all.iter().min_by_key(|(_, (_, next))| *next).map(|(k, _)| *k)
    {
        all.remove(&oldest);
    }
    let (n, next) = all.entry(from).or_insert((0, now));
    *n = n.saturating_add(1);
    *next = now + Duration::from_secs(1u64.checked_shl(*n - 1).map_or(MOST_WAIT, |s| s.min(MOST_WAIT)));
}

/// What to call this PC from elsewhere, so that the certificate fits.
fn far_host(names: &[String], lan: &str) -> String {
    let near = |n: &str| n.eq_ignore_ascii_case("localhost") || n.parse::<IpAddr>().is_ok_and(|a| a.is_loopback());
    if names.iter().any(|n| n == lan) {
        return lan.to_string();
    }
    names.iter().find(|n| !n.starts_with("*.") && !near(n)).cloned().unwrap_or_else(|| lan.to_string())
}

impl Session {
    /// for the log
    fn who(&self) -> String {
        if self.name.is_empty() { self.from.to_string() } else { format!("{}, {}", self.from, self.name) }
    }
}

fn web_app_needs(what: &str) -> String {
    tr(match what {
        "lock" => "Turn on the app lock with a password first: it is what a browser signs in with",
        _ => "Add a password to the app lock first: it is what a browser signs in with",
    })
}

/// The built page, beside the program or in the app bundle's Resources. (native/ui/web/build.py; debug builds:
/// ROUTEDOCK_WEB names another folder)
fn web_folder() -> PathBuf {
    if let Some(dir) = routedock_core::webapp::test_site() {
        return dir;
    }
    #[cfg(debug_assertions)]
    if let Some(dir) = std::env::var_os("ROUTEDOCK_WEB") {
        return dir.into();
    }
    let exe = std::env::current_exe().unwrap_or_default();
    let dir = exe.parent().unwrap_or(std::path::Path::new(""));
    dir.join(if cfg!(target_os = "macos") { "../Resources/web" } else { "web" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_nobody_named_is_not_sent() {
        for ev in [
            "show_text",
            "show_qr",
            "save_file",
            "pick_programs",
            "snippets",
            "prefabs",
            "lock",
            "lock_phrase",
            "update",
            "web_acme",
            "file",
            "anything new",
        ] {
            assert!(shown(&json!({"ev": ev, "text": "x"}), true, true).is_none(), "{ev}");
        }
        // (what another window did)
        assert!(shown(&json!({"ev": "error", "message": "C:\\Users\\me"}), true, false).is_none());
    }

    #[test]
    fn settings_only_for_the_admin_and_never_all() {
        let v = json!({"ev": "settings", "settings": {"app_on": true, "data_dir": "C:\\x", "values": {
            "theme": 1, "timeout": 60, "web_ui_url": "http://secret", "sub_serve_url": "x", "log_dir": "C:\\x"}}});
        let about = json!({"ev": "about", "about": {"version": "1", "app_dir": "C:\\x", "engines": [["e", "C:\\x\\e.exe", "2"], ["f", null, null]]}});
        assert!(shown(&about, false, true).is_none());
        assert_eq!(
            shown(&about, true, true).unwrap()["about"],
            json!({"version": "1", "engines": [["e", "", "2"], ["f", null, null]]})
        );
        let plain = shown(&v, false, false).unwrap();
        assert_eq!(plain["settings"], json!({"app_on": true, "values": {"theme": 1}, "closed": true, "web": SETTINGS}));
        let admin = shown(&v, true, false).unwrap();
        assert_eq!(
            admin["settings"],
            json!({"app_on": true, "values": {"theme": 1, "timeout": 60}, "closed": false, "web": SETTINGS})
        );
    }

    #[test]
    fn a_program_goes_by_its_name_alone() {
        let v = json!({"ev": "connections", "list": [{"process": "C:\\Users\\me\\a.exe"}, {"process": "/home/me/b"}]});
        let list = shown(&v, false, false).unwrap()["list"].clone();
        assert_eq!(list, json!([{"process": "a.exe"}, {"process": "b"}]));
    }

    #[test]
    fn the_pc_block_is_found_wherever_it_is_named() {
        assert!(names_pc(&json!({"cmd": "connect", "from": "pc", "to": "a"})));
        assert!(names_pc(&json!({"cmd": "delete", "keys": ["a", "pc"]})));
        assert!(!names_pc(&json!({"cmd": "delete", "keys": ["pcx"]})));
    }

    #[test]
    fn its_port_is_the_usual_one_unless_changed() {
        let glob = |own: bool| json!({"web_app_port_own": own, "web_app_port": 9000}).as_object().cloned().unwrap();
        assert_eq!((port_in(&glob(false)), port_in(&glob(true))), (PORT, 9000));
    }

    #[test]
    fn a_path_is_told_from_an_address() {
        assert!(names_file("https://a/x.srs, C:\\lists\\a.srs") && names_file("/home/me/a"));
        assert!(!names_file("https://a/x.srs, HTTP://b/y") && !names_file("chrome.exe, game.exe"));
    }

    #[test]
    fn nothing_is_both_free_and_a_change() {
        assert!(FREE.iter().all(|c| !CHANGES.contains(c)));
        for c in [
            "ctl",
            "copy_client",
            "quit",
            "restart",
            "routines_save",
            "file_open",
            "update_install",
            "web_app",
            "web_ui_rotate",
            "bypass_enable",
            "startup",
            "open_window",
        ] {
            assert!(!FREE.contains(&c) && !CHANGES.contains(&c), "{c}");
        }
    }

    #[test]
    fn wrong_tries_hold_up_only_their_own_address() {
        let (mut all, now) = (HashMap::new(), Instant::now());
        let ip = |n: u32| IpAddr::from(std::net::Ipv4Addr::from(n));
        let waits: Vec<u64> = (0..9)
            .map(|_| {
                failed(&mut all, ip(1), now);
                (all[&ip(1)].1 - now).as_secs()
            })
            .collect();
        assert_eq!(waits, [1, 2, 4, 8, 16, 32, 60, 60, 60]);
        assert!(!all.contains_key(&ip(2)));
        for n in 2..3000 {
            failed(&mut all, ip(n), now);
        }
        // (the one that waits longest stays)
        assert!(all.len() <= TRIERS && all.contains_key(&ip(1)));
        failed(&mut all, ip(2), now + TRIER_TIME * 2);
        assert_eq!(all.len(), 1);
    }

    #[test]
    fn the_address_given_out_fits_the_certificate() {
        let host = |names: &[&str]| far_host(&names.iter().map(|n| n.to_string()).collect::<Vec<_>>(), "10.0.0.5");
        assert_eq!(host(&["localhost", "127.0.0.1", "10.0.0.5", "pc"]), "10.0.0.5");
        assert_eq!(host(&["*.a.example", "pc.a.example"]), "pc.a.example");
        assert_eq!(host(&["localhost", "*.a.example"]), "10.0.0.5");
    }
}
