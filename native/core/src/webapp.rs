//! The web app's server: the window's own screens in a browser (native/ui built to wasm), and a WebSocket to the
//! controller (app/src/controller/webapp.rs), which decides what a connection may see and do. This part only serves
//! files and carries messages.
//!
//! Other devices come over HTTPS or not at all; plain HTTP is for this PC (docs/design/web-app.md).

use crate::dashcert::{self, Pem};
use crate::i18n::tr;
use crate::webcert::Known;
use crate::wipe::Wiped;
use base64::Engine;
use bytes::Bytes;
use futures_util::{SinkExt, StreamExt};
use http::header::{self, HeaderMap, HeaderValue};
use serde_json::Value;
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio_tungstenite::{
    WebSocketStream,
    tungstenite::{Message, protocol::Role, protocol::WebSocketConfig},
};

/// WebSockets at once, signed in or not
const MOST: usize = 64;
/// connections of other devices at once, and of one of them (this PC is not kept out by them)
const OTHERS: usize = 256;
const OF_ONE: usize = 32;
/// for the first byte, and for a TLS handshake
const HANDSHAKE: Duration = Duration::from_secs(10);
/// an HTTP/2 or HTTP/3 connection without a request is closed after this long (the browser makes another), and one
/// answer may take so long
const IDLE: Duration = Duration::from_secs(60);
const ANSWER: Duration = Duration::from_secs(600);
/// requests at once on one connection, and the length of a request's headers
const STREAMS: u32 = 64;
const HEADERS: u32 = 32 * 1024;
/// a message from a browser that has signed in, and from one that has not
const MESSAGE_MAX: usize = 1024 * 1024;
const STRANGER_MAX: usize = 16 * 1024;
/// messages waiting for a slow browser: past this it is cut off (it comes back and gets everything anew)
const QUEUE: usize = 2048;
/// an answer to a ping is due within two of these
const PING: Duration = Duration::from_secs(25);
/// a device that is refused is told of again after this long, and so many are remembered
const REFUSED_AGAIN: Duration = Duration::from_secs(600);
const REFUSED: usize = 64;
/// what a browser that has not signed in may say: so much at once, and so much more each second
const WORDS: f32 = 60.;
const WORDS_EACH: f32 = 1.;

/// Tests: the folder that stands for the built page's
static TEST_SITE: std::sync::RwLock<Option<std::path::PathBuf>> = std::sync::RwLock::new(None);

pub fn set_test_site(dir: &std::path::Path) {
    *TEST_SITE.write().unwrap() = Some(dir.to_path_buf());
}

pub fn test_site() -> Option<std::path::PathBuf> {
    TEST_SITE.read().unwrap().clone()
}

/// client numbers: far from the windows', which count up from 0
const FIRST: u64 = 1 << 40;

pub enum Event {
    Open(u64, Peer),
    Text(u64, crate::wipe::Message),
    Closed(u64),
    /// a device that did not come through a card, while only those are taken (one address, once in a while)
    Refused(IpAddr),
}

pub type On = Arc<dyn Fn(Event) + Send + Sync>;

/// The way to one browser. Dropped, its connection closes.
pub struct Peer {
    /// who counts as one: an address, or an IPv6 network
    pub from: IpAddr,
    /// what browser it says it is ("Chrome · Android"; "": it does not)
    pub name: String,
    /// the address the page has in the browser ("https://pc.example:8892")
    pub origin: String,
    /// from an address of this PC, though not over its loopback (through a card, say)
    pub own: bool,
    /// the site a passkey is for: a name, with a certificate browsers trust
    pub site: Option<String>,
    /// "TLS 1.3"; "": without it
    pub tls: &'static str,
    /// the SHA-256 of the device's certificate, where one is needed
    pub cert: Option<String>,
    tx: mpsc::Sender<Wiped>,
    known: Arc<AtomicBool>,
}

impl Peer {
    pub fn send(&self, v: &Value) -> std::io::Result<()> {
        self.tx.try_send(Wiped::of(format_args!("{v}"))).map_err(|e| std::io::Error::other(e.to_string()))
    }

    /// It signed in (or no longer is): longer messages are taken from it.
    pub fn known(&self, yes: bool) {
        self.known.store(yes, Ordering::Relaxed);
    }
}

struct File {
    kind: &'static str,
    /// packed in each way there is, the smallest first: ("" for as it is, or the name of the packing)
    forms: Vec<(&'static str, Bytes)>,
}

impl File {
    /// The smallest form the browser takes (`accepts`: its Accept-Encoding).
    fn best(&self, accepts: &str) -> &(&'static str, Bytes) {
        let takes = |coding: &str| {
            let said = |name: &str| {
                accepts.split(',').find_map(|part| {
                    let mut part = part.split(';').map(str::trim);
                    let named = part.next().is_some_and(|n| n.eq_ignore_ascii_case(name));
                    let q = part.find_map(|p| p.strip_prefix("q=")).and_then(|q| q.trim().parse::<f32>().ok());
                    named.then(|| q.unwrap_or(1.) > 0.)
                })
            };
            coding.is_empty() || said(coding).or_else(|| said("*")).unwrap_or(false)
        };
        // (one that names none it has gets what every browser can read)
        let common = || self.forms.iter().find(|f| f.0 == "gzip").unwrap_or(&self.forms[0]);
        self.forms.iter().find(|f| takes(f.0)).unwrap_or_else(common)
    }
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
        let mut list = HashMap::<String, File>::new();
        for (under, dir) in [("", dir.to_path_buf()), ("fonts/", dir.join("fonts")), ("lang/", dir.join("lang"))] {
            for e in std::fs::read_dir(dir)?.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                let packed = [(".br", "br"), (".gz", "gzip")];
                let packed = packed.iter().find_map(|(end, coding)| Some((name.strip_suffix(end)?, *coding)));
                let (name, coding) = packed.unwrap_or((&name, ""));
                let kind = match name.rsplit_once('.').map(|(_, ext)| ext) {
                    Some("html") => "text/html; charset=utf-8",
                    Some("js") => "text/javascript; charset=utf-8",
                    Some("wasm") => "application/wasm",
                    Some("ttf") => "font/ttf",
                    Some("json") => "application/json",
                    Some("webmanifest") => "application/manifest+json",
                    Some("png") => "image/png",
                    _ => continue,
                };
                let file = list.entry(format!("{under}{name}")).or_insert(File { kind, forms: vec![] });
                file.forms.push((coding, std::fs::read(e.path())?.into()));
            }
        }
        list.values_mut().for_each(|f| f.forms.sort_by_key(|(_, body)| body.len()));
        let mut page = String::new();
        let index = list.get("index.html").and_then(|f| f.forms.iter().find(|(coding, _)| *coding == "gzip"));
        let (_, index) = index.ok_or_else(|| std::io::Error::other("index.html.gz is missing"))?;
        std::io::Read::read_to_string(&mut flate2::read::GzDecoder::new(&index[..]), &mut page)?;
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

/// The certificate, for connections from now on.
struct Tls {
    config: Arc<rustls::ServerConfig>,
    names: Vec<String>,
    /// one browsers trust
    public: bool,
    /// ... as its chain says, until then (Unix seconds; 0: not)
    trusted: i64,
}

impl Tls {
    fn new(pem: &Pem, asks: Option<&[u8]>) -> Result<Tls, String> {
        let info = dashcert::info_pem(&pem.cert)?;
        let config = dashcert::config_asking(pem, &[b"h2", b"http/1.1"], false, asks)?;
        Ok(Tls {
            config,
            names: info.names,
            public: !info.self_signed,
            trusted: if dashcert::trusted(pem) { info.not_after_unix } else { 0 },
        })
    }
}

/// How a connection came.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    /// plain HTTP within this PC
    Here,
    Tls,
}

/// One connection: who is at its other end, and how.
#[derive(Clone, Copy)]
struct Via {
    way: Way,
    from: IpAddr,
    own: bool,
    tls: &'static str,
    /// the SHA-256 of the certificate the device showed
    cert: Option<[u8; 32]>,
}

struct Ctx {
    port: u16,
    /// HTTP/3 answers on the same port over UDP
    h3: bool,
    /// (None: this PC only)
    tls: RwLock<Option<Tls>>,
    others: Mutex<HashMap<IpAddr, usize>>,
    /// other devices only through a card: its engine is on this PC, so they come from an address of this PC
    cards_only: bool,
    /// other devices need one of these certificates (None: they do not)
    certs: Option<RwLock<Known>>,
    refused: Mutex<HashMap<IpAddr, std::time::Instant>>,
    secret: Wiped,
    files: Files,
    /// why nobody can sign in (a title, what to do): the only thing shown while there is one
    notice: RwLock<Option<(String, String)>>,
    /// where the user's own robots.txt would be
    robots: RwLock<Option<PathBuf>>,
    on: On,
    next: AtomicU64,
    open: AtomicUsize,
}

pub struct Server {
    pub port: u16,
    ctx: Arc<Ctx>,
    quic: Vec<quinn::Endpoint>,
    /// why there is no HTTP/3 beside HTTPS
    pub h3_error: Option<String>,
    /// why it has IPv4 alone, on a computer that has IPv6
    pub v6_error: Option<std::io::Error>,
    rt: Option<tokio::runtime::Runtime>,
}

impl Server {
    /// With `pem` it takes other devices too; `cards_only`: those that come through a card; `certs`: those that have
    /// one of these certificates. (No HTTP/3 with them: Firefox shows none over it.)
    pub fn start(
        port: u16,
        secret: &str,
        dir: &Path,
        pem: Option<&Pem>,
        cards_only: bool,
        certs: Option<Known>,
        on: On,
    ) -> std::io::Result<Server> {
        let files = Files::read(dir)?;
        let tls = pem
            .map(|p| Tls::new(p, certs.as_ref().map(|c| &c.subject[..])))
            .transpose()
            .map_err(std::io::Error::other)?;
        let ip = if tls.is_some() { Ipv4Addr::UNSPECIFIED } else { Ipv4Addr::LOCALHOST };
        let port = if port == 0 && tls.is_some() { crate::util::free_port_tcp_udp(ip.into())? } else { port };
        let listener = std::net::TcpListener::bind((ip, port))?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("web-app")
            .enable_all()
            .build()?;
        let ip = if tls.is_some() { Ipv6Addr::UNSPECIFIED } else { Ipv6Addr::LOCALHOST };
        let (listener6, v6_error) = match bind6(ip, port, socket2::Type::STREAM) {
            Ok(s) => (Some(std::net::TcpListener::from(s)), None),
            // (anything else is a computer without IPv6)
            Err(e) => {
                use std::io::ErrorKind::{AddrInUse, PermissionDenied};
                (None, Some(e).filter(|e| matches!(e.kind(), AddrInUse | PermissionDenied)))
            }
        };
        let (mut quic, mut h3_error) = (vec![], None);
        if let Some(p) = pem.filter(|_| certs.is_none()) {
            let _in = rt.enter();
            match quic_beside(p, &listener) {
                Ok(q) => quic.push(q),
                Err(e) => h3_error = Some(e),
            }
            // (without it a browser that came over IPv6 stays with HTTP/2)
            if listener6.is_some()
                && let Ok(s) = bind6(ip, port, socket2::Type::DGRAM)
                && let Ok(q) = quic_endpoint(p, s.into())
            {
                quic.push(q);
            }
        }
        let ctx = Arc::new(Ctx {
            port,
            h3: h3_error.is_none() && !quic.is_empty(),
            tls: RwLock::new(tls),
            others: Mutex::default(),
            cards_only,
            certs: certs.map(RwLock::new),
            refused: Mutex::default(),
            secret: secret.into(),
            files,
            notice: RwLock::default(),
            robots: RwLock::default(),
            on,
            next: AtomicU64::new(FIRST),
            open: AtomicUsize::new(0),
        });
        for q in &quic {
            rt.spawn(quic_accept(q.clone(), ctx.clone()));
        }
        for listener in [Some(listener), listener6].into_iter().flatten() {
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
        }
        Ok(Server { port, ctx, quic, h3_error, v6_error, rt: Some(rt) })
    }

    pub fn secret(&self) -> &str {
        &self.ctx.secret
    }

    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}/{}/", self.port, self.secret())
    }

    /// Which build of the page is served: a page of another one is out of date.
    pub fn build(&self) -> &str {
        &self.ctx.files.script
    }

    /// Whether other devices are taken.
    pub fn open_to_others(&self) -> bool {
        self.ctx.tls.read().unwrap_or_else(|e| e.into_inner()).is_some()
    }

    /// Whether passkeys can be used: browsers trust the certificate, and it is for a name.
    pub fn trusted(&self) -> bool {
        let tls = self.ctx.tls.read().unwrap_or_else(|e| e.into_inner());
        tls.as_ref().is_some_and(|t| t.trusted > crate::lock::now())
    }

    pub fn cards_only(&self) -> bool {
        self.ctx.cards_only
    }

    pub fn asks_certs(&self) -> bool {
        self.ctx.certs.is_some()
    }

    /// The certificates taken from now on, on open connections too. (Whether any are asked for is decided at the
    /// start.)
    pub fn set_certs(&self, known: Known) {
        if let Some(c) = &self.ctx.certs {
            *c.write().unwrap_or_else(|e| e.into_inner()) = known;
        }
    }

    pub fn h3_on(&self) -> bool {
        self.ctx.h3
    }

    /// Another certificate, for connections from now on. (Whether there is one at all is decided at the start.)
    pub fn set_cert(&self, pem: &Pem) -> Result<(), String> {
        let subject = self.ctx.certs.as_ref().map(|c| c.read().unwrap_or_else(|e| e.into_inner()).subject.clone());
        let new = Tls::new(pem, subject.as_deref())?;
        for q in &self.quic {
            q.set_server_config(Some(quic_config(pem)?));
        }
        *self.ctx.tls.write().unwrap_or_else(|e| e.into_inner()) = Some(new);
        Ok(())
    }

    /// The user's own robots.txt, asked for each time: while there is none, every robot is kept out.
    pub fn set_robots(&self, file: PathBuf) {
        *self.ctx.robots.write().unwrap_or_else(|e| e.into_inner()) = Some(file);
    }

    /// Only this is shown from now on (None: the app again). Those connected are the caller's to close.
    pub fn set_notice(&self, notice: Option<(String, String)>) {
        *self.ctx.notice.write().unwrap_or_else(|e| e.into_inner()) = notice;
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        for q in &self.quic {
            q.close(0u32.into(), b"");
        }
        if let Some(rt) = self.rt.take() {
            rt.shutdown_timeout(Duration::from_secs(1));
        }
    }
}

fn quic_config(pem: &Pem) -> Result<quinn::ServerConfig, String> {
    let tls = dashcert::server_config(pem, &[b"h3"], true)?;
    let crypto = quinn::crypto::rustls::QuicServerConfig::try_from(tls).map_err(|e| e.to_string())?;
    let mut cfg = quinn::ServerConfig::with_crypto(Arc::new(crypto));
    let mut tr = quinn::TransportConfig::default();
    tr.max_idle_timeout(Some(
        Duration::from_secs(30).try_into().map_err(|e: quinn::VarIntBoundsExceeded| e.to_string())?,
    ));
    // (a browser opens three streams of its own beside the requests)
    tr.max_concurrent_bidi_streams(64u32.into()).max_concurrent_uni_streams(8u32.into());
    cfg.transport_config(Arc::new(tr));
    Ok(cfg)
}

/// HTTP/3's side of a server: the same port over UDP. (within a tokio runtime)
fn quic_beside(pem: &Pem, tcp: &std::net::TcpListener) -> Result<quinn::Endpoint, String> {
    let socket = tcp.local_addr().and_then(std::net::UdpSocket::bind).map_err(|e| e.to_string())?;
    quic_endpoint(pem, socket)
}

fn quic_endpoint(pem: &Pem, socket: std::net::UdpSocket) -> Result<quinn::Endpoint, String> {
    let runtime = quinn::default_runtime().ok_or("no async runtime")?;
    quinn::Endpoint::new(quinn::EndpointConfig::default(), Some(quic_config(pem)?), socket, runtime)
        .map_err(|e| e.to_string())
}

/// A socket for IPv6 alone, beside the one for IPv4. (On some systems it would take both.)
fn bind6(ip: Ipv6Addr, port: u16, kind: socket2::Type) -> std::io::Result<socket2::Socket> {
    let s = socket2::Socket::new(socket2::Domain::IPV6, kind, None)?;
    s.set_only_v6(true)?;
    // (as std does: else the port is not free for a while after a restart. On Windows it means sharing the port)
    #[cfg(unix)]
    if kind == socket2::Type::STREAM {
        s.set_reuse_address(true)?;
    }
    s.bind(&SocketAddr::from((ip, port)).into())?;
    if kind == socket2::Type::STREAM {
        s.listen(128)?;
    }
    s.set_nonblocking(true)?;
    Ok(s)
}

type Answer = http::Response<http_body_util::Full<Bytes>>;

/// Whose connections and wrong passwords are counted together: whoever has one IPv6 address has its whole /64.
fn one_of(ip: IpAddr) -> IpAddr {
    match ip.to_canonical() {
        IpAddr::V6(a) if !a.is_loopback() => Ipv6Addr::from(u128::from(a) & !u128::from(u64::MAX)).into(),
        ip => ip,
    }
}

/// A place among the connections of other devices, given back when dropped.
struct Place(Arc<Ctx>, IpAddr);

impl Place {
    /// `own`: from this PC, which may stand for every device behind its cards.
    fn take(ctx: &Arc<Ctx>, from: IpAddr, own: bool) -> Option<Place> {
        let mut all = ctx.others.lock().unwrap_or_else(|e| e.into_inner());
        let most = if own { OTHERS } else { OF_ONE };
        if all.values().sum::<usize>() >= OTHERS || all.get(&from).is_some_and(|n| *n >= most) {
            return None;
        }
        *all.entry(from).or_default() += 1;
        Some(Place(ctx.clone(), from))
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let mut all = self.0.others.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(n) = all.get_mut(&self.1) {
            *n -= 1;
            if *n == 0 {
                all.remove(&self.1);
            }
        }
    }
}

/// Whether a connection may go on, by its two ends. (A made-up address of this PC gets no answer, so no connection.)
fn welcome(ctx: &Ctx, own: bool, from: IpAddr) -> bool {
    if own || !ctx.cards_only {
        return true;
    }
    let mut told = ctx.refused.lock().unwrap_or_else(|e| e.into_inner());
    told.retain(|_, at| at.elapsed() < REFUSED_AGAIN);
    if told.len() < REFUSED && !told.contains_key(&from) {
        told.insert(from, std::time::Instant::now());
        drop(told);
        (ctx.on)(Event::Refused(from));
    }
    false
}

async fn connection(s: tokio::net::TcpStream, peer: SocketAddr, ctx: Arc<Ctx>) {
    // (by both ends of the connection: what a request says of itself is up to who sends it)
    let here = peer.ip().to_canonical().is_loopback() && s.local_addr().is_ok_and(|a| a.ip().is_loopback());
    let from = one_of(peer.ip());
    let own = here || s.local_addr().is_ok_and(|a| a.ip().to_canonical() == peer.ip().to_canonical());
    if !welcome(&ctx, own, from) {
        return;
    }
    let _place = if here {
        None
    } else {
        let Some(place) = Place::take(&ctx, from, own) else { return };
        Some(place)
    };
    let _ = s.set_nodelay(true);
    let mut first = [0u8; 1];
    if !matches!(tokio::time::timeout(HANDSHAKE, s.peek(&mut first)).await, Ok(Ok(1))) {
        return;
    }
    // (a TLS connection starts with a handshake record)
    if first[0] == 0x16 {
        let config = ctx.tls.read().unwrap_or_else(|e| e.into_inner()).as_ref().map(|t| t.config.clone());
        let Some(config) = config else { return };
        let accept = tokio_rustls::TlsAcceptor::from(config).accept(s);
        if let Ok(Ok(s)) = tokio::time::timeout(HANDSHAKE, accept).await {
            let h2 = s.get_ref().1.alpn_protocol() == Some(b"h2");
            let tls = match s.get_ref().1.protocol_version() {
                Some(rustls::ProtocolVersion::TLSv1_3) => "TLS 1.3",
                _ => "TLS 1.2",
            };
            let shown = s.get_ref().1.peer_certificates().and_then(|c| c.first());
            let cert = shown.and_then(|c| ring::digest::digest(&ring::digest::SHA256, c).as_ref().try_into().ok());
            let via = Via { way: Way::Tls, from, own, tls, cert };
            let answer = move |req| answer(req, via, &ctx);
            if h2 { serve2(s, answer).await } else { serve(s, answer).await }
        }
    } else if here {
        serve(s, move |req| answer(req, Via { way: Way::Here, from, own, tls: "", cert: None }, &ctx)).await;
    } else {
        // (not sent on to https: the secret path would go out in the clear first, each time)
        serve(s, |_| {
            let text = tr("Only HTTPS connections are taken. Start the address with https://");
            plain(403, "text/plain; charset=utf-8", text)
        })
        .await;
    }
}

async fn serve<I>(s: I, answer: impl Fn(http::Request<hyper::body::Incoming>) -> Answer)
where
    I: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
{
    let svc = hyper::service::service_fn(|req| {
        let r = answer(req);
        async move { Ok::<_, std::convert::Infallible>(r) }
    });
    let _ = hyper::server::conn::http1::Builder::new()
        .timer(hyper_util::rt::TokioTimer::new())
        .header_read_timeout(Duration::from_secs(30))
        .max_buf_size(32 * 1024)
        .serve_connection(hyper_util::rt::TokioIo::new(s), svc)
        .with_upgrades()
        .await;
}

async fn serve2<I>(s: I, answer: impl Fn(http::Request<hyper::body::Incoming>) -> Answer)
where
    I: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
{
    let last = Mutex::new(tokio::time::Instant::now());
    let still = || last.lock().unwrap_or_else(|e| e.into_inner()).elapsed();
    let svc = hyper::service::service_fn(|req| {
        *last.lock().unwrap_or_else(|e| e.into_inner()) = tokio::time::Instant::now();
        let r = answer(req);
        async move { Ok::<_, std::convert::Infallible>(r) }
    });
    let conn = hyper::server::conn::http2::Builder::new(hyper_util::rt::TokioExecutor::new())
        .timer(hyper_util::rt::TokioTimer::new())
        .max_concurrent_streams(STREAMS)
        .max_header_list_size(HEADERS)
        .keep_alive_interval(PING)
        .keep_alive_timeout(HANDSHAKE)
        .serve_connection(hyper_util::rt::TokioIo::new(s), svc);
    let mut conn = std::pin::pin!(conn);
    let mut look = tokio::time::interval(IDLE / 4);
    loop {
        tokio::select! {
            _ = conn.as_mut() => return,
            _ = look.tick() => {
                if still() > ANSWER {
                    return;
                }
                if still() > IDLE {
                    // (what is on its way still gets there)
                    conn.as_mut().graceful_shutdown();
                }
            }
        }
    }
}

async fn quic_accept(q: quinn::Endpoint, ctx: Arc<Ctx>) {
    while let Some(new) = q.accept().await {
        // (over UDP a sender's address may be made up: with half the places gone it has to show it gets our answers)
        let taken: usize = ctx.others.lock().unwrap_or_else(|e| e.into_inner()).values().sum();
        if taken >= OTHERS / 2 && !new.remote_address_validated() {
            let _ = new.retry();
            continue;
        }
        tokio::spawn(connection3(new, ctx.clone()));
    }
}

async fn connection3(new: quinn::Incoming, ctx: Arc<Ctx>) {
    let ip = new.remote_address().ip();
    let from = one_of(ip);
    let here = ip.to_canonical().is_loopback();
    let own = here || new.local_ip().is_some_and(|a| a.to_canonical() == ip.to_canonical());
    if ctx.cards_only && !own {
        // (its address may be made up: not worth a line in the log)
        return new.ignore();
    }
    let _place = if here {
        None
    } else {
        let Some(place) = Place::take(&ctx, from, own) else { return new.refuse() };
        Some(place)
    };
    let Ok(Ok(conn)) = tokio::time::timeout(HANDSHAKE, async { new.await }).await else { return };
    let mut setup = h3::server::builder();
    let h3 = setup.max_field_section_size(HEADERS.into()).build::<_, Bytes>(h3_quinn::Connection::new(conn));
    let Ok(Ok(mut h3)) = tokio::time::timeout(HANDSHAKE, h3).await else { return };
    let mut asked = tokio::task::JoinSet::new();
    loop {
        let req = match tokio::time::timeout(IDLE, h3.accept()).await {
            Ok(Ok(Some(req))) => req,
            Ok(_) => return,
            Err(_) => {
                while asked.try_join_next().is_some() {}
                if asked.is_empty() {
                    return;
                }
                continue;
            }
        };
        while asked.try_join_next().is_some() {}
        let ctx = ctx.clone();
        asked.spawn(tokio::time::timeout(ANSWER, async move {
            let Ok((req, mut to)) = req.resolve_request().await else { return };
            let (head, body) =
                answer(req, Via { way: Way::Tls, from, own, tls: "TLS 1.3", cert: None }, &ctx).into_parts();
            if to.send_response(http::Response::from_parts(head, ())).await.is_ok() {
                let body = http_body_util::BodyExt::collect(body).await.unwrap_or_default().to_bytes();
                let _ = to.send_data(body).await;
                let _ = to.finish().await;
            }
        }));
    }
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
    (matches!(name, "127.0.0.1" | "localhost" | "[::1]") && at.parse() == Ok(port)).then_some(host)
}

/// The same over HTTPS: an address, or a name in the certificate. The port may be a router's own.
fn certified_host<'a>(h: &'a HeaderMap, names: &[String]) -> Option<&'a str> {
    let host = one(h, header::HOST)?;
    // (an IPv6 address has colons of its own)
    let name = match host.rsplit_once(':') {
        Some((name, port)) if !port.ends_with(']') => port.parse::<u16>().ok().map(|_| name)?,
        _ => host,
    };
    let bare = name.strip_prefix('[').and_then(|n| n.strip_suffix(']')).unwrap_or(name);
    let named = |n: &String| match n.strip_prefix("*.") {
        Some(domain) => name.split_once('.').is_some_and(|(_, rest)| rest.eq_ignore_ascii_case(domain)),
        None => name.eq_ignore_ascii_case(n),
    };
    let own = bare.parse::<IpAddr>().is_ok() || name.eq_ignore_ascii_case("localhost") || names.iter().any(named);
    own.then_some(host)
}

/// (Google's ad robots heed only what names them)
const ROBOTS: &str = "User-agent: *\nUser-agent: AdsBot-Google\nUser-agent: AdsBot-Google-Mobile\nDisallow: /\n";
/// what robots read of one at most
const ROBOTS_MAX: u64 = 500 * 1024;

/// The user's own robots.txt.
fn own_robots(ctx: &Ctx) -> Option<Vec<u8>> {
    let file = ctx.robots.read().unwrap_or_else(|e| e.into_inner()).clone().filter(|f| f.is_file())?;
    let mut text = vec![];
    std::io::Read::read_to_end(&mut std::io::Read::take(std::fs::File::open(file).ok()?, ROBOTS_MAX), &mut text)
        .ok()?;
    Some(text)
}

fn answer<B>(mut req: http::Request<B>, via: Via, ctx: &Arc<Ctx>) -> Answer {
    // (HTTP/2 and 3 name the host in the address; where both do, they must agree)
    if req.version() >= http::Version::HTTP_2
        && let Some(name) = req.uri().authority().and_then(|a| HeaderValue::from_str(a.as_str()).ok())
    {
        if req.headers().get_all(header::HOST).iter().any(|h| *h != name) {
            return plain(400, "text/plain", "");
        }
        req.headers_mut().insert(header::HOST, name);
    }
    // (under any name: a robot that is refused this file takes everything for allowed)
    if req.uri().path() == "/robots.txt" && req.method() == http::Method::GET {
        let text = own_robots(ctx).unwrap_or_else(|| ROBOTS.into());
        return plain(200, "text/plain; charset=utf-8", text);
    }
    let own = ctx.robots.read().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|f| f.is_file());
    let mut r = allowed(req, via, ctx);
    if !own {
        r.headers_mut().insert("x-robots-tag", HeaderValue::from_static("noindex, nofollow"));
    }
    r
}

fn allowed<B>(req: http::Request<B>, via: Via, ctx: &Arc<Ctx>) -> Answer {
    let h = req.headers();
    if via.way == Way::Here {
        // (a proxy on this PC brings others in as if they were here)
        let brought = ["forwarded", "x-forwarded-for", "x-forwarded-host", "x-forwarded-proto", "x-real-ip"];
        let Some(host) = own_host(h, ctx.port).filter(|_| !brought.iter().any(|b| h.contains_key(*b))) else {
            return plain(403, "text/plain; charset=utf-8", "This address is for this PC only.");
        };
        let host = host.to_string();
        return page(req, via, &host, ctx);
    }
    let tls = ctx.tls.read().unwrap_or_else(|e| e.into_inner());
    let known = tls.as_ref().and_then(|t| Some((certified_host(h, &t.names)?.to_string(), t.public)));
    drop(tls);
    let Some((host, public)) = known else {
        return plain(403, "text/plain; charset=utf-8", "This name is not in the certificate.");
    };
    let mut r = page(req, via, &host, ctx);
    // (with a certificate browsers do not trust it would take away "continue anyway")
    if public {
        r.headers_mut().insert(header::STRICT_TRANSPORT_SECURITY, HeaderValue::from_static("max-age=31536000"));
        // (nor would it be used with one. The port is the one asked for: a router's may be another)
        let port = host.rsplit_once(':').and_then(|(_, p)| p.parse::<u16>().ok()).unwrap_or(443);
        if ctx.h3
            && let Ok(at) = HeaderValue::from_str(&format!("h3=\":{port}\"; ma=86400"))
        {
            r.headers_mut().insert(header::ALT_SVC, at);
        }
    }
    r
}

fn page<B>(req: http::Request<B>, via: Via, host: &str, ctx: &Arc<Ctx>) -> Answer {
    let path = req.uri().path().strip_prefix('/').and_then(|p| p.split_once('/'));
    let Some((secret, name)) = path else { return plain(404, "text/plain", "") };
    if !same(secret, &ctx.secret) {
        return plain(404, "text/plain", "");
    }
    if req.method() != http::Method::GET {
        return plain(405, "text/plain", "");
    }
    // (after the secret address: to others there is nothing here)
    if via.way == Way::Tls && !certified(&via, ctx) {
        return match name {
            "" => notice_page(
                &tr("This device has no certificate"),
                &tr(
                    "RouteDock takes only devices with a certificate made on the PC: Settings > Remote access. Install it here, then restart the browser.",
                ),
            ),
            _ => plain(if name == "ws" { 403 } else { 404 }, "text/plain", ""),
        };
    }
    let notice = ctx.notice.read().unwrap_or_else(|e| e.into_inner()).clone();
    if name == "ws" {
        return if notice.is_some() { plain(403, "text/plain", "") } else { upgrade(req, via, host, ctx) };
    }
    if let Some((title, text)) = notice {
        return if name.is_empty() { notice_page(&title, &text) } else { plain(404, "text/plain", "") };
    }
    let name = if name.is_empty() { "index.html" } else { name };
    let Some(file) = ctx.files.list.get(name) else { return plain(404, "text/plain", "") };
    let accepts = req.headers().get_all(header::ACCEPT_ENCODING).iter().filter_map(|v| v.to_str().ok());
    let (coding, body) = file.best(&accepts.collect::<Vec<_>>().join(","));
    let mut r = plain(200, file.kind, body.clone());
    let h = r.headers_mut();
    h.insert(header::VARY, HeaderValue::from_static("accept-encoding"));
    if !coding.is_empty() {
        h.insert(header::CONTENT_ENCODING, HeaderValue::from_static(coding));
    }
    if name == "index.html" {
        // (Safari does not take 'self' for a WebSocket)
        let ws = if via.way == Way::Tls { "wss" } else { "ws" };
        let policy = format!(
            "default-src 'none'; script-src 'self' 'wasm-unsafe-eval' {}; style-src 'unsafe-inline'; \
             connect-src 'self' {ws}://{host}; img-src 'self' data: blob:; font-src 'self' data: blob:; manifest-src 'self'; \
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

/// Whether the device may come in at all: it showed a certificate that is on the list, if one is needed.
fn certified(via: &Via, ctx: &Ctx) -> bool {
    let Some(known) = &ctx.certs else { return true };
    let known = known.read().unwrap_or_else(|e| e.into_inner());
    via.cert.is_some_and(|c| known.list.get(&crate::util::hex(&c)).is_some_and(|until| *until > crate::lock::now()))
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
    // (the app, if it is still open somewhere, tells by it that it is not served now)
    let mut r = plain(503, "text/html; charset=utf-8", page);
    r.headers_mut().insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'"),
    );
    r
}

/// The WebSocket, for a page of this server only.
fn upgrade<B>(mut req: http::Request<B>, via: Via, host: &str, ctx: &Arc<Ctx>) -> Answer {
    if req.version() != http::Version::HTTP_11 {
        return plain(400, "text/plain", "");
    }
    let h = req.headers();
    let has =
        |name, what: &str| one(h, name).is_some_and(|v| v.split(',').any(|w| w.trim().eq_ignore_ascii_case(what)));
    let scheme = if via.way == Way::Tls { "https" } else { "http" };
    if one(h, header::ORIGIN) != Some(&format!("{scheme}://{host}")) {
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
    let name = browser_name(one(h, header::USER_AGENT).unwrap_or(""));
    let origin = format!("{scheme}://{host}");
    let tls = ctx.tls.read().unwrap_or_else(|e| e.into_inner());
    let trusted = via.way == Way::Tls && tls.as_ref().is_some_and(|t| t.trusted > crate::lock::now());
    drop(tls);
    let bare = host.rsplit_once(':').filter(|(_, p)| p.parse::<u16>().is_ok()).map_or(host, |(h, _)| h);
    let named = trusted && !bare.starts_with('[') && bare.parse::<IpAddr>().is_err();
    let site = named.then(|| bare.to_ascii_lowercase());
    let cert = via.cert.filter(|_| ctx.certs.is_some()).map(|c| crate::util::hex(&c));
    let (up, ctx) = (hyper::upgrade::on(&mut req), ctx.clone());
    tokio::spawn(async move {
        if let Ok(io) = up.await {
            talk(
                io,
                |tx, known| Peer { from: via.from, name, origin, site, own: via.own, tls: via.tls, cert, tx, known },
                &ctx,
            )
            .await;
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

/// Only words of this list get out: the header is whatever the other side likes.
fn browser_name(agent: &str) -> String {
    // (most name others too: the first that fits is what it is)
    let of = |list: &[(&str, &'static str)]| list.iter().find(|(k, _)| agent.contains(k)).map(|(_, name)| *name);
    let browser = of(&[
        ("SamsungBrowser", "Samsung Internet"),
        ("Whale/", "Whale"),
        ("Edg", "Edge"),
        ("OPR/", "Opera"),
        ("Firefox/", "Firefox"),
        ("FxiOS", "Firefox"),
        ("CriOS", "Chrome"),
        ("Chrome/", "Chrome"),
        ("Safari/", "Safari"),
    ]);
    let system = of(&[
        ("iPhone", "iPhone"),
        ("iPad", "iPad"),
        ("Android", "Android"),
        ("Windows", "Windows"),
        ("Mac OS X", "Mac"),
        ("CrOS", "ChromeOS"),
        ("Linux", "Linux"),
    ]);
    [browser, system].into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

async fn talk(
    io: hyper::upgrade::Upgraded,
    peer: impl FnOnce(mpsc::Sender<Wiped>, Arc<AtomicBool>) -> Peer,
    ctx: &Ctx,
) {
    let limits = WebSocketConfig::default().max_message_size(Some(MESSAGE_MAX)).max_frame_size(Some(MESSAGE_MAX));
    let ws = WebSocketStream::from_raw_socket(hyper_util::rt::TokioIo::new(io), Role::Server, Some(limits)).await;
    let (mut out, mut inp) = ws.split();
    let (tx, mut rx) = mpsc::channel(QUEUE);
    let known = Arc::new(AtomicBool::new(false));
    let n = ctx.next.fetch_add(1, Ordering::Relaxed);
    (ctx.on)(Event::Open(n, peer(tx, known.clone())));
    let mut ping = tokio::time::interval_at(tokio::time::Instant::now() + PING, PING);
    let mut heard = tokio::time::Instant::now();
    let mut words = WORDS;
    loop {
        tokio::select! {
            msg = rx.recv() => {
                let Some(text) = msg else { break };
                // (a browser that takes nothing in holds up only itself)
                let Ok(text) = Bytes::from_owner(text).try_into() else { break };
                let sent = tokio::time::timeout(PING, out.send(Message::Text(text))).await;
                if !matches!(sent, Ok(Ok(()))) {
                    break;
                }
            }
            msg = inp.next() => {
                words = (words + heard.elapsed().as_secs_f32() * WORDS_EACH).min(WORDS);
                heard = tokio::time::Instant::now();
                match msg {
                    Some(Ok(Message::Text(text))) => {
                        // (signed out later, it starts with all of them)
                        words = if known.load(Ordering::Relaxed) { WORDS } else { words - 1. };
                        if !known.load(Ordering::Relaxed) && (words < 0. || text.len() > STRANGER_MAX) {
                            break;
                        }
                        if let Ok(v) = serde_json::from_str::<Value>(&text) {
                            (ctx.on)(Event::Text(n, v.into()));
                        }
                    }
                    Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
                    _ => break,
                }
            }
            _ = ping.tick() => {
                // (a page sees no pings, so it is told in words too that the line is alive)
                let both = async {
                    out.send(Message::Ping(Bytes::new())).await?;
                    out.send(Message::text(r#"{"ev":"web_ping"}"#)).await
                };
                if heard.elapsed() > PING * 2 || !matches!(tokio::time::timeout(PING, both).await, Ok(Ok(()))) {
                    break;
                }
            }
        }
    }
    let _ = tokio::time::timeout(Duration::from_secs(1), out.close()).await;
    (ctx.on)(Event::Closed(n));
}

/// Whether something else has `port` on this PC; `others`: or on its networks. (Windows lets the two be taken apart.)
pub fn port_taken(port: u16, others: bool) -> bool {
    let taken = |ip: Ipv4Addr| std::net::TcpListener::bind((ip, port)).is_err();
    taken(Ipv4Addr::LOCALHOST) || others && taken(Ipv4Addr::UNSPECIFIED)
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
        std::fs::write(dir.join("app.1.wasm.br"), "w").unwrap();
        std::fs::write(dir.join("icon.1.png"), "png").unwrap();
        put("app.1.webmanifest.gz", "{}");
        dir
    }

    type Seen = Arc<Mutex<Vec<Event>>>;

    fn server() -> (Server, Seen) {
        let seen = Seen::default();
        let to = seen.clone();
        let s = Server::start(0, SECRET, &site(), None, false, None, Arc::new(move |e| to.lock().unwrap().push(e)))
            .unwrap();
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

    /// accepts any certificate, offers `alpn`, and can be held to TLS 1.2
    fn client(alpn: &[&[u8]], tls12_only: bool) -> Arc<rustls::ClientConfig> {
        use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
        use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
        #[derive(Debug)]
        struct Any(Vec<rustls::SignatureScheme>);
        impl ServerCertVerifier for Any {
            fn verify_server_cert(
                &self,
                _: &CertificateDer<'_>,
                _: &[CertificateDer<'_>],
                _: &ServerName<'_>,
                _: &[u8],
                _: UnixTime,
            ) -> Result<ServerCertVerified, rustls::Error> {
                Ok(ServerCertVerified::assertion())
            }
            fn verify_tls12_signature(
                &self,
                _: &[u8],
                _: &CertificateDer<'_>,
                _: &rustls::DigitallySignedStruct,
            ) -> Result<HandshakeSignatureValid, rustls::Error> {
                Ok(HandshakeSignatureValid::assertion())
            }
            fn verify_tls13_signature(
                &self,
                _: &[u8],
                _: &CertificateDer<'_>,
                _: &rustls::DigitallySignedStruct,
            ) -> Result<HandshakeSignatureValid, rustls::Error> {
                Ok(HandshakeSignatureValid::assertion())
            }
            fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
                self.0.clone()
            }
        }
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let schemes = provider.signature_verification_algorithms.supported_schemes();
        let versions: &[&rustls::SupportedProtocolVersion] =
            if tls12_only { &[&rustls::version::TLS12] } else { &[&rustls::version::TLS13, &rustls::version::TLS12] };
        let mut c = rustls::ClientConfig::builder_with_provider(provider)
            .with_protocol_versions(versions)
            .unwrap()
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(Any(schemes)))
            .with_no_client_auth();
        c.alpn_protocols = alpn.iter().map(|a| a.to_vec()).collect();
        Arc::new(c)
    }

    #[test]
    fn a_browser_goes_by_the_name_people_know() {
        for (agent, name) in [
            (
                "Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Mobile Safari/537.36",
                "Chrome · Android",
            ),
            (
                "Mozilla/5.0 (iPhone; CPU iPhone OS 18_7 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.1 Mobile/15E148 Safari/604.1",
                "Safari · iPhone",
            ),
            (
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36 Edg/143.0.0.0",
                "Edge · Windows",
            ),
            ("curl/8", ""),
        ] {
            assert_eq!(browser_name(agent), name);
        }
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
    fn each_file_goes_out_in_the_smallest_form_the_browser_takes() {
        let (s, _) = server();
        let host = format!("127.0.0.1:{}", s.port);
        let get = |name: &str, takes: &str| {
            let takes = if takes.is_empty() { String::new() } else { format!("Accept-Encoding: {takes}\r\n") };
            ask(s.port, &format!("/{SECRET}/{name}"), &host, &takes).to_lowercase()
        };
        let wasm = "app.1.wasm";
        for takes in ["gzip, deflate, br, zstd", "br;q=0.5, gzip", "*"] {
            let said = get(wasm, takes);
            assert!(said.contains("content-encoding: br") && said.ends_with("\r\n\r\nw"), "{takes}: {said}");
        }
        for takes in ["gzip, deflate", "gzip, br;q=0", "br; q=0.0, *", "", "zstd"] {
            assert!(get(wasm, takes).contains("content-encoding: gzip"), "{takes}");
        }
        assert!(get(wasm, "br").contains("vary: accept-encoding"));
        let icon = get("icon.1.png", "gzip, br");
        assert!(icon.contains("image/png") && !icon.contains("content-encoding") && icon.ends_with("png"), "{icon}");
        assert!(get("app.1.webmanifest", "gzip").contains("application/manifest+json"));
        assert!(get("", "gzip").contains("manifest-src 'self'"));
    }

    #[test]
    fn robots_are_kept_out_until_the_user_says_otherwise() {
        let (s, _) = server();
        let host = format!("127.0.0.1:{}", s.port);
        let get = |path: &str, host: &str| ask(s.port, path, host, "");
        let path = format!("/{SECRET}/");
        // (a name that is not its own too: refused, it would mean "everything is allowed")
        for host in [host.as_str(), "evil.example"] {
            let said = get("/robots.txt", host);
            assert!(said.starts_with("HTTP/1.1 200") && said.contains("User-agent: *\n"), "{said}");
            assert!(said.ends_with("Disallow: /\n") && !said.contains(SECRET));
        }
        assert!(get(&path, &host).contains("x-robots-tag: noindex, nofollow"));
        assert!(get("/", &host).contains("x-robots-tag: noindex, nofollow"));

        let own = site().join("robots.txt");
        s.set_robots(own.clone());
        assert!(get("/robots.txt", &host).ends_with("Disallow: /\n"), "none there yet");
        std::fs::write(&own, "User-agent: *\nAllow: /\n").unwrap();
        assert!(get("/robots.txt", &host).ends_with("Allow: /\n"));
        assert!(!get(&path, &host).contains("x-robots-tag"));
        // (and while the web app is stopped)
        s.set_notice(Some(("No".into(), "lock".into())));
        assert!(get("/robots.txt", &host).ends_with("Allow: /\n"));
    }

    #[test]
    fn who_has_not_signed_in_cannot_talk_without_end() {
        let (s, seen) = server();
        let host = format!("127.0.0.1:{}", s.port);
        let mut c = TcpStream::connect(("127.0.0.1", s.port)).unwrap();
        c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        write!(
            c,
            "GET /{SECRET}/ws HTTP/1.1\r\nHost: {host}\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\
             Sec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nOrigin: http://{host}\r\n\r\n"
        )
        .unwrap();
        // ("{}", masked with zeros)
        for _ in 0..500 {
            if c.write_all(&[0x81, 0x82, 0, 0, 0, 0, b'{', b'}']).is_err() {
                break;
            }
        }
        let until = std::time::Instant::now() + Duration::from_secs(10);
        let closed = || seen.lock().unwrap().iter().any(|e| matches!(e, Event::Closed(_)));
        while !closed() && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(closed());
        let said = seen.lock().unwrap().iter().filter(|e| matches!(e, Event::Text(..))).count();
        assert!((WORDS as usize..WORDS as usize + 10).contains(&said), "{said}");
    }

    #[test]
    fn a_notice_takes_the_place_of_everything() {
        let (s, _) = server();
        let host = format!("127.0.0.1:{}", s.port);
        s.set_notice(Some(("No <lock>".into(), "Turn it on".into())));
        let page = ask(s.port, &format!("/{SECRET}/"), &host, "");
        assert!(
            page.starts_with("HTTP/1.1 503")
                && page.contains("No &lt;lock&gt;")
                && page.contains("Turn it on")
                && !page.contains("start()")
        );
        assert!(ask(s.port, &format!("/{SECRET}/app.1.wasm"), &host, "").starts_with("HTTP/1.1 404"));
        let ws = ask(s.port, &format!("/{SECRET}/ws"), &host, &format!("Origin: http://{host}\r\n"));
        assert!(ws.starts_with("HTTP/1.1 403"));
        s.set_notice(None);
        assert!(ask(s.port, &format!("/{SECRET}/app.1.wasm"), &host, "").starts_with("HTTP/1.1 200"));
    }

    /// A request over TLS to `ip`, whatever the certificate.
    fn ask_tls(ip: IpAddr, port: u16, host: &str, path: &str, more: &str) -> Option<String> {
        #[derive(Debug)]
        struct Any;
        use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
        use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
        impl ServerCertVerifier for Any {
            fn verify_server_cert(
                &self,
                _: &CertificateDer,
                _: &[CertificateDer],
                _: &ServerName,
                _: &[u8],
                _: UnixTime,
            ) -> Result<ServerCertVerified, rustls::Error> {
                Ok(ServerCertVerified::assertion())
            }
            fn verify_tls12_signature(
                &self,
                _: &[u8],
                _: &CertificateDer,
                _: &rustls::DigitallySignedStruct,
            ) -> Result<HandshakeSignatureValid, rustls::Error> {
                Ok(HandshakeSignatureValid::assertion())
            }
            fn verify_tls13_signature(
                &self,
                _: &[u8],
                _: &CertificateDer,
                _: &rustls::DigitallySignedStruct,
            ) -> Result<HandshakeSignatureValid, rustls::Error> {
                Ok(HandshakeSignatureValid::assertion())
            }
            fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
                vec![rustls::SignatureScheme::ECDSA_NISTP256_SHA256]
            }
        }
        let config = rustls::ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .with_safe_default_protocol_versions()
            .unwrap()
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(Any))
            .with_no_client_auth();
        let conn = rustls::ClientConnection::new(Arc::new(config), "localhost".try_into().unwrap()).unwrap();
        let tcp = TcpStream::connect((ip, port)).ok()?;
        tcp.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut s = rustls::StreamOwned::new(conn, tcp);
        write!(s, "GET {path} HTTP/1.1\r\nHost: {host}\r\n{more}\r\n").ok()?;
        let (mut out, mut b) = (vec![], [0u8; 4096]);
        while !out.windows(4).any(|w| w == b"\r\n\r\n") {
            match s.read(&mut b) {
                Ok(n) if n > 0 => out.extend(&b[..n]),
                _ => break,
            }
        }
        Some(String::from_utf8_lossy(&out).into_owned())
    }

    fn secure() -> (Server, Pem) {
        let names = ["pc.example".to_string(), "*.home.example".into()];
        let (cert, key) = dashcert::make_self_signed(&names, 60).unwrap();
        let pem = Pem { cert, key };
        (Server::start(0, SECRET, &site(), Some(&pem), false, None, Arc::new(|_| {})).unwrap(), pem)
    }

    #[test]
    fn other_devices_only_over_https() {
        let lan: IpAddr = crate::wg::local_lan_ip().parse().unwrap();
        if lan.is_loopback() {
            return eprintln!("no network: skipped");
        }
        let path = format!("/{SECRET}/");
        let (s, _) = server();
        assert!(!s.open_to_others() && TcpStream::connect((lan, s.port)).is_err());
        let own = std::net::Ipv4Addr::LOCALHOST.into();
        assert!(ask_tls(own, s.port, "localhost", &path, "").is_none_or(|t| t.is_empty()));

        let (s, _) = secure();
        let host = format!("{lan}:{}", s.port);
        let plain = |to: &str, name: &str| {
            let mut c = TcpStream::connect((to, s.port)).unwrap();
            c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            write!(c, "GET {name} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n\r\n", s.port).unwrap();
            let mut out = String::new();
            let _ = c.read_to_string(&mut out);
            out
        };
        // (it says it is this PC, which is not asked)
        for name in [path.clone(), format!("{path}app.1.wasm"), format!("{path}ws"), "/".into()] {
            let said = plain(&lan.to_string(), &name);
            assert!(said.starts_with("HTTP/1.1 403") && said.contains("HTTPS") && !said.contains(SECRET), "{said}");
            assert!(!said.to_lowercase().contains("location:"));
        }
        assert!(ask(s.port, &path, &format!("127.0.0.1:{}", s.port), "").starts_with("HTTP/1.1 200"));
        for ip in [lan, own] {
            let page = ask_tls(ip, s.port, &host, &path, "").unwrap();
            assert!(page.starts_with("HTTP/1.1 200") && page.contains(&format!("wss://{host}")), "{page}");
            assert!(!page.contains("strict-transport-security"), "a self-signed one");
        }
        assert!(ask_tls(lan, s.port, &host, "/other/", "").unwrap().starts_with("HTTP/1.1 404"));
    }

    #[test]
    fn over_https_only_the_certificates_names() {
        let (s, _) = secure();
        let (own, path) = (std::net::Ipv4Addr::LOCALHOST.into(), format!("/{SECRET}/"));
        let status = |host: &str| ask_tls(own, s.port, host, &path, "").unwrap()[9..12].to_string();
        // (another port: a router's)
        for host in ["pc.example", "PC.example:8443", "a.home.example:1", "localhost", "192.0.2.7:9", "[2001:db8::1]:9"]
        {
            assert_eq!(status(host), "200", "{host}");
        }
        for host in ["evil.example", "a.b.home.example", "home.example", "pc.example.evil.example", "pc.example:x"] {
            assert_eq!(status(host), "403", "{host}");
        }
        let up = |origin: &str| {
            let more = format!(
                "Connection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: \
                 dGhlIHNhbXBsZSBub25jZQ==\r\nOrigin: {origin}\r\n"
            );
            ask_tls(own, s.port, "pc.example", &format!("{path}ws"), &more).unwrap()[9..12].to_string()
        };
        assert_eq!((up("https://pc.example"), up("http://pc.example")), ("101".into(), "403".into()));
        assert_eq!(up("https://a.home.example"), "403");
    }

    #[test]
    fn http3_first_then_http2_and_http1_for_the_socket() {
        let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).unwrap();
        let ca = rcgen::CertificateParams::new(vec![]).unwrap();
        let ca = rcgen::Issuer::new(ca, rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).unwrap());
        let mut own = rcgen::CertificateParams::new(vec!["pc.example".into()]).unwrap();
        own.distinguished_name.push(rcgen::DnType::CommonName, "pc.example");
        let pem = Pem { cert: own.signed_by(&key, &ca).unwrap().pem(), key: key.serialize_pem().into() };
        let s = Server::start(0, SECRET, &site(), Some(&pem), false, None, Arc::new(|_| {})).unwrap();
        assert!(s.h3_on(), "{:?}", s.h3_error);
        let (own, path) = (std::net::Ipv4Addr::LOCALHOST.into(), format!("/{SECRET}/"));
        let offer = |host: &str| ask_tls(own, s.port, host, &path, "").unwrap().to_lowercase();
        assert!(offer("pc.example").contains("alt-svc: h3=\":443\""));
        assert!(offer("pc.example:8443").contains("alt-svc: h3=\":8443\""));
        let (no, _) = secure();
        assert!(no.h3_on() && !ask_tls(own, no.port, "pc.example", &path, "").unwrap().contains("alt-svc"));

        let picked = |alpn: &[&[u8]], old: bool| {
            let config = client(alpn, old);
            let mut c = rustls::ClientConnection::new(config, "localhost".try_into().unwrap()).unwrap();
            let mut tcp = TcpStream::connect((own, s.port)).unwrap();
            while c.is_handshaking() {
                c.complete_io(&mut tcp).unwrap();
            }
            (c.protocol_version().unwrap(), c.alpn_protocol().unwrap().to_vec())
        };
        use rustls::ProtocolVersion::{TLSv1_2, TLSv1_3};
        assert_eq!(picked(&[b"h2", b"http/1.1"], false), (TLSv1_3, b"h2".to_vec()));
        assert_eq!(picked(&[b"h2", b"http/1.1"], true), (TLSv1_2, b"h2".to_vec()));
        // (as a browser asks for a WebSocket)
        assert_eq!(picked(&[b"http/1.1"], false), (TLSv1_3, b"http/1.1".to_vec()));

        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let tls = client(&[b"h3"], false);
            let tls = quinn::crypto::rustls::QuicClientConfig::try_from(tls).unwrap();
            let mut end = quinn::Endpoint::client("127.0.0.1:0".parse().unwrap()).unwrap();
            end.set_default_client_config(quinn::ClientConfig::new(Arc::new(tls)));
            let conn = end.connect((own, s.port).into(), "localhost").unwrap().await.unwrap();
            let (mut driver, mut send) = h3::client::new(h3_quinn::Connection::new(conn)).await.unwrap();
            tokio::spawn(async move { std::future::poll_fn(|cx| driver.poll_close(cx)).await });
            for (host, name, status, text) in [
                ("pc.example", "app.1.wasm", 200, "w"),
                ("pc.example", "ws", 400, ""),
                ("evil.example", "", 403, "This name is not in the certificate."),
            ] {
                let req = http::Request::get(format!("https://{host}{path}{name}")).header("accept-encoding", "br");
                let mut got = send.send_request(req.body(()).unwrap()).await.unwrap();
                got.finish().await.unwrap();
                assert_eq!(got.recv_response().await.unwrap().status(), status, "{host} {name}");
                let mut body = vec![];
                while let Some(mut part) = got.recv_data().await.unwrap() {
                    let n = bytes::Buf::remaining(&part);
                    body.extend(bytes::Buf::copy_to_bytes(&mut part, n));
                }
                assert_eq!(String::from_utf8(body).unwrap(), text);
            }
        });
    }

    #[test]
    fn ipv6_beside_ipv4_by_the_same_rules() {
        if std::net::TcpListener::bind((Ipv6Addr::LOCALHOST, 0)).is_err() {
            return eprintln!("no IPv6: skipped");
        }
        let six = |port, host: &str| {
            let mut s = TcpStream::connect((Ipv6Addr::LOCALHOST, port)).unwrap();
            s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            write!(s, "GET /{SECRET}/ HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n").unwrap();
            let mut out = vec![];
            let _ = s.read_to_end(&mut out);
            String::from_utf8_lossy(&out).into_owned()
        };
        let (s, _) = server();
        assert!(s.v6_error.is_none(), "{:?}", s.v6_error);
        for name in ["[::1]", "localhost"] {
            assert!(six(s.port, &format!("{name}:{}", s.port)).starts_with("HTTP/1.1 200"), "{name}");
        }
        assert!(six(s.port, &format!("[2001:db8::1]:{}", s.port)).starts_with("HTTP/1.1 403"));

        let (s, _) = secure();
        assert_eq!(s.quic.len(), 2);
        let got = ask_tls(Ipv6Addr::LOCALHOST.into(), s.port, "[2001:db8::1]:9", &format!("/{SECRET}/"), "").unwrap();
        assert!(got.starts_with("HTTP/1.1 200") && got.contains("wss://[2001:db8::1]:9"), "{got}");
        let port = s.port;
        drop(s);
        // (nothing of it is left on the port)
        assert!(bind6(Ipv6Addr::UNSPECIFIED, port, socket2::Type::STREAM).is_ok());
        assert!(bind6(Ipv6Addr::UNSPECIFIED, port, socket2::Type::DGRAM).is_ok());
    }

    #[test]
    fn a_taken_ipv6_port_leaves_ipv4() {
        let Ok(held) = std::net::TcpListener::bind((Ipv6Addr::LOCALHOST, 0)) else { return };
        let port = held.local_addr().unwrap().port();
        let Ok(s) = Server::start(port, SECRET, &site(), None, false, None, Arc::new(|_| {})) else { return };
        assert!(s.v6_error.is_some());
        assert!(ask(port, &format!("/{SECRET}/"), &format!("127.0.0.1:{port}"), "").starts_with("HTTP/1.1 200"));
    }

    #[test]
    fn only_through_a_card_when_asked_to() {
        let Ok(lan) = crate::wg::local_lan_ip().parse::<IpAddr>() else { return };
        let names = ["pc.example".to_string()];
        let (cert, key) = dashcert::make_self_signed(&names, 60).unwrap();
        let (pem, told) = (Pem { cert, key }, Arc::new(Mutex::new(vec![])));
        let to = told.clone();
        let on: On = Arc::new(move |e| {
            if let Event::Refused(from) = e {
                to.lock().unwrap().push(from);
            }
        });
        let s = Server::start(0, SECRET, &site(), Some(&pem), true, None, on).unwrap();
        // (as a card's engine comes)
        let page = ask_tls(lan, s.port, "pc.example", &format!("/{SECRET}/"), "").unwrap();
        assert!(page.starts_with("HTTP/1.1 200"), "{page}");
        let phone = [10, 0, 0, 1].into();
        assert!(welcome(&s.ctx, true, lan) && !welcome(&s.ctx, false, phone) && !welcome(&s.ctx, false, phone));
        assert_eq!(*told.lock().unwrap(), [phone]);
        assert!(welcome(&secure().0.ctx, false, phone));
    }

    #[test]
    fn a_host_named_twice_has_to_be_the_same() {
        let (s, _) = secure();
        let status = |host: Option<&str>, version| {
            let mut req = http::Request::get(format!("https://pc.example/{SECRET}/")).version(version);
            if let Some(h) = host {
                req = req.header("host", h);
            }
            answer(
                req.body(()).unwrap(),
                Via { way: Way::Tls, from: [10, 0, 0, 1].into(), own: false, tls: "", cert: None },
                &s.ctx,
            )
            .status()
            .as_u16()
        };
        for version in [http::Version::HTTP_2, http::Version::HTTP_3] {
            assert_eq!(status(None, version), 200);
            assert_eq!(status(Some("pc.example"), version), 200);
            assert_eq!(status(Some("a.home.example"), version), 400);
        }
    }

    #[test]
    fn a_new_certificate_is_taken_while_running() {
        let (s, old) = secure();
        let (cert, key) = dashcert::make_self_signed(&["new.example".to_string()], 60).unwrap();
        s.set_cert(&Pem { cert, key }).unwrap();
        let (own, path) = (std::net::Ipv4Addr::LOCALHOST.into(), format!("/{SECRET}/"));
        assert!(ask_tls(own, s.port, "new.example", &path, "").unwrap().starts_with("HTTP/1.1 200"));
        assert!(ask_tls(own, s.port, "pc.example", &path, "").unwrap().starts_with("HTTP/1.1 403"));
        assert!(s.set_cert(&Pem { cert: "x".into(), key: old.key }).is_err());
    }

    #[test]
    fn one_device_cannot_take_every_place() {
        let (s, _) = secure();
        let ip = |n: u8| IpAddr::from([10, 0, 0, n]);
        let mut held: Vec<Place> = (0..OF_ONE).map(|_| Place::take(&s.ctx, ip(1), false).unwrap()).collect();
        assert!(Place::take(&s.ctx, ip(1), false).is_none());
        held.push(Place::take(&s.ctx, ip(2), false).unwrap());
        held.remove(0);
        assert!(Place::take(&s.ctx, ip(1), false).is_some());
        held.clear();
        assert!(s.ctx.others.lock().unwrap().is_empty());
        assert_eq!(one_of("2001:db8::1:2:3:4".parse().unwrap()), "2001:db8::".parse::<IpAddr>().unwrap());
        assert_eq!(one_of("::ffff:10.0.0.1".parse().unwrap()), ip(1));
    }
}
