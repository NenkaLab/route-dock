//! Signing in to the web app with an account, and the accounts themselves, which only this PC's window makes and
//! changes. The password is not sent (`pake`): a browser shows that it knows it.

use super::*;
use routedock_core::webaccount::{self, Account};

/// What this PC's settings page may send about them.
pub(in crate::controller) const COMMANDS: [&str; 7] = [
    "web_app_account_add",
    "web_app_account_edit",
    "web_app_account_password",
    "web_app_account_remove",
    "web_app_account_heard",
    "web_app_account_code_off",
    "web_app_account_keys_off",
];

pub(super) const NAME: usize = 60;
pub(super) const NOTE: usize = 200;
/// accounts at most
const MOST: usize = 100;

impl Controller {
    pub(in crate::controller) fn web_accounts_load(&mut self) {
        self.webapp.accounts = Accounts::load(&webaccount::path_of(&self.config_path));
        if let Some(e) = self.webapp.accounts.error.clone() {
            self.web_note(Level::Error, &format!("{}: {e}", tr("The web accounts could not be read")));
        }
    }

    pub(super) fn web_accounts_save(&mut self) -> bool {
        let r = self.webapp.accounts.save();
        if let Err(e) = &r {
            self.web_note(Level::Error, &format!("{}: {e}", tr("The web accounts could not be saved")));
        }
        r.is_ok()
    }

    /// For the settings page: never what a password is known by.
    pub(super) fn web_accounts_json(&self) -> Value {
        let row = |a: &Account| {
            json!({"id": a.id, "user": a.user, "name": a.name, "note": a.note, "rights": a.rights, "on": a.on,
                "renew": a.renew, "made": a.made, "last": a.last, "forgot": a.forgot,
                "code": !a.otp.is_empty(), "keys": a.keys.len()})
        };
        self.webapp.accounts.list.iter().map(row).collect()
    }

    /// Whose browser `n` is.
    pub(super) fn web_account(&self, n: u64) -> Option<&Account> {
        let key = self.web(n)?.session.as_ref()?;
        self.webapp.accounts.get(&self.webapp.sessions.get(key)?.account)
    }

    pub(in crate::controller) fn web_may(&self, n: u64, right: Right) -> bool {
        self.web_account(n).is_some_and(|a| a.on && a.rights.contains(&right))
    }

    /// The settings page's changes.
    pub(super) fn web_account_set(&mut self, cmd: &str, v: &Value) -> Result<(), &'static str> {
        let line = |k: &str, most| webaccount::clean_line(text(&v[k]), most);
        let id = text(&v["id"]).to_string();
        let accounts = &mut self.webapp.accounts;
        if accounts.error.is_some() {
            return Err("accounts_file");
        }
        if cmd != "web_app_account_add" && accounts.get(&id).is_none() {
            return Err("gone");
        }
        let said = match cmd {
            "web_app_account_add" => {
                if accounts.list.len() >= MOST {
                    return Err("many");
                }
                let id = accounts.add(text(&v["user"]))?.id.clone();
                if let Err(e) = accounts.choose(&id, text(&v["text"]), v["renew"] == json!(true)) {
                    accounts.list.retain(|a| a.id != id);
                    return Err(e);
                }
                let a = accounts.get_mut(&id).expect("just made");
                (a.name, a.note, a.rights) = (line("name", NAME), line("note", NOTE), Right::read(&v["rights"]));
                tr("Web app: account '{user}' was made").replace("{user}", &a.user)
            }
            "web_app_account_edit" => {
                let a = accounts.get_mut(&id).expect("looked up");
                (a.name, a.note, a.rights) = (line("name", NAME), line("note", NOTE), Right::read(&v["rights"]));
                a.on = v["on"] == json!(true);
                tr("Web app: account '{user}' was changed").replace("{user}", &a.user)
            }
            "web_app_account_password" => {
                accounts.choose(&id, text(&v["text"]), v["renew"] == json!(true))?;
                let user = &accounts.get(&id).expect("looked up").user;
                tr("Web app: a new password was set for account '{user}'").replace("{user}", user)
            }
            // (a password that was forgotten: seen, and nothing done)
            "web_app_account_heard" => {
                accounts.get_mut(&id).expect("looked up").forgot = 0;
                self.web_accounts_save();
                return Ok(());
            }
            // (a phone that is lost)
            "web_app_account_code_off" => {
                let a = accounts.get_mut(&id).expect("looked up");
                a.otp.clear();
                tr("Web app: the two-step code of account '{user}' was removed").replace("{user}", &a.user)
            }
            "web_app_account_keys_off" => {
                let a = accounts.get_mut(&id).expect("looked up");
                a.keys.clear();
                tr("Web app: the passkeys of account '{user}' were removed").replace("{user}", &a.user)
            }
            _ => {
                let user = accounts.get(&id).expect("looked up").user.clone();
                accounts.list.retain(|a| a.id != id);
                tr("Web app: account '{user}' was removed").replace("{user}", &user)
            }
        };
        self.webapp.codes.remove(&id);
        self.webapp.held.retain(|_, h| h.step.account() != Some(&id));
        self.web_accounts_save();
        self.web_note(Level::Setting, &said);
        self.web_account_changed(&id, cmd == "web_app_account_password");
        Ok(())
    }

    /// Its browsers follow at once; `out`: they sign in again.
    fn web_account_changed(&mut self, id: &str, out: bool) {
        let may = self.webapp.accounts.get(id).is_some_and(|a| a.on);
        let of: Vec<String> =
            self.webapp.sessions.iter().filter(|(_, s)| s.account == id).map(|(k, _)| k.clone()).collect();
        for key in of {
            if out || !may {
                self.web_app_sign_out(&key);
                continue;
            }
            for n in self.web_clients_of(&key) {
                if !self.web_may(n, Right::Edit) {
                    self.drop_draft(n);
                }
                if let Some(w) = self.web_mut(n) {
                    w.waiting.clear();
                }
                self.web_app_enter(n, key.clone());
            }
        }
    }

    pub(super) fn web_clients_of(&self, key: &str) -> Vec<u64> {
        let of = |c: &Client| matches!(&c.line, Line::Web(w) if w.session.as_deref() == Some(key));
        self.clients.iter().filter(|(_, c)| of(c)).map(|(n, _)| *n).collect()
    }

    fn web_failed(&mut self, n: u64, user: &str) {
        let Some(from) = self.web(n).map(|w| w.peer.from) else { return };
        let msg = tr("Web app: a wrong name or password ({user}, {address})")
            .replace("{user}", &webaccount::clean_line(user, 32))
            .replace("{address}", &from.to_string());
        self.web_note(Level::Warn, &msg);
        self.web_error(n, "wrong_user");
    }

    /// The first message of a sign-in, or of a change's confirmation. It counts as a wrong try until it is proven
    /// right: the browser learns from the answer alone whether a guess was good.
    pub(super) fn web_enter(&mut self, n: u64, user: &str, start: &str) {
        if self.web_wait(n) > 0 {
            return self.web_error(n, "wait");
        }
        if self.glob["web_app_passkeys"] == json!("only") {
            return self.web_error(n, "passkey_only");
        }
        let Some(w) = self.web(n) else { return };
        // (one let in for a while has no account to confirm with)
        if w.session.is_some() && self.web_account(n).is_none() {
            return self.web_refused(n);
        }
        if w.key.is_none() {
            return self.web_error(n, "no_key");
        }
        let from = w.peer.from;
        // (whoever signed in confirms as nobody else)
        let account = match self.web_account(n) {
            Some(a) => Some(a),
            None => self.webapp.accounts.by_user(user),
        };
        let account = account.filter(|a| a.on && !a.kept.is_empty()).cloned();
        let user = account.as_ref().map_or_else(|| pake::clean_user(user).unwrap_or_default(), |a| a.user.clone());
        let kept = account.as_ref().map(|a| a.kept.as_str());
        let Some((asked, answer)) = self.webapp.accounts.server().ask(&user, kept, start) else {
            return self.web_error(n, "bad_input");
        };
        failed(&mut self.webapp.fails, from, Instant::now());
        if let Some(w) = self.web_mut(n) {
            let account = account.map(|a| a.id).unwrap_or_default();
            w.step = Step::Proof { asked, user, account, since: Instant::now() };
        }
        self.web_tell(n, json!({"ev": "web_answer", "answer": answer}));
    }

    pub(super) fn web_prove(&mut self, n: u64, proof: &str) {
        let Some(w) = self.web_mut(n) else { return };
        let Step::Proof { asked, user, account, since } = std::mem::take(&mut w.step) else { return };
        let right = asked.right(&user, proof) && since.elapsed() < PROOF_TIME;
        // (turned off or signed out meanwhile: no better than wrong)
        let same = self.web_account(n).is_none_or(|a| a.id == account);
        if !(right && same && self.webapp.accounts.get(&account).is_some_and(|a| a.on)) {
            return self.web_failed(n, &user);
        }
        self.web_proven(n, account, false);
    }

    /// A password of its own instead of the one it was given.
    pub(super) fn web_choose(&mut self, n: u64, start: &str) {
        let Some(Step::Renew { account }) = self.web(n).map(|w| &w.step) else { return };
        let Some(user) = self.webapp.accounts.get(account).map(|a| a.user.clone()) else { return };
        match self.webapp.accounts.server().offer(&user, start) {
            Some(answer) => self.web_tell(n, json!({"ev": "web_offer", "user": user, "answer": answer})),
            None => self.web_error(n, "bad_input"),
        }
    }

    pub(super) fn web_chosen(&mut self, n: u64, record: &str) {
        let Some(w) = self.web_mut(n) else { return };
        let (Step::Renew { account } | Step::Own { account }) = &w.step else { return };
        let own = matches!(w.step, Step::Own { .. });
        if !pake::keepable(record) {
            return self.web_error(n, "bad_input");
        }
        let account = account.clone();
        w.step = Step::None;
        let Some(a) = self.webapp.accounts.get_mut(&account).filter(|a| a.on) else { return self.web_locked(n) };
        (a.kept, a.renew) = (record.into(), false);
        let user = a.user.clone();
        if !self.web_accounts_save() {
            return self.web_error(n, "accounts_file");
        }
        let msg = tr("Web app: '{user}' chose a new password").replace("{user}", &user);
        self.web_note(Level::Info, &msg);
        if own {
            return self.web_me_done(n, "password", true);
        }
        self.web_proven(n, account, true);
    }

    /// A browser gave up: what waited is not done.
    pub(super) fn web_cancel(&mut self, n: u64) {
        self.web_step_over(n);
        let Some(w) = self.web_mut(n) else { return };
        let waited = !std::mem::take(&mut w.waiting).is_empty();
        if w.session.is_none() {
            self.web_locked(n);
        } else if waited {
            self.web_refused(n);
        }
    }

    /// A session for browser `n`: of `account`, or of nobody and for a while (until when, and the device's name).
    pub(super) fn web_app_begin(&mut self, n: u64, account: Option<&str>, temp: Option<(Instant, String)>) {
        let now = Instant::now();
        let Some(w) = self.web(n) else { return };
        let Some(own) = w.key.clone() else { return };
        let (from, name) = (w.peer.from, w.peer.name.clone());
        let account = account.and_then(|a| self.webapp.accounts.get(a)).map(|a| (a.id.clone(), a.user.clone()));
        let (account, user) = account.unwrap_or_default();
        let grace = temp.is_none().then(|| now + self.web_app_grace());
        let (until, called) = temp.map_or((None, String::new()), |(t, c)| (Some(t), c));
        self.web_step_over(n);
        let token = Wiped::from(routedock_core::util::random_hex(32));
        let key = hash(&token);
        let session = Session {
            key: own,
            id: routedock_core::util::random_hex(4),
            account,
            user,
            from,
            name,
            at: lock::now(),
            since: now,
            used: now,
            grace,
            admin: None,
            temp: until,
            called,
            left: None,
        };
        let who = session.who();
        self.webapp.sessions.insert(key.clone(), session);
        let msg = tr("Web app: a browser signed in ({address})").replace("{address}", &who);
        self.web_note(Level::Info, &msg);
        self.web_tell(n, json!({"ev": "web_session", "session": token}));
        self.web_app_enter(n, key);
        self.web_device_seen(n);
        self.web_accounts_save();
    }

    /// It was shown who it is: the browser is signed in, or what waited is done.
    pub(super) fn web_allowed(&mut self, n: u64, account: &str) {
        let now = Instant::now();
        let grace = Some(now + self.web_app_grace());
        let Some(w) = self.web(n) else { return };
        let (from, stranger) = (w.peer.from, w.session.is_none());
        if !stranger && self.web_account(n).is_none_or(|a| a.id != account) {
            return self.web_refused(n);
        }
        self.webapp.fails.remove(&from);
        if stranger {
            let Some(a) = self.webapp.accounts.get_mut(account) else { return };
            (a.last, a.forgot) = (lock::now(), 0);
            return self.web_app_begin(n, Some(account), None);
        }
        let Some(s) = self.web_session(n) else { return };
        (s.used, s.grace) = (now, grace);
        let waited = self.web_mut(n).map(|w| std::mem::take(&mut w.waiting)).unwrap_or_default();
        if waited.iter().any(|v| v["cmd"] == "lock_settings_open")
            && let Some(s) = self.web_session(n)
        {
            s.admin = Some(now);
            let msg = tr("Web app: a browser opened the settings ({address})").replace("{address}", &s.who());
            self.web_note(Level::Info, &msg);
        }
        self.web_tell(n, json!({"ev": "lock", "lock": self.web_lock(n, false)}));
        for v in &waited {
            self.web_do(n, v);
        }
    }
}
