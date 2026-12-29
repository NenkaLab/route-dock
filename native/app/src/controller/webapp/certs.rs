//! Certificates for other devices (`routedock_core::webcert`): made, taken back and, if the user says so, needed.

use super::*;
use routedock_core::webaccount::clean_line;
use routedock_core::webcert::{Known, SOON};

pub(in crate::controller) const COMMANDS: [&str; 3] = ["web_app_certs", "web_app_cert_make", "web_app_cert_remove"];

const NAME: usize = 40;
const MOST: usize = 200;

impl Controller {
    /// What the server is to take (None: anybody).
    pub(super) fn web_certs_known(&self) -> Option<Known> {
        (self.glob["web_app_certs"] == json!(true)).then(|| self.webapp.accounts.known_certs())
    }

    pub(super) fn web_certs_json(&self) -> Value {
        let now = lock::now();
        let row = |c: &routedock_core::webcert::Issued| {
            json!({"id": c.id, "name": c.name, "made": c.made, "until": c.until, "over": c.until <= now,
                "soon": c.until - now < SOON})
        };
        json!(self.webapp.accounts.certs.iter().map(row).collect::<Vec<_>>())
    }

    /// Ok: what the window is told.
    pub(super) fn web_certs_set(&mut self, cmd: &str, v: &Value) -> Result<Value, String> {
        if self.webapp.accounts.error.is_some() {
            return Err(tr("The web accounts could not be read or saved: see the log"));
        }
        let mut told = json!({"ev": "web_account_done"});
        let now = lock::now();
        match cmd {
            "web_app_certs" => {
                let on = v["on"] == json!(true);
                if on && !self.webapp.accounts.certs.iter().any(|c| c.until > now) {
                    return Err(tr("Make a certificate for a device first"));
                }
                self.glob.insert("web_app_certs".into(), json!(on));
                self.glob_saved();
                let said = if on {
                    "Web app: other devices need a certificate now"
                } else {
                    "Web app: other devices need no certificate now"
                };
                self.web_note(Level::Setting, &tr(said));
                self.apply_webapp();
                return Ok(told);
            }
            "web_app_cert_make" => {
                let name = Some(clean_line(text(&v["name"]), NAME)).filter(|n| !n.is_empty());
                let name = name.ok_or_else(|| tr("Name the device"))?;
                if self.webapp.accounts.certs.len() >= MOST {
                    return Err(tr("There are too many certificates: remove one first"));
                }
                let file = self.webapp.accounts.issue(&name)?;
                let path = PathBuf::from(text(&v["path"]));
                // (kept only once the file is there: nobody has its key otherwise)
                if let Err(e) = lock::write_private(&path, &file.p12) {
                    self.webapp.accounts.certs.pop();
                    return Err(format!("{}: {e}", path.display()));
                }
                let msg = tr("Web app: a certificate for '{name}' was made").replace("{name}", &name);
                self.web_note(Level::Setting, &msg);
                told = json!({"ev": "web_cert_made", "name": name, "password": file.password,
                    "path": path.to_string_lossy()});
            }
            "web_app_cert_remove" => {
                let i = self.webapp.accounts.certs.iter().position(|c| c.id == text(&v["id"]));
                let c = self.webapp.accounts.certs.remove(i.ok_or_else(|| tr("That certificate is gone"))?);
                let msg = tr("Web app: the certificate of '{name}' was taken back").replace("{name}", &c.name);
                self.web_note(Level::Setting, &msg);
            }
            _ => {}
        }
        if !self.web_accounts_save() {
            return Err(tr("The web accounts could not be read or saved: see the log"));
        }
        self.web_certs_look();
        Ok(told)
    }

    /// The server takes those there are, and who came with another is out.
    pub(super) fn web_certs_look(&mut self) {
        let Some(known) = self.web_certs_known() else { return };
        let now = lock::now();
        let good = |c: &Option<String>| c.as_ref().and_then(|c| known.list.get(c)).is_some_and(|until| *until > now);
        // (this PC's own pages have none, and need none)
        let over = |w: &WebClient| !w.peer.tls.is_empty() && !good(&w.peer.cert);
        let out: Vec<(u64, Option<String>)> = (self.clients.iter())
            .filter_map(|(n, c)| match &c.line {
                Line::Web(w) if over(w) => Some((*n, w.session.clone())),
                _ => None,
            })
            .collect();
        for (n, session) in out {
            session.iter().for_each(|k| self.web_app_sign_out(k));
            self.web_tell(n, json!({"ev": "web_closed"}));
            self.clients.remove(&n);
            self.web_gone(n);
        }
        let soon: Vec<(String, String, i64)> = (self.webapp.accounts.certs.iter())
            .filter(|c| c.until - now < SOON && !self.webapp.certs_told.contains(&c.id))
            .map(|c| (c.id.clone(), c.name.clone(), c.until))
            .collect();
        for (id, name, until) in soon {
            self.webapp.certs_told.insert(id);
            let said = if until <= now {
                tr("Web app: the certificate of '{name}' has run out. Make another")
            } else {
                tr("Web app: the certificate of '{name}' runs out in {n} days. Make another")
            };
            let days = (until - now) / 86400;
            self.web_note(Level::Warn, &said.replace("{name}", &name).replace("{n}", &days.to_string()));
        }
        if let Some(s) = &self.webapp.server {
            s.set_certs(known);
        }
    }
}
