//! The web app's side of the controller: when its server may run, and what each browser may see and do. A browser
//! signs in with a web account (`accounts`), which opens nothing on this PC. Everything to a browser goes through
//! `WebClient::send` and everything from it through `web_app_command`; what neither names is left out, and what the
//! account has no right to too.

mod accounts;
mod asks;
mod certs;
mod own;

use super::*;
use routedock_core::dashcert::{self, CertInfo, Pem};
use routedock_core::i18n;
use routedock_core::lock;
use routedock_core::pake;
use routedock_core::webaccount::{Accounts, Right};
use routedock_core::webapp::{Event, Peer, Server};
use routedock_core::webkey;
use std::net::IpAddr;

pub(super) use accounts::COMMANDS as ACCOUNT_CMDS;
pub(super) use asks::COMMANDS as ASK_CMDS;
pub(super) use certs::COMMANDS as CERT_CMDS;

pub(super) const PORT: u16 = 8892;
/// browsers that have not signed in: all of them, and at one address
const STRANGERS: usize = 32;
const STRANGERS_OF_ONE: usize = 8;
const STRANGER_TIME: Duration = Duration::from_secs(10 * 60);
/// a session ends then even if it is used, and after this long unused if the app lock says nothing
const SESSION: Duration = Duration::from_secs(12 * 3600);
const IDLE_MINUTES: u32 = 30;
/// between the two messages of a sign-in
const PROOF_TIME: Duration = Duration::from_secs(120);
const MOST_WAIT: u64 = 60;
const PORT_AGAIN: Duration = Duration::from_secs(5);
/// addresses whose wrong tries are remembered, and for how long
const TRIERS: usize = 1000;
const TRIER_TIME: Duration = Duration::from_secs(3600);
/// changes that wait for one confirmation
const WAITING: usize = 32;

/// What a browser that signed in may send at once, and the right it takes.
const FREE: [(&str, Right); 30] = [
    ("start", Right::Run),
    ("stop", Right::Run),
    ("toggle", Right::Run),
    ("stop_all", Right::Run),
    ("set_switch", Right::Run),
    ("set_flag", Right::Edit),
    ("select_member", Right::Run),
    ("home_power", Right::Run),
    ("latency", Right::Test),
    ("conn_test", Right::Test),
    ("conn_pings", Right::Test),
    ("speed_test", Right::Test),
    ("speed_settings", Right::Test),
    ("close_connections", Right::Conns),
    ("connections", Right::Conns),
    ("usage_series", Right::See),
    ("route_of", Right::See),
    ("rule_test", Right::Test),
    ("link_check", Right::Edit),
    ("move", Right::Edit),
    ("group_collapse", Right::Edit),
    ("edit_open", Right::Edit),
    ("edit_preview", Right::Edit),
    ("edit_close", Right::Edit),
    ("wizard_info", Right::Edit),
    // (nothing to do for them here, and the window sends them by itself)
    ("log_clear", Right::See),
    ("web_me", Right::See),
    ("web_me_out", Right::See),
    ("file_close", Right::See),
    ("bypass_refresh", Right::See),
];
const UNHEARD: [&str; 3] = ["log_clear", "file_close", "bypass_refresh"];

/// What it may send once the password is confirmed.
const CHANGES: [(&str, Right); 44] = [
    // (it may run programs here)
    ("routine_run", Right::Run),
    ("web_me_password", Right::See),
    ("web_me_code", Right::See),
    ("web_me_code_off", Right::See),
    ("web_me_key", Right::See),
    ("web_me_key_remove", Right::See),
    ("web_ask_answer", Right::Approve),
    ("profile_save", Right::Edit),
    ("profile_load", Right::Profile),
    ("profile_delete", Right::Edit),
    ("undo", Right::Edit),
    ("redo", Right::Edit),
    ("add", Right::Edit),
    ("connect", Right::Edit),
    ("disconnect", Right::Edit),
    ("lane_map", Right::Edit),
    ("line", Right::Edit),
    ("line_shape", Right::Edit),
    ("delete", Right::Edit),
    ("duplicate", Right::Edit),
    ("rename", Right::Edit),
    ("color", Right::Edit),
    ("fill", Right::Edit),
    ("note", Right::Edit),
    ("zone", Right::Edit),
    ("group", Right::Edit),
    ("ungroup", Right::Edit),
    ("group_delete", Right::Edit),
    ("group_color", Right::Edit),
    ("group_add", Right::Edit),
    ("group_remove", Right::Edit),
    ("group_port_add", Right::Edit),
    ("conn_method", Right::Edit),
    ("test_site_add", Right::Edit),
    ("test_site_remove", Right::Edit),
    ("speed_server_add", Right::Edit),
    ("speed_server_remove", Right::Edit),
    ("node_action", Right::Edit),
    ("edit_action", Right::Edit),
    ("edit_save", Right::Edit),
    ("wizard_make", Right::Edit),
    ("settings_save", Right::Settings),
    ("backup_now", Right::Settings),
    ("lock_settings_open", Right::Settings),
];

/// Tests: every command a browser may send, with its right.
pub fn commands() -> Vec<(&'static str, Right)> {
    FREE.iter().chain(&CHANGES).copied().collect()
}

fn right_of(list: &[(&str, Right)], cmd: &str) -> Option<Right> {
    list.iter().find(|(c, _)| *c == cmd).map(|(_, r)| *r)
}

/// The right that command `v` takes.
fn right_for(v: &Value) -> Option<Right> {
    match text(&v["cmd"]) {
        "node_action" => action_right(text(&v["action"])),
        cmd => right_of(&FREE, cmd).or(right_of(&CHANGES, cmd)),
    }
}

/// A block's menu: what runs, and what changes the board.
const RUNS: [&str; 7] = ["edit", "toggle", "restart", "latency", "speed", "exit_ip", "fill"];
const EDITS: [&str; 8] =
    ["duplicate", "delete", "disconnect", "cut", "wireless.repair", "relay.fold", "relay.open", "rename"];
const EDITS_OF: [&str; 4] = ["lane.add.", "lane.del.", "lane.mode.", "member."];

/// What is sent to a browser that signed in, and the right it takes; what is not here is not sent.
const SENT: [(&str, Right); 40] = [
    ("hello", Right::See),
    ("graph", Right::See),
    ("card", Right::See),
    ("stats", Right::See),
    ("log", Right::Log),
    ("profiles", Right::See),
    ("connections", Right::Conns),
    ("usage_series", Right::See),
    ("flow", Right::See),
    ("latency", Right::See),
    ("undo", Right::Edit),
    ("route", Right::See),
    ("rule_test", Right::Test),
    ("link_check", Right::Edit),
    ("info", Right::See),
    ("error", Right::See),
    ("warn", Right::See),
    ("notice", Right::See),
    ("language", Right::See),
    ("settings", Right::See),
    ("conn_sites", Right::See),
    ("conn_start", Right::Test),
    ("conn_result", Right::Test),
    ("conn_done", Right::Test),
    ("speed_info", Right::See),
    ("speed_start", Right::Test),
    ("speed_progress", Right::Test),
    ("speed_result", Right::Test),
    ("form", Right::Edit),
    ("form_errors", Right::Edit),
    ("form_saved", Right::Edit),
    ("form_gone", Right::Edit),
    ("wizard", Right::Edit),
    ("wizard_info", Right::Edit),
    ("about", Right::Settings),
    ("people", Right::See),
    ("pointer", Right::See),
    ("doing", Right::See),
    ("chat", Right::See),
    ("seen", Right::See),
];

/// Fields of the editor a browser does not have: files of this PC.
const FILES: [&str; 2] = ["tls_cert", "tls_key"];
/// Fields that may name files of this PC: such a one is only looked at.
const MAY_NAME_FILES: [&str; 3] = ["rule_list", "process_name", "tun_programs"];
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
const LOOKS: [&str; 8] =
    ["language", "theme", "theme_color", "canvas_minimap", "canvas_snap", "flow_fins", "log_font_size", "tech_terms"];

/// Settings the admin sees and changes in a browser. No folders, programs, addresses, passwords, nor anything of the
/// lock or the web app.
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
    /// what its key is to sign, once
    nonce: Option<String>,
    /// its key (`webkey::check`), once it has shown that it has it
    key: Option<String>,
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
    /// what its account may do
    rights: Vec<Right>,
    /// what it asked for and has not confirmed
    waiting: Vec<Message>,
    /// what it is in the middle of
    step: Step,
    /// that is kept under this for when its line breaks (`WebApp::held`)
    held: Option<String>,
    /// its system's version, the device's model and processor, as it says
    hints: [String; 3],
}

/// Signing in takes more than one message.
#[derive(Default)]
enum Step {
    #[default]
    None,
    /// the password's proof is to come; `account`: whose ("": nobody's)
    Proof { asked: pake::Asked, user: String, account: String, since: Instant },
    /// it signed in with a password somebody else chose: its own is to come, then it is in
    Renew { account: String },
    /// it asks for an account by this name: its password is to come
    Join { user: String },
    /// the password was right: the two-step code is to come
    Code { account: String, since: Instant },
    /// a two-step code is set up: the first one from the app is to come; `then`: it is in once it did
    NewCode { account: String, secret: Wiped, then: bool },
    /// a passkey is to sign this; `make`: a new one, by this name
    Key { challenge: Vec<u8>, make: Option<String>, since: Instant },
    /// signed in, it changes its password
    Own { account: String },
}

/// A step that waits for the user, who may be in another app for it: a phone breaks the page's line meanwhile.
struct Held {
    /// the browser's, and its session's: worth nothing to another
    key: String,
    session: Option<String>,
    step: Step,
    since: Instant,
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
        match self.session.as_ref().and_then(|_| shown(v, &self.rights, self.admin, own)) {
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
        self.peer.send(&Message::from(v))
    }

    /// The names of files stay, not where they are: a folder names this PC's user.
    fn unplaced(&self, said: &mut Value) {
        if let Some(s) = said.as_str().filter(|s| self.folders.iter().any(|f| s.contains(f.as_str()))) {
            *said = json!(self.folders.iter().fold(s.to_string(), |s, f| s.replace(f.as_str(), "\u{2026}")));
        }
    }
}

struct Session {
    /// the key of the browser it was given to: worth nothing without it
    key: String,
    /// (told to the settings page: neither its token nor made from it)
    id: String,
    /// whose it is
    account: String,
    user: String,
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
    /// nobody's: let in until then, under this name
    temp: Option<Instant>,
    called: String,
    /// no page of it has been open since then
    left: Option<Instant>,
}

#[derive(Default)]
pub(super) struct WebApp {
    server: Option<Server>,
    sessions: HashMap<String, Session>,
    /// by the SHA-256 of the token its tab has
    held: HashMap<String, Held>,
    pub(super) accounts: Accounts,
    asks: asks::Asks,
    /// devices whose certificate was said to run out
    certs_told: std::collections::HashSet<String>,
    /// passkeys alone may be used, and cannot
    stuck: bool,
    /// who asked for an account or a password and was not looked at in the asking window yet
    news: std::collections::HashSet<String>,
    /// wrong tries by address: how many in a row, and when the next may be
    fails: HashMap<IpAddr, (u32, Instant)>,
    /// wrong two-step codes by account: whoever tries them has the password, and may have any number of addresses
    codes: HashMap<String, (u32, Instant)>,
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
    /// the name other devices are told to open, when no DNS has it
    lost: Option<String>,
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

fn web_settings(v: &Value, rights: &[Right], admin: bool) -> Value {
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
    let of = &v["values"];
    let has = |k: &str, id: &Value| of[k].as_array().is_some_and(|a| a.contains(id));
    let routines = (of["routines"].as_array().into_iter().flatten()).map(|r| {
        json!({"id": r["id"], "name": r["name"], "active": has("routines_active", &r["id"]),
            "running": has("routines_running", &r["id"])})
    });
    if rights.contains(&Right::Run) {
        out["routine_names"] = json!(routines.collect::<Vec<_>>());
    }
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

fn action_right(action: &str) -> Option<Right> {
    Some(match action {
        "toggle" | "restart" => Right::Run,
        "latency" | "speed" | "exit_ip" => Right::Test,
        a if menu_allows(a) => Right::Edit,
        _ => return None,
    })
}

fn menu_allows(action: &str) -> bool {
    RUNS.contains(&action) || EDITS.contains(&action) || EDITS_OF.iter().any(|p| action.starts_with(p))
}

fn web_canvas(v: &Value, rights: &[Right]) -> Value {
    let may = |i: &Value| action_right(i["action"].as_str().unwrap_or("")).is_some_and(|r| rights.contains(&r));
    let mut out = v.clone();
    for n in out["nodes"].as_array_mut().into_iter().flatten() {
        for part in ["head", "sub"] {
            if let Some(items) = n["menu"][part].as_array_mut() {
                items.retain(may);
            }
        }
    }
    out
}

/// What of `v` a browser gets (None: nothing).
fn shown(v: &Value, rights: &[Right], admin: bool, acting: bool) -> Option<Value> {
    let ev = v["ev"].as_str().filter(|e| right_of(&SENT, e).is_some_and(|r| rights.contains(&r)))?;
    Some(match ev {
        "hello" | "graph" => {
            let mut out = pick(v, &PARTS);
            if v["settings"].is_object() {
                out["settings"] = web_settings(&v["settings"], rights, admin);
            }
            if admin && v["about"].is_object() {
                out["about"] = web_about(&v["about"]);
            }
            if v["canvas"].is_object() {
                out["canvas"] = web_canvas(&v["canvas"], rights);
            }
            // (blocks kept for later can hold servers; they are made and used on the PC)
            for k in ["snippets", "prefabs"] {
                if out["add_menu"][k].is_array() {
                    out["add_menu"][k] = json!([]);
                }
            }
            if !rights.contains(&Right::Log) && out["logs"].is_array() {
                out["logs"] = json!([]);
            }
            if ev == "hello" {
                out["web"] = json!({});
            }
            out
        }
        "settings" => json!({"ev": "settings", "settings": web_settings(&v["settings"], rights, admin)}),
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

    /// What is missing for it to run: the app lock, which seals the accounts.
    fn web_app_lacks(&self) -> Option<&'static str> {
        (!self.lock.enabled || !lock::enabled_in(&self.lock_dir())).then_some("lock")
    }

    /// The server as the settings say.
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
        if self.glob["web_app_secret"].as_str().unwrap_or("").is_empty() {
            self.glob.insert("web_app_secret".into(), json!(routedock_core::util::random_id()));
            self.glob_saved();
        }
        let secret = self.glob["web_app_secret"].as_str().unwrap_or("").to_string();
        let pem = self.web_app_cert();
        let cards_only = self.glob["web_app_cards_only"] == json!(true);
        // (nothing to show one over without HTTPS)
        let certs = self.web_certs_known().filter(|_| pem.is_some());
        let same = |s: &Server| {
            s.port == port
                && s.secret() == secret
                && s.open_to_others() == pem.is_some()
                && s.cards_only() == cards_only
                && s.asks_certs() == certs.is_some()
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
            match Server::start(port, &secret, &web_folder(), pem.as_ref(), cards_only, certs, on) {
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
        let (mut addresses, mut names, mut at) = (vec![], vec![], None);
        if far {
            let own = routedock_core::netinfo::interfaces().into_iter().map(|i| i.ip);
            let lan = routedock_core::wg::local_lan_ip();
            at = lan.parse::<IpAddr>().ok().filter(|a| !a.is_loopback());
            addresses =
                own.chain([lan]).filter_map(|ip| ip.parse::<IpAddr>().ok().filter(|a| !a.is_loopback())).collect();
            addresses.sort();
            addresses.dedup();
            let named = self.webapp.cert.iter().flat_map(|c| &c.names);
            names = named.filter(|n| *n != "localhost" && n.parse::<IpAddr>().is_err()).cloned().collect();
        }
        self.webapp.ways_failed = routedock_core::singbox::guard::set_web_app(port, &addresses, &names, at).is_err();
        self.web_app_name_look(far);
    }

    /// Looks up the name in the address for other devices, in the background. `cards`: they come through cards, which
    /// know it themselves.
    fn web_app_name_look(&mut self, cards: bool) {
        let open = self.webapp.server.as_ref().is_some_and(|s| s.open_to_others());
        let host = self.webapp.cert.as_ref().map(|c| far_host(&c.names, &routedock_core::wg::local_lan_ip()));
        let Some(name) = host.filter(|h| open && !cards && h.parse::<IpAddr>().is_err()) else {
            self.webapp.lost = None;
            return;
        };
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let found = std::net::ToSocketAddrs::to_socket_addrs(&(name.as_str(), 0));
            let found = found.is_ok_and(|mut all| all.any(|a| !a.ip().is_loopback()));
            let lost = (!found).then_some(name);
            let _ = tx.send(Msg::Work(Box::new(move |c: &mut Controller| {
                if c.webapp.lost != lost {
                    c.webapp.lost = lost;
                    c.send_settings();
                }
            })));
        });
    }

    /// Whether HTTP/3 is up for other devices (None: they are not taken).
    pub(super) fn web_app_h3(&self) -> Option<bool> {
        self.webapp.server.as_ref().filter(|s| s.open_to_others()).map(|s| s.h3_on())
    }

    /// The certificate for other devices (None: this PC only). When it cannot be read they are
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

    pub(super) fn webapp_server(&self) -> Option<&Server> {
        self.webapp.server.as_ref()
    }

    /// The address from the internet, while the router sends its port here.
    fn web_app_url_out(&self) -> String {
        let (Some(s), Some(ip)) = (&self.webapp.server, self.port_json()["ip"].as_str().map(String::from)) else {
            return String::new();
        };
        format!("https://{ip}:{}/{}/", s.port, s.secret())
    }

    /// The address for other devices: one the certificate is for.
    fn web_app_url_far(&self) -> String {
        let (Some(s), Some(cert)) = (self.webapp.server.as_ref().filter(|s| s.open_to_others()), &self.webapp.cert)
        else {
            return String::new();
        };
        let lan = routedock_core::wg::local_lan_ip();
        let host = far_host(&cert.names, &lan);
        // (an address is taken whatever the certificate says: a browser warns, but gets there)
        let host = if self.webapp.lost.as_ref() == Some(&host) { lan } else { host };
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
        if self.web_app_state() == "on" && lacks.is_some() {
            self.glob.insert("web_app".into(), json!("stopped"));
            self.glob_saved();
            self.web_note(Level::Warn, &tr("The web app stopped: the app lock was turned off"));
        }
        if self.web_app_state() == "stopped" {
            self.web_app_close_all();
            let title = tr("The web app is stopped");
            // (put back since: it still takes this PC to turn it on)
            let text = match lacks {
                Some(_) => tr(
                    "The app lock is off, so nobody can sign in. Turn on the app lock in RouteDock on the PC, then turn the web app on again.",
                ),
                None => tr("Turn the web app on again in RouteDock on the PC."),
            };
            if let Some(s) = &self.webapp.server {
                s.set_notice(Some((title, text)));
            }
        } else if !self.webapp.accounts.any() {
            self.web_app_close_all();
            let title = tr("Nobody can sign in yet");
            let text = tr("Make a web account in RouteDock on the PC: Settings > Remote access.");
            if let Some(s) = &self.webapp.server {
                s.set_notice(Some((title, text)));
            }
        } else if let Some(s) = &self.webapp.server {
            s.set_notice(None);
        }
        self.web_certs_look();
        // (a certificate that ran out, or another: nobody gets in by a password instead)
        let stuck = self.webapp.server.is_some()
            && self.web_app_state() == "on"
            && self.glob["web_app_passkeys"] == json!("only")
            && !self.web_passkeys_can();
        if stuck && !self.webapp.stuck {
            self.web_note(Level::Warn, &tr("Web app: nobody can sign in. Only passkeys are allowed, and they need a certificate that browsers trust"));
        }
        self.webapp.stuck = stuck;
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
        self.web_asks_tick();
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
                self.apply_webapp();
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
        let sessions = &self.webapp.sessions;
        self.webapp.held.retain(|_, h| match &h.session {
            Some(k) => sessions.contains_key(k),
            None => now - h.since < STRANGER_TIME,
        });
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
        let nonce = routedock_core::util::random_hex(32);
        let web = WebClient {
            peer,
            since: Instant::now(),
            nonce: Some(nonce.clone()),
            key: None,
            session: None,
            language: None,
            terms: None,
            folders: self.web_folders(),
            admin: false,
            acting: false,
            rights: vec![],
            waiting: vec![],
            step: Step::None,
            held: None,
            hints: Default::default(),
        };
        self.clients.insert(
            n,
            Client { line: Line::Web(Box::new(web)), ready: false, panel: false, ask: false, notice: false },
        );
        self.web_tell(n, json!({"ev": "web_nonce", "nonce": nonce}));
    }

    /// The browser's key, by what it signed; a second time it is not asked.
    fn web_key(&mut self, n: u64, v: &Value) {
        let Some(w) = self.web_mut(n) else { return };
        if let Some(nonce) = w.nonce.take() {
            let words = webkey::words(&nonce, &w.peer.origin);
            w.key = webkey::check(text(&v["key"]), text(&v["proof"]), &words);
        }
    }

    /// The lock as this browser is told: its own, which its account's password opens.
    fn web_lock(&self, n: u64, locked: bool) -> Value {
        let account = self.web_account(n);
        let mut lock = json!({"enabled": true, "locked": locked, "wait": self.web_wait(n), "sign_in": true,
            "user": account.map_or("", |a| &a.user), "slots": self.web_ways(n)});
        if locked {
            self.web_door_json(n, &mut lock);
        }
        lock
    }

    fn web_wait(&self, n: u64) -> u64 {
        let w = self.web(n);
        let of_code = w.and_then(|w| match &w.step {
            Step::Code { account, .. } => self.webapp.codes.get(account),
            _ => None,
        });
        let until =
            w.and_then(|w| self.webapp.fails.get(&w.peer.from)).into_iter().chain(of_code).map(|(_, t)| *t).max();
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

    /// The settings tab: "off" (no right to it: no tab), "locked", "open".
    fn web_admin(&self, n: u64) -> &'static str {
        match self.web(n) {
            _ if !self.web_may(n, Right::Settings) => "off",
            Some(w) if w.admin => "open",
            _ => "locked",
        }
    }

    /// The settings as every browser of session `key` may have them now.
    fn web_app_settings_to(&mut self, key: &str) {
        let open = self.webapp.sessions.get(key).is_some_and(|s| s.admin.is_some());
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
        let Some(s) = self.webapp.sessions.get(&key) else { return };
        let Some(rights) = self.web_rights_of(s) else { return };
        let (open, temp) = (s.admin.is_some(), s.temp.is_some());
        let admin = open && rights.contains(&Right::Settings);
        if let Some(c) = self.clients.get_mut(&n) {
            c.ready = true;
            if let Line::Web(w) = &mut c.line {
                w.session = Some(key);
                w.admin = admin;
                w.rights.clone_from(&rights);
                w.peer.known(true);
            }
        }
        let hello = self.window_hello(true);
        let hello = self.web_words(n).map_or_else(|| hello.clone(), |w| self.web_spoken(&w, &hello, Some(n)));
        let Some(w) = self.web(n) else { return };
        let Some(mut hello) = shown(&hello, &rights, admin, false) else { return };
        hello["web"] = json!({"admin": self.web_admin(n), "build": self.web_build(), "rights": rights, "temp": temp});
        hello["lock"] = self.web_lock(n, false);
        let _ = w.tell(hello);
        if rights.contains(&Right::Approve) {
            self.web_asks_to(n);
            self.web_missed_told(n);
        }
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
            self.person_gone(n);
            if let Some(c) = self.clients.get_mut(&n) {
                c.ready = false;
                if let Line::Web(w) = &mut c.line {
                    w.peer.known(false);
                    (w.session, w.admin, w.step, w.since) = (None, false, Step::None, Instant::now());
                    w.rights.clear();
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
        self.webapp.held.clear();
        // (one that is in the middle of signing in)
        for c in self.clients.values_mut() {
            if let Line::Web(w) = &mut c.line {
                w.step = Step::None;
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
        // (its page sends it at any press, also while it signs in: an answer would take it back to the start)
        if cmd == "web_touch" {
            if let Some(s) = self.web_session(n) {
                s.used = Instant::now();
            }
            return;
        }
        let signed_in = self.web(n).is_some_and(|w| w.session.is_some());
        if matches!(cmd, "hello" | "web_words") {
            self.web_speaks(n, v);
        }
        if cmd == "hello" {
            self.web_key(n, v);
            if let Some(w) = self.web_mut(n) {
                w.hints = ["system", "model", "cpu"]
                    .map(|k| routedock_core::webaccount::clean_line(text(&v["device"][k]), 60));
            }
        }
        // (a device that is not known does not get as far as a password)
        let known = signed_in || self.web_door(n).is_empty();
        let asks = matches!(cmd, "hello" | "web_words" | "web_ask" | "web_join" | "web_joined" | "lock_cancel");
        if !known && !asks {
            return self.web_locked(n);
        }
        match cmd {
            "hello" | "web_words" if !signed_in => return self.web_hello(n, text(&v["session"]), text(&v["step"])),
            "web_enter" => return self.web_enter(n, text(&v["user"]), text(&v["start"])),
            "web_prove" => return self.web_prove(n, text(&v["proof"])),
            "web_choose" => return self.web_choose(n, text(&v["start"])),
            "web_chosen" => return self.web_chosen(n, text(&v["record"])),
            "lock_otp" => return self.web_code(n, text(&v["text"])),
            "web_code_set" => return self.web_code_set(n, text(&v["text"])),
            "web_key_ask" => return self.web_key_ask(n),
            "web_key_proof" => return self.web_key_proof(n, v),
            "web_key_made" => return self.web_key_made(n, v),
            "lock_cancel" => return self.web_cancel(n),
            "web_ask" if !signed_in => return self.web_ask(n, text(&v["name"])),
            "web_join" if !signed_in => return self.web_join(n, text(&v["user"]), text(&v["start"])),
            "web_joined" if !signed_in => return self.web_joined(n, v),
            "web_forgot" if !signed_in => return self.web_forgot(n, text(&v["user"])),
            _ if !signed_in => return self.web_locked(n),
            "pointer" => return self.pointer(n, v),
            "doing" => return self.doing(n, v),
            "chat" => return self.chat(n, v),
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
        let right = right_for(v);
        let free = right_of(&FREE, cmd).is_some() || cmd == "node_action" && RUNS.contains(&action);
        let change = right_of(&CHANGES, cmd).is_some() && (cmd != "node_action" || menu_allows(action));
        if !(free || change) || names_pc(v) || matches!(cmd, "undo" | "redo") && self.undo_moves_pc(cmd == "redo") {
            // (what was drawn already is taken back)
            self.web_tell(n, json!({"ev": "error", "message": pc_only()}));
            return self.web_refused(n);
        }
        let temp = self.web_temp(n);
        if !temp && right.is_none_or(|r| !self.web_may(n, r)) {
            self.web_tell(n, json!({"ev": "error", "message": tr("Your account may not do this")}));
            return self.web_refused(n);
        }
        if self.web_held_off(n, v) {
            return;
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
        if let Some(right) = right.filter(|_| temp) {
            return self.web_temp_command(n, v, right);
        }
        let open = self.web(n).is_some_and(|w| w.admin);
        let only_open = matches!(cmd, "settings_save" | "backup_now");
        if only_open && !open {
            return self.web_refused(n);
        }
        // (the page sends only what it may set: anything else was not sent by it)
        let others = v["values"].as_object().into_iter().flatten().any(|(k, _)| !SETTINGS.contains(&k.as_str()));
        if cmd == "settings_save" && others {
            self.web_tell(n, json!({"ev": "error", "message": pc_only()}));
            return self.web_refused(n);
        }
        // (the settings page is always asked for, also right after another confirmation)
        let mine = change && cmd.starts_with("web_me_");
        let may = if cmd == "lock_settings_open" { open } else { free || !mine && self.web_grace(n) };
        if !may {
            let Some(w) = self.web_mut(n) else { return };
            if w.waiting.len() < WAITING {
                w.waiting.push(v.clone().into());
            }
            let page = cmd == "lock_settings_open";
            let msg = json!({"ev": "lock_confirm", "admin": false, "page": page, "lock": self.web_lock(n, false)});
            self.web_tell(n, msg);
            return;
        }
        self.web_do(n, v);
    }

    fn web_grace(&mut self, n: u64) -> bool {
        self.web_session(n).and_then(|s| s.grace).is_some_and(|t| Instant::now() < t)
    }

    /// What the PC goes by to hold somebody's changes off: the account, so that signing in again changes nothing.
    pub(super) fn holder(&self, n: u64) -> Option<String> {
        let key = self.web(n)?.session.as_ref()?;
        let s = self.webapp.sessions.get(key)?;
        Some(if s.temp.is_some() { format!("temp {}", s.id) } else { s.account.clone() })
    }

    /// What the others on the canvas call it ("": this PC's window).
    pub(super) fn web_name(&self, n: u64) -> String {
        let session = self.web(n).and_then(|w| self.webapp.sessions.get(w.session.as_ref()?));
        let name = self.web_account(n).map(|a| &a.name).filter(|name| !name.is_empty());
        name.or(session.map(|s| if s.temp.is_some() { &s.called } else { &s.user })).cloned().unwrap_or_default()
    }

    /// Whether `v` is not done as its changes are held off; it is told so.
    fn web_held_off(&mut self, n: u64, v: &Value) -> bool {
        if !self.is_held(n) || people::only_looks(text(&v["cmd"]), right_for(v)) {
            return false;
        }
        self.web_tell(n, json!({"ev": "error", "message": tr("The PC has locked your editing")}));
        self.web_refused(n);
        true
    }

    /// What browsers `all` were about to change is dropped with it.
    pub(super) fn web_hold_told(&mut self, all: &[u64], on: bool) {
        let said = tr(if on { "The PC has locked your editing" } else { "You can edit again" });
        for &n in all {
            if let Some(w) = self.web_mut(n) {
                w.waiting.clear();
            }
            self.web_tell(n, json!({"ev": "info", "message": said}));
        }
    }

    pub(super) fn web_put_out(&mut self, n: u64) {
        if let Some(key) = self.web(n).and_then(|w| w.session.clone()) {
            self.web_app_sign_out(&key);
            self.send_settings();
        }
    }

    /// Runs what was allowed.
    fn web_do(&mut self, n: u64, v: &Value) {
        // (held since it asked)
        if self.web_held_off(n, v) {
            return;
        }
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
            c if c.starts_with("web_me") => self.web_me(n, v),
            "web_ask_answer" => {
                if let Err(e) = self.web_ask_answer(text(&v["id"]), text(&v["answer"]), Some(n)) {
                    self.web_tell(n, json!({"ev": "error", "message": ask_error(e)}));
                }
            }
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

    fn web_hello(&mut self, n: u64, token: &str, step: &str) {
        let key = hash(token);
        if !token.is_empty()
            && let Some(s) = self.webapp.sessions.get(&key)
            && self.web(n).is_some_and(|w| w.key.as_ref() == Some(&s.key))
            && (s.temp.is_some() || self.web_door(n).is_empty())
            && s.used.elapsed() < self.web_app_idle()
            && s.since.elapsed() < SESSION
        {
            // (what it began was as somebody else)
            if let Some(w) = self.web_mut(n) {
                w.step = Step::None;
            }
            self.web_app_enter(n, key);
            // (its page still shows what it was at)
            return self.web_step_back(n, step);
        }
        if self.web_door(n).is_empty() {
            self.web_step_back(n, step);
        }
        let looks = pick(&self.settings_json()["values"], &["theme", "theme_color"]);
        let hello = json!({"ev": "hello", "language": self.glob["language"], "tech_terms": self.glob["tech_terms"],
            "settings": {"values": looks}, "web": {"admin": "off", "build": self.web_build()}, "lock": self.web_lock(n, true)});
        self.web_tell(n, hello);
        self.web_step_told(n);
    }

    fn web_build(&self) -> &str {
        self.webapp.server.as_ref().map_or("", Server::build)
    }

    /// The settings page of this PC's window: "web_app" {on}, a new address,
    /// everybody signed out.
    pub(super) fn web_app_set(&mut self, n: u64, cmd: &str, v: &Value) {
        match cmd {
            "web_app" => {
                if v["on"] == json!(false) {
                    self.glob.insert("web_app".into(), json!("off"));
                } else if let Err(e) = self.web_app_can() {
                    self.send_to(n, &json!({"ev": "error", "message": e}));
                    return self.send_settings();
                } else {
                    self.glob.insert("web_app".into(), json!("on"));
                }
                self.glob_saved();
                let on = self.web_app_state() == "on";
                self.web_note(Level::Setting, &tr(if on { "Web app turned on" } else { "Web app turned off" }));
            }
            // (the user was told that the dashboard is gone)
            "web_app_told" => {
                self.glob.insert("web_ui".into(), json!(false));
                self.glob_saved();
                return self.send_settings();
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
            "web_app_accounts" => return self.send_settings(),
            c if ACCOUNT_CMDS.contains(&c) => {
                if let Err(e) = self.web_account_set(c, v) {
                    self.send_to(n, &json!({"ev": "web_account_error", "code": e}));
                    return;
                }
                // (first: whoever is told may open the page at once)
                self.web_app_look();
                self.send_to(n, &json!({"ev": "web_account_done"}));
                return self.send_settings();
            }
            c if CERT_CMDS.contains(&c) => {
                let told = self.web_certs_set(c, v);
                let told = told.unwrap_or_else(|e| json!({"ev": "web_account_error", "code": "cert", "message": e}));
                self.send_to(n, &told);
                return self.send_settings();
            }
            c if ASK_CMDS.contains(&c) => {
                match self.web_asks_set(c, v) {
                    Ok(()) => self.send_to(n, &json!({"ev": "web_account_done"})),
                    Err(e) => {
                        self.send_to(n, &json!({"ev": "web_account_error", "code": e, "message": ask_error(e)}));
                    }
                }
                return self.send_settings();
            }
            _ => return,
        }
        self.apply_webapp();
        self.send_settings();
    }

    /// Why it cannot be turned on now.
    fn web_app_can(&self) -> Result<(), String> {
        let port = self.web_app_port();
        if let Some(what) = self.web_app_lacks() {
            return Err(web_app_needs(what));
        }
        self.web_app_port_free(port, self.glob["web_app_remote"] == json!(true))
    }

    pub(super) fn web_app_port_free(&self, port: u16, others: bool) -> Result<(), String> {
        let ours = self.webapp.server.as_ref().is_some_and(|s| s.port == port);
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
            json!({"id": s.id, "user": s.user, "name": s.name, "from": s.from.to_string(), "here": s.from.is_loopback(),
                "since": s.at, "temp": s.temp.is_some()})
        };
        all.into_iter().map(row).collect()
    }

    /// What this PC's settings page shows of it.
    pub(super) fn web_app_values(&self) -> Map<String, Value> {
        let lacks = self.web_app_lacks();
        let note = match (self.web_app_state(), lacks) {
            ("stopped", None) => tr("Stopped, as the app lock was turned off. Turn it on again to use it"),
            (_, Some(what)) => web_app_needs(what),
            _ => self.webapp.failed.clone(),
        };
        let on = self.web_app_state() == "on";
        let (url, far) = if on { (self.web_app_url(), self.web_app_url_far()) } else { Default::default() };
        let v = json!({
            "web_app_router": self.port_json(), "web_app_url_out": self.web_app_url_out(),
            "web_app": self.web_app_state(), "web_app_can": lacks.is_none(), "web_app_note": note,
            "web_app_url": url, "web_app_url_far": far,
            "web_app_remote": self.glob["web_app_remote"], "web_app_cards_only": self.glob["web_app_cards_only"],
            "web_app_shut": self.webapp.shut, "web_app_accounts": self.web_accounts_json(),
            "web_app_first": self.webapp.accounts.error.is_none() && !self.webapp.accounts.any(),
            "web_app_can_accounts": lacks.is_none(),
            "web_app_joins": self.web_joins_json(), "web_app_join": self.glob["web_app_join"],
            "web_app_join_day": self.glob["web_app_join_day"], "web_app_join_ends": self.web_join_ends(),
            "web_app_otp": self.glob["web_app_otp"], "web_app_passkeys": self.web_passkeys_index(),
            "web_app_passkeys_can": self.web_passkeys_can(), "web_app_passkeys_admin": self.web_passkeys_admin(),
            "web_app_devices": self.glob["web_app_devices"], "web_app_device_list": self.web_devices_json(),
            "web_app_temp": config::WEB_APP_TEMP.iter().position(|m| self.glob["web_app_temp"] == json!(m)).unwrap_or(1),
            "web_app_certs": self.glob["web_app_certs"], "web_app_cert_list": self.web_certs_json(),
            "web_app_asks": self.web_window_asks(),
            "web_app_browsers": self.web_app_browsers(),
            "web_app_port_own": self.glob["web_app_port_own"], "web_app_port": self.glob["web_app_port"],
        });
        v.as_object().cloned().unwrap_or_default()
    }
}

/// A wrong try: the next from there waits 1, 2, 4... seconds.
fn failed<K: Clone + Eq + std::hash::Hash>(all: &mut HashMap<K, (u32, Instant)>, from: K, now: Instant) {
    all.retain(|_, (_, next)| now.saturating_duration_since(*next) < TRIER_TIME);
    if all.len() >= TRIERS
        && !all.contains_key(&from)
        && let Some(oldest) = all.iter().min_by_key(|(_, (_, next))| *next).map(|(k, _)| k.clone())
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
        let all = [&self.user, &self.called, &self.from.to_string(), &self.name];
        all.into_iter().filter(|t| !t.is_empty()).cloned().collect::<Vec<_>>().join(", ")
    }
}

fn ask_error(code: &str) -> String {
    match code {
        "ask_gone" => tr("That request is no longer there"),
        _ => tr("That could not be done"),
    }
}

fn web_app_needs(_: &str) -> String {
    tr("Turn on the app lock first: it keeps the web accounts encrypted")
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

    const ALL: &[Right] = &[
        Right::See,
        Right::Log,
        Right::Conns,
        Right::Test,
        Right::Run,
        Right::Profile,
        Right::Edit,
        Right::Settings,
        Right::Approve,
    ];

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
            assert!(shown(&json!({"ev": ev, "text": "x"}), ALL, true, true).is_none(), "{ev}");
        }
        // (what another window did)
        assert!(shown(&json!({"ev": "error", "message": "C:\\Users\\me"}), ALL, true, false).is_none());
    }

    #[test]
    fn settings_only_for_the_admin_and_never_all() {
        let v = json!({"ev": "settings", "settings": {"app_on": true, "data_dir": "C:\\x", "values": {
            "theme": 1, "timeout": 60, "web_ui_url": "http://secret", "sub_serve_url": "x", "log_dir": "C:\\x",
            "routines": [{"id": "n", "name": "Night", "steps": [{"do": "program", "path": "C:\\x"}]}]}}});
        let about = json!({"ev": "about", "about": {"version": "1", "app_dir": "C:\\x", "engines": [["e", "C:\\x\\e.exe", "2"], ["f", null, null]]}});
        assert!(shown(&about, ALL, false, true).is_none());
        assert_eq!(
            shown(&about, ALL, true, true).unwrap()["about"],
            json!({"version": "1", "engines": [["e", "", "2"], ["f", null, null]]})
        );
        let plain = shown(&v, ALL, false, false).unwrap();
        assert_eq!(
            plain["settings"],
            json!({"app_on": true, "values": {"theme": 1}, "routine_names": plain["settings"]["routine_names"], "closed": true, "web": SETTINGS})
        );
        let names = plain["settings"]["routine_names"].clone();
        assert!(names[0]["name"] == "Night" && names[0]["steps"].is_null());
        let admin = shown(&v, ALL, true, false).unwrap();
        assert_eq!(
            admin["settings"],
            json!({"app_on": true, "values": {"theme": 1, "timeout": 60}, "routine_names": names, "closed": false, "web": SETTINGS})
        );
    }

    #[test]
    fn a_program_goes_by_its_name_alone() {
        let v = json!({"ev": "connections", "list": [{"process": "C:\\Users\\me\\a.exe"}, {"process": "/home/me/b"}]});
        let list = shown(&v, ALL, false, false).unwrap()["list"].clone();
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
        assert!(FREE.iter().all(|(c, _)| right_of(&CHANGES, c).is_none()));
        // (each entry of a block's menu takes a right)
        assert!(RUNS.iter().chain(&EDITS).all(|a| action_right(a).is_some()) && action_right("pc").is_none());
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
            assert!(right_of(&FREE, c).is_none() && right_of(&CHANGES, c).is_none(), "{c}");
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
