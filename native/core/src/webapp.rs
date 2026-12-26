//! The web app's server: the window's own screens in a browser (native/ui built to wasm), and a WebSocket to the
//! controller (app/src/controller/webapp.rs), which decides what a connection may see and do. This part only serves
//! files and carries messages.
//!
//! It listens on 127.0.0.1 alone: other devices need HTTPS, which it does not speak yet (docs/design/web-app.md).

use base64::Engine;
use bytes::Bytes;
use futures_util::{SinkExt, StreamExt};
use http::header::{self, HeaderMap, HeaderValue};
use serde_json::Value;
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio_tungstenite::{
    WebSocketStream,
    tungstenite::{Message, protocol::Role, protocol::WebSocketConfig},
};

/// connections at once, signed in or not
const MOST: usize = 32;
/// a message from a browser that has signed in, and from one that has not
const MESSAGE_MAX: usize = 1024 * 1024;
const STRANGER_MAX: usize = 16 * 1024;
/// messages waiting for a slow browser: past this it is cut off (it comes back and gets everything anew)
const QUEUE: usize = 2048;
/// an answer to a ping is due within two of these
const PING: Duration = Duration::from_secs(25);
/// client numbers: far from the windows', which count up from 0
const FIRST: u64 = 1 << 40;

pub enum Event {
    Open(u64, Peer),
    Text(u64, Value),
    Closed(u64),
}

pub type On = Arc<dyn Fn(Event) + Send + Sync>;

/// The way to one browser. Dropped, its connection closes.
pub struct Peer {
    tx: mpsc::Sender<String>,
    known: Arc<AtomicBool>,
}

impl Peer {
    pub fn send(&self, v: &Value) -> std::io::Result<()> {
        self.tx.try_send(v.to_string()).map_err(|e| std::io::Error::other(e.to_string()))
    }

    /// It signed in (or no longer is): longer messages are taken from it.
    pub fn known(&self, yes: bool) {
        self.known.store(yes, Ordering::Relaxed);
    }
}

struct File {
    kind: &'static str,
    body: Bytes,
}

/// What is served under the secret path.
struct Files {
    list: HashMap<String, File>,
    /// the page's own script, as the content policy names it
    script: String,
}

impl Files {
    /// The build in `dir` (native/ui/web/build.py): only what is there now, by name, so no path leads elsewhere.
    fn read(dir: &Path) -> std::io::Result<Files> {
        let mut list = HashMap::new();
        for (under, dir) in [("", dir.to_path_buf()), ("fonts/", dir.join("fonts")), ("lang/", dir.join("lang"))] {
            for e in std::fs::read_dir(dir)?.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                let Some(name) = name.strip_suffix(".gz") else { continue };
                let kind = match name.rsplit_once('.').map(|(_, ext)| ext) {
                    Some("html") => "text/html; charset=utf-8",
                    Some("js") => "text/javascript; charset=utf-8",
                    Some("wasm") => "application/wasm",
                    Some("ttf") => "font/ttf",
                    Some("json") => "application/json",
                    _ => continue,
                };
                list.insert(format!("{under}{name}"), File { kind, body: std::fs::read(e.path())?.into() });
            }
        }
        let mut page = String::new();
        let index = list.get("index.html").ok_or_else(|| std::io::Error::other("index.html.gz is missing"))?;
        std::io::Read::read_to_string(&mut flate2::read::GzDecoder::new(&index.body[..]), &mut page)?;
        let script = page
            .split_once("<script type=\"module\">")
            .and_then(|(_, rest)| rest.split_once("</script>"))
            .map(|(script, _)| script)
            .ok_or_else(|| std::io::Error::other("index.html has no script"))?;
        use sha2::Digest;
        let script = base64::engine::general_purpose::STANDARD.encode(sha2::Sha256::digest(script.as_bytes()));
        Ok(Files { list, script: format!("'sha256-{script}'") })
    }
}

struct Ctx {
    port: u16,
    secret: String,
    files: Files,
    /// why nobody can sign in (a title, what to do): the only thing shown while there is one
    notice: RwLock<Option<(String, String)>>,
    on: On,
    next: AtomicU64,
    open: AtomicUsize,
}

pub struct Server {
    pub port: u16,
    ctx: Arc<Ctx>,
    rt: Option<tokio::runtime::Runtime>,
}

impl Server {
    pub fn start(port: u16, secret: &str, dir: &Path, on: On) -> std::io::Result<Server> {
        let files = Files::read(dir)?;
        let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("web-app")
            .enable_all()
            .build()?;
        let ctx = Arc::new(Ctx {
            port,
            secret: secret.into(),
            files,
            notice: RwLock::default(),
            on,
            next: AtomicU64::new(FIRST),
            open: AtomicUsize::new(0),
        });
        let c = ctx.clone();
        rt.spawn(async move {
            let Ok(listener) = tokio::net::TcpListener::from_std(listener) else { return };
            loop {
                match listener.accept().await {
                    Ok((s, peer)) => {
                        tokio::spawn(connection(s, peer, c.clone()));
                    }
                    Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
                }
            }
        });
        Ok(Server { port, ctx, rt: Some(rt) })
    }

    pub fn secret(&self) -> &str {
        &self.ctx.secret
    }

    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}/{}/", self.port, self.ctx.secret)
    }

    /// Only this is shown from now on (None: the app again). Those connected are the caller's to close.
    pub fn set_notice(&self, notice: Option<(String, String)>) {
        *self.ctx.notice.write().unwrap_or_else(|e| e.into_inner()) = notice;
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        if let Some(rt) = self.rt.take() {
            rt.shutdown_timeout(Duration::from_secs(1));
        }
    }
}

type Answer = http::Response<http_body_util::Full<Bytes>>;

async fn connection(s: tokio::net::TcpStream, peer: SocketAddr, ctx: Arc<Ctx>) {
    // (it is bound to this PC; should that ever change, plain HTTP still goes no further)
    if !peer.ip().is_loopback() || !s.local_addr().is_ok_and(|a| a.ip().is_loopback()) {
        return;
    }
    let _ = s.set_nodelay(true);
    let svc = hyper::service::service_fn(move |req: http::Request<hyper::body::Incoming>| {
        let ctx = ctx.clone();
        async move { Ok::<_, std::convert::Infallible>(answer(req, &ctx)) }
    });
    let _ = hyper::server::conn::http1::Builder::new()
        .timer(hyper_util::rt::TokioTimer::new())
        .header_read_timeout(Duration::from_secs(30))
        .max_buf_size(32 * 1024)
        .serve_connection(hyper_util::rt::TokioIo::new(s), svc)
        .with_upgrades()
        .await;
}

fn plain(status: u16, kind: &'static str, body: impl Into<Bytes>) -> Answer {
    let mut r = http::Response::new(http_body_util::Full::new(body.into()));
    *r.status_mut() = http::StatusCode::from_u16(status).unwrap_or(http::StatusCode::INTERNAL_SERVER_ERROR);
    let h = r.headers_mut();
    for (name, value) in [
        (header::CONTENT_TYPE, kind),
        (header::CACHE_CONTROL, "no-store"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::REFERRER_POLICY, "no-referrer"),
        (header::X_FRAME_OPTIONS, "DENY"),
        (header::CONTENT_SECURITY_POLICY, "default-src 'none'; frame-ancestors 'none'"),
    ] {
        h.insert(name, HeaderValue::from_static(value));
    }
    h.insert("cross-origin-opener-policy", HeaderValue::from_static("same-origin"));
    h.insert("cross-origin-resource-policy", HeaderValue::from_static("same-origin"));
    r
}

fn one(h: &HeaderMap, name: header::HeaderName) -> Option<&str> {
    let mut all = h.get_all(name).iter();
    let first = all.next()?.to_str().ok()?;
    all.next().is_none().then_some(first)
}

/// The address asked for, if it is one of this server's own: another name that points here is somebody else's page
/// (DNS rebinding).
fn own_host(h: &HeaderMap, port: u16) -> Option<&str> {
    let host = one(h, header::HOST)?;
    let (name, at) = host.rsplit_once(':').unwrap_or((host, "80"));
    (matches!(name, "127.0.0.1" | "localhost") && at.parse() == Ok(port)).then_some(host)
}

fn answer(req: http::Request<hyper::body::Incoming>, ctx: &Arc<Ctx>) -> Answer {
    let h = req.headers();
    // (a proxy on this PC brings others in as if they were here)
    let brought = ["forwarded", "x-forwarded-for", "x-forwarded-host", "x-forwarded-proto", "x-real-ip"];
    let Some(host) = own_host(h, ctx.port).filter(|_| !brought.iter().any(|b| h.contains_key(*b))) else {
        return plain(403, "text/plain; charset=utf-8", "This address is for this PC only.");
    };
    let host = host.to_string();
    let path = req.uri().path().strip_prefix('/').and_then(|p| p.split_once('/'));
    let Some((secret, name)) = path else { return plain(404, "text/plain", "") };
    if !same(secret, &ctx.secret) {
        return plain(404, "text/plain", "");
    }
    if req.method() != http::Method::GET {
        return plain(405, "text/plain", "");
    }
    let notice = ctx.notice.read().unwrap_or_else(|e| e.into_inner()).clone();
    if name == "ws" {
        return if notice.is_some() { plain(403, "text/plain", "") } else { upgrade(req, &host, ctx) };
    }
    if let Some((title, text)) = notice {
        return if name.is_empty() { notice_page(&title, &text) } else { plain(404, "text/plain", "") };
    }
    let name = if name.is_empty() { "index.html" } else { name };
    let Some(file) = ctx.files.list.get(name) else { return plain(404, "text/plain", "") };
    let mut r = plain(200, file.kind, file.body.clone());
    let h = r.headers_mut();
    h.insert(header::CONTENT_ENCODING, HeaderValue::from_static("gzip"));
    if name == "index.html" {
        // (Safari does not take 'self' for a WebSocket)
        let policy = format!(
            "default-src 'none'; script-src 'self' 'wasm-unsafe-eval' {}; style-src 'unsafe-inline'; \
             connect-src 'self' ws://{host}; img-src 'self' data: blob:; font-src 'self' data: blob:; \
             base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
            ctx.files.script
        );
        if let Ok(policy) = HeaderValue::from_str(&policy) {
            h.insert(header::CONTENT_SECURITY_POLICY, policy);
        }
    } else {
        // (named by what is in them)
        h.insert(header::CACHE_CONTROL, HeaderValue::from_static("private, max-age=31536000, immutable"));
    }
    r
}

fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn notice_page(title: &str, text: &str) -> Answer {
    let safe = |t: &str| t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let page = format!(
        "<!doctype html><html lang=\"{}\"><meta charset=\"utf-8\"><meta name=\"viewport\" \
         content=\"width=device-width\"><title>RouteDock</title><style>:root{{color-scheme:light dark}}body{{margin:0;\
         min-height:100vh;display:grid;place-items:center;font:16px/1.7 system-ui,sans-serif}}main{{max-width:420px;\
         padding:24px;text-align:center}}h1{{font-size:24px;font-weight:400;line-height:1.45}}p{{opacity:.8}}</style>\
         <main><h1>{}</h1><p>{}</p></main></html>",
        crate::i18n::current().replace('_', "-"),
        safe(title),
        safe(text)
    );
    let mut r = plain(200, "text/html; charset=utf-8", page);
    r.headers_mut().insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'"),
    );
    r
}

/// The WebSocket, for a page of this server only.
fn upgrade(mut req: http::Request<hyper::body::Incoming>, host: &str, ctx: &Arc<Ctx>) -> Answer {
    let h = req.headers();
    let has =
        |name, what: &str| one(h, name).is_some_and(|v| v.split(',').any(|w| w.trim().eq_ignore_ascii_case(what)));
    if one(h, header::ORIGIN) != Some(&format!("http://{host}")) {
        return plain(403, "text/plain", "");
    }
    let key = one(h, header::SEC_WEBSOCKET_KEY).map(String::from);
    let asked = has(header::UPGRADE, "websocket") && has(header::CONNECTION, "upgrade");
    let (Some(key), true, true) = (key, asked, one(h, header::SEC_WEBSOCKET_VERSION) == Some("13")) else {
        return plain(400, "text/plain", "");
    };
    if ctx.open.fetch_add(1, Ordering::SeqCst) >= MOST {
        ctx.open.fetch_sub(1, Ordering::SeqCst);
        return plain(503, "text/plain", "");
    }
    let sum = ring::digest::digest(
        &ring::digest::SHA1_FOR_LEGACY_USE_ONLY,
        format!("{key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11").as_bytes(),
    );
    let accept = base64::engine::general_purpose::STANDARD.encode(sum);
    let (up, ctx) = (hyper::upgrade::on(&mut req), ctx.clone());
    tokio::spawn(async move {
        if let Ok(io) = up.await {
            talk(io, &ctx).await;
        }
        ctx.open.fetch_sub(1, Ordering::SeqCst);
    });
    let mut r = http::Response::new(http_body_util::Full::default());
    *r.status_mut() = http::StatusCode::SWITCHING_PROTOCOLS;
    let h = r.headers_mut();
    h.insert(header::UPGRADE, HeaderValue::from_static("websocket"));
    h.insert(header::CONNECTION, HeaderValue::from_static("Upgrade"));
    if let Ok(accept) = HeaderValue::from_str(&accept) {
        h.insert(header::SEC_WEBSOCKET_ACCEPT, accept);
    }
    r
}

async fn talk(io: hyper::upgrade::Upgraded, ctx: &Ctx) {
    let limits = WebSocketConfig::default().max_message_size(Some(MESSAGE_MAX)).max_frame_size(Some(MESSAGE_MAX));
    let ws = WebSocketStream::from_raw_socket(hyper_util::rt::TokioIo::new(io), Role::Server, Some(limits)).await;
    let (mut out, mut inp) = ws.split();
    let (tx, mut rx) = mpsc::channel(QUEUE);
    let known = Arc::new(AtomicBool::new(false));
    let n = ctx.next.fetch_add(1, Ordering::Relaxed);
    (ctx.on)(Event::Open(n, Peer { tx, known: known.clone() }));
    let mut ping = tokio::time::interval(PING);
    let mut heard = tokio::time::Instant::now();
    loop {
        tokio::select! {
            msg = rx.recv() => {
                let Some(text) = msg else { break };
                // (a browser that takes nothing in holds up only itself)
                let sent = tokio::time::timeout(PING, out.send(Message::text(text))).await;
                if !matches!(sent, Ok(Ok(()))) {
                    break;
                }
            }
            msg = inp.next() => {
                heard = tokio::time::Instant::now();
                match msg {
                    Some(Ok(Message::Text(text))) => {
                        if !known.load(Ordering::Relaxed) && text.len() > STRANGER_MAX {
                            break;
                        }
                        if let Ok(v) = serde_json::from_str::<Value>(&text) {
                            (ctx.on)(Event::Text(n, v));
                        }
                    }
                    Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
                    _ => break,
                }
            }
            _ = ping.tick() => {
                if heard.elapsed() > PING * 2 || out.send(Message::Ping(Bytes::new())).await.is_err() {
                    break;
                }
            }
        }
    }
    let _ = tokio::time::timeout(Duration::from_secs(1), out.close()).await;
    (ctx.on)(Event::Closed(n));
}

/// Whether something else has `port` on this PC.
pub fn port_taken(port: u16) -> bool {
    std::net::TcpListener::bind((IpAddr::from(Ipv4Addr::LOCALHOST), port)).is_err()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::sync::Mutex;

    const SECRET: &str = "0123456789abcdef";

    fn site() -> std::path::PathBuf {
        static N: AtomicUsize = AtomicUsize::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("routedock-webapp-{}-{n}", std::process::id()));
        let put = |name: &str, text: &str| {
            let to = dir.join(name);
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            let mut gz = flate2::write::GzEncoder::new(vec![], flate2::Compression::fast());
            gz.write_all(text.as_bytes()).unwrap();
            std::fs::write(to, gz.finish().unwrap()).unwrap();
        };
        put("index.html.gz", "<title>x</title><script type=\"module\">start()</script>");
        put("app.1.wasm.gz", "wasm");
        put("fonts/a.ttf.gz", "font");
        put("lang/ko.json.gz", "{}");
        dir
    }

    type Seen = Arc<Mutex<Vec<Event>>>;

    fn server() -> (Server, Seen) {
        let seen = Seen::default();
        let to = seen.clone();
        let s = Server::start(0, SECRET, &site(), Arc::new(move |e| to.lock().unwrap().push(e))).unwrap();
        (s, seen)
    }

    fn ask(port: u16, path: &str, host: &str, more: &str) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        write!(s, "GET {path} HTTP/1.1\r\nHost: {host}\r\n{more}Connection: close\r\n\r\n").unwrap();
        let mut out = vec![];
        let _ = s.read_to_end(&mut out);
        String::from_utf8_lossy(&out).into_owned()
    }

    #[test]
    fn only_its_own_files_and_only_under_the_secret() {
        let (s, _) = server();
        let host = format!("127.0.0.1:{}", s.port);
        let get = |p: &str| ask(s.port, p, &host, "");
        let page = get(&format!("/{SECRET}/"));
        assert!(page.starts_with("HTTP/1.1 200"), "{page}");
        assert!(page.contains("'wasm-unsafe-eval' 'sha256-") && page.contains("cache-control: no-store"), "{page}");
        assert!(!page.contains("script-src 'self' 'unsafe-inline'"));
        assert!(get(&format!("/{SECRET}/app.1.wasm")).contains("immutable"));
        for p in ["/", "/other/", "/0123456789abcdeX/", &format!("/{SECRET}/../../Cargo.toml"), &format!("/{SECRET}/x")]
        {
            assert!(get(p).starts_with("HTTP/1.1 404"), "{p}");
        }
    }

    #[test]
    fn another_name_and_a_proxy_are_turned_away() {
        let (s, _) = server();
        let path = format!("/{SECRET}/");
        let own = format!("localhost:{}", s.port);
        assert!(ask(s.port, &path, &own, "").starts_with("HTTP/1.1 200"));
        for host in ["evil.example", &format!("evil.example:{}", s.port), "127.0.0.1:1", "127.0.0.1"] {
            assert!(ask(s.port, &path, host, "").starts_with("HTTP/1.1 403"), "{host}");
        }
        for more in ["X-Forwarded-For: 10.0.0.9\r\n", "Forwarded: for=10.0.0.9\r\n"] {
            assert!(ask(s.port, &path, &own, more).starts_with("HTTP/1.1 403"), "{more}");
        }
    }

    #[test]
    fn a_socket_only_for_its_own_page() {
        let (s, seen) = server();
        let host = format!("127.0.0.1:{}", s.port);
        let up = |origin: &str| {
            let more = format!(
                "Upgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n{origin}"
            );
            let mut c = TcpStream::connect(("127.0.0.1", s.port)).unwrap();
            c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            write!(c, "GET /{SECRET}/ws HTTP/1.1\r\nHost: {host}\r\nConnection: Upgrade\r\n{more}\r\n").unwrap();
            let mut b = [0u8; 1024];
            let n = c.read(&mut b).unwrap();
            (c, String::from_utf8_lossy(&b[..n]).into_owned())
        };
        for origin in
            ["", "Origin: http://evil.example\r\n", "Origin: null\r\n", &format!("Origin: https://{host}\r\n")]
        {
            assert!(up(origin).1.starts_with("HTTP/1.1 403"), "{origin}");
        }
        assert!(seen.lock().unwrap().is_empty());
        let (_c, ok) = up(&format!("Origin: http://{host}\r\n"));
        assert!(ok.starts_with("HTTP/1.1 101") && ok.contains("s3pPLMBiTxaQ9kYGzzhZRbK+xOo="), "{ok}");
    }

    #[test]
    fn a_notice_takes_the_place_of_everything() {
        let (s, _) = server();
        let host = format!("127.0.0.1:{}", s.port);
        s.set_notice(Some(("No <lock>".into(), "Turn it on".into())));
        let page = ask(s.port, &format!("/{SECRET}/"), &host, "");
        assert!(page.contains("No &lt;lock&gt;") && page.contains("Turn it on") && !page.contains("start()"));
        assert!(ask(s.port, &format!("/{SECRET}/app.1.wasm"), &host, "").starts_with("HTTP/1.1 404"));
        let ws = ask(s.port, &format!("/{SECRET}/ws"), &host, &format!("Origin: http://{host}\r\n"));
        assert!(ws.starts_with("HTTP/1.1 403"));
        s.set_notice(None);
        assert!(ask(s.port, &format!("/{SECRET}/app.1.wasm"), &host, "").starts_with("HTTP/1.1 200"));
    }
}
