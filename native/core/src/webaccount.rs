//! The web app's accounts: who may sign in from a browser and do what. Kept beside the settings in a file of its own,
//! sealed by the app lock, so that no backup, settings file or undo step has it.

use crate::lock::{self, Keys};
use crate::pake::{self, clean_user};
use crate::webcert::{Authority, File, Issued, Known};
use crate::wipe::{Message, Wiped};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// Everybody who signed in sees the cards, the board and the statistics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Right {
    See,
    Log,
    /// open connections: who goes where
    Conns,
    Test,
    Run,
    Profile,
    Edit,
    Settings,
    /// lets others in for a while, and allows their changes
    Approve,
}

impl Right {
    /// those there are in `list`; one of a later version is left out
    pub fn read(list: &Value) -> Vec<Right> {
        let known = |v: &Value| serde_json::from_value(v.clone()).ok();
        let mut out: Vec<Right> = list.as_array().into_iter().flatten().filter_map(known).collect();
        out.insert(0, Right::See);
        let mut seen = vec![];
        out.retain(|r| {
            !seen.contains(r) && {
                seen.push(*r);
                true
            }
        });
        out
    }
}

fn rights<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Right>, D::Error> {
    Ok(Right::read(&Value::deserialize(d)?))
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Account {
    pub id: String,
    /// what is typed to sign in (`clean_user`); never changed, as the password is bound to it
    pub user: String,
    pub name: String,
    pub note: String,
    #[serde(deserialize_with = "rights")]
    pub rights: Vec<Right>,
    pub on: bool,
    /// what the password is known by (`pake`)
    pub kept: Wiped,
    /// the password is somebody else's choice: another is chosen at the next sign-in
    pub renew: bool,
    pub made: i64,
    pub last: i64,
    /// "I forgot my password" was said then
    pub forgot: i64,
    /// the two-step code's secret (base32; "": none), and the step of the last one taken
    pub otp: Wiped,
    pub otp_last: i64,
    pub keys: Vec<Passkey>,
}

/// A passkey of an account (`webauthn`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Passkey {
    pub id: String,
    pub key: String,
    pub name: String,
    /// the site it was made at: it works at no other
    pub site: String,
    pub made: i64,
    pub last: i64,
}

/// Somebody who asked for an account.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Join {
    pub id: String,
    pub user: String,
    pub name: String,
    pub note: String,
    pub kept: Wiped,
    pub from: String,
    /// the browser it was asked with, and that one's key
    pub agent: String,
    pub key: String,
    pub at: i64,
}

/// A browser that may try to sign in, while the PC lets in only those it knows.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Device {
    pub id: String,
    /// its key's SHA-256 (`webkey`)
    pub key: String,
    pub name: String,
    pub on: bool,
    pub made: i64,
    /// who let it in ("": this PC)
    pub by: String,
    pub last: i64,
    /// who signed in with it last
    pub user: String,
    /// where it came from, the last first
    pub from: Vec<String>,
    /// "here", "card", "near", "far"
    pub way: String,
    pub tls: String,
    /// what it says it is; none of this decides anything
    pub agent: String,
    pub system: String,
    pub model: String,
    pub cpu: String,
    /// what this PC's network calls it
    pub host: String,
}

/// addresses kept of one device
const ADDRESSES: usize = 5;

impl Device {
    pub fn came_from(&mut self, address: &str) {
        self.from.retain(|a| a != address);
        self.from.insert(0, address.into());
        self.from.truncate(ADDRESSES);
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Accounts {
    /// RouteDock's own part of every password (`pake::Server`)
    server: Wiped,
    pub list: Vec<Account>,
    pub joins: Vec<Join>,
    pub devices: Vec<Device>,
    /// certificates for devices, and who issues them
    authority: Authority,
    pub certs: Vec<Issued>,
    #[serde(skip)]
    path: PathBuf,
    /// the file is there and could not be read: it is not written over
    #[serde(skip)]
    pub error: Option<String>,
}

/// what the app lock binds the file's encryption to
const LOCK_WHAT: &str = "web-accounts";
/// without the app lock: for this user of this PC alone
const OWN: &str = "own";

pub fn path_of(config_path: &Path) -> PathBuf {
    config_path.with_file_name("web-accounts.json")
}

/// a text of the user's, for one line
pub fn clean_line(text: &str, most: usize) -> String {
    // (nor what breaks a line or turns its direction)
    let odd = |c: char| c.is_control() || matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    let text: String = text.chars().map(|c| if odd(c) { ' ' } else { c }).take(most).collect();
    text.trim().to_string()
}

impl Accounts {
    pub fn load(path: &Path) -> Accounts {
        Self::load_with(path, lock::open_keys().as_ref())
    }

    fn load_with(path: &Path, keys: Option<&Keys>) -> Accounts {
        let empty = |error| Accounts { path: path.into(), error, ..Default::default() };
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return empty(None),
            Err(e) => return empty(Some(e.to_string())),
        };
        match Self::parse(&text, keys) {
            Ok(a) => Accounts { path: path.into(), ..a },
            Err(e) => empty(Some(e)),
        }
    }

    fn parse(text: &str, keys: Option<&Keys>) -> Result<Accounts, String> {
        let plain = if lock::is_sealed(text) {
            keys.and_then(|k| lock::open_text(k, LOCK_WHAT, text)).ok_or("locked")?
        } else {
            let v: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
            crate::secret::unprotect(v[OWN].as_str().unwrap_or("")).ok_or("another user's")?
        };
        serde_json::from_str(&plain).map_err(|e| e.to_string())
    }

    pub fn save(&self) -> Result<(), String> {
        self.save_with(lock::open_keys().as_ref())
    }

    fn save_with(&self, keys: Option<&Keys>) -> Result<(), String> {
        if let Some(e) = &self.error {
            return Err(e.clone());
        }
        let text = Wiped::of(format_args!("{}", *Message::from(json!(self))));
        let text = match keys {
            Some(k) => lock::seal_text(k, LOCK_WHAT, &text),
            None => json!({OWN: crate::secret::protect(&text).map_err(|e| e.0)?}).to_string(),
        };
        lock::write_private(&self.path, text.as_bytes()).map_err(|e| e.to_string())
    }

    /// The keys passwords are checked with; made once.
    pub fn server(&mut self) -> pake::Server {
        if let Some(s) = pake::Server::read(&self.server) {
            return s;
        }
        let new = pake::Server::new();
        self.server = new.text().into();
        // (none of the passwords there were fits it)
        self.list.iter_mut().for_each(|a| a.kept.clear());
        new
    }

    pub fn get(&self, id: &str) -> Option<&Account> {
        self.list.iter().find(|a| a.id == id && !id.is_empty())
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut Account> {
        self.list.iter_mut().find(|a| a.id == id && !id.is_empty())
    }

    pub fn by_user(&self, user: &str) -> Option<&Account> {
        let user = clean_user(user)?;
        self.list.iter().find(|a| a.user == user)
    }

    pub fn device(&self, key: &str) -> Option<&Device> {
        self.devices.iter().find(|d| d.key == key && !key.is_empty())
    }

    pub fn device_mut(&mut self, key: &str) -> Option<&mut Device> {
        self.devices.iter_mut().find(|d| d.key == key && !key.is_empty())
    }

    /// A certificate for the device `name`: the file for it is not kept.
    pub fn issue(&mut self, name: &str) -> Result<File, String> {
        let (issued, file) = self.authority.issue(name, lock::now())?;
        self.certs.push(issued);
        Ok(file)
    }

    pub fn known_certs(&self) -> Known {
        let list = self.certs.iter().map(|c| (c.sha256.clone(), c.until)).collect();
        Known { subject: self.authority.subject(), list }
    }

    /// Whether anybody can sign in.
    pub fn any(&self) -> bool {
        self.list.iter().any(|a| a.on && !a.kept.is_empty())
    }

    /// A new account, on, its password not chosen yet; Err: why not.
    pub fn add(&mut self, user: &str) -> Result<&mut Account, &'static str> {
        let user = clean_user(user).ok_or("user")?;
        if self.by_user(&user).is_some() {
            return Err("taken");
        }
        let id = crate::util::random_hex(6);
        self.list.push(Account {
            id,
            user,
            on: true,
            rights: vec![Right::See],
            made: lock::now(),
            ..Default::default()
        });
        Ok(self.list.last_mut().expect("just added"))
    }

    /// `password` for account `id`, chosen on this PC.
    pub fn choose(&mut self, id: &str, password: &str, renew: bool) -> Result<(), &'static str> {
        if !(pake::MIN..=pake::MAX).contains(&password.chars().count()) {
            return Err("password_short");
        }
        let server = self.server();
        let account = self.get_mut(id).ok_or("gone")?;
        account.kept = server.keep(&account.user, password).ok_or("bad_input")?.into();
        (account.renew, account.forgot) = (renew, 0);
        Ok(())
    }
}

/// Read with `from` and written again with `to`, when the app lock is turned on or off. How many files that failed
/// for (0 or 1).
pub fn rewrite(path: &Path, from: Option<&Keys>, to: Option<&Keys>) -> usize {
    usize::from(path.exists() && Accounts::load_with(path, from).save_with(to).is_err())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys() -> Keys {
        lock::Vault::create(&lock::Secret::of("password", &crate::util::random_hex(8)).unwrap(), 12, Default::default())
            .unwrap()
            .1
    }

    #[test]
    fn one_line_stays_one() {
        assert_eq!(clean_line(" a\nb\u{2028}c\u{202e}d ", 60), "a b c d");
    }

    #[test]
    fn a_right_nobody_knows_is_not_one() {
        assert_eq!(Right::read(&json!(["run", "see", "everything", "run"])), [Right::See, Right::Run]);
        let a: Account = serde_json::from_value(json!({"rights": ["edit"]})).unwrap();
        assert!(a.rights == [Right::See, Right::Edit] && !a.on);
    }

    #[test]
    fn an_account_shows_none_of_its_secrets() {
        let (kept, otp) = (crate::util::random_hex(8), crate::util::random_hex(8));
        let a = Account {
            user: "mina".into(),
            kept: kept.as_str().into(),
            otp: otp.as_str().into(),
            rights: vec![Right::See],
            ..Default::default()
        };
        let shown = format!("{a:?}");
        assert!(shown.contains("mina") && !shown.contains(&kept) && !shown.contains(&otp));
        // (its file has them as before)
        let v = serde_json::to_value(&a).unwrap();
        assert_eq!((&v["kept"], &v["otp"]), (&json!(kept), &json!(otp)));
        assert_eq!(serde_json::from_value::<Account>(v).unwrap(), a);
    }

    #[test]
    fn the_file_is_opened_by_the_lock_or_this_user_alone() {
        let dir = std::env::temp_dir().join(format!("routedock-accounts-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("web-accounts.json");
        let _ = std::fs::remove_file(&path);
        let (own, other) = (keys(), keys());
        let mut a = Accounts::load_with(&path, None);
        let id = a.add("mina").unwrap().id.clone();
        assert!(a.add("MINA").is_err() && !a.any());
        assert_eq!(a.choose(&id, "short", false), Err("password_short"));
        a.choose(&id, &crate::util::random_hex(8), true).unwrap();
        assert!(a.any() && a.list[0].renew);
        a.save_with(Some(&own)).unwrap();
        let there = |keys| Accounts::load_with(&path, keys);
        assert_eq!(there(Some(&own)).list, a.list);
        // (what cannot be read is not written over)
        for keys in [None, Some(&other)] {
            let bad = there(keys);
            assert!(bad.list.is_empty() && bad.error.is_some() && bad.save_with(Some(&own)).is_err());
        }
        assert_eq!((rewrite(&path, Some(&other), None), rewrite(&path, Some(&own), None)), (1, 0));
        assert!(!std::fs::read_to_string(&path).unwrap().contains("mina"));
        assert_eq!((there(None).list, rewrite(&path, None, Some(&own))), (a.list.clone(), 0));
        assert_eq!(there(Some(&own)).list, a.list);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
