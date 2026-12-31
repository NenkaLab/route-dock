//! The TXT record of a DNS-01 check, put in the domain's zone and taken away over the API of the service that has it.
//! Records of the same name that were there before stay.

use super::Txt;
use crate::i18n::tr;
use crate::wipe::{Message, Wiped};
use serde_json::{Value, json};

/// (deSEC and Porkbun take no less than theirs)
const TTL: u32 = 60;
const TTL_GANDI: u32 = 300;
const TTL_PORKBUN: &str = "600";
const TTL_DESEC: u32 = 3600;

/// A service of `dnsservices::SERVICES` with the user's key for it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Api {
    service: String,
    /// (empty where the secret alone is enough)
    id: Wiped,
    secret: Wiped,
    /// tests: another address than the service's
    at: Option<String>,
}

/// A record that was added: what [`Api::remove`] needs.
#[derive(Clone, Debug, PartialEq)]
pub struct Added {
    zone: String,
    txt: Txt,
    /// the service's own name for it, where it has one
    id: String,
}

struct Answer {
    status: u16,
    text: String,
}

impl Answer {
    fn json(&self) -> Value {
        serde_json::from_str(&self.text).unwrap_or_default()
    }

    fn ok(&self) -> bool {
        let v = self.json();
        // (Cloudflare and Porkbun can say no with a 200)
        (200..300).contains(&self.status) && v["success"] != false && v["status"] != "ERROR"
    }

    /// what the service says is wrong
    fn why(&self) -> String {
        let v = self.json();
        let said = [&v["message"], &v["error"]["message"], &v["errors"][0]["message"], &v["detail"]];
        let said =
            said.into_iter().find_map(Value::as_str).map(String::from).or_else(|| element(&self.text, "Message"));
        said.unwrap_or_else(|| format!("HTTP {}", self.status))
    }
}

/// The text of the first <name> of an XML answer.
fn element(xml: &str, name: &str) -> Option<String> {
    let rest = xml.split_once(&format!("<{name}>"))?.1;
    let text = rest.split_once(&format!("</{name}>"))?.0;
    Some(text.replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&"))
}

/// An id as text or as a number (Porkbun gives either).
fn id_of(v: &Value) -> Option<String> {
    v.as_str().map(String::from).or_else(|| v.as_u64().map(|n| n.to_string()))
}

fn quoted(value: &str) -> String {
    format!("\"{value}\"")
}

fn same(a: &str, b: &str) -> bool {
    a.trim_matches('"') == b.trim_matches('"')
}

/// the zones to try for a name: example.co.uk, then co.uk… (the longest that exists is the domain's zone)
fn zone_candidates(record: &str) -> Vec<String> {
    let name = record.trim_start_matches("_acme-challenge.").trim_start_matches("*.");
    let parts: Vec<&str> = name.split('.').collect();
    (0..parts.len().saturating_sub(1)).map(|i| parts[i..].join(".")).collect()
}

/// The name as the zone has it: without the zone's own.
fn within<'a>(name: &'a str, zone: &str) -> &'a str {
    name.strip_suffix(zone).map_or(name, |n| n.trim_end_matches('.'))
}

/// (RFC 3986: all but letters, digits and -._~)
fn encoded(text: &str) -> String {
    let one = |b: u8| match b {
        b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => (b as char).to_string(),
        _ => format!("%{b:02X}"),
    };
    text.bytes().map(one).collect()
}

impl Api {
    pub fn new(service: &str, id: Wiped, secret: Wiped) -> Self {
        Self { service: service.into(), id, secret, at: None }
    }

    /// Whether a name has one TXT value at most: a second one takes the first away.
    pub fn one_value(&self) -> bool {
        self.service == "duckdns"
    }

    fn name(&self) -> &str {
        crate::dnsservices::service(&self.service).map_or("DNS", |s| s.name)
    }

    fn call(&self, method: &str, path: &str, body: Option<&Value>) -> Result<Answer, String> {
        let base = match self.service.as_str() {
            "digitalocean" => "https://api.digitalocean.com/v2",
            "gandi" => "https://api.gandi.net/v5/livedns",
            "hetzner" => "https://api.hetzner.cloud/v1",
            "desec" => "https://desec.io/api/v1",
            "porkbun" => "https://api.porkbun.com/api/json/v3",
            "duckdns" => "https://www.duckdns.org",
            _ => "https://api.cloudflare.com/client/v4",
        };
        let secret = self.secret.trim();
        let auth = match self.service.as_str() {
            "desec" => Wiped::of(format_args!("Token {secret}")),
            "porkbun" | "duckdns" => Wiped::default(),
            _ => Wiped::of(format_args!("Bearer {secret}")),
        };
        let mut headers = vec![("Accept", "application/json")];
        if !auth.is_empty() {
            headers.push(("Authorization", auth.as_str()));
        }
        if body.is_some() {
            headers.push(("Content-Type", "application/json"));
        }
        self.send(method, base, path, &headers, body.map(|b| Wiped::of(format_args!("{b}"))))
    }

    fn send(
        &self,
        method: &str,
        base: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: Option<Wiped>,
    ) -> Result<Answer, String> {
        // (an address can hold the key: it is in no message)
        let fail = |e: String| format!("{}: {e}", self.name());
        let base = self.at.as_deref().unwrap_or(base);
        let mut req = http::Request::builder().method(method).uri(format!("{base}{path}"));
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        let agent = super::agent();
        let sent = match body {
            Some(b) => {
                let req = req.body(b.as_str()).map_err(|e| fail(e.to_string()))?;
                agent.run(agent.configure_request(req).http_status_as_error(false).build())
            }
            None => {
                let req = req.body(()).map_err(|e| fail(e.to_string()))?;
                agent.run(agent.configure_request(req).http_status_as_error(false).build())
            }
        };
        let mut r = sent.map_err(|e| fail(e.to_string()))?;
        let text = r.body_mut().read_to_string().map_err(|e| fail(e.to_string()))?;
        Ok(Answer { status: r.status().as_u16(), text })
    }

    /// A call that has to work.
    fn done(&self, method: &str, path: &str, body: Option<&Value>) -> Result<Value, String> {
        let a = self.call(method, path, body)?;
        if a.ok() { Ok(a.json()) } else { Err(self.said(&a)) }
    }

    fn said(&self, a: &Answer) -> String {
        format!("{}: {}", self.name(), a.why())
    }

    /// The first zone for which `ask` finds something; Err: what the service said, or that there is none.
    fn zone<T>(&self, name: &str, ask: impl Fn(&str) -> Result<(Answer, Option<T>), String>) -> Result<T, String> {
        let mut why = None;
        for z in zone_candidates(name) {
            let (a, found) = ask(&z)?;
            if let Some(found) = found {
                return Ok(found);
            }
            if a.status == 401 {
                return Err(self.said(&a));
            }
            if !a.ok() && a.status != 404 {
                why = Some(self.said(&a));
            }
        }
        Err(why.unwrap_or_else(|| {
            tr("{service}: this account has no zone that holds the domain").replace("{service}", self.name())
        }))
    }

    /// The zone, where one is asked for by its name.
    fn zone_named(&self, name: &str) -> Result<String, String> {
        self.zone(name, |z| {
            let a = match self.service.as_str() {
                "porkbun" => self.call("POST", &format!("/dns/retrieve/{z}"), Some(&self.porkbun(json!({}))))?,
                "hetzner" => self.call("GET", &format!("/zones/{z}"), None)?,
                "desec" => self.call("GET", &format!("/domains/{z}/"), None)?,
                _ => self.call("GET", &format!("/domains/{z}"), None)?,
            };
            let found = a.ok().then(|| z.to_string());
            Ok((a, found))
        })
    }

    fn porkbun(&self, mut body: Value) -> Message {
        (body["apikey"], body["secretapikey"]) = (json!(self.id.trim()), json!(self.secret.trim()));
        body.into()
    }

    pub fn add(&self, txt: &Txt) -> Result<Added, String> {
        let (zone, id) = match self.service.as_str() {
            "route53" => (self.route53_add(txt)?, String::new()),
            "duckdns" => (self.duckdns(txt, false)?, String::new()),
            "digitalocean" => {
                let zone = self.zone_named(&txt.name)?;
                let body = json!({"type": "TXT", "name": within(&txt.name, &zone), "data": txt.value, "ttl": TTL});
                let v = self.done("POST", &format!("/domains/{zone}/records"), Some(&body))?;
                (zone, self.id_in(&v["domain_record"]["id"])?)
            }
            "porkbun" => {
                let zone = self.zone_named(&txt.name)?;
                let name = within(&txt.name, &zone);
                let body = self.porkbun(json!({"type": "TXT", "name": name, "content": txt.value, "ttl": TTL_PORKBUN}));
                let v = self.done("POST", &format!("/dns/create/{zone}"), Some(&body))?;
                (zone, self.id_in(&v["id"])?)
            }
            "hetzner" => {
                let zone = self.zone_named(&txt.name)?;
                let path = format!("/zones/{zone}/rrsets/{}/TXT/actions/add_records", within(&txt.name, &zone));
                let mut body = json!({"ttl": TTL, "records": [{"value": quoted(&txt.value)}]});
                if !self.call("POST", &path, Some(&body))?.ok() {
                    // (it takes no other TTL than the one of records that are there)
                    body["ttl"] = Value::Null;
                    self.done("POST", &path, Some(&body))?;
                }
                (zone, String::new())
            }
            "gandi" | "desec" => {
                let zone = self.zone_named(&txt.name)?;
                let ours = if self.service == "gandi" { TTL_GANDI } else { TTL_DESEC };
                let (ttl, mut values) = self.values(&zone, &txt.name)?.unwrap_or((ours.into(), vec![]));
                values.push(quoted(&txt.value));
                self.set_values(&zone, &txt.name, &ttl, &values)?;
                (zone, String::new())
            }
            _ => {
                let zone = self.zone(&txt.name, |z| {
                    let a = self.call("GET", &format!("/zones?name={z}"), None)?;
                    let found = a.json()["result"][0]["id"].as_str().map(String::from);
                    Ok((a, found))
                })?;
                let body = json!({"type": "TXT", "name": txt.name, "content": txt.value, "ttl": TTL,
                    "comment": "RouteDock ACME"});
                let v = self.done("POST", &format!("/zones/{zone}/dns_records"), Some(&body))?;
                (zone, self.id_in(&v["result"]["id"])?)
            }
        };
        Ok(Added { zone, txt: txt.clone(), id })
    }

    pub fn remove(&self, r: &Added) -> Result<(), String> {
        let Added { zone, txt, id } = r;
        match self.service.as_str() {
            "route53" => self.route53_remove(zone, txt),
            "duckdns" => self.duckdns(txt, true).map(drop),
            "digitalocean" => self.done("DELETE", &format!("/domains/{zone}/records/{id}"), None).map(drop),
            "porkbun" => {
                let body = self.porkbun(json!({}));
                self.done("POST", &format!("/dns/delete/{zone}/{id}"), Some(&body)).map(drop)
            }
            "hetzner" => {
                let path = format!("/zones/{zone}/rrsets/{}/TXT/actions/remove_records", within(&txt.name, zone));
                self.done("POST", &path, Some(&json!({"records": [{"value": quoted(&txt.value)}]}))).map(drop)
            }
            "gandi" | "desec" => {
                let Some((ttl, mut values)) = self.values(zone, &txt.name)? else { return Ok(()) };
                values.retain(|v| !same(v, &txt.value));
                self.set_values(zone, &txt.name, &ttl, &values)
            }
            _ => self.done("DELETE", &format!("/zones/{zone}/dns_records/{id}"), None).map(drop),
        }
    }

    fn id_in(&self, v: &Value) -> Result<String, String> {
        id_of(v).ok_or_else(|| tr("{service}: no record id").replace("{service}", self.name()))
    }

    /// Gandi and deSEC keep a name's values as one, with one TTL. None: there are none.
    fn values(&self, zone: &str, name: &str) -> Result<Option<(Value, Vec<String>)>, String> {
        let (path, key) = self.values_at(zone, name);
        let a = self.call("GET", &path, None)?;
        if a.status == 404 {
            return Ok(None);
        }
        if !a.ok() {
            return Err(self.said(&a));
        }
        let v = a.json();
        let ttl = v[if self.service == "gandi" { "rrset_ttl" } else { "ttl" }].clone();
        let list = v[key].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from));
        Ok(Some((ttl, list.collect())))
    }

    fn values_at(&self, zone: &str, name: &str) -> (String, &'static str) {
        let name = within(name, zone);
        match self.service.as_str() {
            "gandi" => (format!("/domains/{zone}/records/{name}/TXT"), "rrset_values"),
            _ => (format!("/domains/{zone}/rrsets/{name}/TXT/"), "records"),
        }
    }

    fn set_values(&self, zone: &str, name: &str, ttl: &Value, values: &[String]) -> Result<(), String> {
        let path = self.values_at(zone, name).0;
        if values.is_empty() {
            return self.done("DELETE", &path, None).map(drop);
        }
        if self.service == "gandi" {
            let body = json!({"rrset_ttl": ttl, "rrset_values": values});
            return self.done("PUT", &path, Some(&body)).map(drop);
        }
        // (deSEC: a PUT of the list makes what is not there and replaces what is)
        let body = json!([{"subname": within(name, zone), "type": "TXT", "ttl": ttl, "records": values}]);
        self.done("PUT", &format!("/domains/{zone}/rrsets/"), Some(&body)).map(drop)
    }

    /// DuckDNS has one TXT value for a domain and all names under it.
    fn duckdns(&self, txt: &Txt, clear: bool) -> Result<String, String> {
        let name = txt.name.trim_start_matches("_acme-challenge.");
        let own = name.strip_suffix(".duckdns.org").and_then(|n| n.rsplit('.').next()).filter(|n| !n.is_empty());
        let own = own.ok_or_else(|| tr("DuckDNS only has names that end in .duckdns.org"))?;
        // (with "clear" but no "txt" it would clear the domain's address)
        let mut path = Wiped::of(format_args!(
            "/update?domains={own}&token={}&txt={}",
            encoded(self.secret.trim()),
            encoded(&txt.value)
        ));
        if clear {
            path.push_str("&clear=true");
        }
        let a = self.call("GET", &path, None)?;
        match a.text.trim() {
            "OK" => Ok(own.into()),
            _ => Err(tr("DuckDNS refused: check the token and the domain")),
        }
    }

    fn route53(
        &self,
        method: &str,
        path: &str,
        query: &[(&str, &str)],
        body: Option<String>,
    ) -> Result<Answer, String> {
        const HOST: &str = "route53.amazonaws.com";
        let query = query.iter().map(|(k, v)| format!("{k}={}", encoded(v))).collect::<Vec<_>>().join("&");
        let now = time::OffsetDateTime::now_utc();
        let stamp = format!(
            "{:04}{:02}{:02}T{:02}{:02}{:02}Z",
            now.year(),
            now.month() as u8,
            now.day(),
            now.hour(),
            now.minute(),
            now.second()
        );
        let path = format!("/2013-04-01{path}");
        let what = Signed { method, host: HOST, path: &path, query: &query, body: body.as_deref().unwrap_or("") };
        let auth = what.header(self.id.trim(), self.secret.trim(), "us-east-1", "route53", &stamp);
        let mut headers = vec![("Authorization", auth.as_str()), ("X-Amz-Date", stamp.as_str())];
        if body.is_some() {
            headers.push(("Content-Type", "application/xml"));
        }
        let whole = if query.is_empty() { path.clone() } else { format!("{path}?{query}") };
        self.send(method, &format!("https://{HOST}"), &whole, &headers, body.map(Wiped::from))
    }

    fn route53_add(&self, txt: &Txt) -> Result<String, String> {
        let zone = self.zone(&txt.name, |z| {
            let a = self.route53("GET", "/hostedzonesbyname", &[("dnsname", z), ("maxitems", "10")], None)?;
            // (zones from that name on; a private one is not seen from the internet)
            let found = a.text.split("<HostedZone>").skip(1).find_map(|h| {
                let named = element(h, "Name")?.trim_end_matches('.') == z;
                let public = element(h, "PrivateZone").as_deref() != Some("true");
                (named && public).then(|| element(h, "Id"))?.map(|id| id.trim_start_matches("/hostedzone/").to_string())
            });
            Ok((a, found))
        })?;
        let (ttl, mut values) = self.route53_values(&zone, &txt.name)?.unwrap_or((TTL, vec![]));
        values.push(quoted(&txt.value));
        self.route53_change(&zone, "UPSERT", &txt.name, ttl, &values)?;
        Ok(zone)
    }

    fn route53_remove(&self, zone: &str, txt: &Txt) -> Result<(), String> {
        let Some((ttl, all)) = self.route53_values(zone, &txt.name)? else { return Ok(()) };
        let left: Vec<String> = all.iter().filter(|v| !same(v, &txt.value)).cloned().collect();
        // (it deletes only what is told exactly as it is there)
        let (action, values) = if left.is_empty() { ("DELETE", &all) } else { ("UPSERT", &left) };
        self.route53_change(zone, action, &txt.name, ttl, values)
    }

    /// The TTL and the values of a name's TXT records.
    fn route53_values(&self, zone: &str, name: &str) -> Result<Option<(u32, Vec<String>)>, String> {
        let query = [("maxitems", "1"), ("name", name), ("type", "TXT")];
        let a = self.route53("GET", &format!("/hostedzone/{zone}/rrset"), &query, None)?;
        if !a.ok() {
            return Err(self.said(&a));
        }
        // (the first from that name on: it may be another)
        let text = |k: &str| element(&a.text, k).unwrap_or_default();
        if text("Name").trim_end_matches('.') != name || text("Type") != "TXT" {
            return Ok(None);
        }
        let values = a.text.split("<ResourceRecord>").skip(1).filter_map(|r| element(r, "Value")).collect();
        Ok(Some((text("TTL").parse().unwrap_or(TTL), values)))
    }

    fn route53_change(&self, zone: &str, action: &str, name: &str, ttl: u32, values: &[String]) -> Result<(), String> {
        let safe = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        let values: String =
            values.iter().map(|v| format!("<ResourceRecord><Value>{}</Value></ResourceRecord>", safe(v))).collect();
        let body = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
            <ChangeResourceRecordSetsRequest xmlns=\"https://route53.amazonaws.com/doc/2013-04-01/\"><ChangeBatch>\
            <Changes><Change><Action>{action}</Action><ResourceRecordSet><Name>{}</Name><Type>TXT</Type>\
            <TTL>{ttl}</TTL><ResourceRecords>{values}</ResourceRecords></ResourceRecordSet></Change></Changes>\
            </ChangeBatch></ChangeResourceRecordSetsRequest>",
            safe(name)
        );
        let a = self.route53("POST", &format!("/hostedzone/{zone}/rrset"), &[], Some(body))?;
        if a.ok() { Ok(()) } else { Err(self.said(&a)) }
    }
}

/// A request as AWS wants it signed (Signature Version 4). `query`: encoded, its keys in order.
struct Signed<'a> {
    method: &'a str,
    host: &'a str,
    path: &'a str,
    query: &'a str,
    body: &'a str,
}

impl Signed<'_> {
    fn header(&self, id: &str, secret: &str, region: &str, service: &str, stamp: &str) -> Wiped {
        use ring::hmac;
        let sign = |key: &[u8], text: &str| hmac::sign(&hmac::Key::new(hmac::HMAC_SHA256, key), text.as_bytes());
        let day = &stamp[..8];
        let scope = format!("{day}/{region}/{service}/aws4_request");
        let Signed { method, host, path, query, body } = self;
        let hash = crate::util::sha256_hex(body.as_bytes());
        let asked = format!("{method}\n{path}\n{query}\nhost:{host}\nx-amz-date:{stamp}\n\nhost;x-amz-date\n{hash}");
        let text = format!("AWS4-HMAC-SHA256\n{stamp}\n{scope}\n{}", crate::util::sha256_hex(asked.as_bytes()));
        let mut key = sign(Wiped::of(format_args!("AWS4{secret}")).as_bytes(), day);
        for part in [region, service, "aws4_request"] {
            key = sign(key.as_ref(), part);
        }
        let signature = crate::util::hex(sign(key.as_ref(), &text).as_ref());
        Wiped::of(format_args!(
            "AWS4-HMAC-SHA256 Credential={id}/{scope}, SignedHeaders=host;x-amz-date, Signature={signature}"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::sync::{Arc, Mutex};

    type Asked = Arc<Mutex<Vec<String>>>;

    /// A service that gives these answers in turn, and what it was asked ("METHOD path body").
    fn service(service: &str, answers: &[(u16, &str)]) -> (Api, Asked) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = Some(format!("http://{}", l.local_addr().unwrap()));
        let asked = Asked::default();
        let (told, answers) = (asked.clone(), answers.iter().map(|(s, t)| (*s, t.to_string())).collect::<Vec<_>>());
        std::thread::spawn(move || {
            for (status, text) in answers {
                let Ok((s, _)) = l.accept() else { return };
                let mut r = BufReader::new(s);
                let (mut first, mut length) = (String::new(), 0);
                r.read_line(&mut first).unwrap();
                loop {
                    let mut line = String::new();
                    r.read_line(&mut line).unwrap();
                    if let Some(n) = line.to_lowercase().strip_prefix("content-length:") {
                        length = n.trim().parse().unwrap();
                    }
                    if line.trim().is_empty() {
                        break;
                    }
                }
                let mut body = vec![0; length];
                r.read_exact(&mut body).unwrap();
                let first = first.trim().trim_end_matches(" HTTP/1.1");
                told.lock().unwrap().push(format!("{first} {}", String::from_utf8(body).unwrap()).trim().to_string());
                let head =
                    format!("HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", text.len());
                let _ = r.get_mut().write_all((head + &text).as_bytes());
            }
        });
        let api = Api { service: service.into(), id: "the-id".into(), secret: crate::util::random_hex(8).into(), at };
        (api, asked)
    }

    fn txt() -> Txt {
        Txt { name: "_acme-challenge.www.example.com".into(), value: "new".into() }
    }

    #[test]
    fn names_and_zones() {
        assert_eq!(
            zone_candidates("_acme-challenge.a.b.example.co.uk"),
            ["a.b.example.co.uk", "b.example.co.uk", "example.co.uk", "co.uk"]
        );
        assert_eq!(zone_candidates("_acme-challenge.example.com"), ["example.com"]);
        assert_eq!(within("_acme-challenge.www.example.com", "example.com"), "_acme-challenge.www");
    }

    /// (the "get-vanilla" case of AWS's own test suite, whose key is published)
    #[test]
    fn signs_as_aws_does() {
        let what = Signed { method: "GET", host: "example.amazonaws.com", path: "/", query: "", body: "" };
        let secret = ["wJalrXUtnFEMI", "K7MDENG+bPxRfiCYEXAMPLEKEY"].join("/");
        let h = what.header("AKIDEXAMPLE", &secret, "us-east-1", "service", "20150830T123600Z");
        assert!(h.ends_with("Signature=5fa00fa31553b73ebf1942676e86291e8372ff2a2260956d9b8aae1d763fbf31"), "{}", &*h);
    }

    #[test]
    fn records_with_an_id_are_added_and_taken_away() {
        let (api, asked) =
            service("digitalocean", &[(404, "{}"), (200, "{}"), (201, r#"{"domain_record": {"id": 7}}"#), (204, "")]);
        let r = api.add(&txt()).unwrap();
        api.remove(&r).unwrap();
        let asked = asked.lock().unwrap();
        assert_eq!(asked[..2], ["GET /domains/www.example.com", "GET /domains/example.com"]);
        assert!(asked[2].starts_with("POST /domains/example.com/records {"), "{}", asked[2]);
        assert!(asked[2].contains(r#""name":"_acme-challenge.www""#));
        assert_eq!(asked[3], "DELETE /domains/example.com/records/7");

        let zone = r#"{"success": true, "result": [{"id": "z1"}]}"#;
        let none = r#"{"success": true, "result": []}"#;
        let made = r#"{"success": true, "result": {"id": "r1"}}"#;
        let (api, asked) = service("cloudflare", &[(200, none), (200, zone), (200, made), (200, "{}")]);
        api.remove(&api.add(&txt()).unwrap()).unwrap();
        assert_eq!(asked.lock().unwrap()[3], "DELETE /zones/z1/dns_records/r1");

        let made = r#"{"status": "SUCCESS", "id": "106926652"}"#;
        let (api, asked) = service("porkbun", &[(200, "{}"), (200, made), (200, "{}")]);
        api.remove(&api.add(&txt()).unwrap()).unwrap();
        let asked = asked.lock().unwrap();
        assert!(asked[1].contains(r#""apikey":"the-id""#));
        assert!(asked[2].starts_with("POST /dns/delete/www.example.com/106926652 "));
    }

    #[test]
    fn what_was_under_the_name_stays() {
        let had = r#"{"rrset_ttl": 900, "rrset_values": ["\"old\""]}"#;
        let both = r#"{"rrset_ttl": 900, "rrset_values": ["\"old\"", "\"new\""]}"#;
        let answers = [(200, "{}"), (200, had), (201, "{}"), (200, both), (201, "{}")];
        let (api, asked) = service("gandi", &answers);
        api.remove(&api.add(&txt()).unwrap()).unwrap();
        let asked = asked.lock().unwrap();
        assert!(asked[2].starts_with("PUT /domains/www.example.com/records/_acme-challenge/TXT "));
        assert!(asked[2].contains(r#"["\"old\"","\"new\""]"#), "{}", asked[2]);
        assert!(asked[4].contains(r#"["\"old\""]"#), "{}", asked[4]);
        assert!([2, 4].iter().all(|i| asked[*i].contains("\"rrset_ttl\":900")), "its own TTL stays");

        let (api, asked) = service(
            "desec",
            &[(200, "{}"), (404, "{}"), (200, "[]"), (200, r#"{"ttl": 3600, "records": ["\"new\""]}"#), (204, "")],
        );
        api.remove(&api.add(&txt()).unwrap()).unwrap();
        let asked = asked.lock().unwrap();
        assert!(asked[2].starts_with("PUT /domains/www.example.com/rrsets/ ["));
        assert_eq!(asked[4], "DELETE /domains/www.example.com/rrsets/_acme-challenge/TXT/");

        let (api, asked) = service("hetzner", &[(200, "{}"), (409, "{}"), (201, "{}"), (201, "{}")]);
        api.remove(&api.add(&txt()).unwrap()).unwrap();
        let path = "POST /zones/www.example.com/rrsets/_acme-challenge/TXT/actions";
        let asked = asked.lock().unwrap();
        assert!(asked[1].starts_with(&format!("{path}/add_records ")), "{}", asked[1]);
        assert!(asked[2].contains(r#""ttl":null"#), "again with the TTL that is there: {}", asked[2]);
        assert!(asked[3].starts_with(&format!("{path}/remove_records ")), "{}", asked[3]);
    }

    #[test]
    fn route53_takes_the_public_zone_and_keeps_the_others() {
        let zone = |id: &str, private: bool| {
            format!(
                "<HostedZone><Id>/hostedzone/{id}</Id><Name>www.example.com.</Name><Config><PrivateZone>{private}\
                </PrivateZone></Config></HostedZone>"
            )
        };
        let zones = zone("ZIN", true) + &zone("ZOUT", false);
        let set = |values: &str| {
            format!(
                "<ResourceRecordSet><Name>_acme-challenge.www.example.com.</Name><Type>TXT</Type><TTL>120</TTL>\
                <ResourceRecords>{values}</ResourceRecords></ResourceRecordSet>"
            )
        };
        let one = |v: &str| format!("<ResourceRecord><Value>&quot;{v}&quot;</Value></ResourceRecord>");
        let (had, both, alone) = (set(&one("old")), set(&(one("old") + &one("new"))), set(&one("new")));
        let (api, asked) = service("route53", &[(200, &zones), (200, &had), (200, ""), (200, &both), (200, "")]);
        api.remove(&api.add(&txt()).unwrap()).unwrap();
        let asked = asked.lock().unwrap().clone();
        assert!(asked[2].starts_with("POST /2013-04-01/hostedzone/ZOUT/rrset "));
        assert!(asked[2].contains("UPSERT") && asked[2].contains("\"old\"") && asked[2].contains("\"new\""));
        assert!(asked[2].contains("<TTL>120</TTL>"), "{}", asked[2]);
        assert!(asked[4].contains("UPSERT") && !asked[4].contains("\"new\""));

        let (api, asked) = service("route53", &[(200, &alone), (200, "")]);
        api.route53_remove("ZOUT", &txt()).unwrap();
        let asked = asked.lock().unwrap();
        assert!(asked[1].contains("DELETE") && asked[1].contains("<TTL>120</TTL>"));
    }

    #[test]
    fn duckdns_has_one_value() {
        let (api, asked) = service("duckdns", &[(200, "OK"), (200, "OK"), (200, "KO")]);
        let t = Txt { name: "_acme-challenge.home.mine.duckdns.org".into(), value: "new".into() };
        let r = api.add(&t).unwrap();
        api.remove(&r).unwrap();
        let why = api.add(&t).unwrap_err();
        assert!(!why.contains(api.secret.as_str()) && api.one_value());
        let asked = asked.lock().unwrap();
        assert!(asked[0].starts_with("GET /update?domains=mine&token=") && asked[0].ends_with("&txt=new"));
        assert!(asked[1].ends_with("&txt=new&clear=true"));
        assert!(api.add(&txt()).is_err(), "not a name of theirs");
    }

    #[test]
    fn a_refusal_says_why() {
        for (of, status, text, why) in [
            (
                "cloudflare",
                403,
                r#"{"success": false, "errors": [{"message": "Invalid access token"}]}"#,
                "Invalid access token",
            ),
            ("hetzner", 401, r#"{"error": {"message": "token is required"}}"#, "token is required"),
            ("desec", 401, r#"{"detail": "Invalid token."}"#, "Invalid token."),
            ("route53", 403, "<Error><Message>not authorized</Message></Error>", "not authorized"),
            ("digitalocean", 500, "oops", "HTTP 500"),
            ("porkbun", 200, r#"{"status": "ERROR", "message": "Invalid API key."}"#, "Invalid API key."),
        ] {
            let (api, _) = service(of, &[(status, text), (status, text)]);
            let e = api.add(&txt()).unwrap_err();
            assert!(e.ends_with(why), "{of}: {e}");
        }
        let (api, _) = service("gandi", &[(404, "{}"), (404, "{}")]);
        assert!(api.add(&txt()).unwrap_err().starts_with("Gandi: "));
    }
}
