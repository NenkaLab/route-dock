//! The web app as a browser meets it: signing in, what is refused, the settings behind the admin's password, and
//! what is left when the app lock goes. The window's side is beside it, as each must not open the other.

use base64::Engine;
use routedock::{controller, ipc};
use serde_json::{Value, json};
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

fn expect(rx: &News, f: impl Fn(&Value) -> bool) -> Option<Value> {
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
                "sub_serve_secret": SECRETS[2], "web_ui_secret": SECRETS[3],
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
        let rx = reader(&w, |r, tx| ipc::messages(r).for_each(|v| drop(tx.send(v))));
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

    /// The web app on: its address.
    fn web_on(&mut self, password: &str) -> String {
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
        self.rx = reader(&self.w, |r, tx| ipc::messages(r).for_each(|v| drop(tx.send(v))));
        self.pc_expect(is("hello"));
        self
    }

    /// Turns the dashboard on at `port`, kept there.
    fn dashboard(&mut self, port: u16) {
        let mut values = self.settings.clone();
        (values["web_ui"], values["web_ui_port_auto"], values["web_ui_port"]) =
            (json!(true), json!(false), json!(port));
        values["web_ui_host"] = json!("127.0.0.1");
        self.confirmed(json!({"cmd": "settings_save", "values": values}), &USER);
        self.pc_expect(|v| v["settings"]["values"]["web_ui_url"].as_str().is_some_and(|u| !u.is_empty()));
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
}

impl Browser {
    fn open(url: &str) -> Browser {
        let (host, path) = url.strip_prefix("http://").unwrap().split_once('/').unwrap();
        let mut s = TcpStream::connect(host).unwrap();
        let key = base64::engine::general_purpose::STANDARD.encode([7u8; 16]);
        write!(
            s,
            "GET /{path}ws HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\nConnection: Upgrade\r\nUpgrade: \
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
        Browser { s, rx, all }
    }

    fn send(&mut self, v: Value) {
        let text = v.to_string();
        let mut out = vec![0x81, 0x80 | 126];
        out.extend((text.len() as u16).to_be_bytes());
        // (masked with zeros)
        out.extend([0; 4]);
        out.extend(text.bytes());
        self.s.write_all(&out).unwrap();
    }

    #[track_caller]
    fn expect(&self, f: impl Fn(&Value) -> bool) -> Value {
        expect(&self.rx, f).expect("the browser was not told")
    }

    fn password(&mut self, text: &str) {
        self.send(json!({"cmd": "lock_unlock", "kind": "password", "text": text}));
    }

    /// Signed in: its token and what it was told.
    #[track_caller]
    fn sign_in(&mut self, text: &str) -> (String, Value) {
        self.send(json!({"cmd": "hello", "session": ""}));
        self.expect(is("hello"));
        self.password(text);
        let token = self.expect(is("web_session"))["session"].as_str().unwrap().to_string();
        (token, self.expect(is("hello")))
    }

    /// `v` is not done, and this says why it is not (an "error", or the lock's own refusal).
    #[track_caller]
    fn refused(&mut self, v: Value) {
        self.send(v.clone());
        let said = self.expect(|e| e["ev"] == "lock_refused" || e["ev"] == "lock_confirm");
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
    let url = app.web_on(&USER);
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
    b.password("not it at all");
    assert_eq!(b.expect(is("lock_error"))["code"], "wrong");
    b.password(&USER);
    assert_eq!(b.expect(is("lock_error"))["code"], "wait");
    std::thread::sleep(Duration::from_millis(1100));
    b.password("nor this one");
    assert_eq!(b.expect(is("lock_error"))["code"], "wrong");
    assert_eq!(app.fails(), 0);
    std::thread::sleep(Duration::from_millis(2100));
    let (token, hello) = b.sign_in(&USER);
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
        json!({"cmd": "web_ui_rotate"}),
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
    other.sign_in(&USER);
    b.send(json!({"cmd": "rename", "key": "a1", "name": "renamed"}));
    b.expect(is("lock_confirm"));
    other.password(&USER);
    other.expect(is("lock"));
    assert!(!b.all.lock().unwrap().contains("renamed"));
    b.password(&USER);
    b.expect(|v| v["ev"] == "graph" && v["cards"][0]["name"] == "renamed");
    b.send(json!({"cmd": "rename", "key": "a1", "name": "again"}));
    b.expect(is("lock_confirm"));
    b.send(json!({"cmd": "lock_cancel"}));
    b.expect(is("lock_refused"));

    // the page loaded again is still signed in; signed out, its token is worth nothing
    let mut again = Browser::open(&url);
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
    let url = app.web_on(&USER);
    let mut b = Browser::open(&url);
    b.send(json!({"cmd": "hello", "session": "", "language": "ko", "tech_terms": false}));
    b.expect(is("hello"));
    b.password(&USER);
    b.expect(is("web_session"));
    let hello = b.expect(is("hello"));
    let mut plain = Browser::open(&url);
    let (_, english) = plain.sign_in(&USER);
    let said = |text: &str| routedock_core::i18n::in_words("ko", false, || routedock_core::i18n::tr(text));
    let theme = |v: &Value| v["settings"]["themes"][1].clone();
    assert_eq!((theme(&hello), theme(&english)), (json!(said("Light")), json!("Light")));
    assert_ne!(hello["add_menu"], english["add_menu"]);
    assert_ne!(hello["canvas"], english["canvas"]);

    // the board after a change, a form, a refusal and the log: each in its own
    b.send(json!({"cmd": "rename", "key": "a1", "name": "renamed"}));
    b.expect(is("lock_confirm"));
    b.password(&USER);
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
    let url = app.web_on(&USER);
    let mut b = Browser::open(&url);
    b.sign_in(&USER);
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
    b.password(&USER);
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
    b.password(&USER);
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
    b.password(&USER);
    assert_eq!(b.expect(is("notice"))["ok"], false);

    // signed out, its draft is gone
    open(&mut b, "a1");
    b.send(json!({"cmd": "lock_now"}));
    b.expect(is("lock"));
    std::thread::sleep(Duration::from_millis(1100));
    b.password(&USER);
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
    let url = app.web_on(&USER);
    let mut b = Browser::open(&url);
    b.sign_in(&USER);
    b.send(json!({"cmd": "wizard_info"}));
    let info = b.expect(is("wizard_info"));
    assert_eq!((&info["pc_can"], &info["exits"][0][1]), (&json!(false), &json!("Up")));
    let spec =
        json!({"cmd": "wizard_make", "use": "app", "name": "pc", "port": info["port"], "exit": {"kind": "direct"}});
    b.send(spec);
    b.expect(is("lock_confirm"));
    b.password(&USER);
    assert_eq!(b.expect(is("wizard"))["address"]["name"], "pc");
    // one added on the board opens its editor
    b.send(json!({"cmd": "add", "what": "router", "x": 0, "y": 0}));
    b.expect(is("lock_confirm"));
    b.password(&USER);
    assert_eq!(b.expect(is("form"))["kind"], "router");
    b.told_no_secret();
    app.end();
}

#[test]
fn the_pc_sees_who_is_signed_in_and_signs_one_out() {
    let mut app = App::start("who");
    app.lock();
    let url = app.web_on(&USER);
    let (mut a, mut b) = (Browser::open(&url), Browser::open(&url));
    a.sign_in(&USER);
    b.sign_in(&USER);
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
    let url = app.web_on(&USER);
    let mut b = Browser::open(&url);
    b.sign_in(&USER);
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

#[test]
fn the_dashboard_and_the_web_app_share_a_port_one_at_a_time() {
    let mut app = App::start("dash");
    app.lock();
    let port = app.port;
    app.dashboard(port);
    // the dashboard has it: the web app waits until told to take its place
    app.confirmed(json!({"cmd": "web_app", "on": true}), &USER);
    app.pc_expect(is("error"));
    let told = app.pc_expect(is("settings"))["settings"]["values"].clone();
    assert_eq!((&told["web_app"], &told["web_app_dashboard"]), (&json!("off"), &json!(true)));
    app.confirmed(json!({"cmd": "web_app_instead"}), &USER);
    let told = app.pc_expect(|v| v["settings"]["values"]["web_app"] == "on")["settings"]["values"].clone();
    assert_eq!(told["web_ui"], false);
    assert!(get(told["web_app_url"].as_str().unwrap()).contains("200 OK"));

    // the dashboard on a port of its own: both
    let mut other = routedock_core::util::free_port().unwrap();
    while other == port {
        other = routedock_core::util::free_port().unwrap();
    }
    app.dashboard(other);
    app.pc(json!({"cmd": "web_app", "on": true}));
    for p in [port, other] {
        assert!(TcpStream::connect(("127.0.0.1", p)).is_ok(), "{p}");
    }
    app.end();
}

#[test]
fn a_port_in_use_at_the_start_is_taken_once_it_is_free() {
    let mut app = App::start("busy");
    app.lock();
    let url = app.web_on(&USER);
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
fn the_settings_open_for_the_admin_alone() {
    let mut app = App::start("admin");
    app.lock();
    let url = app.web_on(&USER);
    let mut b = Browser::open(&url);
    b.sign_in(&USER);
    app.confirmed(json!({"cmd": "lock_admin", "on": true, "kind": "password", "text": *ADMIN}), &USER);
    app.pc_expect(|v| v["lock"]["admin_separate"] == true);
    // (other ways to sign in: everybody does so again)
    b.expect(|v| v["ev"] == "web_session" && v["session"] == "");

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
    // (a user has a password too: nothing says that it must be the admin's)
    let (_, hello) = b.sign_in(&USER);
    assert_eq!(hello["lock"]["admin_password"], false);
    assert_eq!((&hello["web"]["admin"], &hello["settings"]["closed"]), (&json!("locked"), &json!(true)));
    assert!(hello["settings"]["values"]["timeout"].is_null());
    b.refused(json!({"cmd": "settings_save", "values": {"timeout": 5}}));
    b.send(json!({"cmd": "lock_settings_open"}));
    assert_eq!(b.expect(is("lock_confirm"))["admin"], true);
    b.password(&USER);
    assert_eq!(b.expect(is("lock_error"))["code"], "admin_needed");
    b.password(&ADMIN);
    let open = b.expect(|v| v["ev"] == "settings" && v["settings"]["closed"] == false);
    assert_eq!(open["settings"]["values"]["timeout"], 60);
    // one with anything it may not set is not taken at all
    for (key, value) in [
        ("web_ui", json!(true)),
        ("web_app_port", json!(1)),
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
    b.password(&ADMIN);
    b.expect(|v| v["ev"] == "settings" && v["settings"]["values"]["timeout"] == 77);
    let pc = app.pc_expect(|v| v["ev"] == "settings" && v["settings"]["values"]["timeout"] == 77);
    let now = &pc["settings"]["values"];
    assert_eq!((&now["web_ui"], &now["web_app_port"]), (&json!(false), &json!(app.port)));
    assert_eq!((&now["log_dir"], &now["run_as_admin"]), (&json!(""), &json!(false)));
    assert_eq!((&now["language"], &now["check_updates"]), (&json!(0), &json!(false)));
    // a backup now, where this PC keeps them
    b.send(json!({"cmd": "backup_now", "what": "settings"}));
    b.expect(is("lock_confirm"));
    b.password(&ADMIN);
    b.expect(|v| v["settings"]["settings_backup_last"].as_str().is_some_and(|t| !t.is_empty()));
    b.told_no_secret();
    app.end();
}

#[test]
fn the_admins_code_is_asked_of_the_admin_alone() {
    let mut app = App::start("admin-code");
    app.lock();
    let url = app.web_on(&USER);
    app.confirmed(json!({"cmd": "lock_admin", "on": true, "kind": "password", "text": *ADMIN}), &USER);
    app.pc_expect(|v| v["lock"]["admin_separate"] == true);
    app.pc(json!({"cmd": "lock_otp_new", "admin": true}));
    let new = app.pc_expect(is("lock_otp_new"));
    let secret = routedock_core::totp::unbase32(new["secret"].as_str().unwrap()).unwrap();
    let code = |ahead: i64| {
        let step = routedock_core::totp::step_of(routedock_core::lock::now()) + ahead;
        format!("{:06}", routedock_core::totp::code_at(&secret, step))
    };
    app.confirmed(json!({"cmd": "lock_otp_on", "code": code(0), "when": "change"}), &ADMIN);
    app.pc_expect(|v| v["ev"] == "lock" && v["lock"]["codes"] == json!({"user": "", "admin": "change"}));
    let mut b = Browser::open(&url);
    b.sign_in(&USER);
    b.send(json!({"cmd": "lock_settings_open"}));
    b.expect(is("lock_confirm"));
    b.password(&ADMIN);
    b.expect(is("lock_otp"));
    b.send(json!({"cmd": "lock_otp", "text": code(1)}));
    b.expect(|v| v["ev"] == "settings" && v["settings"]["closed"] == false);
    // to sign in as well, though it is only for changes
    let mut other = Browser::open(&url);
    other.password(&ADMIN);
    other.expect(is("lock_otp"));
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
        let rx = reader(&w, |r, tx| ipc::messages(r).for_each(|v| drop(tx.send(v))));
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
    let url = app.web_on(&USER);
    let mut b = Browser::open(&url);
    let (token, _) = b.sign_in(&USER);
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
    let url = app.web_on(&USER);
    let mut b = Browser::open(&url);
    b.send(json!({"cmd": "hello", "session": token}));
    assert_eq!(b.expect(is("hello"))["lock"]["locked"], true);
    // off: nothing answers
    app.confirmed(json!({"cmd": "web_app", "on": false}), &USER);
    app.pc_expect(|v| v["ev"] == "settings" && v["settings"]["values"]["web_app"] == "off");
    assert!(TcpStream::connect(("127.0.0.1", app.port)).is_err());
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
    app.web_on(&USER);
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

    // only through a card: this PC, where the cards' engines are, still gets an answer
    save(&mut app, json!({"web_app_cards_only": true}), &|v| {
        v["web_app_cards_only"] == true && v["web_app_url_far"] != ""
    });
    assert!(far(app.port).unwrap().starts_with("HTTP/1.1 403"));

    // one that cannot be read: shut, not another in its place
    let gone = app.home.join("gone.pem").display().to_string();
    let files = json!({"web_ui_tls": 2, "web_ui_cert_file": gone, "web_ui_key_file": gone});
    let told = save(&mut app, files, &|v| v["web_app_shut"] != "");
    assert_eq!(text(&told, "web_app_url_far"), "");
    assert!(far(app.port).is_none() && get(&text(&told, "web_app_url")).contains("200 OK"));
    app.end();
}

#[test]
fn the_sign_in_page_says_when_only_the_admin_has_a_password() {
    let mut app = App::start("adminonly");
    let policy = json!({"lock_on_open": false, "idle_minutes": 0, "lock_on_os_lock": false, "grace_minutes": 0,
        "wipe_after": 0, "autostart": "prompt"});
    app.pc(json!({"cmd": "lock_setup", "kind": "pin", "text": "135790", "words": 12, "policy": policy}));
    app.pc_expect(is("lock_phrase"));
    app.pc(json!({"cmd": "lock_admin", "on": true, "kind": "password", "text": *ADMIN}));
    app.pc_expect(is("lock_confirm"));
    app.pc(json!({"cmd": "lock_unlock", "kind": "pin", "text": "135790"}));
    app.pc_expect(|v| v["lock"]["admin_separate"] == true);
    let url = app.web_on(&ADMIN);
    let mut b = Browser::open(&url);
    b.send(json!({"cmd": "hello", "session": ""}));
    let hello = b.expect(is("hello"));
    assert_eq!((&hello["lock"]["locked"], &hello["lock"]["admin_password"]), (&json!(true), &json!(true)));
    b.password(&ADMIN);
    assert_eq!(b.expect(|v| v["ev"] == "hello" && v["lock"]["locked"] == false)["web"]["admin"], "locked");
    app.end();
}
