//! What comes after a password (the two-step code), what comes in its place (a passkey), and what an account changes of
//! itself in a browser: its password, its code, its passkeys and the browsers it is signed in with.

use super::*;
use routedock_core::{
    totp,
    webaccount::{self, Account, Passkey},
    webauthn::{self, Site},
};

/// how long a code or a passkey is waited for
const STEP_TIME: Duration = Duration::from_secs(5 * 60);
/// passkeys of one account
const KEYS: usize = 10;

const MODES: [&str; 3] = ["off", "on", "only"];

impl Step {
    /// Whose it is, of those that are kept when the line breaks.
    pub(super) fn account(&self) -> Option<&String> {
        match self {
            Step::Renew { account } | Step::Code { account, .. } | Step::NewCode { account, .. } => Some(account),
            _ => None,
        }
    }

    fn again(&self) -> Step {
        match self {
            Step::Renew { account } => Step::Renew { account: account.clone() },
            Step::Code { account, since } => Step::Code { account: account.clone(), since: *since },
            Step::NewCode { account, secret, then } => {
                Step::NewCode { account: account.clone(), secret: secret.clone(), then: *then }
            }
            _ => Step::None,
        }
    }
}

impl Controller {
    pub(super) fn web_passkeys_index(&self) -> usize {
        MODES.iter().position(|m| self.glob["web_app_passkeys"] == json!(m)).unwrap_or(0)
    }

    /// Browsers trust the certificate as it is now.
    pub(super) fn web_passkeys_can(&self) -> bool {
        self.webapp.server.as_ref().is_some_and(Server::trusted)
    }

    /// Somebody who can let others in has a passkey: without one nobody could any more.
    pub(super) fn web_passkeys_admin(&self) -> bool {
        self.webapp.accounts.list.iter().any(|a| a.on && a.rights.contains(&Right::Approve) && !a.keys.is_empty())
    }

    /// The settings page's choice, where it can be.
    pub(in crate::controller) fn web_passkeys_saved(&self, vals: &Value, g: &mut Map<String, Value>) {
        let Some(mode) = vals["web_app_passkeys"].as_u64().and_then(|i| MODES.get(i as usize)) else { return };
        let can = match *mode {
            "off" => true,
            "on" => self.web_passkeys_can(),
            _ => self.web_passkeys_can() && self.web_passkeys_admin(),
        };
        if can {
            g.insert("web_app_passkeys".into(), json!(mode));
        }
    }

    /// Where browser `n` can use a passkey.
    fn web_site(&self, n: u64) -> Option<Site> {
        if self.web_passkeys_index() == 0 {
            return None;
        }
        let w = self.web(n)?;
        Some(Site { host: w.peer.site.clone()?, origin: w.peer.origin.clone() })
    }

    /// The ways to sign in, or to confirm, that browser `n` has.
    pub(super) fn web_ways(&self, n: u64) -> Value {
        let only = self.glob["web_app_passkeys"] == json!("only");
        let mut out = vec![];
        if !only {
            out.push(json!({"id": "password", "kind": "password", "label": ""}));
        }
        let has = |a: &Account, at: &Site| a.keys.iter().any(|k| k.site == at.host);
        if let Some(at) = self.web_site(n)
            && self.web_account(n).is_none_or(|a| has(a, &at))
        {
            out.push(json!({"id": "webkey", "kind": "webkey", "label": ""}));
        }
        json!(out)
    }

    fn web_step(&mut self, n: u64, step: Step) {
        if let Some(w) = self.web_mut(n) {
            w.step = step;
        }
    }

    /// Begins `step`, which another line of the same tab may go on with.
    fn web_step_hold(&mut self, n: u64, step: Step) {
        self.web_step_over(n);
        let Some(w) = self.web(n) else { return };
        if let Some(key) = w.key.clone() {
            let token = Wiped::from(routedock_core::util::random_hex(32));
            let held = Held { key, session: w.session.clone(), step: step.again(), since: Instant::now() };
            let name = hash(&token);
            self.webapp.held.insert(name.clone(), held);
            if let Some(w) = self.web_mut(n) {
                w.held = Some(name);
            }
            self.web_tell(n, json!({"ev": "web_step", "step": token}));
        }
        self.web_step(n, step);
    }

    /// Done, or given up.
    pub(super) fn web_step_over(&mut self, n: u64) {
        let Some(w) = self.web_mut(n) else { return };
        w.step = Step::None;
        if let Some(name) = w.held.take() {
            self.webapp.held.remove(&name);
        }
    }

    /// A tab whose line broke goes on where it was.
    pub(super) fn web_step_back(&mut self, n: u64, token: &str) {
        let name = hash(token);
        let (Some(w), Some(h)) = (self.web(n), self.webapp.held.get(&name)) else { return };
        let old = h.session.is_none() && h.since.elapsed() >= STRANGER_TIME;
        if old || w.key.as_ref() != Some(&h.key) || w.session != h.session {
            return;
        }
        let account = h.step.account().and_then(|a| self.webapp.accounts.get(a)).filter(|a| a.on);
        let due = account.is_some_and(|a| match &h.step {
            Step::Renew { .. } => a.renew,
            Step::Code { since, .. } => !a.otp.is_empty() && since.elapsed() < STEP_TIME,
            _ => a.otp.is_empty(),
        });
        if !due {
            return;
        }
        let (step, since) = (h.step.again(), h.since);
        // (the broken line may not be known as such yet)
        for c in self.clients.values_mut() {
            if let Line::Web(w) = &mut c.line
                && w.held.as_ref() == Some(&name)
            {
                (w.step, w.held) = (Step::None, None);
            }
        }
        if let Some(w) = self.web_mut(n) {
            (w.step, w.held) = (step, Some(name));
            if w.session.is_none() {
                w.since = since;
            }
        }
    }

    /// What browser `n` is to do next to be in: a "hello" took its page to the start.
    pub(super) fn web_step_told(&self, n: u64) {
        let Some(w) = self.web(n) else { return };
        let stranger = w.session.is_none();
        let user = |a: &str| self.webapp.accounts.get(a).map(|a| a.user.clone()).unwrap_or_default();
        self.web_tell(
            n,
            match &w.step {
                Step::Code { .. } => json!({"ev": "lock_otp", "lock": self.web_lock(n, stranger)}),
                Step::Renew { account } => {
                    json!({"ev": "lock_new", "user": user(account), "lock": self.web_lock(n, true)})
                }
                Step::NewCode { account, secret, then } => {
                    let uri = totp::uri(&totp::unbase32(secret).unwrap_or_default(), &user(account));
                    json!({"ev": "web_code_new", "uri": uri, "secret": secret, "signing": then})
                }
                _ => return,
            },
        );
    }

    /// The password was right. What else there is to do comes one by one; `code`: that was given already.
    pub(super) fn web_proven(&mut self, n: u64, account: String, code: bool) {
        let Some(a) = self.webapp.accounts.get(&account) else { return self.web_locked(n) };
        let (has, renew) = (!a.otp.is_empty(), a.renew);
        let stranger = self.web(n).is_some_and(|w| w.session.is_none());
        if has && !code {
            // (the try that was counted when it began was no wrong one)
            self.web_forgive(n);
            let step = Step::Code { account, since: Instant::now() };
            // (what it confirms waits on this line alone)
            if stranger {
                self.web_step_hold(n, step)
            } else {
                self.web_step(n, step)
            }
            return self.web_step_told(n);
        }
        if renew {
            self.web_step_hold(n, Step::Renew { account });
            return self.web_step_told(n);
        }
        if !has && stranger && self.glob["web_app_otp"] == json!(true) {
            self.web_forgive(n);
            return self.web_code_new(n, account, true);
        }
        self.web_allowed(n, &account);
    }

    fn web_forgive(&mut self, n: u64) {
        let Some(from) = self.web(n).map(|w| w.peer.from) else { return };
        if let Some((tries, next)) = self.webapp.fails.get_mut(&from) {
            (*tries, *next) = (tries.saturating_sub(1), Instant::now());
            if *tries == 0 {
                self.webapp.fails.remove(&from);
            }
        }
    }

    /// `used`: it was right once, so it is no guess.
    fn web_code_wrong(&mut self, n: u64, step: Step, used: bool) {
        if !used && let Step::Code { account, .. } = &step {
            failed(&mut self.webapp.codes, account.clone(), Instant::now());
        }
        self.web_step(n, step);
        let Some(from) = self.web(n).map(|w| w.peer.from) else { return };
        if !used {
            failed(&mut self.webapp.fails, from, Instant::now());
        }
        let msg = tr("Web app: a wrong two-step code ({address})").replace("{address}", &from.to_string());
        self.web_note(Level::Warn, &msg);
        self.web_error(n, if used { "otp_used" } else { "otp_wrong" });
    }

    /// The two-step code after a password.
    pub(super) fn web_code(&mut self, n: u64, code: &str) {
        if self.web_wait(n) > 0 {
            return self.web_error(n, "wait");
        }
        let Some(w) = self.web_mut(n) else { return };
        if !matches!(w.step, Step::Code { .. }) {
            return;
        }
        let Step::Code { account, since } = std::mem::take(&mut w.step) else { return };
        let Some(a) = self.webapp.accounts.get_mut(&account).filter(|a| a.on && since.elapsed() < STEP_TIME) else {
            return self.web_error(n, "wrong_user");
        };
        let secret = totp::unbase32(&a.otp).unwrap_or_default();
        match totp::verify(&secret, code, lock::now(), a.otp_last) {
            Some(step) => {
                // (each is taken once)
                a.otp_last = step;
                self.webapp.codes.remove(&account);
                self.web_accounts_save();
                self.web_proven(n, account, true);
            }
            None => {
                let used = totp::used(&secret, code, lock::now(), a.otp_last);
                self.web_code_wrong(n, Step::Code { account, since }, used);
            }
        }
    }

    /// A new secret for its app; nothing is kept until a code of it came. `then`: that is all it needs to be in.
    fn web_code_new(&mut self, n: u64, account: String, then: bool) {
        let secret = totp::base32(&totp::new_secret());
        self.web_step_hold(n, Step::NewCode { account, secret, then });
        self.web_step_told(n);
    }

    pub(super) fn web_code_set(&mut self, n: u64, code: &str) {
        if self.web_wait(n) > 0 {
            return self.web_error(n, "wait");
        }
        let Some(w) = self.web_mut(n) else { return };
        if !matches!(w.step, Step::NewCode { .. }) {
            return;
        }
        let Step::NewCode { account, secret, then } = std::mem::take(&mut w.step) else { return };
        let right = totp::unbase32(&secret).and_then(|s| totp::verify(&s, code, lock::now(), 0));
        let Some(step) = right else { return self.web_code_wrong(n, Step::NewCode { account, secret, then }, false) };
        let Some(a) = self.webapp.accounts.get_mut(&account).filter(|a| a.on) else { return self.web_locked(n) };
        (a.otp, a.otp_last) = (secret, step);
        let msg = tr("Web app: '{user}' set up the two-step code").replace("{user}", &a.user);
        self.web_accounts_save();
        self.web_note(Level::Info, &msg);
        if then { self.web_allowed(n, &account) } else { self.web_me_done(n, "code", false) }
    }

    fn web_challenge(&mut self, n: u64, make: Option<String>) -> String {
        let challenge = routedock_core::util::random_bytes(32);
        let text = webauthn::b64(&challenge);
        self.web_step(n, Step::Key { challenge, make, since: Instant::now() });
        text
    }

    /// It wants to sign in, or to confirm, with a passkey.
    pub(super) fn web_key_ask(&mut self, n: u64) {
        if self.web_wait(n) > 0 {
            return self.web_error(n, "wait");
        }
        if self.web(n).is_none_or(|w| w.key.is_none()) {
            return self.web_error(n, "no_key");
        }
        let Some(at) = self.web_site(n) else { return self.web_error(n, "passkey_here") };
        // (whoever signed in confirms with one of theirs)
        let own =
            self.web_account(n).map(|a| a.keys.iter().filter(|k| k.site == at.host).map(|k| k.id.clone()).collect());
        let own: Vec<String> = own.unwrap_or_default();
        let challenge = self.web_challenge(n, None);
        self.web_tell(
            n,
            json!({"ev": "web_key_do", "make": false, "challenge": challenge, "site": at.host, "keys": own}),
        );
    }

    pub(super) fn web_key_proof(&mut self, n: u64, v: &Value) {
        let Some(w) = self.web_mut(n) else { return };
        let Step::Key { challenge, make: None, since } = std::mem::take(&mut w.step) else { return };
        let Some(at) = self.web_site(n) else { return self.web_error(n, "passkey_here") };
        // (given up in the browser's own window: no wrong try)
        if v["id"].is_null() {
            return self.web_error(n, "passkey_none");
        }
        let part = |k: &str| webauthn::unb64(text(&v[k])).unwrap_or_default();
        let (client, auth, sig) = (part("client"), part("auth"), part("sig"));
        let mine = self.web_account(n).map(|a| a.id.clone());
        let signed_in = self.web(n).is_some_and(|w| w.session.is_some());
        let id = text(&v["id"]);
        let of = |a: &&mut Account| {
            a.on && (!signed_in || mine.as_ref() == Some(&a.id))
                && a.keys.iter().any(|k| k.id == id && k.site == at.host)
        };
        let account = self.webapp.accounts.list.iter_mut().find(of).and_then(|a| {
            let k = a.keys.iter_mut().find(|k| k.id == id)?;
            let right = webauthn::right(&at, &challenge, &k.key, &client, &auth, &sig);
            (right && since.elapsed() < STEP_TIME).then(|| {
                k.last = lock::now();
                a.id.clone()
            })
        });
        let Some(account) = account else {
            let Some(from) = self.web(n).map(|w| w.peer.from) else { return };
            failed(&mut self.webapp.fails, from, Instant::now());
            let msg = tr("Web app: a passkey that is not known ({address})").replace("{address}", &from.to_string());
            self.web_note(Level::Warn, &msg);
            return self.web_error(n, "passkey_unknown");
        };
        self.web_allowed(n, &account);
        self.web_accounts_save();
    }

    pub(super) fn web_key_made(&mut self, n: u64, v: &Value) {
        let Some(w) = self.web_mut(n) else { return };
        let Step::Key { challenge, make: Some(name), since } = std::mem::take(&mut w.step) else { return };
        let part = |k: &str| webauthn::unb64(text(&v[k])).unwrap_or_default();
        let made = self.web_site(n).filter(|_| since.elapsed() < STEP_TIME).and_then(|at| {
            let (id, key) = webauthn::made(&at, &challenge, &part("client"), &part("auth"))?;
            Some(Passkey { id, key, name, site: at.host, made: lock::now(), last: 0 })
        });
        let taken = |id: &str| self.webapp.accounts.list.iter().any(|a| a.keys.iter().any(|k| k.id == id));
        let Some(made) = made.filter(|k| !taken(&k.id)) else { return self.web_me_error(n, "passkey_none") };
        let account = self.web_account(n).map(|a| a.id.clone()).unwrap_or_default();
        let Some(a) = self.webapp.accounts.get_mut(&account).filter(|a| a.keys.len() < KEYS) else {
            return self.web_me_error(n, "passkey_none");
        };
        a.keys.push(made);
        let msg = tr("Web app: '{user}' added a passkey").replace("{user}", &a.user);
        self.web_accounts_save();
        self.web_note(Level::Info, &msg);
        self.web_me_done(n, "key", false);
    }

    /// `out`: its other browsers sign in again.
    pub(super) fn web_me_done(&mut self, n: u64, what: &str, out: bool) {
        self.web_step_over(n);
        if out && let Some(own) = self.web(n).and_then(|w| w.session.clone()) {
            let account = self.webapp.sessions.get(&own).map(|s| s.account.clone()).unwrap_or_default();
            let others: Vec<String> = (self.webapp.sessions.iter())
                .filter(|(k, s)| **k != own && s.account == account)
                .map(|(k, _)| k.clone())
                .collect();
            others.iter().for_each(|k| self.web_app_sign_out(k));
        }
        self.web_tell(n, json!({"ev": "web_me_done", "what": what}));
        self.web_me_told(n);
        self.send_settings();
    }

    fn web_me_error(&self, n: u64, code: &str) {
        self.web_tell(n, json!({"ev": "web_me_error", "code": code}));
    }

    fn web_me_told(&self, n: u64) {
        let Some(a) = self.web_account(n) else { return };
        let own = self.web(n).and_then(|w| w.session.clone());
        let keys: Vec<Value> = (a.keys.iter())
            .map(|k| {
                let here = self.web(n).is_some_and(|w| w.peer.site.as_ref() == Some(&k.site));
                json!({"id": k.id, "name": k.name, "made": day(k.made), "last": day(k.last), "here": here})
            })
            .collect();
        let mut all: Vec<_> = self.webapp.sessions.iter().filter(|(_, s)| s.account == a.id).collect();
        all.sort_by_key(|(k, s)| (Some(*k) != own.as_ref(), std::cmp::Reverse(s.at)));
        let sessions: Vec<Value> = (all.into_iter())
            .map(|(k, s)| {
                json!({"id": s.id, "name": s.name, "from": s.from.to_string(), "since": day(s.at),
                    "this": Some(k) == own.as_ref()})
            })
            .collect();
        self.web_tell(n, json!({"ev": "web_me", "user": a.user, "name": a.name, "code": !a.otp.is_empty(),
            "code_must": self.glob["web_app_otp"], "keys": keys, "key_can": self.web_site(n).is_some(),
            "key_on": self.web_passkeys_index() > 0, "password_can": self.web_passkeys_index() < 2, "sessions": sessions}));
    }

    /// What an account may do to itself; all but looking was confirmed just now.
    pub(super) fn web_me(&mut self, n: u64, v: &Value) {
        let Some(a) = self.web_account(n) else { return self.web_refused(n) };
        let (account, user) = (a.id.clone(), a.user.clone());
        match text(&v["cmd"]) {
            "web_me_out" => {
                let of = |s: &Session| s.id == text(&v["id"]) && s.account == account;
                if let Some(k) = self.webapp.sessions.iter().find(|(_, s)| of(s)).map(|(k, _)| k.clone()) {
                    self.web_app_sign_out(&k);
                }
            }
            "web_me_password" => match self.webapp.accounts.server().offer(&user, text(&v["start"])) {
                Some(answer) => {
                    self.web_step(n, Step::Own { account });
                    return self.web_tell(n, json!({"ev": "web_offer", "user": user, "answer": answer}));
                }
                None => return self.web_me_error(n, "bad_input"),
            },
            "web_me_code" => return self.web_code_new(n, account, false),
            "web_me_code_off" => {
                if self.glob["web_app_otp"] == json!(true) {
                    return self.web_me_error(n, "code_must");
                }
                if let Some(a) = self.webapp.accounts.get_mut(&account) {
                    a.otp.clear();
                }
                self.web_accounts_save();
                let msg = tr("Web app: '{user}' removed the two-step code").replace("{user}", &user);
                self.web_note(Level::Warn, &msg);
            }
            "web_me_key" => {
                let Some(at) = self.web_site(n) else { return self.web_me_error(n, "passkey_here") };
                let ids: Vec<String> =
                    self.web_account(n).map(|a| a.keys.iter().map(|k| k.id.clone()).collect()).unwrap_or_default();
                if ids.len() >= KEYS {
                    return self.web_me_error(n, "passkey_many");
                }
                let name = webaccount::clean_line(text(&v["name"]), 40);
                let challenge = self.web_challenge(n, Some(name));
                return self.web_tell(
                    n,
                    json!({"ev": "web_key_do", "make": true, "challenge": challenge, "site": at.host,
                    "keys": ids, "account": account, "user": user}),
                );
            }
            "web_me_key_remove" => {
                let only = self.glob["web_app_passkeys"] == json!("only");
                if let Some(a) = self.webapp.accounts.get_mut(&account)
                    && let Some(i) = a.keys.iter().position(|k| k.id == text(&v["id"]))
                {
                    let last = !a.keys.iter().enumerate().any(|(j, k)| j != i && k.site == a.keys[i].site);
                    if only && last {
                        return self.web_me_error(n, "passkey_last");
                    }
                    a.keys.remove(i);
                }
                self.web_accounts_save();
                let msg = tr("Web app: '{user}' removed a passkey").replace("{user}", &user);
                self.web_note(Level::Info, &msg);
            }
            _ => {}
        }
        self.web_me_told(n);
        self.send_settings();
    }
}

fn day(at: i64) -> String {
    if at > 0 { routedock_core::log::local_minute(at) } else { String::new() }
}
