//! The web app's HTTPS: the certificate's settings, what they say of it, and Let's Encrypt. (The names of the settings
//! are those of the web dashboard, which had them first.)

use super::*;
use routedock_core::acme::dns::Api;
use routedock_core::acme::{Challenge, Order, Step, Txt, UnboundedSender, days_left, domains, due, unbounded_channel};
use routedock_core::dashcert::{self, CertInfo};
use routedock_core::dnsservices::{SERVICES, service as service_of};
use routedock_core::wipe::Wiped;

/// how often the Let's Encrypt certificate's date is looked at; after a failed renewal, when to try again
const ACME_LOOK: Duration = Duration::from_secs(3600);
const ACME_RETRY: Duration = Duration::from_secs(6 * 3600);
/// how often the user is told to renew one that takes DNS records added by hand
const ACME_REMIND: Duration = Duration::from_secs(24 * 3600);

#[derive(Default)]
pub(super) struct Https {
    acme_busy: bool,
    acme_next: Option<Instant>,
    acme_told: Option<Instant>,
    hand: Option<ByHand>,
    /// what Let's Encrypt is doing / did last (the settings page shows it)
    status: String,
}

/// A certificate asked for that waits for the user's DNS records. Dropped, it is cancelled.
struct ByHand {
    order: Order,
    checks: UnboundedSender<()>,
    records: Vec<Txt>,
    seen: bool,
}

impl Controller {
    pub(super) fn certs(&self) -> PathBuf {
        self.data_dir().join("certs")
    }

    pub(super) fn glob_saved(&mut self) {
        *self.shared_glob.locked() = self.glob.clone();
        self.save();
    }

    /// The settings page's commands for it, and for the subscription
    pub(super) fn https_command(&mut self, n: u64, cmd: &str, v: &Value) {
        match cmd {
            "sub_serve_rotate" => {
                self.glob.insert("sub_serve_secret".into(), json!(routedock_core::util::random_hex(12)));
                self.glob_saved();
                self.update_subserve();
                self.app_log(
                    Level::Setting,
                    &tr("Subscription for other devices: a new address was made; the old one no longer works"),
                );
                self.send_settings();
            }
            // "Read certificate": the file in the field, or the one in use
            "web_ui_cert_read" => {
                let path = v["path"].as_str().unwrap_or("").trim().to_string();
                let r = if path.is_empty() {
                    self.web_app_cert_info().cloned().ok_or_else(|| tr("No certificate is in use now"))
                } else {
                    std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|p| dashcert::info_pem(&p))
                };
                let text = match r {
                    Ok(i) => cert_text(&i),
                    Err(e) => format!("{}: {e}", tr("Could not read the certificate")),
                };
                self.send_to(n, &json!({"ev": "web_cert", "text": text}));
            }
            "web_ui_acme_issue" => self.acme_issue(true),
            "web_ui_acme_check" => {
                if let Some(h) = &self.https.hand {
                    let _ = h.checks.send(());
                }
            }
            "web_ui_acme_cancel" => {
                self.https.hand = self.https.hand.take().filter(|h| h.seen);
                self.send_settings();
            }
            _ => {}
        }
    }

    /// what the settings page shows of it (merged into its values)
    pub(super) fn https_values(&self) -> Map<String, Value> {
        let g = &self.glob;
        let index = |list: &[&str], v: &Value| list.iter().position(|x| Some(*x) == v.as_str()).unwrap_or(0);
        let mut m = Map::new();
        for k in [
            "web_ui_cert_names",
            "web_ui_cert_days",
            "web_ui_cert_file",
            "web_ui_key_file",
            "web_ui_acme_domain",
            "web_ui_acme_email",
            "web_ui_acme_staging",
            "web_ui_acme_auto_renew",
            "web_ui_acme_renew_days",
            "web_ui_acme_tos",
        ] {
            m.insert(k.into(), g[k].clone());
        }
        m.insert("web_ui_tls".into(), json!(index(&config::WEB_TLS, &g["web_ui_tls"])));
        m.insert("web_ui_acme_challenge".into(), json!(index(&config::ACME_CHECKS, &g["web_ui_acme_challenge"])));
        let service = SERVICES.iter().position(|s| g["web_ui_acme_dns"] == s.code);
        m.insert("web_ui_acme_dns".into(), json!(service.unwrap_or(0)));
        let keys = SERVICES.iter().flat_map(|s| s.keys()).map(|(k, _)| k);
        let kept: Vec<&str> = keys.filter(|k| g[*k].as_str().is_some_and(|v| !v.is_empty())).collect();
        m.insert("web_ui_acme_kept".into(), json!(kept));
        let shown = self.web_app_cert_info();
        let mut cert = shown.map(cert_text).unwrap_or_default();
        if let Some(h3) = self.web_app_h3() {
            // (browsers take HTTP/3 only with a certificate they trust: it is not offered with a self-signed one)
            cert += &if !h3 {
                tr(" · HTTP/3 off")
            } else if shown.is_some_and(|c| c.self_signed) {
                tr(" · HTTP/3 only with a trusted certificate")
            } else {
                tr(" · HTTP/3 on")
            };
        }
        m.insert("web_ui_cert".into(), json!(cert));
        m.insert("web_ui_acme_status".into(), json!(self.https.status));
        let records = self.https.hand.iter().filter(|h| !h.seen).flat_map(|h| &h.records);
        let records: Vec<Value> = records.map(|r| json!({"name": r.name, "value": r.value})).collect();
        m.insert("web_ui_acme_records".into(), json!(records));
        m
    }

    /// Its fields of a settings save into `g`; Err: what to tell the user (nothing saved)
    pub(super) fn https_save(&self, vals: &Value, g: &mut Map<String, Value>) -> Result<(), String> {
        let text = |k: &str| routedock_core::parse::strip(vals[k].as_str().unwrap_or("")).to_string();
        let tls = config::WEB_TLS.get(vals["web_ui_tls"].as_u64().unwrap_or(0) as usize).copied().unwrap_or("off");
        if tls == "files"
            && vals["web_app_remote"] == json!(true)
            && (text("web_ui_cert_file").is_empty() || text("web_ui_key_file").is_empty())
        {
            return Err(tr("Choose the certificate file and its key file"));
        }
        let challenge = vals["web_ui_acme_challenge"].as_u64().unwrap_or(0) as usize;
        let challenge = config::ACME_CHECKS.get(challenge).copied().unwrap_or("http");
        g.insert("web_ui_tls".into(), json!(tls));
        for k in ["web_ui_cert_names", "web_ui_cert_file", "web_ui_key_file", "web_ui_acme_domain", "web_ui_acme_email"]
        {
            g.insert(k.into(), json!(text(k)));
        }
        for k in ["web_ui_cert_days", "web_ui_acme_renew_days"] {
            if let Some(n) = vals[k].as_i64() {
                g.insert(k.into(), json!(n));
            }
        }
        for k in ["web_ui_acme_staging", "web_ui_acme_auto_renew", "web_ui_acme_tos"] {
            g.insert(k.into(), json!(vals[k] == json!(true)));
        }
        g.insert("web_ui_acme_challenge".into(), json!(challenge));
        let service = vals["web_ui_acme_dns"].as_u64().unwrap_or(0) as usize;
        let service = SERVICES.get(service).unwrap_or(&SERVICES[0]);
        g.insert("web_ui_acme_dns".into(), json!(service.code));
        // (a key typed in replaces the saved one, sealed to this user; an empty field keeps it)
        for (k, _) in SERVICES.iter().flat_map(|s| s.keys()) {
            let key = Wiped::from(text(k));
            if !key.is_empty() {
                let sealed = routedock_core::secret::protect(&key).map_err(|e| format!("{e:?}"))?;
                g.insert(k.into(), json!(sealed));
            }
        }
        Ok(())
    }

    /// The settings were saved: the records shown are for what they said before.
    pub(super) fn acme_saved(&mut self) {
        let Some(h) = &self.https.hand else { return };
        if self.glob["web_ui_tls"] != "acme" || self.acme_order().ok().as_ref() != Some(&h.order) {
            self.https.hand = None;
        }
    }

    fn acme_order(&self) -> Result<Order, String> {
        let g = &self.glob;
        if g["web_ui_acme_tos"] != json!(true) {
            return Err(tr("Agree to Let's Encrypt's terms first"));
        }
        let challenge = if g["web_ui_acme_challenge"] == "dns" {
            let service = g["web_ui_acme_dns"].as_str().and_then(service_of);
            let service = service.unwrap_or(&SERVICES[0]);
            let key = |(k, label): (&str, &str)| {
                let key = routedock_core::secret::unprotect(g[k].as_str().unwrap_or("")).unwrap_or_default();
                let missing = || tr("{service}: enter the {key}");
                (!key.is_empty())
                    .then(|| Wiped::from(key))
                    .ok_or_else(|| missing().replace("{service}", service.name).replace("{key}", &tr(label)))
            };
            let id = service.id.map(key).transpose()?.unwrap_or_default();
            Challenge::Dns(Api::new(service.code, id, key(service.secret)?))
        } else if g["web_ui_acme_challenge"] == "manual" {
            Challenge::ByHand
        } else {
            Challenge::Http
        };
        Ok(Order {
            domains: domains(g["web_ui_acme_domain"].as_str().unwrap_or("")),
            email: g["web_ui_acme_email"].as_str().unwrap_or("").to_string(),
            challenge,
            staging: g["web_ui_acme_staging"] == json!(true),
        })
    }

    fn acme_status(&mut self, text: String) {
        self.https.status = text;
        self.broadcast(&json!({"ev": "web_acme", "text": self.https.status}));
    }

    /// Gets a Let's Encrypt certificate in the background ("Get certificate now", or renewing)
    fn acme_issue(&mut self, manual: bool) {
        if self.https.acme_busy {
            return;
        }
        let order = match self.acme_order() {
            Ok(o) => o,
            Err(e) => {
                if manual {
                    self.broadcast(&json!({"ev": "error", "message": e}));
                }
                self.acme_status(e);
                return;
            }
        };
        self.https.acme_busy = true;
        self.acme_status(tr("Let's Encrypt: starting"));
        let (tx, dir) = (self.tx.clone(), self.certs());
        let (checks, rx) = unbounded_channel();
        let by_hand = order.challenge == Challenge::ByHand;
        self.https.hand = by_hand.then(|| ByHand { order: order.clone(), checks, records: vec![], seen: false });
        std::thread::spawn(move || {
            let txp = std::sync::Mutex::new(tx.clone());
            let progress = move |s: Step| {
                let _ = txp.locked().send(Msg::Work(Box::new(move |c: &mut Controller| c.acme_step(s))));
            };
            let r = routedock_core::acme::issue(&order, &dir, &progress, rx);
            let _ = tx.send(Msg::Work(Box::new(move |c: &mut Controller| {
                c.https.acme_busy = false;
                let hand = c.https.hand.take();
                match r {
                    Ok(p) => {
                        let info = dashcert::info_pem(&p.cert).ok();
                        let text = info.as_ref().map(cert_text).unwrap_or_default();
                        c.web_note(Level::Setting, &format!("{} {text}", tr("Let's Encrypt: certificate received.")));
                        let mut said = format!("{} {text}", tr("Let's Encrypt: certificate received."));
                        if hand.is_some_and(|h| !h.records.is_empty()) {
                            said += &format!("\n{}", tr("You can delete the TXT records now."));
                        }
                        c.acme_status(said);
                        c.https.acme_next = Some(Instant::now() + ACME_LOOK);
                        c.apply_webapp();
                        c.send_settings();
                    }
                    Err(_) if by_hand && hand.is_none() => {
                        c.acme_status(String::new());
                        c.send_settings();
                    }
                    Err(e) => {
                        let msg = format!("{}: {e}", tr("Let's Encrypt failed"));
                        c.web_note(Level::Warn, &msg);
                        c.acme_status(msg.clone());
                        c.send_settings();
                        c.https.acme_next = Some(Instant::now() + ACME_RETRY);
                        if manual {
                            c.broadcast(&json!({"ev": "error", "message": msg}));
                        }
                    }
                }
            })));
        });
    }

    fn acme_step(&mut self, step: Step) {
        match step {
            Step::Doing(s) => self.acme_status(s),
            Step::Add(records) => {
                if let Some(h) = &mut self.https.hand {
                    h.records = records;
                    self.send_settings();
                }
            }
            Step::Seen => {
                if let Some(h) = &mut self.https.hand {
                    h.seen = true;
                    self.send_settings();
                }
            }
        }
    }

    /// Nobody but the user can renew one whose DNS records are added by hand.
    fn acme_remind(&mut self, days: u32) {
        let now = Instant::now();
        let Some(left) = days_left(&self.certs()).filter(|left| *left <= days as i64) else { return };
        if self.https.acme_told.is_some_and(|t| now < t + ACME_REMIND) {
            return;
        }
        self.https.acme_told = Some(now);
        let msg = if left < 0 {
            tr("Let's Encrypt: the certificate has run out. Get a new one in the settings")
        } else {
            tr("Let's Encrypt: the certificate runs out in {n} days. Get a new one in the settings")
        };
        let msg = msg.replace("{n}", &left.to_string());
        self.web_note(Level::Warn, &msg);
        self.notify_user(&msg);
    }

    /// Once a minute: renews the Let's Encrypt certificate when it runs out within the days set
    pub(super) fn acme_tick(&mut self) {
        let g = &self.glob;
        let used = g["web_app"] == "on" && g["web_app_remote"] == json!(true);
        let by_hand = g["web_ui_acme_challenge"] == "manual";
        if !used || g["web_ui_tls"] != "acme" || !(by_hand || g["web_ui_acme_auto_renew"] == json!(true)) {
            return;
        }
        let now = Instant::now();
        if self.https.acme_busy || self.https.acme_next.is_some_and(|t| now < t) {
            return;
        }
        self.https.acme_next = Some(now + ACME_LOOK);
        let days = g["web_ui_acme_renew_days"].as_u64().unwrap_or(30) as u32;
        if by_hand {
            self.acme_remind(days);
        } else if due(&self.certs(), days) {
            self.web_note(Level::Info, &tr("Let's Encrypt: renewing the certificate"));
            self.acme_issue(false);
        }
    }
}

/// a certificate in one line: who issued it, its names, until when
pub(super) fn cert_text(i: &CertInfo) -> String {
    let issuer = if i.self_signed { tr("Self-signed") } else { i.issuer.clone() };
    tr("{issuer} · {names} · until {date} ({days} days)")
        .replace("{issuer}", &issuer)
        .replace("{names}", &i.names.join(", "))
        .replace("{date}", i.not_after.get(..10).unwrap_or(&i.not_after))
        .replace("{days}", &i.days_left().to_string())
}
