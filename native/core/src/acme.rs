//! A Let's Encrypt certificate for the web app (`instant-acme`): the domain must point at this PC.
//! HTTP-01 answers Let's Encrypt on port 80 for the moment it checks (the router must forward port 80 here);
//! DNS-01 needs a TXT record in the domain's zone and no open port: put there with a Cloudflare API token, or by the
//! user.

use crate::dashcert::{self, Pem};
use crate::i18n::tr;
use crate::wipe::{Message, Wiped};
use instant_acme::{
    Account, AccountCredentials, AuthorizationStatus, ChallengeType, Identifier, LetsEncrypt, NewAccount, NewOrder,
    OrderStatus, RetryPolicy,
};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
pub use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

#[derive(Clone, Debug, PartialEq)]
pub enum Challenge {
    Http,
    /// a Cloudflare API token that may edit the zone's DNS
    Cloudflare(Wiped),
    /// the user adds the TXT records, wherever the domain's DNS is
    ByHand,
}

/// A TXT record Let's Encrypt looks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Txt {
    pub name: String,
    pub value: String,
}

/// What [`issue`] tells while it is at it.
pub enum Step {
    Doing(String),
    /// the user is to add these; `issue` waits for a word on its `checks`
    Add(Vec<Txt>),
    /// they are there: too late to cancel
    Seen,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Order {
    /// the names, the first one the main one ("*.example.com" needs DNS-01)
    pub domains: Vec<String>,
    pub email: String,
    pub challenge: Challenge,
    /// Let's Encrypt's test service: certificates browsers do not trust, much higher limits
    pub staging: bool,
}

/// the names from the setting (commas or spaces between them)
pub fn domains(text: &str) -> Vec<String> {
    text.split([',', ' ', '\n'])
        .map(|s| s.trim().trim_end_matches('.').to_lowercase())
        .filter(|s| !s.is_empty())
        .collect()
}

/// How long the certificate in `dir` still lasts
pub fn days_left(dir: &Path) -> Option<i64> {
    let (c, _) = dashcert::own_paths(dir, "acme");
    let pem = std::fs::read_to_string(c).ok()?;
    dashcert::info_pem(&pem).ok().map(|i| i.days_left())
}

/// The certificate in `dir` runs out within `days` (or there is none)
pub fn due(dir: &Path, days: u32) -> bool {
    days_left(dir).is_none_or(|left| left <= days as i64)
}

/// Gets a certificate and saves it in `dir` (where [`dashcert::load`] reads it); `progress` hears each step.
/// With [`Challenge::ByHand`], each message on `checks` says that the records are there; its sender gone cancels.
pub fn issue(
    order: &Order,
    dir: &Path,
    progress: &(dyn Fn(Step) + Sync),
    checks: UnboundedReceiver<()>,
) -> Result<Pem, String> {
    if order.domains.is_empty() {
        return Err(tr("Enter the domain that points at this PC"));
    }
    if order.domains.iter().any(|d| d.starts_with("*.")) && order.challenge == Challenge::Http {
        return Err(tr("A wildcard domain needs the DNS check"));
    }
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
    let pem = rt.block_on(run(order, dir, progress, checks))?;
    let (c, k) = dashcert::own_paths(dir, "acme");
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    crate::tls::write_key(&k, &pem.key).map_err(|e| e.to_string())?;
    std::fs::write(&c, &pem.cert).map_err(|e| e.to_string())?;
    Ok(pem)
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

async fn account(order: &Order, dir: &Path) -> Result<Account, String> {
    let which = if order.staging { "staging" } else { "production" };
    let path = dir.join(format!("dashboard-acme-account-{which}.json"));
    if let Some(creds) =
        crate::tls::read_key(&path).ok().and_then(|t| serde_json::from_str::<AccountCredentials>(&t).ok())
        && let Ok(a) = Account::builder().map_err(err)?.from_credentials(creds).await
    {
        return Ok(a);
    }
    let url = if order.staging { LetsEncrypt::Staging.url() } else { LetsEncrypt::Production.url() };
    let contact = format!("mailto:{}", order.email.trim());
    let contacts: Vec<&str> = if order.email.trim().is_empty() { vec![] } else { vec![contact.as_str()] };
    let (a, creds) = Account::builder()
        .map_err(err)?
        .create(
            // (the user agreed to the terms in the settings before the button could be used)
            &NewAccount { contact: &contacts, terms_of_service_agreed: true, only_return_existing: false },
            url.to_owned(),
            None,
        )
        .await
        .map_err(err)?;
    std::fs::create_dir_all(dir).map_err(err)?;
    crate::tls::write_key(&path, &Wiped::of(format_args!("{}", *Message::from(json!(creds))))).map_err(err)?;
    Ok(a)
}

async fn run(
    order: &Order,
    dir: &Path,
    tell: &(dyn Fn(Step) + Sync),
    mut checks: UnboundedReceiver<()>,
) -> Result<Pem, String> {
    let progress = |s: String| tell(Step::Doing(s));
    progress(tr("Let's Encrypt: signing in"));
    let account = account(order, dir).await?;
    let ids: Vec<Identifier> = order.domains.iter().map(|d| Identifier::Dns(d.clone())).collect();
    let mut o = account.new_order(&NewOrder::new(&ids)).await.map_err(err)?;
    // HTTP-01: the answers port 80 gives while Let's Encrypt checks; DNS-01: the records to take away after
    let answers: Arc<Mutex<HashMap<String, String>>> = Arc::default();
    let mut http80 = None;
    let mut records: Vec<(String, String)> = vec![];
    let mut by_hand: Vec<Txt> = vec![];
    let result = async {
        let mut auths = o.authorizations();
        while let Some(a) = auths.next().await {
            let mut a = a.map_err(err)?;
            match a.status {
                AuthorizationStatus::Pending => {}
                AuthorizationStatus::Valid => continue,
                s => return Err(format!("Let's Encrypt: {s:?}")),
            }
            let name = match a.identifier().identifier {
                Identifier::Dns(d) => d.clone(),
                other => format!("{other:?}"),
            };
            match &order.challenge {
                Challenge::Http => {
                    let mut ch =
                        a.challenge(ChallengeType::Http01).ok_or_else(|| tr("Let's Encrypt offers no HTTP check"))?;
                    if http80.is_none() {
                        progress(tr("Let's Encrypt: answering on port 80"));
                        http80 = Some(serve_http01(answers.clone()).await?);
                    }
                    answers
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .insert(ch.token.clone(), ch.key_authorization().as_str().to_string());
                    ch.set_ready().await.map_err(err)?;
                }
                Challenge::Cloudflare(token) => {
                    let mut ch =
                        a.challenge(ChallengeType::Dns01).ok_or_else(|| tr("Let's Encrypt offers no DNS check"))?;
                    let value = ch.key_authorization().dns_value();
                    let record = format!("_acme-challenge.{name}");
                    progress(tr("Let's Encrypt: adding the DNS record {name}").replace("{name}", &record));
                    let (t, r, v) = (token.clone(), record.clone(), value.clone());
                    let (zone, id) =
                        tokio::task::spawn_blocking(move || cloudflare_add(&t, &r, &v)).await.map_err(err)??;
                    records.push((zone, id));
                    progress(tr("Let's Encrypt: waiting for the DNS record to show"));
                    let (r, v) = (record.clone(), value.clone());
                    tokio::task::spawn_blocking(move || wait_txt(&r, &v, Duration::from_secs(180)))
                        .await
                        .map_err(err)??;
                    ch.set_ready().await.map_err(err)?;
                }
                Challenge::ByHand => {
                    let ch =
                        a.challenge(ChallengeType::Dns01).ok_or_else(|| tr("Let's Encrypt offers no DNS check"))?;
                    let value = ch.key_authorization().dns_value();
                    by_hand.push(Txt { name: format!("_acme-challenge.{name}"), value });
                }
            }
        }
        // (all of them at once: "example.com" and "*.example.com" have two values under one name)
        if !by_hand.is_empty() {
            by_hand.sort_by(|a, b| a.name.cmp(&b.name));
            tell(Step::Add(by_hand.clone()));
            wait_by_hand(&by_hand, &mut checks, &progress, txt_seen).await?;
            tell(Step::Seen);
            let mut auths = o.authorizations();
            while let Some(a) = auths.next().await {
                let mut a = a.map_err(err)?;
                if a.status == AuthorizationStatus::Pending
                    && let Some(mut ch) = a.challenge(ChallengeType::Dns01)
                {
                    ch.set_ready().await.map_err(err)?;
                }
            }
        }
        progress(tr("Let's Encrypt: checking"));
        let status = o.poll_ready(&RetryPolicy::default()).await.map_err(err)?;
        if status != OrderStatus::Ready {
            let mut why = None;
            let mut auths = o.authorizations();
            while let Some(Ok(mut a)) = auths.next().await {
                // (what is kept of it is from before the check)
                let now = a.refresh().await.map_err(err)?;
                why = now.challenges.iter().find_map(|c| c.error.as_ref().map(|e| e.to_string()));
                if why.is_some() {
                    break;
                }
            }
            let why = why.unwrap_or_else(|| format!("{status:?}"));
            return Err(tr("Let's Encrypt could not check the domain: {why}").replace("{why}", &why));
        }
        progress(tr("Let's Encrypt: getting the certificate"));
        let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).map_err(err)?;
        let csr =
            rcgen::CertificateParams::new(order.domains.clone()).map_err(err)?.serialize_request(&key).map_err(err)?;
        o.finalize_csr(csr.der()).await.map_err(err)?;
        let chain = o.poll_certificate(&RetryPolicy::default()).await.map_err(err)?;
        Ok(Pem { cert: chain, key: key.serialize_pem().into() })
    }
    .await;
    if let Some(h) = http80 {
        h.abort();
    }
    if let Challenge::Cloudflare(token) = &order.challenge {
        for (zone, id) in records {
            let t = token.clone();
            let _ = tokio::task::spawn_blocking(move || cloudflare_delete(&t, &zone, &id)).await;
        }
    }
    result
}

/// Until every record is `seen` after the user said so. Err: cancelled.
async fn wait_by_hand(
    records: &[Txt],
    checks: &mut UnboundedReceiver<()>,
    progress: &(dyn Fn(String) + Sync),
    seen: fn(&Txt) -> bool,
) -> Result<(), String> {
    progress(tr("Add the TXT records below to the domain's DNS, then press Check"));
    loop {
        checks.recv().await.ok_or_else(|| tr("Cancelled"))?;
        progress(tr("Looking for the DNS records"));
        let all = records.to_vec();
        let missing =
            tokio::task::spawn_blocking(move || all.iter().filter(|r| !seen(r)).count()).await.map_err(err)?;
        // (pressed again, or cancelled, meanwhile)
        while checks.try_recv().is_ok() {}
        if checks.is_closed() {
            return Err(tr("Cancelled"));
        }
        if missing == 0 {
            return Ok(());
        }
        let said =
            tr("{n} of the DNS records cannot be seen yet. It can take from minutes to an hour: check again later");
        progress(said.replace("{n}", &missing.to_string()));
    }
}

/// port 80 answers `/.well-known/acme-challenge/<token>` until the task is stopped
async fn serve_http01(answers: Arc<Mutex<HashMap<String, String>>>) -> Result<tokio::task::JoinHandle<()>, String> {
    let l = tokio::net::TcpListener::bind(("0.0.0.0", 80)).await.map_err(|e| {
        format!("{}: {}", tr("Port 80 cannot be opened (another program uses it, or it is not allowed)"), e)
    })?;
    Ok(tokio::spawn(async move {
        while let Ok((s, _)) = l.accept().await {
            let answers = answers.clone();
            tokio::spawn(async move {
                let svc = hyper::service::service_fn(move |req: http::Request<hyper::body::Incoming>| {
                    let answers = answers.clone();
                    async move {
                        let token = req.uri().path().strip_prefix("/.well-known/acme-challenge/").unwrap_or("");
                        let found = answers.lock().unwrap_or_else(|e| e.into_inner()).get(token).cloned();
                        let r = match found {
                            Some(body) => http::Response::builder()
                                .header("content-type", "application/octet-stream")
                                .body(http_body_util::Full::new(bytes::Bytes::from(body))),
                            None => http::Response::builder().status(404).body(http_body_util::Full::default()),
                        };
                        Ok::<_, std::convert::Infallible>(r.unwrap_or_default())
                    }
                });
                let _ = hyper::server::conn::http1::Builder::new()
                    .serve_connection(hyper_util::rt::TokioIo::new(s), svc)
                    .await;
            });
        }
    }))
}

const CF: &str = "https://api.cloudflare.com/client/v4";

fn cf_agent() -> ureq::Agent {
    crate::http::agent(crate::paths::APP_ID, Some(Duration::from_secs(20)))
}

/// the result of a Cloudflare call, or its error messages
fn cf_result(v: &Value) -> Result<&Value, String> {
    if v["success"] == json!(true) {
        return Ok(&v["result"]);
    }
    let msgs: Vec<String> =
        v["errors"].as_array().into_iter().flatten().filter_map(|e| e["message"].as_str().map(String::from)).collect();
    Err(format!("Cloudflare: {}", if msgs.is_empty() { tr("the call failed") } else { msgs.join("; ") }))
}

fn cf_call(token: &str, method: &str, path: &str, body: Option<Value>) -> Result<Value, String> {
    let agent = cf_agent();
    let url = format!("{CF}{path}");
    let auth = format!("Bearer {}", token.trim());
    let r = match (method, body) {
        ("POST", Some(b)) => agent
            .post(&url)
            .header("Authorization", &auth)
            .header("Content-Type", "application/json")
            .send(b.to_string()),
        ("DELETE", _) => agent.delete(&url).header("Authorization", &auth).call(),
        _ => agent.get(&url).header("Authorization", &auth).call(),
    };
    // (Cloudflare explains a refusal in the body: read it whatever the status)
    match r {
        Ok(mut resp) => serde_json::from_str(&resp.body_mut().read_to_string().map_err(err)?).map_err(err),
        Err(ureq::Error::StatusCode(c)) => Err(format!("Cloudflare: HTTP {c}")),
        Err(e) => Err(format!("Cloudflare: {e}")),
    }
}

/// the zones to try for a name: example.co.uk, then co.uk… (the longest that exists is the domain's zone)
fn zone_candidates(record: &str) -> Vec<String> {
    let name = record.trim_start_matches("_acme-challenge.").trim_start_matches("*.");
    let parts: Vec<&str> = name.split('.').collect();
    (0..parts.len().saturating_sub(1)).map(|i| parts[i..].join(".")).collect()
}

fn first_id(v: &Value) -> Option<String> {
    v.as_array()?.first()?["id"].as_str().map(String::from)
}

/// adds the TXT record: (zone id, record id)
fn cloudflare_add(token: &str, record: &str, value: &str) -> Result<(String, String), String> {
    let mut zone = None;
    for z in zone_candidates(record) {
        let v = cf_call(token, "GET", &format!("/zones?name={z}"), None)?;
        if let Some(id) = first_id(cf_result(&v)?) {
            zone = Some(id);
            break;
        }
    }
    let zone = zone.ok_or_else(|| tr("Cloudflare: no zone of this token holds the domain"))?;
    let body = json!({"type": "TXT", "name": record, "content": value, "ttl": 60, "comment": "RouteDock ACME"});
    let v = cf_call(token, "POST", &format!("/zones/{zone}/dns_records"), Some(body))?;
    let id = cf_result(&v)?["id"].as_str().map(String::from).ok_or_else(|| tr("Cloudflare: no record id"))?;
    Ok((zone, id))
}

fn cloudflare_delete(token: &str, zone: &str, id: &str) -> Result<(), String> {
    cf_call(token, "DELETE", &format!("/zones/{zone}/dns_records/{id}"), None).and_then(|v| cf_result(&v).map(|_| ()))
}

const RESOLVERS: [&str; 2] = ["https://cloudflare-dns.com/dns-query", "https://dns.google/resolve"];

/// (a resolver that was asked too early keeps "not there" for up to an hour: the other may not have been)
fn txt_seen(r: &Txt) -> bool {
    RESOLVERS.iter().any(|at| txt_values(at, &r.name).contains(&r.value))
}

/// the TXT values a public resolver gives for `name` (DNS over HTTPS, JSON)
fn txt_values(resolver: &str, name: &str) -> Vec<String> {
    let url = format!("{resolver}?name={name}&type=TXT");
    let Ok(mut r) = cf_agent().get(&url).header("Accept", "application/dns-json").call() else { return vec![] };
    let v: Value = r.body_mut().read_to_string().ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    v["Answer"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| a["data"].as_str().map(|d| d.trim_matches('"').to_string()))
        .collect()
}

fn wait_txt(name: &str, value: &str, limit: Duration) -> Result<(), String> {
    let start = Instant::now();
    while start.elapsed() < limit {
        if txt_values(RESOLVERS[0], name).iter().any(|v| v == value) {
            // (other resolvers may be a moment behind)
            std::thread::sleep(Duration::from_secs(5));
            return Ok(());
        }
        std::thread::sleep(Duration::from_secs(5));
    }
    Err(tr("The DNS record did not show in time"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_zones_and_cloudflare_answers() {
        assert_eq!(domains(" pd.example.com, *.lan.example.com. "), ["pd.example.com", "*.lan.example.com"]);
        assert_eq!(
            zone_candidates("_acme-challenge.a.b.example.co.uk"),
            ["a.b.example.co.uk", "b.example.co.uk", "example.co.uk", "co.uk"]
        );
        assert_eq!(zone_candidates("_acme-challenge.example.com"), ["example.com"]);
        let ok = json!({"success": true, "result": [{"id": "z1"}]});
        assert_eq!(first_id(cf_result(&ok).unwrap()).as_deref(), Some("z1"));
        let bad = json!({"success": false, "errors": [{"code": 9109, "message": "Invalid access token"}]});
        assert_eq!(cf_result(&bad).unwrap_err(), "Cloudflare: Invalid access token");
        assert_eq!(first_id(&json!([])), None);
    }

    #[test]
    fn refuses_what_cannot_work() {
        let dir = std::env::temp_dir();
        let o = Order { domains: vec![], email: String::new(), challenge: Challenge::Http, staging: true };
        let none = || tokio::sync::mpsc::unbounded_channel().1;
        assert!(issue(&o, &dir, &|_| {}, none()).is_err());
        let o = Order { domains: vec!["*.x.example".into()], ..o };
        assert!(issue(&o, &dir, &|_| {}, none()).unwrap_err().contains("DNS"));
        assert!(due(&dir.join("routedock-no-such-dir"), 30));
    }

    #[test]
    fn by_hand_waits_until_the_records_are_seen_or_it_is_cancelled() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let records = ["a", "b"].map(|v| Txt { name: "_acme-challenge.x.example".into(), value: v.into() });
        let wait = |presses: usize, stay: bool, seen: fn(&Txt) -> bool| {
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            (0..presses).for_each(|_| tx.send(()).unwrap());
            let keep = stay.then_some(tx);
            let said = Mutex::new(vec![]);
            let progress = |s: String| said.lock().unwrap().push(s);
            let limit = Duration::from_secs(2);
            let r = rt.block_on(async {
                tokio::time::timeout(limit, wait_by_hand(&records, &mut rx, &progress, seen)).await
            });
            drop(keep);
            (r.ok(), said.into_inner().unwrap())
        };
        assert_eq!(wait(1, true, |_| true).0, Some(Ok(())));
        // one of two is not enough, and it goes on waiting
        let (r, said) = wait(1, true, |r| r.value == "a");
        assert!(r.is_none() && said.last().unwrap().contains('1'), "{said:?}");
        // cancelled: before a check, and while one runs
        assert!(matches!(wait(0, false, |_| true).0, Some(Err(_))));
        assert!(matches!(wait(1, false, |_| true).0, Some(Err(_))));
    }

    /// the HTTP-01 answerer (port 80 may be taken or not allowed: then only that is checked)
    #[test]
    fn http01_answers_tokens() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let answers: Arc<Mutex<HashMap<String, String>>> = Arc::default();
            answers.lock().unwrap().insert("tok".into(), "tok.thumb".into());
            let Ok(h) = serve_http01(answers).await else { return };
            let got = tokio::task::spawn_blocking(|| {
                let a = crate::http::agent("t", Some(Duration::from_secs(5)));
                let ok = a
                    .get("http://127.0.0.1/.well-known/acme-challenge/tok")
                    .call()
                    .unwrap()
                    .body_mut()
                    .read_to_string()
                    .unwrap();
                let missing = a.get("http://127.0.0.1/.well-known/acme-challenge/nope").call().is_err();
                (ok, missing)
            })
            .await
            .unwrap();
            assert_eq!(got, ("tok.thumb".to_string(), true));
            h.abort();
        });
    }
}
