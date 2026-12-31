//! The web app as a browser meets it: signing in with an account, what its rights leave out, the settings, and
//! what is left when the app lock goes. The window's side is beside it, as each must not open the other.

use base64::Engine;
use routedock::{controller, ipc};
use routedock_core::webkey::TestKey;
use routedock_core::{pake, webaccount::Right, webkey};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

static SERIAL: Mutex<()> = Mutex::new(());

/// the passwords, others each time (CodeQL takes a fixed one for a real one)
static USER: LazyLock<String> = LazyLock::new(|| routedock_core::util::random_hex(8));
static ADMIN: LazyLock<String> = LazyLock::new(|| routedock_core::util::random_hex(8));
/// what must never reach a browser
const SECRETS: [&str; 7] = [
    "card-pass-7731",
    "server-pass-9914",
    "sub-secret-5520",
    "dash-secret-6637",
    "3b1f6c52-77aa-4c3e-9d10-aa55aa55aa55",
    "plugin-pass-4418",
    "sub-token-2296",
];

/// what MINA may do, and BOSS besides
const WORKS: [&str; 6] = ["log", "conns", "test", "run", "profile", "edit"];
const ALL: [&str; 8] = ["log", "conns", "test", "run", "profile", "edit", "settings", "approve"];

type News = Receiver<Value>;

struct App {
    h: controller::Handle,
    home: PathBuf,
    w: TcpStream,
    rx: News,
    port: u16,
    settings: Value,
    _turn: std::sync::MutexGuard<'static, ()>,
}

fn reader(s: &TcpStream, f: impl FnOnce(TcpStream, std::sync::mpsc::Sender<Value>) + Send + 'static) -> News {
    let (tx, rx) = channel();
    let r = routedock_core::net::clone_stream(s).unwrap();
    std::thread::spawn(move || f(r, tx));
    rx
}

fn expect(rx: &News, mut f: impl FnMut(&Value) -> bool) -> Option<Value> {
    let until = Instant::now() + Duration::from_secs(10);
    while let Some(left) = until.checked_duration_since(Instant::now()) {
        match rx.recv_timeout(left) {
            Ok(v) if f(&v) => return Some(v),
            Ok(_) => {}
            Err(_) => return None,
        }
    }
    None
}

fn is(ev: &'static str) -> impl Fn(&Value) -> bool {
    move |v| v["ev"] == ev
}

impl App {
    fn start(name: &str) -> App {
        let turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let base = format!(r"Software\RouteDockTest\web{}", std::process::id());
        routedock_core::platform::set_test_keys(&format!(r"{base}\Run"), &format!(r"{base}\Inet"));
        let home = std::env::temp_dir().join(format!("routedock-webapp-{name}-{}", std::process::id()));
        routedock_core::platform::set_test_dir(&home.join("login"));
        let _ = std::fs::remove_dir_all(&home);
        let site = home.join("web");
        for dir in ["fonts", "lang"] {
            std::fs::create_dir_all(site.join(dir)).unwrap();
        }
        std::fs::write(site.join("index.html.gz"), packed(b"<script type=\"module\">1</script>")).unwrap();
        routedock_core::webapp::set_test_site(&site);
        // (its own key file: on macOS the keychain asks before another program reads the key, and nobody answers)
        // SAFETY: the tests of this file take turns, and the core that reads it is not started yet
        unsafe { std::env::set_var("ROUTEDOCK_HOME", &home) };
        let port = routedock_core::util::free_port().unwrap();
        let card = routedock_core::util::free_port().unwrap();
        let settings = json!({
            "version": 3,
            "global": {"language": "en", "singbox_path": home.join("missing.exe").display().to_string(),
                "sub_serve_secret": SECRETS[2], "web_ui_acme_cf_token": SECRETS[3],
                "web_app_port_own": true, "web_app_port": port, "timeout": 60},
            "graph": {
                "inbounds": [{"id": "a1", "name": "card", "inbound": {"type": "http", "host": "127.0.0.1",
                    "port": card, "auth_enabled": true, "username": "u", "password": SECRETS[0],
                    "tls_key": "C:\\Users\\me\\AppData\\key.pem"}, "target": "s"}],
                "outbounds": [{"id": "s", "name": "Up", "outbound": {"type": "socks5", "host": "192.0.2.1",
                    "port": 1080, "auth_enabled": true, "username": "u", "password": SECRETS[1]}},
                    {"id": "v", "name": "Vless", "outbound": {"type": "vless", "host": "192.0.2.2", "port": 443,
                        "uuid": SECRETS[4]}},
                    {"id": "p", "name": "Plug", "outbound": {"type": "shadowsocks", "host": "192.0.2.3", "port": 443,
                        "ss_method": "aes-256-gcm", "ss_password": SECRETS[1], "ss_plugin": "obfs-local",
                        "ss_plugin_opts": format!("obfs=http;password={}", SECRETS[5])}},
                    {"id": "h", "name": "Ssh", "outbound": {"type": "ssh", "host": "192.0.2.4", "port": 22,
                        "username": "u", "password": SECRETS[1]}},
                    {"id": "sub", "name": "Sub", "outbound": {"type": "subscription",
                        "sub_url": format!("https://127.0.0.1:9/{}", SECRETS[6])}}],
                "routers": [{"id": "r", "name": "Rules", "default": "s", "rules": [{"id": "r1", "name": "List",
                    "target": "s", "match": {"rule_list": ["C:\\Users\\me\\AppData\\work.srs"],
                        "process_name": ["C:\\Users\\me\\AppData\\game.exe"]}}]}],
            },
        });
        let path = home.join("config.json");
        std::fs::write(&path, settings.to_string()).unwrap();
        routedock_core::singbox::guard::set_run_dir(home.join("run"));
        let h = controller::spawn(path).unwrap();
        let mut w = TcpStream::connect(("127.0.0.1", h.port)).unwrap();
        ipc::send(&mut w, &json!({"cmd": "hello", "token": h.token})).unwrap();
        let rx = reader(&w, |r, tx| ipc::messages(r).for_each(|v| drop(tx.send(Value::clone(&v)))));
        let settings = expect(&rx, is("hello")).unwrap()["settings"]["values"].clone();
        App { h, home, w, rx, port, settings, _turn: turn }
    }

    fn pc(&mut self, v: Value) {
        ipc::send(&mut self.w, &v).unwrap();
    }

    #[track_caller]
    fn pc_expect(&self, f: impl Fn(&Value) -> bool) -> Value {
        expect(&self.rx, f).expect("the window was not told")
    }

    /// The lock with USER's password; every change asks.
    fn lock(&mut self) {
        let policy = json!({"lock_on_open": false, "idle_minutes": 0, "lock_on_os_lock": false, "grace_minutes": 0,
            "wipe_after": 3, "autostart": "prompt"});
        self.pc(json!({"cmd": "lock_setup", "kind": "password", "text": *USER, "words": 12, "policy": policy}));
        self.pc_expect(is("lock_phrase"));
    }

    /// `v`, confirmed with `password`.
    #[track_caller]
    fn confirmed(&mut self, v: Value, password: &str) {
        self.pc(v);
        self.pc_expect(is("lock_confirm"));
        self.pc(json!({"cmd": "lock_unlock", "kind": "password", "text": password}));
    }

    /// An account whose password is this PC user's word (USER) with its name.
    fn account(&mut self, user: &str, rights: &[&str]) {
        let v = json!({"cmd": "web_app_account_add", "user": user, "text": pass(user), "rights": rights});
        self.confirmed(v, &USER);
        self.pc_expect(is("web_account_done"));
    }

    /// The settings as they are now, not as they were told before.
    fn values(&mut self) -> Value {
        std::thread::sleep(Duration::from_millis(100));
        while self.rx.try_recv().is_ok() {}
        self.pc(json!({"cmd": "web_app_accounts"}));
        self.pc_expect(|v| v["settings"]["values"]["web_app_accounts"].is_array())["settings"]["values"].clone()
    }

    /// Every account, as the settings page has them.
    fn accounts(&mut self) -> Vec<Value> {
        self.values()["web_app_accounts"].as_array().unwrap().clone()
    }

    /// The web app on, with MINA's account and BOSS's: its address.
    fn web_on(&mut self) -> String {
        self.account("mina", &WORKS);
        self.account("boss", &ALL);
        self.web_again(&USER)
    }

    fn web_again(&mut self, password: &str) -> String {
        self.confirmed(json!({"cmd": "web_app", "on": true}), password);
        let told = self.pc_expect(|v| v["settings"]["values"]["web_app_url"].as_str().is_some_and(|u| !u.is_empty()));
        told["settings"]["values"]["web_app_url"].as_str().unwrap().to_string()
    }

    /// The lock file's count of wrong tries.
    fn fails(&self) -> u32 {
        routedock_core::lock::Vault::load(&self.home).unwrap().fails
    }

    /// Quits and starts again on the same settings, as after an update.
    fn again(mut self) -> App {
        self.h.quit(Duration::from_secs(10));
        self.h = controller::spawn(self.home.join("config.json")).unwrap();
        self.w = TcpStream::connect(("127.0.0.1", self.h.port)).unwrap();
        self.pc(json!({"cmd": "hello", "token": self.h.token}));
        self.rx = reader(&self.w, |r, tx| ipc::messages(r).for_each(|v| drop(tx.send(Value::clone(&v)))));
        self.pc_expect(is("hello"));
        self
    }

    /// What the PC's own editor holds in field `key` of block `id`.
    fn field(&mut self, id: &str, key: &str) -> Value {
        self.pc(json!({"cmd": "edit_open", "id": id}));
        let form = self.pc_expect(|v| v["ev"] == "form" && v["id"] == *id);
        self.pc(json!({"cmd": "edit_close"}));
        field(&form, key)["value"].clone()
    }

    fn end(self) {
        self.h.quit(Duration::from_secs(10));
        let _ = std::fs::remove_dir_all(&self.home);
    }
}

/// gzip with nothing packed: one stored block.
fn packed(text: &[u8]) -> Vec<u8> {
    let mut crc = !0u32;
    for b in text {
        crc ^= u32::from(*b);
        for _ in 0..8 {
            crc = if crc & 1 == 1 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    let n = text.len() as u16;
    let mut out = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 255, 1];
    out.extend(n.to_le_bytes());
    out.extend((!n).to_le_bytes());
    out.extend(text);
    out.extend((!crc).to_le_bytes());
    out.extend(u32::from(n).to_le_bytes());
    out
}

/// The password of `user` in this run. Passwords are made up here, never written out: code scanning takes each one that
/// is for a leaked one.
fn pass(user: &str) -> String {
    static ALL: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Mutex::default);
    ALL.lock().unwrap().entry(user.into()).or_insert_with(|| routedock_core::util::random_hex(8)).clone()
}

fn get(url: &str) -> String {
    let (host, path) = url.strip_prefix("http://").unwrap().split_once('/').unwrap();
    let mut s = TcpStream::connect(host).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    write!(s, "GET /{path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n").unwrap();
    let mut out = vec![];
    let _ = s.read_to_end(&mut out);
    String::from_utf8_lossy(&out).into_owned()
}

/// A browser's WebSocket.
struct Browser {
    s: TcpStream,
    rx: News,
    /// everything it was ever sent
    all: Arc<Mutex<String>>,
    key: TestKey,
    /// what this connection's key is to sign
    words: String,
    user: String,
    /// an answer that `password` read and the test is to see
    left: std::cell::RefCell<Option<Value>>,
}

impl Browser {
    fn open(url: &str) -> Browser {
        Self::with(url, TestKey::new())
    }

    /// Another connection of the browser that has `key`.
    fn with(url: &str, key: TestKey) -> Browser {
        let (host, path) = url.strip_prefix("http://").unwrap().split_once('/').unwrap();
        Self::at(TcpStream::connect(host).unwrap(), &format!("http://{host}"), path, key)
    }

    /// At `origin`, wherever `s` goes.
    fn at(mut s: TcpStream, origin: &str, path: &str, key: TestKey) -> Browser {
        let mine = key;
        let host = origin.split_once("://").unwrap().1;
        let key = base64::engine::general_purpose::STANDARD.encode([7u8; 16]);
        write!(
            s,
            "GET /{path}ws HTTP/1.1\r\nHost: {host}\r\nOrigin: {origin}\r\nConnection: Upgrade\r\nUpgrade: \
             websocket\r\nUser-Agent: X (X11; Linux x86_64) Firefox/145.0\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: {key}\r\n\r\n"
        )
        .unwrap();
        let mut head = vec![];
        while !head.ends_with(b"\r\n\r\n") {
            let mut b = [0];
            s.read_exact(&mut b).unwrap();
            head.push(b[0]);
        }
        assert!(head.starts_with(b"HTTP/1.1 101"), "{}", String::from_utf8_lossy(&head));
        let all = Arc::new(Mutex::new(String::new()));
        let keep = all.clone();
        let rx = reader(&s, move |mut r, tx| {
            loop {
                let mut h = [0u8; 2];
                if r.read_exact(&mut h).is_err() {
                    return;
                }
                let long = match h[1] & 127 {
                    126 => 2,
                    127 => 8,
                    _ => 0,
                };
                let mut n = [0u8; 8];
                r.read_exact(&mut n[8 - long..]).unwrap();
                let n = if long == 0 { usize::from(h[1] & 127) } else { u64::from_be_bytes(n) as usize };
                let mut text = vec![0; n];
                if r.read_exact(&mut text).is_err() {
                    return;
                }
                if h[0] & 15 == 1 {
                    let text = String::from_utf8(text).unwrap();
                    keep.lock().unwrap().push_str(&text);
                    let _ = tx.send(serde_json::from_str(&text).unwrap());
                }
            }
        });
        let nonce = expect(&rx, is("web_nonce")).unwrap()["nonce"].as_str().unwrap().to_string();
        Browser {
            s,
            rx,
            all,
            key: mine,
            words: webkey::words(&nonce, origin),
            user: "mina".into(),
            left: Default::default(),
        }
    }

    fn send(&mut self, mut v: Value) {
        if v["cmd"] == "hello" && v["key"].is_null() {
            (v["key"], v["proof"]) = (json!(self.key.public()), json!(self.key.sign(&self.words)));
        }
        let text = v.to_string();
        let mut out = vec![0x81, 0x80 | 126];
        out.extend((text.len() as u16).to_be_bytes());
        // (masked with zeros)
        out.extend([0; 4]);
        out.extend(text.bytes());
        self.s.write_all(&out).unwrap();
    }

    #[track_caller]
    fn expect(&self, mut f: impl FnMut(&Value) -> bool) -> Value {
        if let Some(v) = self.left.take().filter(|v| f(v)) {
            return v;
        }
        expect(&self.rx, f).expect("the browser was not told")
    }

    /// As the page does it: the password itself is never sent.
    fn password(&mut self, text: &str) {
        let (state, start) = pake::enter(&self.user, text).unwrap();
        self.send(json!({"cmd": "web_enter", "user": self.user, "start": start}));
        let said = self.expect(|v| v["ev"] == "web_answer" || v["ev"] == "lock_error");
        if said["ev"] == "lock_error" {
            self.left.replace(Some(said));
            return;
        }
        let proof = state.prove(said["answer"].as_str().unwrap()).unwrap_or_default();
        self.send(json!({"cmd": "web_prove", "proof": proof}));
    }

    fn own_password(&mut self) {
        self.password(&pass(&self.user.clone()));
    }

    /// Signed in: its token and what it was told.
    #[track_caller]
    fn sign_in(&mut self, user: &str) -> (String, Value) {
        self.user = user.into();
        self.send(json!({"cmd": "hello", "session": ""}));
        self.expect(is("hello"));
        self.own_password();
        let token = self.expect(is("web_session"))["session"].as_str().unwrap().to_string();
        (token, self.expect(is("hello")))
    }

    /// `v` is not done, and this says why it is not (an "error", or the lock's own refusal).
    #[track_caller]
    fn refused(&mut self, v: Value) {
        self.send(v.clone());
        let said = expect(&self.rx, |e| e["ev"] == "lock_refused" || e["ev"] == "lock_confirm");
        let said = said.unwrap_or_else(|| panic!("no answer to {v}"));
        assert_eq!(said["ev"], "lock_refused", "{v}");
        self.expect(is("settings"));
    }

    fn told_no_secret(&self) {
        let all = self.all.lock().unwrap();
        for s in SECRETS {
            assert!(!all.contains(s), "{s} reached the browser");
        }
        for folder in ["routedock-webapp-", "AppData", "singbox_path"] {
            assert!(!all.contains(folder), "{folder} reached the browser");
        }
    }
}

#[test]
fn a_browser_signs_in_and_does_only_what_it_may() {
    let mut app = App::start("in");
    // without a lock it does not go on
    app.pc(json!({"cmd": "web_app", "on": true}));
    app.pc_expect(is("error"));
    assert!(TcpStream::connect(("127.0.0.1", app.port)).is_err());

    app.lock();
    let url = app.web_on();
    assert!(get(&url).contains("200 OK"));

    // before a password: the lock and the look, whatever it sends
    let mut b = Browser::open(&url);
    b.send(json!({"cmd": "hello", "session": "made up"}));
    let hello = b.expect(is("hello"));
    assert!(hello["lock"]["locked"] == true && hello["cards"].is_null() && hello["canvas"].is_null());
    assert_eq!(hello["lock"]["slots"].as_array().unwrap().len(), 1);
    for v in [
        json!({"cmd": "start", "id": "a1"}),
        json!({"cmd": "connections"}),
        json!({"cmd": "lock_settings_open"}),
        json!({"cmd": "lock_disable", "kind": "password", "text": *USER}),
        json!({"cmd": "ctl", "args": ["status"]}),
    ] {
        b.send(v.clone());
        assert_eq!(b.expect(|_| true)["ev"], "lock", "{v}");
    }
    // wrong ones are counted here alone (three on this PC would wipe the settings)
    b.password(&pass("wrong"));
    assert_eq!(b.expect(is("lock_error"))["code"], "wrong_user");
    b.own_password();
    assert_eq!(b.expect(is("lock_error"))["code"], "wait");
    std::thread::sleep(Duration::from_millis(1100));
    b.password(&pass("wrong again"));
    assert_eq!(b.expect(is("lock_error"))["code"], "wrong_user");
    assert_eq!(app.fails(), 0);
    std::thread::sleep(Duration::from_millis(2100));
    let (token, hello) = b.sign_in("mina");
    assert_eq!(hello["cards"][0]["name"], "card");
    assert_eq!((&hello["web"]["admin"], &hello["settings"]["values"]["timeout"]), (&json!("off"), &Value::Null));

    // only on the PC
    for v in [
        json!({"cmd": "copy_client", "id": "a1"}),
        json!({"cmd": "wizard_make", "use": "pc", "port": 7890, "exit": {"kind": "direct"}}),
        json!({"cmd": "node_action", "key": "a1", "action": "copy"}),
        json!({"cmd": "node_action", "key": "a1", "action": "pc"}),
        json!({"cmd": "connect", "from": "pc", "to": "a1"}),
        json!({"cmd": "ctl", "args": ["stop"]}),
        json!({"cmd": "web_app", "on": false}),
        json!({"cmd": "web_app_rotate"}),
        json!({"cmd": "lock_policy", "policy": {}}),
        json!({"cmd": "lock_disable", "kind": "password", "text": *USER}),
        json!({"cmd": "routines_save", "routines": []}),
        json!({"cmd": "settings_save", "values": {"timeout": 5}}),
        json!({"cmd": "backup_now", "what": "settings"}),
        json!({"cmd": "lock_settings_open"}),
        json!({"cmd": "quit"}),
        json!({"cmd": "never heard of"}),
    ] {
        b.refused(v);
    }

    // a change waits for the password, each time, and for this browser alone
    let mut other = Browser::open(&url);
    other.sign_in("mina");
    b.send(json!({"cmd": "rename", "key": "a1", "name": "renamed"}));
    b.expect(is("lock_confirm"));
    other.own_password();
    other.expect(is("lock"));
    assert!(!b.all.lock().unwrap().contains("renamed"));
    b.own_password();
    b.expect(|v| v["ev"] == "graph" && v["cards"][0]["name"] == "renamed");
    b.send(json!({"cmd": "rename", "key": "a1", "name": "again"}));
    b.expect(is("lock_confirm"));
    b.send(json!({"cmd": "lock_cancel"}));
    b.expect(is("lock_refused"));

    // the page loaded again is still signed in; signed out, its token is worth nothing
    // (only where it was given: to another browser, or with a signature of before, it is nothing)
    let mut thief = Browser::open(&url);
    thief.send(json!({"cmd": "hello", "session": token}));
    assert_eq!(thief.expect(is("hello"))["lock"]["locked"], true);
    let (public, old) = (b.key.public(), b.key.sign(&b.words));
    let mut thief = Browser::open(&url);
    thief.send(json!({"cmd": "hello", "session": token, "key": public, "proof": old}));
    assert_eq!(thief.expect(is("hello"))["lock"]["locked"], true);
    thief.own_password();
    assert_eq!(thief.expect(is("lock_error"))["code"], "no_key");
    let key = std::mem::replace(&mut b.key, TestKey::new());
    let mut again = Browser::with(&url, key);
    again.send(json!({"cmd": "hello", "session": token}));
    assert_eq!(again.expect(is("hello"))["lock"]["locked"], false);
    again.send(json!({"cmd": "lock_now"}));
    assert_eq!(again.expect(is("lock"))["lock"]["locked"], true);
    b.expect(|v| v["ev"] == "lock" && v["lock"]["locked"] == true);
    again.send(json!({"cmd": "hello", "session": token}));
    assert_eq!(again.expect(is("hello"))["lock"]["locked"], true);
    // (the window and the other browser are as they were)
    app.pc(json!({"cmd": "lock_state"}));
    assert_eq!(app.pc_expect(is("lock"))["lock"]["locked"], false);
    other.send(json!({"cmd": "connections"}));
    other.expect(is("connections"));

    for b in [&b, &other, &again] {
        b.told_no_secret();
    }
    app.end();
}

#[test]
fn a_browser_has_words_of_its_own() {
    let mut app = App::start("words");
    app.lock();
    let url = app.web_on();
    let mut b = Browser::open(&url);
    b.send(json!({"cmd": "hello", "session": "", "language": "ko", "tech_terms": false}));
    b.expect(is("hello"));
    b.own_password();
    b.expect(is("web_session"));
    let hello = b.expect(is("hello"));
    let mut plain = Browser::open(&url);
    let (_, english) = plain.sign_in("mina");
    let said = |text: &str| routedock_core::i18n::in_words("ko", false, || routedock_core::i18n::tr(text));
    let theme = |v: &Value| v["settings"]["themes"][1].clone();
    assert_eq!((theme(&hello), theme(&english)), (json!(said("Light")), json!("Light")));
    assert_ne!(hello["add_menu"], english["add_menu"]);
    assert_ne!(hello["canvas"], english["canvas"]);

    // the board after a change, a form, a refusal and the log: each in its own
    b.send(json!({"cmd": "rename", "key": "a1", "name": "renamed"}));
    b.expect(is("lock_confirm"));
    b.own_password();
    let renamed = |v: &Value| v["ev"] == "graph" && v["cards"][0]["name"] == "renamed";
    let state = |v: Value| v["canvas"]["pc_status"][1].clone();
    let (own, here, pc) = (state(b.expect(renamed)), state(plain.expect(renamed)), state(app.pc_expect(renamed)));
    assert!(own != here && here == pc, "{own} {here} {pc}");
    b.send(json!({"cmd": "quit"}));
    assert_eq!(b.expect(is("error"))["message"], said("This can only be done in RouteDock on the PC"));
    plain.send(json!({"cmd": "quit"}));
    assert_eq!(plain.expect(is("error"))["message"], "This can only be done in RouteDock on the PC");
    let form = |b: &mut Browser| {
        b.send(json!({"cmd": "edit_open", "id": "a1"}));
        b.expect(is("form"))["fields"].clone()
    };
    assert_ne!(form(&mut b), form(&mut plain));

    // while it is asked for a password too: another tab chose
    let mut waiting = Browser::open(&url);
    waiting.send(json!({"cmd": "hello"}));
    waiting.expect(is("hello"));
    waiting.send(json!({"cmd": "web_words", "language": "de"}));
    assert_eq!(waiting.expect(is("hello"))["lock"]["locked"], true);

    // others while it is open; one that is not ours is this PC's again
    let menu = |b: &Browser| b.expect(is("hello"))["add_menu"].clone();
    b.send(json!({"cmd": "web_words", "language": "de", "tech_terms": true}));
    let german = menu(&b);
    assert!(german != hello["add_menu"] && german != english["add_menu"]);
    b.send(json!({"cmd": "web_words", "language": "../x"}));
    assert_eq!(menu(&b), english["add_menu"]);
    app.end();
}

fn field<'a>(form: &'a Value, key: &str) -> &'a Value {
    form["fields"].as_array().unwrap().iter().find(|f| f["key"] == key).unwrap_or(&Value::Null)
}

#[test]
fn the_editor_keeps_what_is_secret_on_the_pc() {
    let mut app = App::start("edit");
    app.lock();
    let url = app.web_on();
    let mut b = Browser::open(&url);
    b.sign_in("mina");
    let open = |b: &mut Browser, id: &str| {
        b.send(json!({"cmd": "edit_open", "id": id}));
        b.expect(|v| v["ev"] == "form" && v["id"] == *id)
    };

    // a password: only that there is one
    for (id, key) in [
        ("a1", "inbound.password"),
        ("s", "outbound.password"),
        ("v", "outbound.uuid"),
        ("p", "outbound.ss_plugin_opts"),
        ("p", "outbound.ss_password"),
        ("sub", "outbound.sub_url"),
    ] {
        let form = open(&mut b, id);
        let f = field(&form, key);
        assert_eq!((&f["kind"], &f["value"], &f["saved"]), (&json!("secret"), &json!(""), &json!(true)), "{key}");
    }
    // files of the PC: none, or their names to look at
    let form = open(&mut b, "a1");
    assert!(field(&form, "inbound.tls_key").is_null() && field(&form, "ui.browse.inbound.tls_key").is_null());
    let form = open(&mut b, "r");
    let list = field(&form, "rules.0.match.rule_list");
    assert_eq!((&list["kind"], &list["value"]), (&json!("info"), &json!("work.srs")), "{form}");
    assert_eq!(field(&form, "rules.0.match.process_name")["value"], "game.exe");

    // saved with nothing typed for it, the password stays; what the form does not have is not taken
    open(&mut b, "a1");
    let values = json!({"name": "from afar", "inbound.password": "", "inbound.tls_key": "C:/x.pem", "id": "b2"});
    b.send(json!({"cmd": "edit_save", "id": "a1", "values": values}));
    b.expect(is("lock_confirm"));
    b.own_password();
    b.expect(is("form_saved"));
    assert_eq!(app.field("a1", "name"), "from afar");
    assert_eq!(app.field("a1", "inbound.password"), SECRETS[0]);
    assert!(app.field("a1", "inbound.tls_key").as_str().unwrap().ends_with("key.pem"));
    // a new one takes its place
    let new = routedock_core::util::random_hex(8);
    open(&mut b, "a1");
    b.send(json!({"cmd": "edit_preview", "id": "a1", "values": {"inbound.password": new}}));
    assert_eq!(b.expect(is("form"))["dirty"], true);
    b.send(json!({"cmd": "edit_save", "id": "a1", "values": {}}));
    b.expect(is("lock_confirm"));
    b.own_password();
    b.expect(is("form_saved"));
    assert_eq!(app.field("a1", "inbound.password"), new);
    assert!(!b.all.lock().unwrap().contains(&new));

    // a path in place of a key or an address is not taken, nor a button the form does not have
    for (id, key, value) in [
        ("h", "outbound.ssh_private_key", "C:/id_rsa"),
        ("a1", "", "wgdev.conf.0"),
        ("a1", "", "ui.browse.inbound.tls_key"),
    ] {
        open(&mut b, id);
        let (values, action) = if key.is_empty() { (json!({}), value) } else { (json!({key: value}), "probe") };
        b.send(json!({"cmd": "edit_action", "id": id, "action": action, "values": values}));
        b.expect(is("form_errors"));
        b.expect(is("lock_refused"));
    }
    // an answer that comes later is for it too, without the address
    open(&mut b, "sub");
    b.send(json!({"cmd": "edit_action", "id": "sub", "action": "sub.update", "values": {}}));
    b.expect(is("lock_confirm"));
    b.own_password();
    assert_eq!(b.expect(is("notice"))["ok"], false);

    // signed out, its draft is gone
    open(&mut b, "a1");
    b.send(json!({"cmd": "lock_now"}));
    b.expect(is("lock"));
    std::thread::sleep(Duration::from_millis(1100));
    b.own_password();
    b.expect(is("hello"));
    b.send(json!({"cmd": "edit_save", "id": "a1", "values": {"name": "no"}}));
    b.expect(is("form_gone"));
    b.told_no_secret();
    app.end();
}

#[test]
fn a_browser_makes_a_card() {
    let mut app = App::start("make");
    app.lock();
    let url = app.web_on();
    let mut b = Browser::open(&url);
    b.sign_in("mina");
    b.send(json!({"cmd": "wizard_info"}));
    let info = b.expect(is("wizard_info"));
    assert_eq!((&info["pc_can"], &info["exits"][0][1]), (&json!(false), &json!("Up")));
    let spec =
        json!({"cmd": "wizard_make", "use": "app", "name": "pc", "port": info["port"], "exit": {"kind": "direct"}});
    b.send(spec);
    b.expect(is("lock_confirm"));
    b.own_password();
    assert_eq!(b.expect(is("wizard"))["address"]["name"], "pc");
    // one added on the board opens its editor
    b.send(json!({"cmd": "add", "what": "router", "x": 0, "y": 0}));
    b.expect(is("lock_confirm"));
    b.own_password();
    assert_eq!(b.expect(is("form"))["kind"], "router");
    b.told_no_secret();
    app.end();
}

#[test]
fn the_pc_sees_who_is_signed_in_and_signs_one_out() {
    let mut app = App::start("who");
    app.lock();
    let url = app.web_on();
    let (mut a, mut b) = (Browser::open(&url), Browser::open(&url));
    a.sign_in("mina");
    b.sign_in("mina");
    let all = |v: &Value| v["settings"]["values"]["web_app_browsers"].as_array().cloned().unwrap_or_default();
    let two = all(&app.pc_expect(|v| all(v).len() == 2));
    assert_eq!((&two[0]["here"], &two[0]["name"]), (&json!(true), &json!("Firefox · Linux")));
    app.confirmed(json!({"cmd": "web_app_sign_out", "id": two[0]["id"]}), &USER);
    let line = |v: &Value| v["entries"][0]["message"].as_str().unwrap_or("").to_string();
    let out = app.pc_expect(|v| v["ev"] == "log" && line(v).contains("signed out"));
    assert!(out["entries"][0]["id"] == "web" && line(&out).contains("127.0.0.1, Firefox · Linux"), "{out}");
    assert_eq!(all(&app.pc_expect(|v| all(v).len() == 1))[0]["id"], two[1]["id"]);
    a.expect(|v| v["ev"] == "web_session" && v["session"] == "");
    b.send(json!({"cmd": "connections"}));
    b.expect(is("connections"));
    app.end();
}

#[test]
fn lock_now_signs_the_browsers_out_too_when_asked_to() {
    let mut app = App::start("lockweb");
    app.lock();
    let url = app.web_on();
    let mut b = Browser::open(&url);
    b.sign_in("mina");
    app.pc(json!({"cmd": "lock_state"}));
    let mut policy = app.pc_expect(is("lock"))["lock"]["policy"].clone();
    assert!(policy["lock_web"].is_null(), "off by itself");

    app.pc(json!({"cmd": "lock_now"}));
    app.pc_expect(|v| v["ev"] == "lock" && v["lock"]["locked"] == true);
    b.send(json!({"cmd": "connections"}));
    b.expect(is("connections"));
    app.pc(json!({"cmd": "lock_unlock", "kind": "password", "text": *USER}));
    app.pc_expect(|v| v["ev"] == "lock" && v["lock"]["locked"] == false);

    policy["lock_web"] = json!(true);
    app.confirmed(json!({"cmd": "lock_policy", "policy": policy}), &USER);
    app.pc_expect(|v| v["ev"] == "lock" && v["lock"]["policy"]["lock_web"] == true);
    app.pc(json!({"cmd": "lock_now"}));
    b.expect(|v| v["ev"] == "web_session" && v["session"] == "");
    app.end();
}

/// What a block's own menu offers in a browser.
fn menu_of<'a>(hello: &'a Value, key: &str) -> Vec<&'a str> {
    let node = hello["canvas"]["nodes"].as_array().unwrap().iter().find(|n| n["key"] == *key).unwrap();
    node["menu"]["head"].as_array().unwrap().iter().filter_map(|i| i["action"].as_str()).collect()
}

#[test]
fn a_browser_runs_a_routine_and_restarts_a_card() {
    let mut app = App::start("routine");
    app.lock();
    let r = json!({"id": "n", "name": "Night",
        "steps": [{"do": "profile", "name": "none there"}]});
    app.confirmed(json!({"cmd": "routines_save", "routines": [r]}), &USER);
    app.pc_expect(|v| v["settings"]["values"]["routines"][0]["name"] == "Night");
    let url = app.web_on();
    app.account("looker", &["see"]);

    let mut b = Browser::open(&url);
    let (_, hello) = b.sign_in("mina");
    let names = &hello["settings"]["routine_names"];
    assert_eq!((&names[0]["id"], &names[0]["name"], &names[1]), (&json!("n"), &json!("Night"), &Value::Null));
    assert!(names[0]["steps"].is_null());
    let menu = menu_of(&hello, "a1");
    assert!(menu.contains(&"edit") && menu.contains(&"toggle") && !menu.contains(&"copy"), "{menu:?}");
    // (it may run programs on the PC: confirmed each time)
    b.send(json!({"cmd": "routine_run", "id": "n"}));
    b.expect(is("lock_confirm"));
    b.own_password();
    app.pc_expect(|v| v["entries"][0]["message"].as_str().is_some_and(|m| m.contains("Night")));

    let mut l = Browser::open(&url);
    let (_, hello) = l.sign_in("looker");
    assert!(hello["settings"]["routine_names"].is_null());
    assert!(menu_of(&hello, "a1").is_empty());
    l.refused(json!({"cmd": "routine_run", "id": "n"}));
    l.refused(json!({"cmd": "node_action", "key": "a1", "action": "restart"}));
    app.end();
}

#[test]
fn a_port_in_use_at_the_start_is_taken_once_it_is_free() {
    let mut app = App::start("busy");
    app.lock();
    let url = app.web_on();
    app.h.quit(Duration::from_secs(10));
    let held = std::net::TcpListener::bind(("127.0.0.1", app.port)).unwrap();
    let mut app = app.again();
    app.pc(json!({"cmd": "lock_unlock", "kind": "password", "text": *USER}));
    let note = |v: &Value| v["settings"]["values"]["web_app_note"].as_str().unwrap_or("").to_string();
    app.pc_expect(|v| note(v).contains("could not start"));
    drop(held);
    app.pc_expect(|v| v["settings"]["values"]["web_app_url"] == *url);
    assert!(get(&url).contains("200 OK"));
    let mut b = Browser::open(&url);
    b.send(json!({"cmd": "hello"}));
    assert!(b.expect(is("hello"))["web"]["build"].as_str().is_some_and(|b| b.starts_with("'sha256-")));
    app.end();
}

#[test]
fn the_settings_open_for_who_may_and_only_when_asked() {
    let mut app = App::start("admin");
    app.lock();
    let url = app.web_on();
    // (the PC's own admin lock has nothing to do with it)
    app.confirmed(json!({"cmd": "lock_admin", "on": true, "kind": "password", "text": *ADMIN}), &USER);
    app.pc_expect(|v| v["lock"]["admin_separate"] == true);

    // the PC's window: open for whoever turned it on, locked with the rest, and not opened by a user's password
    app.pc(json!({"cmd": "lock_now"}));
    let closed = app.pc_expect(|v| v["ev"] == "settings" && v["settings"]["closed"] == true);
    let values = closed["settings"]["values"].as_object().unwrap();
    assert!(values.contains_key("theme") && !values.contains_key("timeout") && !values.contains_key("web_app_url"));
    app.pc(json!({"cmd": "lock_unlock", "kind": "password", "text": *USER}));
    app.pc_expect(|v| v["ev"] == "lock" && v["lock"]["locked"] == false);
    app.pc(json!({"cmd": "settings_save", "values": {"timeout": 5}}));
    app.pc_expect(is("lock_refused"));
    app.confirmed(json!({"cmd": "lock_settings_open"}), &USER);
    assert_eq!(app.pc_expect(is("lock_error"))["code"], "admin_needed");
    app.pc(json!({"cmd": "lock_unlock", "kind": "password", "text": *ADMIN}));
    let open = app.pc_expect(|v| v["ev"] == "settings" && v["settings"]["closed"].is_null());
    assert_eq!(open["settings"]["values"]["timeout"], 60);

    // a browser: that the window is open opens nothing in it
    let mut b = Browser::open(&url);
    let (_, hello) = b.sign_in("boss");
    assert_eq!((&hello["web"]["admin"], &hello["settings"]["closed"]), (&json!("locked"), &json!(true)));
    assert!(hello["settings"]["values"]["timeout"].is_null() && hello["about"].is_null());
    b.refused(json!({"cmd": "settings_save", "values": {"timeout": 5}}));
    b.send(json!({"cmd": "lock_settings_open"}));
    assert_eq!(b.expect(is("lock_confirm"))["page"], true);
    // (another's password confirms nothing here, whatever name is sent with it)
    b.password(&pass("mina"));
    assert_eq!(b.expect(is("lock_error"))["code"], "wrong_user");
    std::thread::sleep(Duration::from_millis(1100));
    b.own_password();
    let open = b.expect(|v| v["ev"] == "settings" && v["settings"]["closed"] == false);
    assert_eq!(open["settings"]["values"]["timeout"], 60);
    // one with anything it may not set is not taken at all
    for (key, value) in [
        ("sub_serve", json!(true)),
        ("web_app_port", json!(1)),
        ("web_app_accounts", json!([])),
        ("log_dir", json!("C:/x")),
        ("run_as_admin", json!(true)),
        ("settings_backup_plain", json!(true)),
        ("singbox_latest", json!(true)),
        ("language", json!(1)),
    ] {
        b.refused(json!({"cmd": "settings_save", "values": {"timeout": 76, key: value}}));
    }
    b.send(json!({"cmd": "settings_save", "values": {"timeout": 77, "check_updates": false}}));
    b.expect(is("lock_confirm"));
    b.own_password();
    b.expect(|v| v["ev"] == "settings" && v["settings"]["values"]["timeout"] == 77);
    let pc = app.pc_expect(|v| v["ev"] == "settings" && v["settings"]["values"]["timeout"] == 77);
    let now = &pc["settings"]["values"];
    assert_eq!((&now["sub_serve"], &now["web_app_port"]), (&json!(false), &json!(app.port)));
    assert_eq!((&now["log_dir"], &now["run_as_admin"]), (&json!(""), &json!(false)));
    assert_eq!((&now["language"], &now["check_updates"]), (&json!(0), &json!(false)));
    // a backup now, where this PC keeps them
    b.send(json!({"cmd": "backup_now", "what": "settings"}));
    b.expect(is("lock_confirm"));
    b.own_password();
    b.expect(|v| v["settings"]["settings_backup_last"].as_str().is_some_and(|t| !t.is_empty()));
    b.told_no_secret();
    app.end();
}

#[test]
fn an_account_does_what_its_rights_say_and_no_more() {
    let mut app = App::start("rights");
    app.lock();
    let url = app.web_on();
    app.account("guest", &[]);
    let mut b = Browser::open(&url);
    let (_, hello) = b.sign_in("guest");
    assert_eq!(hello["cards"][0]["name"], "card");
    assert_eq!((&hello["logs"], &hello["web"]["rights"]), (&json!([]), &json!(["see"])));
    for (cmd, _) in controller::web_commands().iter().filter(|(_, r)| *r != Right::See) {
        b.refused(json!({"cmd": cmd, "id": "a1", "key": "a1", "action": "edit"}));
    }
    for action in ["toggle", "latency", "speed", "exit_ip", "fill", "duplicate", "member.x", "lane.add.a"] {
        b.refused(json!({"cmd": "node_action", "key": "a1", "action": action}));
    }
    // nobody's accounts are a browser's business
    let mut boss = Browser::open(&url);
    boss.sign_in("boss");
    for cmd in ["web_app_account_add", "web_app_account_edit", "web_app_account_password", "web_app_account_remove"] {
        boss.refused(json!({"cmd": cmd, "user": "evil", "text": *ADMIN, "rights": ALL}));
    }
    assert!(!boss.all.lock().unwrap().contains("web_app_accounts"));

    // another right, at once
    let id = |app: &mut App, user: &str| app.accounts().iter().find(|a| a["user"] == *user).unwrap()["id"].clone();
    let guest = id(&mut app, "guest");
    let edit =
        |on: bool| json!({"cmd": "web_app_account_edit", "id": guest, "name": "G", "rights": ["conns"], "on": on});
    app.confirmed(edit(true), &USER);
    assert_eq!(b.expect(is("hello"))["web"]["rights"], json!(["see", "conns"]));
    b.send(json!({"cmd": "connections"}));
    b.expect(is("connections"));
    b.refused(json!({"cmd": "start", "id": "a1"}));
    // off: out, and not in again
    app.confirmed(edit(false), &USER);
    b.expect(|v| v["ev"] == "web_session" && v["session"] == "");
    b.own_password();
    assert_eq!(b.expect(is("lock_error"))["code"], "wrong_user");
    // (its log had its name)
    app.pc_expect(|v| v["entries"][0]["message"].as_str().is_some_and(|m| m.contains("guest, 127.0.0.1")));
    app.end();
}

#[test]
fn a_name_is_not_given_away_nor_does_an_account_open_the_pc() {
    let mut app = App::start("names");
    app.lock();
    let url = app.web_on();
    let mut said = vec![];
    for user in ["mina", "nobody", "../x"] {
        let mut b = Browser::open(&url);
        b.send(json!({"cmd": "hello"}));
        b.expect(is("hello"));
        b.user = user.into();
        let (_, start) = pake::enter(user, &pass("a guess")).unwrap();
        b.send(json!({"cmd": "web_enter", "user": user, "start": start}));
        let answer = b.expect(is("web_answer"))["answer"].as_str().unwrap().len();
        // (left there it was a try all the same)
        b.send(json!({"cmd": "web_enter", "user": user, "start": start}));
        let wait = b.expect(is("lock_error"))["code"].clone();
        std::thread::sleep(Duration::from_millis(4100));
        b.password(&pass("a guess"));
        let mut no = b.expect(is("lock_error"));
        no["lock"]["wait"].take();
        no["wait"].take();
        said.push((answer, wait, no));
        std::thread::sleep(Duration::from_millis(100));
        // (its address starts anew)
        let mut own = Browser::open(&url);
        std::thread::sleep(Duration::from_millis(2100));
        own.sign_in("boss");
    }
    assert!(said.iter().all(|s| *s == said[0]), "{said:?}");
    // what signs in there does not open this PC
    app.pc(json!({"cmd": "lock_now"}));
    app.pc_expect(|v| v["ev"] == "lock" && v["lock"]["locked"] == true);
    app.pc(json!({"cmd": "lock_unlock", "kind": "password", "text": pass("boss")}));
    assert_eq!(app.pc_expect(is("lock_error"))["code"], "wrong");
    // nor the other way round
    let mut b = Browser::open(&url);
    b.send(json!({"cmd": "hello"}));
    b.user = "boss".into();
    b.password(&USER);
    assert_eq!(b.expect(is("lock_error"))["code"], "wrong_user");
    app.end();
}

#[test]
fn a_password_somebody_else_chose_is_changed_first() {
    let mut app = App::start("renew");
    app.lock();
    let url = app.web_on();
    let id = app.accounts()[0]["id"].clone();
    let mut old = Browser::open(&url);
    old.sign_in("mina");
    let given = routedock_core::util::random_hex(6);
    app.confirmed(json!({"cmd": "web_app_account_password", "id": id, "text": given, "renew": true}), &USER);
    old.expect(|v| v["ev"] == "web_session" && v["session"] == "");

    let mut b = Browser::open(&url);
    b.send(json!({"cmd": "hello"}));
    b.expect(is("hello"));
    b.password(&given);
    b.expect(is("lock_new"));
    // (not in yet)
    b.send(json!({"cmd": "connections"}));
    b.expect(is("lock"));
    let own = routedock_core::util::random_hex(6);
    let (state, start) = pake::choose("mina", &own).unwrap();
    b.send(json!({"cmd": "web_choose", "start": start}));
    let offer = b.expect(is("web_offer"));
    let record = state.finish(offer["answer"].as_str().unwrap()).unwrap();
    b.send(json!({"cmd": "web_chosen", "record": record}));
    b.expect(is("web_session"));
    assert_eq!(b.expect(is("hello"))["lock"]["user"], "mina");
    let mut again = Browser::open(&url);
    again.send(json!({"cmd": "hello"}));
    again.password(&own);
    again.expect(is("web_session"));
    assert!([&b, &again].iter().all(|b| !b.all.lock().unwrap().contains(&own)));
    app.end();
}

#[test]
fn without_an_account_only_a_notice_is_shown() {
    let mut app = App::start("noone");
    app.lock();
    let url = app.web_again(&USER);
    assert!(get(&url).contains("Nobody can sign in yet"));
    app.pc(json!({"cmd": "web_app_accounts"}));
    app.pc_expect(|v| v["settings"]["values"]["web_app_first"] == true);
    app.account("mina", &WORKS);
    assert!(get(&url).contains("200 OK"));
    let mut b = Browser::open(&url);
    b.sign_in("mina");
    let id = app.accounts()[0]["id"].clone();
    app.confirmed(json!({"cmd": "web_app_account_remove", "id": id}), &USER);
    b.expect(is("web_closed"));
    assert!(get(&url).contains("Nobody can sign in yet"));
    // (what is in the file is for this PC alone)
    assert!(!std::fs::read_to_string(app.home.join("web-accounts.json")).unwrap().contains("mina"));
    app.end();
}

/// Whoever opens the next window need not be the admin.
#[test]
fn the_settings_lock_again_with_the_window() {
    let mut app = App::start("reopen");
    app.lock();
    app.confirmed(json!({"cmd": "lock_admin", "on": true, "kind": "password", "text": *ADMIN}), &USER);
    app.pc_expect(|v| v["lock"]["admin_separate"] == true);
    let open = |app: &App| {
        let mut w = TcpStream::connect(("127.0.0.1", app.h.port)).unwrap();
        ipc::send(&mut w, &json!({"cmd": "hello", "token": app.h.token})).unwrap();
        let rx = reader(&w, |r, tx| ipc::messages(r).for_each(|v| drop(tx.send(Value::clone(&v)))));
        let hello = expect(&rx, is("hello")).unwrap();
        (w, hello["settings"]["closed"] == true)
    };
    // (open for whoever turned it on, in a second window too)
    let (second, closed) = open(&app);
    assert!(!closed);
    for w in [&app.w, &second] {
        w.shutdown(std::net::Shutdown::Both).unwrap();
    }
    std::thread::sleep(Duration::from_millis(500));
    let (_third, closed) = open(&app);
    assert!(closed);
    app.end();
}

#[test]
fn without_the_lock_only_a_notice_is_left() {
    let mut app = App::start("off");
    app.lock();
    let url = app.web_on();
    let mut b = Browser::open(&url);
    let (token, _) = b.sign_in("mina");
    app.pc(json!({"cmd": "lock_disable", "kind": "password", "text": *USER}));
    app.pc_expect(|v| v["ev"] == "settings" && v["settings"]["values"]["web_app"] == "stopped");
    b.expect(is("web_closed"));
    let page = get(&url);
    assert!(page.contains("The web app is stopped") && !page.contains("<script"), "{page}");
    let (host, path) = url.strip_prefix("http://").unwrap().split_once('/').unwrap();
    let mut s = TcpStream::connect(host).unwrap();
    write!(s, "GET /{path}ws HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\n\r\n").unwrap();
    let mut said = [0; 12];
    s.read_exact(&mut said).unwrap();
    assert_eq!(&said, b"HTTP/1.1 403");

    // (after a restart too)
    let mut app = app.again();
    assert!(get(&url).contains("The web app is stopped"));

    // a lock again: only the user turns it on again, and nobody is signed in still
    app.lock();
    app.pc(json!({"cmd": "lock_state"}));
    app.pc_expect(|v| v["ev"] == "lock" && v["lock"]["enabled"] == true);
    assert!(get(&url).contains("The web app is stopped"));
    let url = app.web_again(&USER);
    let mut b = Browser::open(&url);
    b.send(json!({"cmd": "hello", "session": token}));
    assert_eq!(b.expect(is("hello"))["lock"]["locked"], true);
    // off: nothing answers
    app.confirmed(json!({"cmd": "web_app", "on": false}), &USER);
    app.pc_expect(|v| v["ev"] == "settings" && v["settings"]["values"]["web_app"] == "off");
    assert!(TcpStream::connect(("127.0.0.1", app.port)).is_err());
    app.end();
}

type Maps = std::sync::Arc<std::sync::Mutex<Vec<String>>>;

/// A router that opens every port it is asked for: those open now.
fn router() -> Maps {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let at = l.local_addr().unwrap();
    routedock_core::portmap::set_test_router(&format!("http://{at}/d.xml"));
    let maps = Maps::default();
    let kept = maps.clone();
    std::thread::spawn(move || {
        for mut s in l.incoming().flatten() {
            let (mut got, mut buf) = (String::new(), [0u8; 4096]);
            while !got.contains("</s:Envelope>") && !(got.starts_with("GET") && got.contains("\r\n\r\n")) {
                match s.read(&mut buf) {
                    Ok(n @ 1..) => got += &String::from_utf8_lossy(&buf[..n]),
                    _ => break,
                }
            }
            let port = got.find("<NewExternalPort>").map(|a| {
                let end = got.find("</NewProtocol>").unwrap() + "</NewProtocol>".len();
                got[a..end].to_string()
            });
            let mut all = kept.lock().unwrap();
            let said = if got.starts_with("GET") {
                "<service><serviceType>urn:schemas-upnp-org:service:WANIPConnection:1</serviceType><controlURL>/c</controlURL></service>"
            } else if got.contains("#AddPortMapping") {
                all.extend(port);
                "<AddPortMappingResponse/>"
            } else if got.contains("#DeletePortMapping") {
                all.retain(|m| Some(m) != port.as_ref());
                "<DeletePortMappingResponse/>"
            } else if got.contains("#GetExternalIPAddress") {
                "<GetExternalIPAddressResponse><NewExternalIPAddress>203.0.113.5</NewExternalIPAddress></GetExternalIPAddressResponse>"
            } else {
                "<errorCode>714</errorCode>"
            };
            let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{said}", said.len());
        }
    });
    maps
}

#[test]
fn a_certificate_with_records_by_hand_is_only_reminded_of() {
    let mut app = App::start("by-hand");
    app.lock();
    app.web_on();
    let (cert, key) = routedock_core::dashcert::make_self_signed(&["a.example".into()], 10).unwrap();
    let (c, k) = routedock_core::dashcert::own_paths(&app.home.join("certs"), "acme");
    std::fs::create_dir_all(c.parent().unwrap()).unwrap();
    std::fs::write(&c, &cert).unwrap();
    routedock_core::tls::write_key(&k, &key).unwrap();
    app.set(&[
        ("web_app_remote", json!(true)),
        ("web_ui_tls", json!(3)),
        ("web_ui_acme_challenge", json!(2)),
        ("web_ui_acme_auto_renew", json!(true)),
        ("web_ui_acme_renew_days", json!(30)),
        ("web_ui_acme_tos", json!(true)),
    ]);
    app.pc_expect(|v| {
        v["ev"] == "info" && v["message"].as_str().is_some_and(|m| m.contains("the certificate runs out"))
    });
    let v = app.values();
    assert_eq!((&v["web_ui_acme_challenge"], &v["web_ui_acme_records"]), (&json!(2), &json!([])));
    assert_eq!(v["web_ui_acme_status"], "", "nothing is asked for by itself");

    // a service's key is kept sealed and not told, and another service's is not sent to it
    let key = routedock_core::util::random_hex(12);
    app.set(&[
        ("web_ui_acme_dns", json!(1)),
        ("web_ui_acme_route53_secret", json!(key)),
        ("web_ui_acme_desec_token", json!(key)),
        ("web_ui_acme_challenge", json!(1)),
    ]);
    let v = app.values();
    let kept = ["web_ui_acme_cf_token", "web_ui_acme_route53_secret", "web_ui_acme_desec_token"];
    assert_eq!(v["web_ui_acme_kept"], json!(kept));
    let file = std::fs::read_to_string(app.home.join("config.json")).unwrap();
    assert!(!v.to_string().contains(&key) && !file.contains(&key));
    app.confirmed(json!({"cmd": "web_ui_acme_issue"}), &USER);
    let said = app.pc_expect(is("error"))["message"].clone();
    assert_eq!(said, "Amazon Route 53: enter the Access key ID");
    app.end();
}

#[test]
fn other_devices_need_https_and_its_certificate() {
    let lan = routedock_core::wg::local_lan_ip();
    if lan.starts_with("127.") {
        return eprintln!("no network: skipped");
    }
    let mut app = App::start("far");
    app.lock();
    app.web_on();
    let far = |port: u16| {
        let mut s = TcpStream::connect((lan.as_str(), port)).ok()?;
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        write!(s, "GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n").unwrap();
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
        Some(out)
    };
    let mut values = app.settings.clone();
    values["web_app_port_own"] = json!(true);
    values["web_app_port"] = json!(app.port);
    let mut save = |app: &mut App, changes: Value, shown: &dyn Fn(&Value) -> bool| {
        for (k, v) in changes.as_object().unwrap() {
            values[k] = v.clone();
        }
        app.confirmed(json!({"cmd": "settings_save", "values": values}), &USER);
        app.pc_expect(|v| v["ev"] == "settings" && shown(&v["settings"]["values"]))["settings"]["values"].clone()
    };
    let text = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    assert!(far(app.port).is_none());

    // no certificate chosen
    let told = save(&mut app, json!({"web_app_remote": true}), &|v| v["web_app_shut"] != "");
    assert_eq!(text(&told, "web_app_url_far"), "");
    assert!(far(app.port).is_none() && text(&told, "web_app_url").starts_with("http://127.0.0.1"));

    let told = save(&mut app, json!({"web_ui_tls": 1}), &|v| v["web_app_url_far"] != "");
    assert_eq!(text(&told, "web_app_shut"), "");
    assert!(text(&told, "web_app_url_far").starts_with(&format!("https://{lan}:{}/", app.port)), "{told}");
    let said = far(app.port).unwrap();
    assert!(said.starts_with("HTTP/1.1 403") && said.contains("https://"), "{said}");
    assert!(get(&text(&told, "web_app_url")).contains("200 OK"));

    // the router sends the port here, to a sign-in that is reached by its address
    let maps = router();
    assert_eq!(told["web_app_router"]["on"], false);
    app.confirmed(json!({"cmd": "port_map", "on": true}), &USER);
    let told = app.pc_expect(|v| v["ev"] == "settings" && v["settings"]["values"]["web_app_url_out"] != "");
    let out = text(&told["settings"]["values"], "web_app_url_out");
    assert!(out.starts_with(&format!("https://203.0.113.5:{}/", app.port)), "{out}");
    let tcp = format!("<NewExternalPort>{}</NewExternalPort><NewProtocol>TCP</NewProtocol>", app.port);
    let open = |maps: &Maps| maps.lock().unwrap().contains(&tcp);
    assert!(open(&maps));

    // only through a card: the router's port closes; this PC, where the cards' engines are, still gets an answer
    save(&mut app, json!({"web_app_cards_only": true}), &|v| {
        v["web_app_cards_only"] == true && v["web_app_url_far"] != ""
    });
    let until = Instant::now() + Duration::from_secs(15);
    while open(&maps) {
        assert!(Instant::now() < until, "still open");
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(far(app.port).unwrap().starts_with("HTTP/1.1 403"));

    // one that cannot be read: shut, not another in its place
    let gone = app.home.join("gone.pem").display().to_string();
    let files = json!({"web_ui_tls": 2, "web_ui_cert_file": gone, "web_ui_key_file": gone});
    let told = save(&mut app, files, &|v| v["web_app_shut"] != "");
    assert_eq!(text(&told, "web_app_url_far"), "");
    assert!(far(app.port).is_none() && get(&text(&told, "web_app_url")).contains("200 OK"));
    app.end();
}

impl App {
    /// The window that tells of requests: what it is asked, and an answer it gives with the lock's `password`.
    fn notice(&self) -> (TcpStream, News, Value) {
        let mut s = TcpStream::connect(("127.0.0.1", self.h.port)).unwrap();
        ipc::send(&mut s, &json!({"cmd": "hello", "token": self.h.token, "panel": true, "notice": true})).unwrap();
        let rx = reader(&s, |r, tx| ipc::messages(r).for_each(|v| drop(tx.send(Value::clone(&v)))));
        let hello = expect(&rx, is("hello")).unwrap();
        (s, rx, hello["asks"].clone())
    }

    #[track_caller]
    fn set(&mut self, values: &[(&str, Value)]) {
        let mut all = self.settings.clone();
        // (what is on already stays so)
        for (k, v) in [("web_app_port_own", json!(true)), ("web_app_port", json!(self.port))] {
            all[k] = v;
        }
        values.iter().for_each(|(k, v)| all[*k] = v.clone());
        self.confirmed(json!({"cmd": "settings_save", "values": all}), &USER);
        let (k, v) = values[0].clone();
        let mut said = vec![];
        let done = expect(&self.rx, |e| {
            said.push(e["ev"].to_string() + &e["message"].to_string());
            e["ev"] == "settings" && e["settings"]["values"][&k] == v
        });
        assert!(done.is_some(), "{k}: {said:?}");
        self.settings = all;
    }

    /// The board as this PC's window has it.
    fn graph(&mut self) -> Value {
        self.h.graph()
    }

    /// A note on the canvas: its id.
    fn does_note(&mut self) -> String {
        self.pc(json!({"cmd": "add", "what": "note", "x": 0, "y": 0}));
        let came = |v: &Value| v["ev"] == "graph" && v["canvas"]["notes"][0]["id"].is_string();
        self.pc_expect(came)["canvas"]["notes"][0]["id"].as_str().unwrap().to_string()
    }

    fn does(&mut self, v: Value) {
        self.confirmed(v, &USER);
        self.pc_expect(is("web_account_done"));
    }
}

#[track_caller]
fn hears(rx: &News, f: impl Fn(&Value) -> bool) -> Value {
    expect(rx, f).expect("the window was not told")
}

#[test]
fn an_account_is_asked_for_and_given_here() {
    let mut app = App::start("join");
    app.lock();
    let url = app.web_on();
    let own = routedock_core::util::random_hex(6);
    let ask = |b: &mut Browser, user: &str, own: &str| {
        let (state, start) = pake::choose(user, own).unwrap();
        b.send(json!({"cmd": "web_join", "user": user, "start": start}));
        let said = b.expect(|v| v["ev"] == "web_offer" || v["ev"] == "lock_error");
        if said["ev"] == "lock_error" {
            return said["code"].as_str().unwrap().to_string();
        }
        let record = state.finish(said["answer"].as_str().unwrap()).unwrap();
        b.send(json!({"cmd": "web_joined", "user": "boss", "name": "Kim", "note": "let me in", "record": record}));
        b.expect(|v| v["ev"] == "lock_told" || v["ev"] == "lock_error")["what"].as_str().unwrap_or("").to_string()
    };
    let mut b = Browser::open(&url);
    b.send(json!({"cmd": "hello"}));
    assert_eq!(b.expect(is("hello"))["lock"]["join"], false);
    assert_eq!(ask(&mut b, "kim", &own), "join_off");
    app.set(&[("web_app_join", json!(true))]);
    b.expect(|v| v["ev"] == "lock" && v["lock"]["join"] == true);
    // (a name that is taken gets the same answer; the third is too many from there)
    assert_eq!((ask(&mut b, "kim", &own).as_str(), ask(&mut b, "mina", &own).as_str()), ("join", "join"));
    assert_eq!(ask(&mut b, "third", &own), "join_full");
    // asked for is not signed in
    b.user = "kim".into();
    b.password(&own);
    assert_eq!(b.expect(is("lock_error"))["code"], "wrong_user");

    let values = app.values();
    let joins = values["web_app_joins"].as_array().unwrap().clone();
    assert!(!values["web_app_join_ends"].as_str().unwrap().is_empty());
    assert_eq!(
        (&joins[0]["user"], &joins[0]["note"], &joins[0]["taken"]),
        (&json!("kim"), &json!("let me in"), &json!(false))
    );
    assert!(joins[1]["taken"] == true && joins[0]["kept"].is_null() && !joins[0].to_string().contains(&own));
    let (_s, _rx, asks) = app.notice();
    assert_eq!(asks.as_array().unwrap().iter().filter(|a| a["kind"] == "join").count(), 2);
    app.does(json!({"cmd": "web_app_join_yes", "id": joins[0]["id"], "name": "Kim", "rights": ["run"]}));
    app.confirmed(json!({"cmd": "web_app_join_yes", "id": joins[1]["id"], "rights": ALL}), &USER);
    assert_eq!(app.pc_expect(is("web_account_error"))["code"], "taken");
    app.does(json!({"cmd": "web_app_join_no", "id": joins[1]["id"]}));
    std::thread::sleep(Duration::from_millis(1100));
    b.password(&own);
    b.expect(is("web_session"));
    assert_eq!(b.expect(is("hello"))["web"]["rights"], json!(["see", "run"]));
    app.end();
}

#[test]
fn a_forgotten_password_is_only_a_mark() {
    let mut app = App::start("forgot");
    app.lock();
    let url = app.web_on();
    let mut boss = Browser::open(&url);
    boss.sign_in("boss");
    let mut b = Browser::open(&url);
    b.send(json!({"cmd": "hello"}));
    b.expect(is("hello"));
    let before = b.all.lock().unwrap().len();
    for user in ["nobody", "mina", "mina"] {
        b.send(json!({"cmd": "web_forgot", "user": user}));
        assert_eq!(b.expect(is("lock_told"))["what"], "forgot");
    }
    let said = b.all.lock().unwrap()[before..].to_string();
    assert!(!said.contains("nobody") && !said.contains("mina"), "{said}");
    b.send(json!({"cmd": "web_forgot", "user": "boss"}));
    assert_eq!(b.expect(is("lock_error"))["code"], "forgot_full");
    let told = boss.expect(is("info"));
    assert!(told["message"].as_str().unwrap().contains("mina"));
    let forgot = |app: &mut App| {
        let marks = |a: &Value| a["forgot"].as_i64().unwrap() > 0;
        app.accounts().iter().filter(|a| marks(a)).map(|a| a["user"].as_str().unwrap().to_string()).collect::<Vec<_>>()
    };
    assert_eq!(forgot(&mut app), ["mina"]);
    // an admin who comes later is told too
    let mut late = Browser::open(&url);
    late.sign_in("boss");
    late.expect(|v| v["ev"] == "info" && v["message"] == "'mina' forgot the password");
    // the password is as it was, and using it takes the mark away
    b.own_password();
    b.expect(is("web_session"));
    assert!(forgot(&mut app).is_empty());
    app.end();
}

#[test]
fn a_new_device_waits_until_it_is_let_in() {
    let mut app = App::start("devices");
    app.lock();
    let url = app.web_on();
    let mut known = Browser::open(&url);
    known.sign_in("mina");
    let mut other = Browser::open(&url);
    other.sign_in("mina");
    // the browsers signed in are kept, or not
    app.does(json!({"cmd": "web_app_devices", "on": true, "keep": true}));
    let list = |app: &mut App| app.values()["web_app_device_list"].as_array().unwrap().clone();
    let all = list(&mut app);
    assert!(
        all.len() == 2 && all.iter().all(|d| d["on"] == true && d["user"] == "mina" && d["key"].is_null()),
        "{all:?}"
    );
    app.does(json!({"cmd": "web_app_device_remove", "id": all[1]["id"]}));

    let mut b = Browser::open(&url);
    b.send(json!({"cmd": "hello", "device": {"system": "Windows 11", "model": "PC"}}));
    let hello = b.expect(is("hello"));
    assert_eq!((&hello["lock"]["device"], &hello["cards"]), (&json!("new"), &Value::Null));
    // no password is tried, and none forgotten
    for v in [
        json!({"cmd": "web_enter", "user": "mina", "start": pake::enter("mina", &pass("mina")).unwrap().1}),
        json!({"cmd": "web_forgot", "user": "mina"}),
        json!({"cmd": "start", "id": "a1"}),
    ] {
        b.send(v);
        assert_eq!(b.expect(is("lock"))["lock"]["device"], "new");
    }
    let (mut s, rx, _) = app.notice();
    b.send(json!({"cmd": "web_ask", "name": "Mina's phone"}));
    let code = b.expect(|v| v["lock"]["device"] == "waiting")["lock"]["code"].clone();
    let ask = hears(&rx, is("asks"))["list"][0].clone();
    assert!(
        ask["code"] == code && ask["kind"] == "device" && ask["lines"][0].as_str().unwrap().contains("Mina's phone")
    );
    // refused, it is not told about again
    ipc::send(&mut s, &json!({"cmd": "web_ask_answer", "id": ask["id"], "answer": "no"})).unwrap();
    b.expect(|v| v["lock"]["device"] == "refused");
    b.send(json!({"cmd": "web_ask", "name": "again"}));
    b.expect(|v| v["lock"]["device"] == "refused");

    // another is registered, once whoever is at the PC has shown that they may
    let mut c = Browser::open(&url);
    c.send(json!({"cmd": "hello"}));
    c.expect(is("hello"));
    c.send(json!({"cmd": "web_ask", "name": "Tablet"}));
    let ask = hears(&rx, |v| v["ev"] == "asks" && v["list"][0]["code"].is_string())["list"][0].clone();
    ipc::send(&mut s, &json!({"cmd": "web_ask_answer", "id": ask["id"], "answer": "register"})).unwrap();
    hears(&rx, is("lock_confirm"));
    ipc::send(&mut s, &json!({"cmd": "lock_unlock", "kind": "password", "text": *USER})).unwrap();
    assert_eq!(c.expect(|v| v["ev"] == "lock" && v["lock"]["device"] == "")["lock"]["locked"], true);
    c.user = "mina".into();
    c.own_password();
    c.expect(is("web_session"));
    let tablet = list(&mut app).into_iter().find(|d| d["name"] == "Tablet").unwrap();
    // turned off, it is out at once and cannot ask
    app.does(json!({"cmd": "web_app_device_edit", "id": tablet["id"], "on": false}));
    c.expect(|v| v["ev"] == "lock" && v["lock"]["device"] == "off");
    c.send(json!({"cmd": "web_ask", "name": "Tablet"}));
    assert_eq!(c.expect(is("lock"))["lock"]["device"], "off");
    // one that comes with a new key each time is heard only so often
    let heard = (0..6).take_while(|i| {
        let mut b = Browser::open(&url);
        b.send(json!({"cmd": "hello"}));
        b.expect(is("hello"));
        b.send(json!({"cmd": "web_ask", "name": format!("again {i}")}));
        let said = b.expect(|v| v["ev"] == "lock_error" || v["lock"]["device"] == "waiting");
        if said["ev"] == "lock_error" {
            assert_eq!(said["code"], "forgot_full");
            return false;
        }
        let ask = hears(&rx, |v| v["ev"] == "asks" && v["list"].to_string().contains(&format!("again {i}")));
        let id = &ask["list"][0]["id"];
        ipc::send(&mut s, &json!({"cmd": "web_ask_answer", "id": id, "answer": "no"})).unwrap();
        b.expect(|v| v["lock"]["device"] == "refused");
        true
    });
    assert_eq!(heard.count(), 2);
    app.end();
}

#[test]
fn one_let_in_for_a_while_changes_nothing_by_itself() {
    let mut app = App::start("temp");
    app.lock();
    let url = app.web_on();
    app.account("helper", &["approve"]);
    app.does(json!({"cmd": "web_app_devices", "on": true}));
    let (mut s, rx, _) = app.notice();
    let unlock = |s: &mut TcpStream, v: Value| {
        ipc::send(s, &v).unwrap();
        let said = hears(&rx, |v| v["ev"] == "lock_confirm" || v["ev"] == "asks");
        if said["ev"] == "lock_confirm" {
            ipc::send(s, &json!({"cmd": "lock_unlock", "kind": "password", "text": *USER})).unwrap();
            hears(&rx, is("asks"));
        }
    };
    // (two that approve in a browser: one that may do everything, one that may only let others in)
    let mut ask_and = |name: &str, answer: &str| {
        let mut b = Browser::open(&url);
        b.send(json!({"cmd": "hello"}));
        b.expect(is("hello"));
        b.send(json!({"cmd": "web_ask", "name": name}));
        let of = |v: &Value| {
            let mut l = v["list"].as_array()?.iter();
            l.find(|a| a["kind"] == "device" && a["lines"].to_string().contains(name)).map(|a| a["id"].clone())
        };
        let list = hears(&rx, |v| v["ev"] == "asks" && of(v).is_some());
        unlock(&mut s, json!({"cmd": "web_ask_answer", "id": of(&list), "answer": answer}));
        b
    };
    let mut boss = ask_and("boss's", "register");
    boss.expect(|v| v["lock"]["device"] == "");
    boss.user = "boss".into();
    boss.own_password();
    boss.expect(is("web_asks"));
    let mut helper = ask_and("helper's", "register");
    helper.expect(|v| v["lock"]["device"] == "");
    helper.user = "helper".into();
    helper.own_password();
    helper.expect(is("web_asks"));

    let mut b = ask_and("guest's", "temp");
    b.expect(is("web_session"));
    let hello = b.expect(is("hello"));
    assert!(hello["web"]["temp"] == true && hello["cards"][0]["name"] == "card" && hello["logs"] == json!([]));
    b.send(json!({"cmd": "conn_sites"}));
    // everything else is asked for or refused, never done
    for (cmd, right) in controller::web_commands() {
        let shows = matches!(right, Right::See | Right::Test);
        let looks = matches!(cmd, "edit_open" | "edit_preview" | "edit_close" | "wizard_info");
        // (these can be told, and are looked at below)
        let told = matches!(cmd, "start" | "stop" | "toggle" | "stop_all" | "home_power");
        if shows || looks || told {
            continue;
        }
        let before = app.graph();
        b.send(json!({"cmd": cmd, "id": "a1", "key": "a1", "keys": ["zz"], "from": "zz", "to": "s", "group": "zz",
            "action": "duplicate", "on": true, "values": {}}));
        let said = expect(&b.rx, |v| matches!(v["ev"].as_str(), Some("lock_refused" | "info" | "form_gone")));
        assert!(said.is_some() && app.graph() == before, "{cmd}");
    }
    // (gone with its page, and so is what it asked for)
    boss.expect(|v| v["list"].as_array().is_some_and(|l| !l.is_empty()));
    b.s.shutdown(std::net::Shutdown::Both).unwrap();
    boss.expect(|v| v["ev"] == "web_asks" && v["list"] == json!([]));
    let mut b = ask_and("guest's", "temp");
    b.expect(is("web_session"));
    b.expect(is("hello"));

    // a change, as it is shown to whoever allows it
    b.send(json!({"cmd": "edit_open", "id": "s"}));
    b.expect(is("form"));
    let values = |host: &str| json!({"outbound.host": host, "outbound.password": "another-one"});
    b.send(json!({"cmd": "edit_save", "values": values("b.example")}));
    let mine = |v: &Value| {
        let l = v["list"].as_array()?.iter().find(|a| a["lines"].to_string().contains("b.example"))?;
        Some(l.clone())
    };
    let ask = mine(&boss.expect(|v| v["ev"] == "web_asks" && mine(v).is_some())).unwrap();
    let lines = ask["lines"].to_string();
    assert!(
        lines.contains("192.0.2.1 → b.example") && !lines.contains("another-one") && lines.contains("changed"),
        "{lines}"
    );
    // (changed since: what was shown is what is done)
    b.send(json!({"cmd": "edit_preview", "values": values("evil.example")}));
    // one without the right to edit cannot allow an edit
    helper.send(json!({"cmd": "web_ask_answer", "id": ask["id"], "answer": "once"}));
    let said = helper.expect(|v| v["ev"] == "lock_confirm" || v["ev"] == "error");
    if said["ev"] == "lock_confirm" {
        helper.own_password();
        helper.expect(is("error"));
    }
    boss.send(json!({"cmd": "web_ask_answer", "id": ask["id"], "answer": "once"}));
    if expect(&boss.rx, |v| v["ev"] == "lock_confirm" || v["ev"] == "web_asks").unwrap()["ev"] == "lock_confirm" {
        boss.own_password();
    }
    b.expect(|v| v["ev"] == "info" && v["message"].as_str().unwrap().contains("approved"));
    b.expect(is("form_saved"));
    let up = app.graph()["outbounds"][0]["outbound"].clone();
    assert_eq!(up["host"], "b.example");
    // a name cannot pass for a line of the question
    b.send(json!({"cmd": "rename", "key": "s", "name": "x\nStop every card"}));
    let named = boss.expect(|v| v["ev"] == "web_asks" && v["list"].to_string().contains("Rename"));
    assert!(!named["list"].to_string().contains("\\n"), "{named}");
    // it approves nothing itself, nor does it get the settings, the log or who is connected
    for v in [
        json!({"cmd": "web_ask_answer", "id": ask["id"], "answer": "once"}),
        json!({"cmd": "lock_settings_open"}),
        json!({"cmd": "settings_save", "values": {"timeout": 5}}),
        json!({"cmd": "connections"}),
    ] {
        b.send(v);
        b.expect(is("lock_refused"));
    }
    // registering those signed in leaves it out: its time still runs
    let registered = |app: &mut App| {
        let all = app.values()["web_app_device_list"].clone();
        all.as_array().unwrap().iter().filter(|d| d["temp"].is_null()).count()
    };
    assert_eq!(registered(&mut app), 2);
    app.does(json!({"cmd": "web_app_devices", "on": false}));
    app.does(json!({"cmd": "web_app_devices", "on": true, "keep": true}));
    assert_eq!(registered(&mut app), 2);
    // ended here
    let list = app.values()["web_app_device_list"].clone();
    let open = |d: &&Value| d["temp"].is_u64() && d["name"] == "guest's";
    // (the one before may still be there, for a reload)
    let ids: Vec<Value> = list.as_array().unwrap().iter().filter(open).map(|d| d["id"].clone()).collect();
    for id in ids {
        app.does(json!({"cmd": "web_app_temp_end", "id": id}));
    }
    b.expect(|v| v["ev"] == "lock" && v["lock"]["device"] == "new");
    app.end();
}

/// A way for `Browser` to the app over HTTPS: takes one connection.
fn through_tls(port: u16, name: &'static str, root: rustls::pki_types::CertificateDer<'static>) -> TcpStream {
    through_tls_with(port, name, root, None)
}

type Shown = (rustls::pki_types::CertificateDer<'static>, rustls::pki_types::PrivateKeyDer<'static>);

/// ... of a device that shows this certificate.
fn through_tls_with(
    port: u16,
    name: &'static str,
    root: rustls::pki_types::CertificateDer<'static>,
    shown: Option<Shown>,
) -> TcpStream {
    let mut roots = rustls::RootCertStore::empty();
    roots.add(root).unwrap();
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(roots);
    let config = match shown {
        Some((cert, key)) => config.with_client_auth_cert(vec![cert], key).unwrap(),
        None => config.with_no_client_auth(),
    };
    let mut tls = rustls::ClientConnection::new(Arc::new(config), name.try_into().unwrap()).unwrap();
    let mut far = TcpStream::connect(("127.0.0.1", port)).unwrap();
    let door = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let mine = TcpStream::connect(door.local_addr().unwrap()).unwrap();
    let mut near = door.accept().unwrap().0;
    std::thread::spawn(move || {
        let soon = Some(Duration::from_millis(3));
        near.set_read_timeout(soon).unwrap();
        far.set_read_timeout(soon).unwrap();
        let quiet =
            |e: &std::io::Error| matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut);
        let mut b = [0; 16384];
        loop {
            while tls.wants_write() {
                if tls.write_tls(&mut far).is_err() {
                    return;
                }
            }
            match tls.read_tls(&mut far) {
                Ok(0) => return drop(near.shutdown(std::net::Shutdown::Both)),
                Ok(_) => drop(tls.process_new_packets().unwrap()),
                Err(e) if quiet(&e) => {}
                Err(_) => return,
            }
            while let Ok(n @ 1..) = tls.reader().read(&mut b) {
                near.write_all(&b[..n]).unwrap();
            }
            if tls.is_handshaking() {
                continue;
            }
            match near.read(&mut b) {
                Ok(0) => return,
                Ok(n) => tls.writer().write_all(&b[..n]).unwrap(),
                Err(e) if quiet(&e) => {}
                Err(_) => return,
            }
        }
    });
    mine
}

/// The code of `secret`'s app, `off` steps from now.
fn code(secret: &Value, off: i64) -> String {
    use routedock_core::totp;
    let secret = totp::unbase32(secret.as_str().unwrap()).unwrap();
    format!("{:06}", totp::code_at(&secret, totp::step_of(routedock_core::lock::now()) + off))
}

#[test]
fn a_two_step_code_follows_the_password() {
    let mut app = App::start("code");
    app.lock();
    let url = app.web_on();
    let mut b = Browser::open(&url);
    b.sign_in("mina");
    // set up by its owner, who shows once more who it is
    b.send(json!({"cmd": "web_me_code"}));
    b.expect(is("lock_confirm"));
    b.own_password();
    let new = b.expect(is("web_code_new"));
    assert!(new["uri"].as_str().unwrap().contains("mina") && new["signing"] == false);
    b.send(json!({"cmd": "web_code_set", "text": "000000"}));
    assert_eq!(b.expect(is("lock_error"))["code"], "otp_wrong");
    std::thread::sleep(Duration::from_millis(1100));
    let first = code(&new["secret"], -1);
    b.send(json!({"cmd": "web_code_set", "text": first}));
    b.expect(is("web_me_done"));
    assert_eq!(b.expect(is("web_me"))["code"], true);

    // the password alone does nothing any more, and a code is taken once
    let mut c = Browser::open(&url);
    c.send(json!({"cmd": "hello"}));
    c.user = "mina".into();
    c.own_password();
    let asked = c.expect(is("lock_otp"));
    assert!(asked["lock"]["locked"] == true && !c.all.lock().unwrap().contains("web_session"));
    let taken = code(&new["secret"], 0);
    c.send(json!({"cmd": "lock_otp", "text": taken}));
    c.expect(is("web_session"));
    // (told so, and not held up for it)
    let mut again = Browser::open(&url);
    again.send(json!({"cmd": "hello"}));
    again.own_password();
    again.expect(is("lock_otp"));
    for _ in 0..2 {
        again.send(json!({"cmd": "lock_otp", "text": taken}));
        let said = again.expect(is("lock_error"));
        assert_eq!((&said["code"], &said["wait"]), (&json!("otp_used"), &json!(0)));
    }
    again.send(json!({"cmd": "lock_cancel"}));
    // wrong codes hold up the account, though a right password has just cleared the address
    let mut p = Browser::open(&url);
    p.send(json!({"cmd": "hello"}));
    p.own_password();
    p.expect(is("lock_otp"));
    let mut q = Browser::open(&url);
    q.send(json!({"cmd": "hello"}));
    let (state, start) = pake::enter("mina", &pass("mina")).unwrap();
    q.send(json!({"cmd": "web_enter", "user": "mina", "start": start}));
    let proof = state.prove(q.expect(is("web_answer"))["answer"].as_str().unwrap()).unwrap();
    std::thread::sleep(Duration::from_millis(1100));
    p.send(json!({"cmd": "lock_otp", "text": "000000"}));
    assert_eq!(p.expect(is("lock_error"))["code"], "otp_wrong");
    q.send(json!({"cmd": "web_prove", "proof": proof}));
    q.expect(is("lock_otp"));
    q.send(json!({"cmd": "lock_otp", "text": "000000"}));
    assert_eq!(q.expect(is("lock_error"))["code"], "wait");
    std::thread::sleep(Duration::from_millis(1100));
    // begun as mina, it confirms nothing once the browser is boss again
    let mut o = Browser::open(&url);
    let (token, _) = o.sign_in("boss");
    let mut x = Browser::with(&url, o.key);
    x.send(json!({"cmd": "hello", "session": ""}));
    x.expect(is("hello"));
    x.user = "mina".into();
    x.own_password();
    x.expect(is("lock_otp"));
    x.send(json!({"cmd": "hello", "session": token}));
    x.expect(|v| v["ev"] == "hello" && v["lock"]["user"] == "boss");
    x.send(json!({"cmd": "web_me_password", "start": pake::choose("boss", &pass("taken over")).unwrap().1}));
    x.expect(is("lock_confirm"));
    x.send(json!({"cmd": "lock_otp", "text": code(&new["secret"], 1)}));
    x.send(json!({"cmd": "lock_cancel"}));
    x.expect(is("lock_refused"));
    assert!(!x.all.lock().unwrap().contains("web_offer"));
    // a change takes both too
    c.send(json!({"cmd": "web_me_code_off"}));
    c.expect(is("lock_confirm"));
    c.own_password();
    c.expect(is("lock_otp"));
    c.send(json!({"cmd": "lock_otp", "text": code(&new["secret"], 1)}));
    assert_eq!(c.expect(is("web_me"))["code"], false);

    // needed by everybody: whoever has none sets one up before anything else
    app.set(&[("web_app_otp", json!(true))]);
    let mut d = Browser::open(&url);
    d.send(json!({"cmd": "hello"}));
    d.user = "boss".into();
    d.own_password();
    let new = d.expect(is("web_code_new"));
    assert!(new["signing"] == true && !d.all.lock().unwrap().contains("web_session"));
    d.send(json!({"cmd": "web_code_set", "text": code(&new["secret"], 0)}));
    d.expect(is("web_session"));
    d.send(json!({"cmd": "web_me_code_off"}));
    d.expect(is("lock_confirm"));
    d.own_password();
    d.expect(is("lock_otp"));
    d.send(json!({"cmd": "lock_otp", "text": code(&new["secret"], 1)}));
    assert_eq!(d.expect(is("web_me_error"))["code"], "code_must");
    // lost: taken away on the PC
    let boss = app.accounts().iter().find(|a| a["user"] == "boss").unwrap().clone();
    assert!(boss["code"] == true && !app.values().to_string().contains(new["secret"].as_str().unwrap()));
    app.does(json!({"cmd": "web_app_account_code_off", "id": boss["id"]}));
    assert!(app.accounts().iter().all(|a| a["code"] == false));
    app.end();
}

#[test]
fn a_sign_in_goes_on_after_a_press_and_a_broken_line() {
    let mut app = App::start("held");
    app.lock();
    let url = app.web_on();
    app.set(&[("web_app_otp", json!(true))]);
    let step = |b: &Browser| b.expect(is("web_step"))["step"].clone();
    let mut a = Browser::open(&url);
    a.send(json!({"cmd": "hello"}));
    a.own_password();
    let token = step(&a);
    let new = a.expect(is("web_code_new"));
    // a press while the code is typed says nothing
    a.send(json!({"cmd": "web_touch"}));
    a.send(json!({"cmd": "web_code_set", "text": "000000"}));
    assert_eq!(a.expect(|_| true)["ev"], "lock_error");
    std::thread::sleep(Duration::from_millis(1100));

    // worth nothing to another browser
    let mut thief = Browser::open(&url);
    thief.send(json!({"cmd": "hello", "step": token}));
    thief.expect(is("hello"));
    thief.send(json!({"cmd": "start", "id": "a1"}));
    assert_eq!(thief.expect(|_| true)["ev"], "lock");

    // the same tab goes on with the same secret, and the old line no more
    let mut b = Browser::with(&url, a.key.clone());
    b.send(json!({"cmd": "hello", "step": token}));
    b.expect(is("hello"));
    assert_eq!(b.expect(|_| true), new);
    a.send(json!({"cmd": "web_code_set", "text": code(&new["secret"], -1)}));
    b.send(json!({"cmd": "web_code_set", "text": code(&new["secret"], -1)}));
    b.expect(is("web_session"));
    assert!(!a.all.lock().unwrap().contains("web_session"));

    // done: nothing to go on with; then a code for a sign-in, until it is given up
    let mut c = Browser::with(&url, b.key.clone());
    c.send(json!({"cmd": "hello", "step": token}));
    c.expect(is("hello"));
    c.own_password();
    let token = step(&c);
    c.expect(is("lock_otp"));
    let mut d = Browser::with(&url, c.key.clone());
    d.send(json!({"cmd": "hello", "step": token}));
    d.expect(is("hello"));
    assert_eq!(d.expect(|_| true)["ev"], "lock_otp");
    d.send(json!({"cmd": "lock_cancel"}));
    d.expect(is("lock"));
    let mut e = Browser::with(&url, c.key.clone());
    e.send(json!({"cmd": "hello", "step": token}));
    e.expect(is("hello"));
    e.send(json!({"cmd": "lock_cancel"}));
    assert_eq!(e.expect(|_| true)["ev"], "lock");
    app.end();
}

#[test]
fn an_account_sets_up_its_code_after_a_broken_line() {
    let mut app = App::start("heldown");
    app.lock();
    let url = app.web_on();
    let mut a = Browser::open(&url);
    let (session, _) = a.sign_in("mina");
    a.send(json!({"cmd": "web_me_code"}));
    a.expect(is("lock_confirm"));
    a.own_password();
    let token = a.expect(is("web_step"))["step"].clone();
    let new = a.expect(is("web_code_new"));
    // (without the session it is not a way in)
    let mut b = Browser::with(&url, a.key.clone());
    b.send(json!({"cmd": "hello", "step": token}));
    b.expect(is("hello"));
    b.send(json!({"cmd": "web_code_set", "text": code(&new["secret"], 0)}));
    let mut c = Browser::with(&url, a.key.clone());
    c.send(json!({"cmd": "hello", "session": session, "step": token}));
    c.expect(is("hello"));
    c.send(json!({"cmd": "web_code_set", "text": code(&new["secret"], 0)}));
    c.expect(is("web_me_done"));
    assert_eq!(c.expect(is("web_me"))["code"], true);
    assert!(!b.all.lock().unwrap().contains("web_session"));
    app.end();
}

#[test]
fn an_account_changes_its_password_and_sees_its_browsers() {
    let mut app = App::start("own");
    app.lock();
    let url = app.web_on();
    let (mut b, mut other, mut boss) = (Browser::open(&url), Browser::open(&url), Browser::open(&url));
    b.sign_in("mina");
    other.sign_in("mina");
    boss.sign_in("boss");
    b.send(json!({"cmd": "web_me"}));
    let me = b.expect(is("web_me"));
    let all = me["sessions"].as_array().unwrap();
    assert!(all.len() == 2 && all[0]["this"] == true && me["key_can"] == false, "{me}");
    // nobody ends another account's
    boss.send(json!({"cmd": "web_me_out", "id": all[0]["id"]}));
    assert_eq!(boss.expect(is("web_me"))["sessions"].as_array().unwrap().len(), 1);
    let new = routedock_core::util::random_hex(6);
    let (state, start) = pake::choose("mina", &new).unwrap();
    b.send(json!({"cmd": "web_me_password", "start": start}));
    b.expect(is("lock_confirm"));
    b.own_password();
    let record = state.finish(b.expect(is("web_offer"))["answer"].as_str().unwrap()).unwrap();
    b.send(json!({"cmd": "web_chosen", "record": record}));
    b.expect(is("web_me_done"));
    assert_eq!(other.expect(is("lock"))["lock"]["locked"], true);
    other.own_password();
    assert_eq!(other.expect(is("lock_error"))["code"], "wrong_user");
    std::thread::sleep(Duration::from_millis(1100));
    other.password(&new);
    other.expect(is("web_session"));
    app.end();
}

#[test]
fn a_passkey_signs_in_where_the_certificate_is_trusted() {
    use rcgen::{BasicConstraints, CertificateParams, CertifiedIssuer, IsCa, KeyPair};
    use routedock_core::webauthn::{self, Site, TestDevice};
    let mut app = App::start("passkey");
    app.lock();
    let mut ca = CertificateParams::new(vec![]).unwrap();
    ca.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    let ca = CertifiedIssuer::self_signed(ca, KeyPair::generate().unwrap()).unwrap();
    let key = KeyPair::generate().unwrap();
    let cert = CertificateParams::new(vec!["rd.example".to_string()]).unwrap().signed_by(&key, &ca).unwrap();
    let (c, k) = (app.home.join("c.pem"), app.home.join("k.pem"));
    std::fs::write(&c, cert.pem()).unwrap();
    std::fs::write(&k, key.serialize_pem()).unwrap();
    app.web_on();
    let files = [
        ("web_app_remote", json!(true)),
        ("web_ui_tls", json!(2)),
        ("web_ui_cert_file", json!(c)),
        ("web_ui_key_file", json!(k)),
    ];
    app.set(&files);
    let mode = |app: &mut App| app.values()["web_app_passkeys"].clone();
    // an authority nobody knows: passkeys cannot be turned on
    app.set(&[("timeout", json!(60)), ("web_app_passkeys", json!(1))]);
    assert_eq!(mode(&mut app), 0);
    routedock_core::dashcert::set_test_root(&ca.pem());
    app.set(&[("web_app_remote", json!(false))]);
    app.set(&[("web_app_remote", json!(true))]);
    app.set(&[("web_app_passkeys", json!(1))]);
    // (nor alone, while no account that may let others in has one)
    app.set(&[("timeout", json!(70)), ("web_app_passkeys", json!(2))]);
    assert_eq!(mode(&mut app), 1);

    let url = app.values()["web_app_url"].as_str().unwrap().to_string();
    let path = url.rsplit_once("/").unwrap().0.rsplit_once('/').unwrap().1.to_string() + "/";
    let origin = format!("https://rd.example:{}", app.port);
    let open = || {
        let mut b = Browser::at(through_tls(app.port, "rd.example", ca.der().clone()), &origin, &path, TestKey::new());
        b.send(json!({"cmd": "hello"}));
        let ways = b.expect(is("hello"))["lock"]["slots"].clone();
        (b, ways)
    };
    let kinds =
        |v: &Value| v.as_array().unwrap().iter().map(|w| w["kind"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    let at = Site { host: "rd.example".into(), origin: origin.clone() };
    let device = TestDevice::new();
    let b64 = webauthn::b64;
    let (mut b, ways) = open();
    assert_eq!(kinds(&ways), ["password", "webkey"]);
    b.user = "boss".into();
    b.own_password();
    b.expect(is("web_session"));
    b.send(json!({"cmd": "web_me_key", "name": "Phone"}));
    b.expect(is("lock_confirm"));
    b.own_password();
    let asked = b.expect(is("web_key_do"));
    assert!(asked["make"] == true && asked["site"] == "rd.example");
    let challenge = webauthn::unb64(asked["challenge"].as_str().unwrap()).unwrap();
    let (client, auth) = device.make(&at, &challenge);
    b.send(json!({"cmd": "web_key_made", "client": b64(&client), "auth": b64(&auth)}));
    b.expect(is("web_me_done"));
    let me = b.expect(is("web_me"));
    assert_eq!((&me["keys"][0]["name"], &me["keys"][0]["here"]), (&json!("Phone"), &json!(true)));

    let sign = |b: &mut Browser, device: &TestDevice, id: &[u8]| {
        b.send(json!({"cmd": "web_key_ask"}));
        let asked = b.expect(is("web_key_do"));
        let challenge = webauthn::unb64(asked["challenge"].as_str().unwrap()).unwrap();
        let (client, auth, sig) = device.sign(&at, &challenge, true);
        json!({"cmd": "web_key_proof", "id": b64(id), "client": b64(&client), "auth": b64(&auth), "sig": b64(&sig)})
    };
    // another device under this one's name, then an answer that was used already
    let (mut c, _) = open();
    let v = sign(&mut c, &TestDevice::new(), &device.id);
    c.send(v);
    assert_eq!(c.expect(is("lock_error"))["code"], "passkey_unknown");
    std::thread::sleep(Duration::from_millis(1100));
    let v = sign(&mut c, &device, &device.id);
    c.send(v.clone());
    c.expect(is("web_session"));
    assert_eq!(c.expect(is("hello"))["lock"]["user"], "boss");
    let (mut d, _) = open();
    d.send(json!({"cmd": "web_key_ask"}));
    d.expect(is("web_key_do"));
    d.send(v);
    assert_eq!(d.expect(is("lock_error"))["code"], "passkey_unknown");
    std::thread::sleep(Duration::from_millis(1100));

    // from now on nothing else
    app.set(&[("web_app_passkeys", json!(2))]);
    let mut e = Browser::open(&url);
    e.send(json!({"cmd": "hello"}));
    assert_eq!(e.expect(is("hello"))["lock"]["slots"], json!([]));
    e.user = "boss".into();
    e.own_password();
    assert_eq!(e.expect(is("lock_error"))["code"], "passkey_only");
    // the last one stays: without it nobody would get in as boss
    c.send(json!({"cmd": "web_me_key_remove", "id": b64(&device.id)}));
    c.expect(is("lock_confirm"));
    let v = sign(&mut c, &device, &device.id);
    c.send(v);
    assert_eq!(c.expect(is("web_me_error"))["code"], "passkey_last");
    // a change is confirmed with it too
    c.send(json!({"cmd": "lock_settings_open"}));
    assert_eq!(kinds(&c.expect(is("lock_confirm"))["lock"]["slots"]), ["webkey"]);
    let v = sign(&mut c, &device, &device.id);
    c.send(v);
    assert_eq!(c.expect(is("web"))["admin"], "open");
    app.end();
}

/// What a `.p12` file holds, as `openssl` reads it.
fn unpacked(file: &std::path::Path, password: &str) -> Option<Shown> {
    use rustls::pki_types::pem::PemObject;
    let out = std::process::Command::new("openssl")
        .args(["pkcs12", "-nodes", "-passin", &format!("pass:{password}"), "-in"])
        .arg(file)
        .output()
        .ok()?;
    let cert = rustls::pki_types::CertificateDer::from_pem_slice(&out.stdout).expect("a certificate");
    Some((cert, rustls::pki_types::PrivateKeyDer::from_pem_slice(&out.stdout).expect("its key")))
}

#[test]
fn a_device_needs_a_certificate_made_here_when_asked_to() {
    use rustls::pki_types::{CertificateDer, pem::PemObject};
    let mut app = App::start("certs");
    app.lock();
    let url = app.web_on();
    let path = url.split_once("://").unwrap().1.split_once('/').unwrap().1.to_string();
    app.set(&[("web_app_remote", json!(true)), ("web_ui_tls", json!(1)), ("web_ui_cert_names", json!("rd.example"))]);
    let own = std::fs::read(app.home.join("certs").join("dashboard-self.crt"));
    let own = own.or_else(|_| std::fs::read(app.home.join("dashboard-self.crt"))).expect("the certificate");
    let root = CertificateDer::from_pem_slice(&own).unwrap();
    let origin = format!("https://rd.example:{}", app.port);

    // not before there is one: nobody could come in
    app.confirmed(json!({"cmd": "web_app_certs", "on": true}), &USER);
    app.pc_expect(is("web_account_error"));
    let file = app.home.join("phone.p12");
    app.confirmed(json!({"cmd": "web_app_cert_make", "name": "Phone", "path": file}), &USER);
    let made = app.pc_expect(is("web_cert_made"));
    let password = made["password"].as_str().unwrap().to_string();
    app.does(json!({"cmd": "web_app_certs", "on": true}));
    let list = app.values()["web_app_cert_list"].clone();
    assert!(list[0]["name"] == "Phone" && list[0]["over"] == false && !app.values().to_string().contains(&password));

    let get = |shown: Option<Shown>, what: &str| {
        let mut s = through_tls_with(app.port, "rd.example", root.clone(), shown);
        write!(s, "GET /{path}{what} HTTP/1.1\r\nHost: rd.example:{}\r\nConnection: close\r\n\r\n", app.port).unwrap();
        let mut said = vec![];
        let _ = s.read_to_end(&mut said);
        String::from_utf8_lossy(&said).into_owned()
    };
    let socket = |shown: Option<Shown>| {
        let mut s = through_tls_with(app.port, "rd.example", root.clone(), shown);
        write!(
            s,
            "GET /{path}ws HTTP/1.1\r\nHost: rd.example:{}\r\nOrigin: {origin}\r\nUpgrade: websocket\r\n\
             Connection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n",
            app.port
        )
        .unwrap();
        let mut b = [0; 12];
        s.read_exact(&mut b).unwrap();
        String::from_utf8_lossy(&b).into_owned()
    };
    // without one, or with one of somebody else's authority under the same name: the fixed page alone
    let (other, theirs) = {
        let key = rcgen::KeyPair::generate().unwrap();
        let cert = rcgen::CertificateParams::new(vec!["Phone".to_string()]).unwrap().self_signed(&key).unwrap();
        (cert.der().clone(), key.serialize_der())
    };
    let other = || Some((other.clone(), rustls::pki_types::PrivateKeyDer::try_from(theirs.clone()).unwrap()));
    for shown in [None, other()] {
        let page = get(shown, "");
        assert!(page.starts_with("HTTP/1.1 503") && !page.contains("<script"), "{page}");
    }
    assert!(get(None, "index.html").starts_with("HTTP/1.1 404"));
    assert!(socket(None).ends_with("403") && socket(other()).ends_with("403"));
    // this PC needs none
    Browser::open(&url).sign_in("mina");

    let Some(shown) = unpacked(&file, &password) else { return app.end() };
    let with = || Some((shown.0.clone(), shown.1.clone_key()));
    assert!(get(with(), "").starts_with("HTTP/1.1 200"));
    let at = through_tls_with(app.port, "rd.example", root.clone(), with());
    let mut b = Browser::at(at, &origin, &path, TestKey::new());
    b.sign_in("mina");
    // taken back: out at once, and not in again
    app.does(json!({"cmd": "web_app_cert_remove", "id": list[0]["id"]}));
    b.expect(is("web_closed"));
    let page = {
        let mut s = through_tls_with(app.port, "rd.example", root.clone(), with());
        write!(s, "GET /{path} HTTP/1.1\r\nHost: rd.example:{}\r\nConnection: close\r\n\r\n", app.port).unwrap();
        let mut said = vec![];
        let _ = s.read_to_end(&mut said);
        String::from_utf8_lossy(&said).into_owned()
    };
    assert!(page.starts_with("HTTP/1.1 503"), "{page}");
    app.end();
}

#[test]
fn pointers_are_shared_on_the_canvas_and_the_pc_holds_and_puts_out() {
    let mut app = App::start("people");
    app.lock();
    let url = app.web_on();
    let (mut a, mut b, mut out) = (Browser::open(&url), Browser::open(&url), Browser::open(&url));
    a.sign_in("mina");
    b.sign_in("boss");
    let here = json!({"cmd": "pointer", "canvas": true, "k": null});
    let many = |n: usize| move |v: &Value| v["ev"] == "people" && v["list"].as_array().unwrap().len() == n;
    app.pc(here.clone());
    app.pc_expect(many(1));
    let way = json!([[90, 0, 0, 0, 0], [0, 10, -20.5, 300, -40]]);
    let border = routedock_core::graph::BORDER;
    a.send(json!({"cmd": "pointer", "canvas": true, "t": 5000, "k": way, "touch": true}));
    let list = app.pc_expect(many(2));
    assert_eq!(list["may"], true);
    let of = |list: &Value, name: &str| {
        list["list"].as_array().unwrap().iter().find(|p| p["name"] == name).cloned().expect("somebody")
    };
    let (pc, mina) = (of(&list, ""), of(&list, "mina"));
    assert_eq!((&pc["pc"], &pc["id"], &mina["pc"]), (&json!(true), &list["me"], &json!(false)));
    assert_ne!(pc["color"], mina["color"]);
    let moved = app.pc_expect(is("pointer"));
    let floats = json!([[90.0, 0.0, 0.0, 0.0, 0.0], [0.0, 10.0, -20.5, 300.0, -40.0]]);
    assert_eq!((&moved["id"], &moved["t"], &moved["k"]), (&mina["id"], &json!(5000), &floats));
    assert_eq!(moved["touch"], true);
    // one that comes later sees where the others are, at rest; one that did not sign in sees nothing
    b.send(here.clone());
    assert_eq!(b.expect(many(3))["may"], false);
    let seen = b.expect(is("pointer"));
    assert_eq!((&seen["id"], &seen["k"]), (&mina["id"], &json!([[0.0, 10.0, -20.5, 0, 0]])));
    out.send(here.clone());
    out.expect(is("lock"));
    // (no way at all)
    a.send(json!({"cmd": "pointer", "canvas": true, "t": 5050, "k": [[0, border, -border, 0, 0]]}));
    assert_eq!(b.expect(is("pointer"))["k"][0][1], json!(border));
    for k in
        [json!([[0, 1e300, 0, 0, 0]]), json!([[-5, 1, 1, 0, 0]]), json!([[0, 1, 1]]), json!(vec![way[1].clone(); 65])]
    {
        a.send(json!({"cmd": "pointer", "canvas": true, "t": 5100, "k": way}));
        assert!(b.expect(is("pointer"))["k"].is_array());
        a.send(json!({"cmd": "pointer", "canvas": true, "t": 5200, "k": k}));
        assert_eq!(b.expect(is("pointer"))["k"], Value::Null, "{k}");
    }

    // a browser does nothing about the others; the PC confirms it as any change
    let hold = |on: bool| json!({"cmd": "person_hold", "id": mina["id"], "on": on});
    b.refused(hold(true));
    b.refused(json!({"cmd": "person_out", "id": mina["id"]}));
    app.confirmed(hold(true), &USER);
    assert_eq!(of(&app.pc_expect(many(3)), "mina")["held"], true);
    a.expect(|v| v["ev"] == "info" && v["message"].as_str().unwrap().contains("locked your editing"));
    for v in [
        json!({"cmd": "move", "moves": []}),
        json!({"cmd": "start", "id": "a1"}),
        json!({"cmd": "node_action", "id": "a1", "action": "toggle"}),
        json!({"cmd": "delete", "ids": ["s"]}),
    ] {
        a.refused(v);
    }
    // (signing in again changes nothing)
    let mut again = Browser::open(&url);
    again.sign_in("mina");
    again.refused(json!({"cmd": "start", "id": "a1"}));
    // it still looks, and the others work on
    a.send(json!({"cmd": "usage_series", "id": "", "range": "hour"}));
    a.expect(is("usage_series"));
    b.send(json!({"cmd": "edit_open", "id": "s"}));
    b.expect(is("form"));
    app.confirmed(hold(false), &USER);
    a.expect(|v| v["ev"] == "info" && v["message"].as_str().unwrap().contains("edit again"));
    a.send(json!({"cmd": "edit_open", "id": "s"}));
    a.expect(is("form"));

    app.confirmed(json!({"cmd": "person_out", "id": mina["id"]}), &USER);
    a.expect(|v| v["ev"] == "web_session" && v["session"] == "");
    app.pc_expect(many(2));
    b.send(json!({"cmd": "pointer", "canvas": false}));
    app.pc_expect(many(1));
    drop(out);
    app.end();
}

/// The canvas in what comes next that has it as `f` wants it.
fn canvas(f: impl Fn(&Value) -> bool) -> impl Fn(&Value) -> bool {
    move |v| v["ev"] == "graph" && f(&v["canvas"])
}

#[test]
fn every_change_of_the_canvas_reaches_the_others_at_once() {
    let mut app = App::start("canvas-live");
    let id = app.does_note();
    app.lock();
    let url = app.web_on();
    let mut b = Browser::open(&url);
    b.sign_in("boss");
    let node = |c: &Value, key: &str| c["nodes"].as_array().unwrap().iter().find(|n| n["key"] == key).cloned().unwrap();

    // a browser moves a block: the PC has it, and the browser hears of its edit after the canvas with it
    b.send(json!({"cmd": "move", "seq": 7, "blocks": [{"key": "s", "x": 640, "y": 320}]}));
    app.pc_expect(canvas(|c| node(c, "s")["x"] == 640.0 && node(c, "s")["y"] == 320.0));
    let mut had = false;
    expect(&b.rx, |v| {
        had |= canvas(|c| node(c, "s")["x"] == 640.0)(v);
        v["ev"] == "seen" && v["seq"] == 7
    })
    .expect("not told that its edit was done");
    assert!(had, "told before the canvas came");

    // and the PC's changes reach the browser
    let own = |app: &mut App, v: Value| {
        app.pc(v);
        if expect(&app.rx, |v| v["ev"] == "lock_confirm").is_some() {
            app.pc(json!({"cmd": "lock_unlock", "kind": "password", "text": *USER}));
        }
    };
    app.pc(json!({"cmd": "move", "blocks": [{"key": "s", "x": 100, "y": 60}]}));
    b.expect(canvas(|c| node(c, "s")["x"] == 100.0));
    own(
        &mut app,
        json!({"cmd": "line", "from": "a1", "out": 0, "to": "s", "in": 0, "shape": "straight", "points": [[5, 6]]}),
    );
    b.expect(canvas(|c| c.to_string().contains("[5.0,6.0]")));
    own(&mut app, json!({"cmd": "line_shape", "shape": "straight"}));
    b.expect(canvas(|c| c.to_string().contains("\"straight\"")));
    own(&mut app, json!({"cmd": "note", "op": "move", "id": id, "x": 11, "y": 12}));
    b.expect(canvas(|c| c["notes"][0]["x"] == 11.0));
    own(&mut app, json!({"cmd": "note", "op": "text", "id": id, "text": "written"}));
    b.expect(canvas(|c| c["notes"][0]["text"] == "written"));
    // (a block's settings)
    app.pc(json!({"cmd": "edit_open", "id": "s"}));
    app.pc_expect(is("form"));
    own(&mut app, json!({"cmd": "edit_save", "id": "s", "values": {"name": "Renamed"}}));
    b.expect(canvas(|c| node(c, "s")["title"] == "Renamed"));
    app.end();
}

#[test]
fn chat_reaches_only_those_on_the_canvas_now() {
    let mut app = App::start("chat");
    app.lock();
    app.account("eve", &["see"]);
    let url = app.web_on();
    let (mut a, mut b) = (Browser::open(&url), Browser::open(&url));
    a.sign_in("boss");
    b.sign_in("eve");
    let here = json!({"cmd": "pointer", "canvas": true, "k": null});
    let say = |text: &str| json!({"cmd": "chat", "text": text});
    app.pc(here.clone());
    app.pc_expect(is("people"));
    // (not on the canvas: neither heard nor sent anything)
    a.send(say("before"));
    a.send(here.clone());
    a.send(say("  one\n\u{202e}two\u{0} "));
    let got = app.pc_expect(is("chat"));
    assert_eq!((&got["text"], &got["pc"]), (&json!("one two"), &json!(false)));
    assert_eq!(a.expect(is("chat"))["text"], "one two", "its sender has it too");
    // one that comes later has none of it, and may talk though it may only look
    b.send(here);
    b.expect(is("people"));
    b.send(say(&"가".repeat(300)));
    let got = b.expect(is("chat"));
    assert_eq!((&got["name"], got["text"].as_str().unwrap().chars().count()), (&json!("eve"), 200));
    a.expect(is("chat"));
    // too many at once are dropped, also after leaving and coming back
    for i in 0..9 {
        b.send(say(&i.to_string()));
    }
    b.send(json!({"cmd": "pointer", "canvas": false}));
    b.send(json!({"cmd": "pointer", "canvas": true, "k": null}));
    b.send(say("again"));
    // (one browser's messages keep their order, two browsers' may cross: this is told after all of them)
    b.send(json!({"cmd": "doing", "keys": ["s"]}));
    let mut heard = vec![];
    a.expect(|v| {
        if v["ev"] == "chat" {
            heard.push(v["text"].as_str().unwrap().to_string());
        }
        v["ev"] == "doing"
    });
    assert_eq!(heard, ["0", "1", "2", "3", "4"]);
    app.end();
}

#[test]
fn what_somebody_is_at_is_shared_and_only_who_may_edit_moves_anything() {
    let mut app = App::start("doing");
    app.lock();
    app.account("eve", &["see"]);
    let url = app.web_on();
    let (mut a, mut b) = (Browser::open(&url), Browser::open(&url));
    a.sign_in("boss");
    b.sign_in("eve");
    let here = json!({"cmd": "pointer", "canvas": true, "k": null});
    app.pc(here.clone());
    app.pc_expect(is("people"));
    let at = json!({"cmd": "doing", "keys": ["s", 5], "links": [["a1", 0, "s", 0], ["a1"]], "box": [0, 1, 2, 3],
        "at": [["s", 10, 20.5], ["v", 1e300, 0]], "notes": [["n", 1, 2]], "text": ["n", "typed"],
        "lines": [{"from": "a1", "out": 0, "to": "s", "in": 0, "points": [[1, 2], [3]]}], "more": 1});
    // (not on the canvas: nobody hears of it)
    a.send(at.clone());
    a.send(here.clone());
    a.send(at.clone());
    let said = app.pc_expect(is("doing"));
    let boss = said["id"].clone();
    let seen = json!({"keys": ["s"], "links": [["a1", 0, "s", 0]], "box": [0.0, 1.0, 2.0, 3.0]});
    let mut all = seen.clone();
    all["at"] = json!([["s", 10.0, 20.5]]);
    all["notes"] = json!([["n", 1.0, 2.0]]);
    all["text"] = json!(["n", "typed"]);
    all["lines"] = json!([{"from": "a1", "out": 0, "to": "s", "in": 0, "points": [[1.0, 2.0]]}]);
    assert_eq!(said["doing"], all);
    // one that comes later, and may only look: it sees, and moves nothing itself
    b.send(here.clone());
    assert_eq!(b.expect(is("doing"))["doing"], all);
    b.send(at.clone());
    assert_eq!(a.expect(is("doing"))["doing"], seen);
    app.pc_expect(is("doing"));
    // held: what was dragged goes back
    app.confirmed(json!({"cmd": "person_hold", "id": boss, "on": true}), &USER);
    assert_eq!(app.pc_expect(is("doing"))["doing"], seen);
    a.send(at);
    a.send(json!({"cmd": "doing"}));
    assert_eq!(app.pc_expect(is("doing"))["doing"], json!({}));
    app.end();
}
