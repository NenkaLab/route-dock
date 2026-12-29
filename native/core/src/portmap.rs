//! Ports of the router sent to this PC, over UPnP (an Internet Gateway Device's WANIPConnection): the router is looked
//! for on the network, and asked to open a port, to close it, and for its address on the internet.

use crate::i18n::tr;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How long the router keeps a port open unasked: what this app no longer renews (a crash, a PC turned off) closes.
pub const LEASE: Duration = Duration::from_secs(3600);
const SEARCH: Duration = Duration::from_millis(2500);
const ANSWER: Duration = Duration::from_secs(5);
const MOST: u64 = 256 * 1024;

/// "tcp" or "udp", and the port: the same one outside and on this PC.
pub type Port = (&'static str, u16);

#[derive(Debug, PartialEq)]
enum Fail {
    /// the router's own error code
    Code(u32),
    Said(String),
}

pub struct Router {
    control: String,
    service: String,
    /// this PC's address on its network
    own: Ipv4Addr,
}

static TEST: Mutex<Option<String>> = Mutex::new(None);

/// For tests: the router's description is at this address, and no router is looked for.
#[doc(hidden)]
pub fn set_test_router(location: &str) {
    *TEST.lock().unwrap_or_else(|e| e.into_inner()) = Some(location.into());
}

/// The router of the network this PC is on as `own`. `gateway`: its address, and then nobody else is believed to be it
/// (any device there may answer, and give an address of its own as the one on the internet).
pub fn find(own: Ipv4Addr, gateway: Option<Ipv4Addr>) -> Result<Router, String> {
    let test = TEST.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let places = match test {
        Some(t) => vec![t],
        None => search(own, gateway).map_err(|e| format!("{}: {e}", tr("The router could not be looked for")))?,
    };
    if places.is_empty() {
        return Err(tr("No router answers over UPnP. Turn on UPnP in the router's settings"));
    }
    let mut read = false;
    for at in &places {
        let Ok(text) = body(agent().get(at).call()) else { continue };
        read = true;
        if let Some((service, control)) = service(&text)
            && let Some(control) = beside(at, &control)
        {
            return Ok(Router { control, service, own });
        }
    }
    Err(match read {
        true => tr("The router does not open ports over UPnP"),
        false => {
            tr("The router announces UPnP but refuses the connection. Turn UPnP off and on in the router's settings")
        }
    })
}

/// Where the routers that answer describe themselves.
fn search(own: Ipv4Addr, gateway: Option<Ipv4Addr>) -> std::io::Result<Vec<String>> {
    let s = UdpSocket::bind((own, 0))?;
    for kind in ["device:InternetGatewayDevice:1", "device:InternetGatewayDevice:2", "service:WANIPConnection:1"] {
        let ask = format!(
            "M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 2\r\nST: urn:schemas-upnp-org:{kind}\r\n\r\n"
        );
        s.send_to(ask.as_bytes(), ("239.255.255.250", 1900))?;
    }
    let (until, mut out, mut buf) = (Instant::now() + SEARCH, vec![], [0u8; 2048]);
    loop {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Ok(out);
        }
        s.set_read_timeout(Some(left))?;
        // (Windows tells of an earlier message nobody took as an error of this one)
        let Ok((n, SocketAddr::V4(from))) = s.recv_from(&mut buf) else { continue };
        if gateway.is_some_and(|g| g != *from.ip()) {
            continue;
        }
        if let Some(at) = location(&String::from_utf8_lossy(&buf[..n]), *from.ip())
            && !out.contains(&at)
        {
            out.push(at);
            if gateway.is_some() {
                return Ok(out);
            }
        }
    }
}

/// The description's address in an answer: at the one who answered, on a private network. (Anybody may answer; it
/// must not send this PC to another place.)
fn location(text: &str, from: Ipv4Addr) -> Option<String> {
    let gateway = text.lines().any(|l| {
        let l = l.to_ascii_lowercase();
        l.starts_with("st:") && (l.contains("internetgatewaydevice") || l.contains("wanipconnection"))
    });
    let line = text.lines().find(|l| l.get(..9).is_some_and(|k| k.eq_ignore_ascii_case("location:")))?;
    let at = line[9..].trim();
    let own = from.is_private() || from.is_link_local();
    (gateway && own && host_of(at)? == from.to_string()).then(|| at.to_string())
}

/// "http://host:port/path" -> host
fn host_of(url: &str) -> Option<&str> {
    let host = url.strip_prefix("http://")?.split(['/', '?', '#']).next()?;
    (!host.contains('@')).then(|| host.rsplit_once(':').map_or(host, |(h, _)| h))
}

/// The address `to` in the description at `at`; None: it is another host's.
fn beside(at: &str, to: &str) -> Option<String> {
    if to.contains("://") {
        return (host_of(to)? == host_of(at)?).then(|| to.to_string());
    }
    let start = at.strip_prefix("http://")?.split('/').next()?;
    Some(format!("http://{start}/{}", to.trim_start_matches('/')))
}

fn tag<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let from = text.find(&format!("<{name}>"))? + name.len() + 2;
    let len = text[from..].find(&format!("</{name}>"))?;
    Some(text[from..from + len].trim())
}

/// (type, control address) of the service that opens ports
fn service(text: &str) -> Option<(String, String)> {
    text.split("<service>").skip(1).find_map(|s| {
        let kind = tag(s, "serviceType")?;
        let name = kind.strip_prefix("urn:schemas-upnp-org:service:")?;
        let fits = name.starts_with("WANIPConnection:") || name.starts_with("WANPPPConnection:");
        let plain = name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b':');
        (fits && plain).then_some((kind.to_string(), tag(s, "controlURL")?.to_string()))
    })
}

/// (not through a proxy: the router is on this network)
fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(ANSWER))
        .proxy(None)
        .max_redirects(0)
        .http_status_as_error(false)
        .user_agent("RouteDock")
        .build()
        .into()
}

fn body(r: Result<http::Response<ureq::Body>, ureq::Error>) -> Result<String, String> {
    let mut r = r.map_err(|e| e.to_string())?;
    r.body_mut().with_config().limit(MOST).lossy_utf8(true).read_to_string().map_err(|e| e.to_string())
}

impl Router {
    fn ask(&self, what: &str, args: &[(&str, String)]) -> Result<String, Fail> {
        let args: String = args.iter().map(|(k, v)| format!("<{k}>{v}</{k}>")).collect();
        let kind = &self.service;
        let text = format!(
            "<?xml version=\"1.0\"?>\r\n<s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\"><s:Body><u:{what} xmlns:u=\"{kind}\">{args}</u:{what}></s:Body></s:Envelope>"
        );
        let r = agent()
            .post(&self.control)
            .header("Content-Type", "text/xml; charset=\"utf-8\"")
            .header("SOAPAction", format!("\"{kind}#{what}\""))
            .send(text);
        let said = body(r).map_err(Fail::Said)?;
        match tag(&said, "errorCode").map(str::parse) {
            Some(Ok(code)) => Err(Fail::Code(code)),
            _ if said.contains(&format!("{what}Response")) => Ok(said),
            _ => Err(Fail::Said(tr("The router's answer makes no sense"))),
        }
    }

    fn named((network, port): Port) -> Vec<(&'static str, String)> {
        vec![
            ("NewRemoteHost", String::new()),
            ("NewExternalPort", port.to_string()),
            ("NewProtocol", network.to_uppercase()),
        ]
    }

    /// whom the router sends this port to
    fn sent_to(&self, port: Port) -> Option<String> {
        let said = self.ask("GetSpecificPortMappingEntry", &Self::named(port)).ok()?;
        tag(&said, "NewInternalClient").map(String::from)
    }

    /// Opens the port, or keeps it open for another [`LEASE`].
    pub fn open(&self, port: Port) -> Result<(), String> {
        let taken =
            || tr("The router already sends port {port} to another device").replace("{port}", &port.1.to_string());
        // (some routers would let this PC take it away from the other)
        if self.sent_to(port).is_some_and(|to| to != self.own.to_string()) {
            return Err(taken());
        }
        let add = |lease: u64| {
            let mut args = Self::named(port);
            args.extend([
                ("NewInternalPort", port.1.to_string()),
                ("NewInternalClient", self.own.to_string()),
                ("NewEnabled", "1".into()),
                ("NewPortMappingDescription", "RouteDock".into()),
                ("NewLeaseDuration", lease.to_string()),
            ]);
            self.ask("AddPortMapping", &args).map(drop)
        };
        let r = match add(LEASE.as_secs()) {
            // (it knows only ports that stay open)
            Err(Fail::Code(725 | 402)) => add(0),
            r => r,
        };
        r.map_err(|e| match e {
            Fail::Code(718) => taken(),
            Fail::Code(606) => tr("The router does not let this PC open ports"),
            Fail::Code(n) => tr("The router refused to open the port (error {n})").replace("{n}", &n.to_string()),
            Fail::Said(e) => e,
        })
    }

    /// Closes the port, unless it is sent to another device by now.
    pub fn close(&self, port: Port) -> Result<(), String> {
        if self.sent_to(port).is_some_and(|to| to != self.own.to_string()) {
            return Ok(());
        }
        match self.ask("DeletePortMapping", &Self::named(port)) {
            // (714: there is none)
            Ok(_) | Err(Fail::Code(714)) => Ok(()),
            Err(Fail::Code(n)) => {
                Err(tr("The router refused to close the port (error {n})").replace("{n}", &n.to_string()))
            }
            Err(Fail::Said(e)) => Err(e),
        }
    }

    /// The router's address on the internet. An error: it has none of its own there (another router or the provider's
    /// shared address is in between), so an open port leads nowhere.
    pub fn address(&self) -> Result<Ipv4Addr, String> {
        let said = self.ask("GetExternalIPAddress", &[]).ok();
        let ip = said.and_then(|s| tag(&s, "NewExternalIPAddress")?.parse::<Ipv4Addr>().ok());
        match ip.filter(|ip| !ip.is_unspecified()) {
            Some(ip) if public(ip) => Ok(ip),
            Some(ip) => Err(tr("The router has no public address ({ip}), so nothing gets to it from the internet")
                .replace("{ip}", &ip.to_string())),
            None => Err(tr("The router is not connected to the internet")),
        }
    }
}

fn public(ip: Ipv4Addr) -> bool {
    let shared = ip.octets()[0] == 100 && ip.octets()[1] & 0xc0 == 64;
    !(ip.is_private() || ip.is_loopback() || ip.is_link_local() || shared)
}

/// Why a card's port must not be opened to the internet (None: it may).
pub fn unsafe_card(ib: &serde_json::Value) -> Option<String> {
    let kind = ib["type"].as_str().unwrap_or("");
    if kind == "dns" {
        return Some(tr("A DNS server open to the internet is used for attacks on others"));
    }
    if kind == "socks4" {
        return Some(tr("SOCKS4 has no authentication, so anyone on the internet could use this card"));
    }
    let asks = !crate::config::AUTH_INBOUND_TYPES.contains(&kind) || ib["auth_enabled"] == serde_json::json!(true);
    (!asks).then(|| tr("Turn on authentication for this card first: anyone on the internet could use it"))
}

/// this PC's address on the router's network
pub fn own() -> Option<Ipv4Addr> {
    match crate::wg::local_lan_ip().parse() {
        Ok(IpAddr::V4(ip)) if !ip.is_loopback() => Some(ip),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const OWN: Ipv4Addr = Ipv4Addr::new(192, 168, 0, 5);

    #[test]
    fn only_the_router_that_answered_is_asked() {
        let gw = Ipv4Addr::new(192, 168, 0, 1);
        let said = |at: &str| {
            format!(
                "HTTP/1.1 200 OK\r\nST: urn:schemas-upnp-org:device:InternetGatewayDevice:1\r\nLocation: {at}\r\n\r\n"
            )
        };
        assert_eq!(location(&said("http://192.168.0.1:5000/d.xml"), gw).unwrap(), "http://192.168.0.1:5000/d.xml");
        for at in ["http://192.168.0.9/d.xml", "https://192.168.0.1/", "http://192.168.0.1@evil.example/", "file:///c"]
        {
            assert_eq!(location(&said(at), gw), None, "{at}");
        }
        assert_eq!(location(&said("http://8.8.8.8/d.xml"), Ipv4Addr::new(8, 8, 8, 8)), None);
        assert_eq!(location(&said("http://192.168.0.1/").replace("InternetGateway", "Media"), gw), None);
        let at = "http://192.168.0.1:5000/a/d.xml";
        assert_eq!(beside(at, "/ctl").unwrap(), "http://192.168.0.1:5000/ctl");
        assert_eq!(beside(at, "http://192.168.0.1:80/ctl").unwrap(), "http://192.168.0.1:80/ctl");
        assert_eq!(beside(at, "http://192.168.0.2/ctl"), None);
    }

    #[test]
    fn a_card_anybody_could_use_stays_closed() {
        let bad = |ib: serde_json::Value| unsafe_card(&ib).is_some();
        assert!(bad(json!({"type": "socks5", "auth_enabled": false})) && bad(json!({"type": "mixed"})));
        assert!(bad(json!({"type": "dns"})) && bad(json!({"type": "socks4", "auth_enabled": true})));
        assert!(!bad(json!({"type": "http", "auth_enabled": true})) && !bad(json!({"type": "openvpn"})));
    }

    type Maps = std::sync::Arc<Mutex<Vec<(String, String, String)>>>;

    /// A router of a few lines: (port, network) -> (client, lease).
    fn router(only_forever: bool, ip: &'static str) -> (Router, Maps) {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = l.local_addr().unwrap();
        let maps = std::sync::Arc::new(Mutex::new(vec![("80TCP".to_string(), "192.168.0.9".to_string(), "0".into())]));
        let kept = maps.clone();
        std::thread::spawn(move || {
            for mut s in l.incoming().flatten() {
                let (mut got, mut buf) = (String::new(), [0u8; 4096]);
                while !got.contains("</s:Envelope>") {
                    match s.read(&mut buf) {
                        Ok(n @ 1..) => got += &String::from_utf8_lossy(&buf[..n]),
                        _ => break,
                    }
                }
                let of = |k: &str| tag(&got, k).unwrap_or("").to_string();
                let key = of("NewExternalPort") + &of("NewProtocol");
                let mut all = kept.lock().unwrap();
                let what = got.split("#").nth(1).and_then(|t| t.split('"').next()).unwrap_or("").to_string();
                let r = match what.as_str() {
                    "GetSpecificPortMappingEntry" => all
                        .iter()
                        .find(|m| m.0 == key)
                        .map(|m| format!("<NewInternalClient>{}</NewInternalClient>", m.1))
                        .ok_or(714),
                    "AddPortMapping" if only_forever && of("NewLeaseDuration") != "0" => Err(725),
                    "AddPortMapping" => {
                        all.retain(|m| m.0 != key);
                        all.push((key, of("NewInternalClient"), of("NewLeaseDuration")));
                        Ok(String::new())
                    }
                    "DeletePortMapping" => {
                        let had = all.len();
                        all.retain(|m| m.0 != key);
                        if all.len() < had { Ok(String::new()) } else { Err(714) }
                    }
                    _ => Ok(format!("<NewExternalIPAddress>{ip}</NewExternalIPAddress>")),
                };
                let (status, text) = match r {
                    Ok(t) => ("200 OK", format!("<u:{what}Response>{t}</u:{what}Response>")),
                    Err(n) => ("500 Internal Server Error", format!("<errorCode>{n}</errorCode>")),
                };
                let _ =
                    write!(s, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}", text.len());
            }
        });
        let service = "urn:schemas-upnp-org:service:WANIPConnection:1".to_string();
        (Router { control: format!("http://{at}/ctl"), service, own: OWN }, maps)
    }

    fn here() -> Option<Ipv4Addr> {
        crate::netwatch::current().gateway_of(own()?)
    }

    /// Only reads: nothing is opened.
    #[test]
    #[ignore = "asks the router of this network"]
    fn the_router_here() {
        match find(own().unwrap(), here()) {
            Ok(r) => println!("found: {}, public address: {}", r.service, r.address().is_ok()),
            Err(e) => println!("{e}"),
        }
    }

    /// A port nothing listens on is open for a moment.
    #[test]
    #[ignore = "opens a port of the router of this network and closes it"]
    fn the_router_here_opens_and_closes() {
        let (r, port) = (find(own().unwrap(), here()).unwrap(), ("tcp", 47913));
        assert_eq!(r.sent_to(port), None, "in use");
        let opened = r.open(port);
        let to = r.sent_to(port);
        let closed = r.close(port);
        println!("opened {opened:?}, sent here {}, closed {closed:?}", to == Some(r.own.to_string()));
        assert_eq!(r.sent_to(port), None, "still open");
        assert!(opened.is_ok() && closed.is_ok());
    }

    #[test]
    fn a_port_opens_and_closes() {
        let (r, maps) = router(false, "203.0.113.5");
        r.open(("tcp", 8892)).unwrap();
        r.open(("tcp", 8892)).unwrap();
        r.open(("udp", 8892)).unwrap();
        let of = |k: &str| maps.lock().unwrap().iter().find(|m| m.0 == k).cloned();
        assert_eq!(of("8892TCP").unwrap(), ("8892TCP".into(), OWN.to_string(), "3600".into()));
        r.close(("tcp", 8892)).unwrap();
        r.close(("tcp", 8892)).unwrap();
        assert!(of("8892TCP").is_none() && of("8892UDP").is_some());
        // another device's stays as it is
        assert!(r.open(("tcp", 80)).is_err() && r.close(("tcp", 80)).is_ok());
        assert_eq!(of("80TCP").unwrap().1, "192.168.0.9");
        assert_eq!(r.address(), Ok(Ipv4Addr::new(203, 0, 113, 5)));
    }

    #[test]
    fn a_router_that_only_keeps_ports_open_and_one_behind_another() {
        let (r, maps) = router(true, "100.64.3.2");
        r.open(("udp", 1194)).unwrap();
        assert_eq!(maps.lock().unwrap().last().unwrap().2, "0");
        assert!(r.address().unwrap_err().contains("100.64.3.2"));
    }

    #[test]
    fn the_service_is_found_in_the_description() {
        let s = |kind: &str| {
            format!(
                "<service><serviceType>urn:schemas-upnp-org:service:{kind}</serviceType><controlURL>/c/{kind}</controlURL></service>"
            )
        };
        let text = format!("<root>{}{}</root>", s("WANCommonInterfaceConfig:1"), s("WANIPConnection:1"));
        assert_eq!(service(&text).unwrap().1, "/c/WANIPConnection:1");
        assert_eq!(service(&s("WANIPConnection:1\"")), None);
    }
}
