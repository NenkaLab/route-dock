//! RouteDock's own files, to keep or to give to another PC or person. One layout, a kind for each ([`Content`]):
//! `.rdconf` the whole settings (blocks, cards, passwords; the kept profiles, snippets and prefabs), `.rdprofile` one board, `.rdsnippet` a few blocks,
//! `.rdprefab` a prefab. The first two are always under a password of the user's; the others can go without one, and
//! then hold no passwords or keys.
//!
//! ```text
//! 14 bytes  89 "ROUTEDOCK" 0D 0A 1A 0A   what it is (an editor that saves it as text breaks these)
//!  2        the layout's version, 4 the head's length (little endian)
//!           the head: {"kind": "settings", "meta": {"app", "app_version", "created", "os", "holds"},
//!               "key": {"algorithm": "argon2id", "memory_kib", "passes", "lanes", "salt"},
//!               "cipher": "chacha20-poly1305"}
//!           the content: nonce | ciphertext and tag, or without a password (no "key" and "cipher") as it is
//! 32        SHA-256 of all the rest
//! ```
//! The head and the content are JSON, deflated.
//!
//! What is outside the content can be read without the password, so of what is inside it says only how much there is
//! ([`Counts`]), no names or addresses; it is bound to the encryption all the same (the AEAD's additional data), so
//! nothing of the file can be changed without the password. The checksum keeps nobody out (anyone can make a new one,
//! also of a file without a password): it tells a file broken on its way, or edited as text, before a password is
//! asked for.
//! Inside is a [`Payload`]: the settings with the type of every field ([`Types`]). A value that is not of its
//! field's type makes the file damaged, and a field this version knows differently is told before it is used.

use std::{
    collections::BTreeMap,
    io::{Read, Write},
    path::Path,
};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::{config, lock, prefabs::Prefab, util, wipe::Bytes};

/// the newest layout this version reads, and the one it writes
pub const VERSION: u16 = 1;
pub const MAX_BYTES: u64 = 64 * 1024 * 1024;
/// the most a file's content, and its head, may be once inflated
const MAX_PLAIN: u64 = 256 * 1024 * 1024;
const MAX_HEAD: u64 = 64 * 1024;

/// how each file starts, whatever its version
pub const MAGIC: &[u8; 14] = b"\x89ROUTEDOCK\r\n\x1a\n";
/// the magic, the version and the head's length
const START: usize = MAGIC.len() + 2 + 4;
const SUM: usize = 32;

type Obj = Map<String, Value>;

/// What the file holds. (What it says counts, not the file name's ending.)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Content {
    /// every block, card and setting
    Settings,
    /// one board under a name
    Profile,
    /// a few blocks
    Snippet,
    Prefab,
}

impl Content {
    pub const ALL: [Content; 4] = [Content::Settings, Content::Profile, Content::Snippet, Content::Prefab];

    /// the file name's ending
    pub fn ext(self) -> &'static str {
        match self {
            Content::Settings => "rdconf",
            Content::Profile => "rdprofile",
            Content::Snippet => "rdsnippet",
            Content::Prefab => "rdprefab",
        }
    }

    /// what it is called in the file
    pub fn key(self) -> &'static str {
        match self {
            Content::Settings => "settings",
            Content::Profile => "profile",
            Content::Snippet => "snippet",
            Content::Prefab => "prefab",
        }
    }

    pub fn of_key(key: &str) -> Option<Content> {
        Content::ALL.into_iter().find(|k| k.key() == key)
    }

    /// never written or read without a password: it has passwords in it
    pub fn always_sealed(self) -> bool {
        matches!(self, Content::Settings | Content::Profile)
    }

    pub fn file_name(self, name: &str) -> String {
        let clean = |c: char| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { '_' } else { c };
        let name: String = name.chars().take(80).map(clean).collect();
        let name = name.trim_matches([' ', '.']);
        format!("{}.{}", if name.is_empty() { "RouteDock" } else { name }, self.ext())
    }
}

/// How much is in it
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Counts {
    pub cards: usize,
    pub exits: usize,
    /// routers and relays
    pub others: usize,
    pub routines: usize,
    /// None: the file says nothing of them
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profiles: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snippets: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prefabs: Option<usize>,
}

impl Counts {
    pub fn of(global: &Obj, graph: &Obj) -> Counts {
        let n = |o: &Obj, k: &str| o.get(k).and_then(Value::as_array).map_or(0, Vec::len);
        Counts {
            cards: n(graph, "inbounds"),
            exits: n(graph, "outbounds"),
            others: n(graph, "routers") + n(graph, "relays"),
            routines: n(global, "routines"),
            ..Counts::default()
        }
    }
}

/// Who made it, when and how much is in it (readable without the password). The automatic backups have it too
/// ([`config::with_meta`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Meta {
    pub app: String,
    pub app_version: String,
    /// seconds since 1970, UTC
    pub created: i64,
    /// "windows", "macos" or "linux" ("": up to 4.10 no file said it, nor what follows)
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub os: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub holds: Option<Counts>,
    /// it had passwords or keys, which are not in the file
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub secrets_left_out: bool,
    /// a backup RouteDock made by itself
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub auto: bool,
    /// a backup's: "all", "secrets" or "none" (one of these files tells it by its key)
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub encrypted: String,
}

impl Meta {
    pub fn now(holds: Counts) -> Meta {
        Meta {
            app: "RouteDock".into(),
            app_version: crate::update::current_version().into(),
            created: lock::now(),
            os: std::env::consts::OS.into(),
            holds: Some(holds),
            secrets_left_out: false,
            auto: false,
            encrypted: String::new(),
        }
    }
}

/// how the key is made from the password
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "algorithm", rename_all = "lowercase")]
pub enum KeyFrom {
    Argon2id { memory_kib: u32, passes: u32, lanes: u32, salt: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Cipher {
    #[serde(rename = "chacha20-poly1305")]
    ChaCha20Poly1305,
}

/// What is told of the content before it
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Head {
    pub kind: Content,
    pub meta: Meta,
    /// both or neither: under a password or not
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<KeyFrom>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cipher: Option<Cipher>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FieldType {
    Bool,
    Integer,
    Number,
    Text,
    List,
    Object,
    /// blocks have it with different types (or it was empty everywhere)
    Any,
}

impl FieldType {
    fn of(v: &Value) -> FieldType {
        match v {
            Value::Null => FieldType::Any,
            Value::Bool(_) => FieldType::Bool,
            Value::Number(n) if n.is_f64() => FieldType::Number,
            Value::Number(_) => FieldType::Integer,
            Value::String(_) => FieldType::Text,
            Value::Array(_) => FieldType::List,
            Value::Object(_) => FieldType::Object,
        }
    }

    /// the type that holds both
    fn with(self, other: FieldType) -> FieldType {
        use FieldType::*;
        match (self, other) {
            (a, b) if a == b => a,
            (Integer, Number) | (Number, Integer) => Number,
            _ => Any,
        }
    }

    fn holds(self, v: &Value) -> bool {
        self == FieldType::Any || self.with(FieldType::of(v)) == self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Field {
    #[serde(rename = "type")]
    pub kind: FieldType,
    /// it may be null
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub optional: bool,
}

pub type Fields = BTreeMap<String, Field>;

/// The type of every field, by what has it: the app's settings, an inbound / outbound card's settings, and the
/// blocks themselves (name, place, links).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Types {
    pub global: Fields,
    pub inbound: Fields,
    pub outbound: Fields,
    pub inbound_block: Fields,
    pub outbound_block: Fields,
    pub router_block: Fields,
    pub relay_block: Fields,
}

fn fields_of<'a>(records: impl Iterator<Item = &'a Obj>) -> Fields {
    let mut out = Fields::new();
    for (k, v) in records.flatten() {
        let new = Field { kind: FieldType::of(v), optional: v.is_null() };
        out.entry(k.clone())
            .and_modify(|f| {
                // (a null says nothing of the type)
                f.kind = match (f.optional && f.kind == FieldType::Any, v.is_null()) {
                    (_, true) => f.kind,
                    (true, false) => new.kind,
                    (false, false) => f.kind.with(new.kind),
                };
                f.optional |= new.optional;
            })
            .or_insert(new);
    }
    out
}

fn blocks<'a>(graph: &'a Obj, list: &str) -> impl Iterator<Item = &'a Obj> {
    graph.get(list).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_object)
}

fn settings_of<'a>(graph: &'a Obj, list: &str, field: &'static str) -> impl Iterator<Item = &'a Obj> {
    blocks(graph, list).filter_map(move |b| b.get(field)?.as_object())
}

impl Types {
    pub fn of(global: &Obj, graphs: &[&Obj]) -> Types {
        let blocks = |list: &'static str| graphs.iter().flat_map(move |g| blocks(g, list));
        let settings_of = |list: &'static str, field| graphs.iter().flat_map(move |g| settings_of(g, list, field));
        Types {
            global: fields_of(std::iter::once(global)),
            inbound: fields_of(settings_of("inbounds", "inbound")),
            outbound: fields_of(settings_of("outbounds", "outbound")),
            inbound_block: fields_of(blocks("inbounds")),
            outbound_block: fields_of(blocks("outbounds")),
            router_block: fields_of(blocks("routers")),
            relay_block: fields_of(blocks("relays")),
        }
    }

    /// every value is of the type its field is said to have
    fn check(&self, global: &Obj, graph: &Obj) -> Result<(), Error> {
        fn all<'a>(what: &str, fields: &Fields, records: impl Iterator<Item = &'a Obj>) -> Result<(), Error> {
            for (k, v) in records.flatten() {
                let ok = fields.get(k).is_some_and(|f| if v.is_null() { f.optional } else { f.kind.holds(v) });
                if !ok {
                    return Err(Error::Damaged(format!("{what}.{k}")));
                }
            }
            Ok(())
        }
        all("global", &self.global, std::iter::once(global))?;
        all("inbound", &self.inbound, settings_of(graph, "inbounds", "inbound"))?;
        all("outbound", &self.outbound, settings_of(graph, "outbounds", "outbound"))?;
        all("inbound_block", &self.inbound_block, blocks(graph, "inbounds"))?;
        all("outbound_block", &self.outbound_block, blocks(graph, "outbounds"))?;
        all("router_block", &self.router_block, blocks(graph, "routers"))?;
        all("relay_block", &self.relay_block, blocks(graph, "relays"))
    }

    /// The settings this version does not have, or has with another type: it leaves them out.
    pub fn unknown_here(&self) -> Vec<String> {
        let ours = [
            ("global", &self.global, config::global_defaults()),
            ("inbound", &self.inbound, config::inbound_defaults()),
            ("outbound", &self.outbound, config::outbound_defaults()),
        ];
        let mut out = vec![];
        for (what, fields, defaults) in ours {
            for (k, f) in fields {
                // up to 4.7 every file had it, always with the same value
                if (what, k.as_str()) == ("global", "engine") {
                    continue;
                }
                let same = defaults.get(k).is_some_and(|d| {
                    let d = FieldType::of(d);
                    d == FieldType::Any || f.kind == FieldType::Any || d.with(f.kind) != FieldType::Any
                });
                if !same {
                    out.push(format!("{what}.{k}"));
                }
            }
        }
        out
    }
}

/// What is encrypted
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Payload {
    pub types: Types,
    /// a profile's, a snippet's or a prefab's
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// a prefab's id: the same one again is a new version of it
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    /// the whole settings': the app's own
    #[serde(default, skip_serializing_if = "Obj::is_empty")]
    pub global: Obj,
    pub graph: Obj,
    /// the whole settings': what is kept beside them (None: the file says nothing of it)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profiles: Option<Vec<Named>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snippets: Option<Vec<Named>>,
    /// with their earlier versions: copies on the boards may follow one of those
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefabs: Option<Vec<Prefab>>,
    /// the PC a backup is of
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub pc: String,
    /// what the user wrote about it
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// for [`Meta::secrets_left_out`]
    #[serde(skip)]
    pub secrets_left_out: bool,
}

/// blocks kept under a name: a profile or a snippet
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Named {
    pub name: String,
    pub graph: Obj,
}

impl Payload {
    pub fn settings(global: &Obj, graph: &Obj) -> Payload {
        Payload {
            types: Types::of(global, &[graph]),
            name: String::new(),
            id: String::new(),
            global: global.clone(),
            graph: graph.clone(),
            profiles: None,
            snippets: None,
            prefabs: None,
            pc: String::new(),
            note: String::new(),
            secrets_left_out: false,
        }
    }

    pub fn counts(&self) -> Counts {
        Counts {
            profiles: self.profiles.as_ref().map(Vec::len),
            snippets: self.snippets.as_ref().map(Vec::len),
            prefabs: self.prefabs.as_ref().map(Vec::len),
            ..Counts::of(&self.global, &self.graph)
        }
    }

    /// The whole settings with what is kept beside them.
    pub fn with_kept(mut self, profiles: Vec<Named>, snippets: Vec<Named>, prefabs: Option<Vec<Prefab>>) -> Payload {
        (self.profiles, self.snippets, self.prefabs) = (Some(profiles), Some(snippets), prefabs);
        self.types = Types::of(&self.global, &self.graphs());
        self
    }

    /// every board in it
    fn graphs(&self) -> Vec<&Obj> {
        let named = self.profiles.iter().chain(&self.snippets).flatten().map(|n| &n.graph);
        std::iter::once(&self.graph)
            .chain(named)
            .chain(self.prefabs.iter().flatten().flat_map(Prefab::graphs))
            .collect()
    }

    pub fn blocks(name: &str, graph: &Obj) -> Payload {
        Payload { name: name.into(), ..Payload::settings(&Obj::new(), graph) }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// not one of these files
    NotOurs,
    /// made by a newer RouteDock (its version, if it can be read), or of a kind only that one knows
    Newer(String),
    /// fewer than [`lock::MIN_PASSWORD`] characters (writing)
    PasswordShort,
    /// cut off, or not as it was written (its checksum tells)
    Broken,
    /// the password is not the file's (or somebody changed the file and its checksum: the two look the same)
    Password,
    /// decrypted, but not what it says it is: where
    Damaged(String),
    /// it could not be written: what the system said
    Disk(String),
    /// written, but it does not read back
    NotAsWritten,
    /// over [`MAX_BYTES`]: it could not be read again
    TooLarge,
}

/// The file. Without a password anybody can read it: the caller has taken the secrets out.
pub fn write(kind: Content, payload: &Payload, password: Option<&str>) -> Result<Vec<u8>, Error> {
    if password.map_or(kind.always_sealed(), |p| p.chars().count() < lock::MIN_PASSWORD) {
        return Err(Error::PasswordShort);
    }
    let (memory_kib, passes, lanes) = lock::KDF;
    let head = Head {
        kind,
        meta: Meta { secrets_left_out: payload.secrets_left_out, ..Meta::now(payload.counts()) },
        key: password.map(|_| {
            let salt = lock::b64(&lock::random::<16>());
            KeyFrom::Argon2id { memory_kib, passes, lanes, salt }
        }),
        cipher: password.map(|_| Cipher::ChaCha20Poly1305),
    };
    seal(&head, payload, password.unwrap_or(""))
}

fn seal(head: &Head, payload: &Payload, password: &str) -> Result<Vec<u8>, Error> {
    let bad = |e: serde_json::Error| Error::Damaged(e.to_string());
    let mut plain = Bytes::default();
    serde_json::to_writer(&mut plain, payload).map_err(bad)?;
    if plain.len() as u64 > MAX_PLAIN {
        return Err(Error::TooLarge);
    }
    let plain = deflate(&plain);
    let head_bytes = deflate(&serde_json::to_vec(head).map_err(bad)?);
    let mut file = MAGIC.to_vec();
    file.extend(VERSION.to_le_bytes());
    file.extend(u32::try_from(head_bytes.len()).map_err(|_| Error::TooLarge)?.to_le_bytes());
    file.extend(head_bytes.iter());
    match &head.key {
        Some(from) => {
            let data = lock::seal_raw(&*key(from, password)?, &plain, &file);
            file.extend(data);
        }
        None => file.extend(plain.iter()),
    }
    file.extend(Sha256::digest(&file));
    Ok(file)
}

fn deflate(plain: &[u8]) -> Bytes {
    let mut e = flate2::write::DeflateEncoder::new(Bytes::default(), flate2::Compression::best());
    e.write_all(plain).expect("writing to memory");
    e.finish().expect("writing to memory")
}

/// None: it is not deflated, or more than `max` (a small file from somebody else must not fill the memory)
fn inflate(data: &[u8], max: u64) -> Option<Bytes> {
    let mut plain = Bytes::default();
    let mut from = flate2::read::DeflateDecoder::new(data).take(max + 1);
    // (`std::io::copy` would leave its own buffer as it was)
    let mut part = Zeroizing::new(vec![0; 8192]);
    loop {
        match from.read(&mut part).ok()? {
            0 => break,
            n => plain.write_all(&part[..n]).ok()?,
        }
    }
    (plain.len() as u64 <= max).then_some(plain)
}

/// Writes a file to `path`. It is written beside it, read back and opened first, so that a file already there
/// is lost only to a good one.
pub fn save(path: &Path, kind: Content, payload: &Payload, password: Option<&str>) -> Result<(), Error> {
    let file = write(kind, payload, password)?;
    if file.len() as u64 > MAX_BYTES {
        return Err(Error::TooLarge);
    }
    // (a link stays one: what it points to is replaced)
    let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{}.tmp", util::hex(&lock::random::<4>())));
    let tmp = path.with_file_name(name);
    let saved = put(&tmp, &file).and_then(|()| {
        let back = std::fs::read(&tmp).map_err(disk)?;
        if back != file || read(&back, password).is_err() {
            return Err(Error::NotAsWritten);
        }
        std::fs::rename(&tmp, &path).map_err(disk)
    });
    match &saved {
        Err(_) => drop(std::fs::remove_file(&tmp)),
        Ok(()) => {
            if let Ok(head) = head(&file) {
                label(&path, &head.meta, if head.key.is_some() { "all" } else { "none" });
            }
        }
    }
    saved
}

/// How much there is and whether it is encrypted, in the app's language: "Cards 2 · Exits 1 · Encrypted"
#[cfg(not(windows))]
fn told(meta: &Meta, encrypted: &str) -> String {
    use crate::i18n::tr;
    let n = meta.holds.unwrap_or_default();
    let more = [
        (tr("Other blocks"), n.others),
        (tr("Routines"), n.routines),
        (tr("Profiles"), n.profiles.unwrap_or(0)),
        (tr("Snippets"), n.snippets.unwrap_or(0)),
        (tr("Prefabs"), n.prefabs.unwrap_or(0)),
    ];
    let count = |(name, n): (String, usize)| format!("{name} {n}");
    let mut all = vec![count((tr("Cards"), n.cards)), count((tr("Exits"), n.exits))];
    all.extend(more.into_iter().filter(|(_, n)| *n > 0).map(count));
    all.push(match encrypted {
        "all" => tr("Encrypted"),
        "secrets" => tr("Only passwords encrypted"),
        _ => tr("Not encrypted"),
    });
    if meta.secrets_left_out {
        all.push(tr("Without its passwords and keys"));
    }
    all.join(" · ")
}

/// What the file manager can show of a file without opening it: extended attributes, which Dolphin and others (Linux)
/// and Spotlight (macOS) read. They are lost where a file goes through something that has none, and it is as good
/// without them. (Windows reads the file itself: native/props.)
pub fn label(path: &Path, meta: &Meta, encrypted: &str) {
    #[cfg(not(windows))]
    {
        let app = format!("{} {}", meta.app, meta.app_version);
        for (linux, macos, text) in [
            ("user.xdg.comment", "com.apple.metadata:kMDItemDescription", told(meta, encrypted)),
            ("user.xdg.publisher", "com.apple.metadata:kMDItemCreator", app),
        ] {
            let mac = cfg!(target_os = "macos");
            let value = if mac { plist_text(&text) } else { text.into_bytes() };
            let _ = set_attribute(path, if mac { macos } else { linux }, &value);
        }
    }
    #[cfg(windows)]
    let _ = (path, meta, encrypted);
}

#[cfg(not(windows))]
fn set_attribute(path: &Path, name: &str, value: &[u8]) -> std::io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(path.as_os_str().as_bytes())?;
    let name = std::ffi::CString::new(name)?;
    let (path, name, data) = (path.as_ptr(), name.as_ptr(), value.as_ptr().cast());
    // SAFETY: two texts that end in a zero, and `value` with its length
    #[cfg(target_os = "macos")]
    let r = unsafe { libc::setxattr(path, name, data, value.len(), 0, 0) };
    #[cfg(not(target_os = "macos"))]
    let r = unsafe { libc::setxattr(path, name, data, value.len(), 0) };
    if r == 0 { Ok(()) } else { Err(std::io::Error::last_os_error()) }
}

/// a binary property list of one text, the form Spotlight takes
#[cfg(any(test, not(windows)))]
fn plist_text(text: &str) -> Vec<u8> {
    let units: Vec<u16> = text.encode_utf16().take(u16::MAX.into()).collect();
    let mut out = b"bplist00".to_vec();
    // (6: UTF-16 text; F and a two-byte number: its length)
    out.extend([0x6f, 0x11]);
    out.extend((units.len() as u16).to_be_bytes());
    out.extend(units.iter().flat_map(|u| u.to_be_bytes()));
    let table = out.len() as u64;
    // where the only object is; then the sizes of an offset and a reference, how many objects, the top one, the table
    out.push(8);
    out.extend([0, 0, 0, 0, 0, 0, 1, 1]);
    for n in [1, 0, table] {
        out.extend(n.to_be_bytes());
    }
    out
}

/// a new file, on the disk when this returns
fn put(path: &Path, bytes: &[u8]) -> Result<(), Error> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(disk)?;
    }
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    let mut f = o.open(path).map_err(disk)?;
    f.write_all(bytes).and_then(|()| f.sync_all()).map_err(disk)
}

fn disk(e: std::io::Error) -> Error {
    Error::Disk(e.to_string())
}

fn key(from: &KeyFrom, password: &str) -> Result<lock::Key, Error> {
    let KeyFrom::Argon2id { memory_kib, passes, lanes, salt } = from;
    // (a file from somebody else must not take the PC's memory or minutes)
    if *memory_kib > 512 * 1024 || *passes > 16 || *lanes > 8 {
        return Err(Error::Damaged("key".into()));
    }
    let salt = lock::unb64(salt).ok_or_else(|| Error::Damaged("key.salt".into()))?;
    lock::argon2id(password.as_bytes(), &salt, (*memory_kib, *passes, *lanes)).map_err(Error::Damaged)
}

/// Whether a program argument is such a file's path (the system starts RouteDock with it when one is opened).
pub fn is_path(arg: &str) -> bool {
    let ext = Path::new(arg).extension();
    !arg.starts_with("--") && ext.is_some_and(|e| Content::ALL.iter().any(|k| e.eq_ignore_ascii_case(k.ext())))
}

/// Whether it is meant to be one of these files, a broken one too (a backup of an older version is not).
pub fn is_ours(file: &[u8]) -> bool {
    // (saved as text by an editor the name is still there, a few bytes further on)
    let name = &MAGIC[1..10];
    file.iter().take(32).copied().collect::<Vec<_>>().windows(name.len()).any(|w| w == name)
}

/// A file in its parts, whole: the head, and where the content is.
fn parts(file: &[u8]) -> Result<(Head, std::ops::Range<usize>), Error> {
    if !file.starts_with(MAGIC) {
        return Err(if is_ours(file) { Error::Broken } else { Error::NotOurs });
    }
    let start = file.get(MAGIC.len()..START).ok_or(Error::Broken)?;
    let version = u16::from_le_bytes([start[0], start[1]]);
    let len = u32::from_le_bytes([start[2], start[3], start[4], start[5]]) as usize;
    let head = file[START..].get(..len).and_then(|h| inflate(h, MAX_HEAD));
    let head = head.and_then(|h| serde_json::from_slice::<Value>(&h).ok());
    let newer = || {
        let v = head.as_ref().and_then(|h| h["meta"]["app_version"].as_str());
        Error::Newer(v.unwrap_or("").chars().take(32).collect())
    };
    // (looked at first: the rest of a newer file may not be readable)
    if version > VERSION {
        return Err(newer());
    }
    let end = file.len().checked_sub(SUM).filter(|end| *end >= START).ok_or(Error::Broken)?;
    if Sha256::digest(&file[..end])[..] != file[end..] {
        return Err(Error::Broken);
    }
    let v = head.as_ref().filter(|_| START + len <= end).ok_or_else(|| Error::Damaged("head".into()))?;
    // (whole, but with something this version has no name for)
    let known = |v: &Value, ok: fn(&str) -> bool| v.as_str().is_none_or(ok);
    if !known(&v["kind"], |k| Content::of_key(k).is_some())
        || !known(&v["cipher"], |c| c == "chacha20-poly1305")
        || !known(&v["key"]["algorithm"], |a| a == "argon2id")
    {
        return Err(newer());
    }
    let head = Head::deserialize(v).map_err(|e| Error::Damaged(e.to_string()))?;
    if head.key.is_some() != head.cipher.is_some() || (head.key.is_none() && head.kind.always_sealed()) {
        return Err(Error::Damaged("key".into()));
    }
    Ok((head, START + len..end))
}

/// What can be told without the password.
pub fn head(file: &[u8]) -> Result<Head, Error> {
    parts(file).map(|(head, _)| head)
}

/// What is in the file, each value of the type the file says its field has. (The password: of one that has one.)
pub fn read(file: &[u8], password: Option<&str>) -> Result<Payload, Error> {
    let (head, content) = parts(file)?;
    let (before, data) = (&file[..content.start], &file[content]);
    let plain = match &head.key {
        Some(from) => {
            let key = key(from, password.unwrap_or(""))?;
            inflate(&lock::open_raw(&key, data, before).ok_or(Error::Password)?, MAX_PLAIN)
        }
        None => inflate(data, MAX_PLAIN),
    };
    let plain = plain.ok_or_else(|| Error::Damaged("content".into()))?;
    let p: Payload = serde_json::from_slice(&plain).map_err(|e| Error::Damaged(e.to_string()))?;
    p.graphs().into_iter().try_for_each(|g| p.types.check(&p.global, g))?;
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const PW: &str = "made up 1";

    fn obj(v: Value) -> Obj {
        v.as_object().unwrap().clone()
    }

    fn settings() -> (Obj, Obj) {
        let global = config::validate_global(&json!({"language": "ko", "routines": [{"id": "r", "name": "R"}],
            "speed_servers": [{"id": "custom-1", "name": "A", "download": "https://a.example/f"}]}));
        let graph = crate::graph::validate(&json!({
            "inbounds": [{"id": "i", "name": "In", "target": "r", "pos": [1.5, 2],
                "inbound": {"type": "socks5", "port": 1080, "auth_enabled": true, "username": "u", "password": "secret-in"}},
                {"id": "j", "name": "Alone", "inbound": {"type": "http", "port": 1081}}],
            "outbounds": [{"id": "o", "name": "Out", "outbound": {"type": "trojan", "host": "h.example", "port": 443,
                "password": "secret-out"}}],
            "routers": [{"id": "r", "name": "Router", "default": "o", "rules": []}]}));
        (global, graph)
    }

    fn write(global: &Obj, graph: &Obj, password: &str) -> Result<Vec<u8>, Error> {
        super::write(Content::Settings, &Payload::settings(global, graph), Some(password))
    }

    fn save(path: &Path, global: &Obj, graph: &Obj, password: &str) -> Result<(), Error> {
        super::save(path, Content::Settings, &Payload::settings(global, graph), Some(password))
    }

    fn read(file: &[u8], password: &str) -> Result<Payload, Error> {
        super::read(file, Some(password))
    }

    fn has(file: &[u8], text: &str) -> bool {
        file.windows(text.len()).any(|w| w == text.as_bytes())
    }

    /// `file` with its head changed by `f`, the checksum still the old one
    fn with_head(file: &[u8], f: impl FnOnce(&mut Value)) -> Vec<u8> {
        let (_, content) = parts(file).unwrap();
        let mut head = serde_json::from_slice(&inflate(&file[START..content.start], MAX_HEAD).unwrap()).unwrap();
        f(&mut head);
        let head = deflate(&serde_json::to_vec(&head).unwrap());
        let len = u32::try_from(head.len()).unwrap().to_le_bytes();
        [&file[..START - 4], &len, &head, &file[content.start..]].concat()
    }

    /// as somebody would who changes a file on purpose
    fn sum_again(mut file: Vec<u8>) -> Vec<u8> {
        file.truncate(file.len() - SUM);
        file.extend(Sha256::digest(&file));
        file
    }

    #[test]
    fn settings_come_back_as_they_were() {
        let (global, graph) = settings();
        let text = write(&global, &graph, PW).unwrap();
        assert!(text.starts_with(MAGIC) && std::str::from_utf8(&text).is_err());
        for hidden in ["secret-in", "secret-out", "h.example", "Router"] {
            assert!(!has(&text, hidden), "{hidden} can be read without the password");
        }
        let h = head(&text).unwrap();
        assert_eq!((h.meta.app.as_str(), h.kind), ("RouteDock", Content::Settings));
        assert!(h.meta.created > 1_700_000_000 && !h.meta.app_version.is_empty());
        let p = read(&text, PW).unwrap();
        assert_eq!((&p.global, &p.graph), (&global, &graph));
        assert_eq!(p.types.inbound["port"], Field { kind: FieldType::Integer, optional: false });
        assert_eq!(p.types.inbound["auth_enabled"].kind, FieldType::Bool);
        let holds = Counts { cards: 2, exits: 1, others: 1, routines: 1, ..Counts::default() };
        assert_eq!((h.meta.holds, h.meta.os.as_str()), (Some(holds), std::env::consts::OS));
        // (one card goes somewhere, the other nowhere)
        assert_eq!(p.types.inbound_block["target"], Field { kind: FieldType::Text, optional: true });
        // what this version wrote it knows
        assert_eq!(p.types.unknown_here(), Vec::<String>::new());
        assert!(is_path(r"C:\My files\a.RdConf") && !is_path("a.json") && !is_path("--x.rdconf"));
        assert!(is_ours(&text) && !is_ours(b"{\"version\": 3}") && !is_ours(b"no"));
    }

    #[test]
    fn nothing_opens_it_but_its_password_and_no_part_can_be_changed() {
        let (global, graph) = settings();
        assert_eq!(write(&global, &graph, "short").unwrap_err(), Error::PasswordShort);
        let text = write(&global, &graph, PW).unwrap();
        assert_eq!(read(&text, "made up 2").unwrap_err(), Error::Password);
        let changed = |file: Vec<u8>| {
            // (seen without the password, unless the checksum is made again)
            assert_eq!(head(&file).unwrap_err(), Error::Broken);
            read(&sum_again(file), PW).map(|_| ()).unwrap_err()
        };
        assert_eq!(changed(with_head(&text, |h| h["meta"]["created"] = json!(1))), Error::Password);
        assert_eq!(changed(with_head(&text, |h| h["note"] = json!("trust me"))), Error::Password);
        let mut one = text.clone();
        let at = one.len() - SUM - 20;
        one[at] ^= 1;
        assert_eq!(changed(one), Error::Password);
    }

    #[test]
    fn files_that_are_not_to_be_read() {
        let (global, graph) = settings();
        let file = write(&global, &graph, PW).unwrap();
        for other in ["{}", "hello", "", "\u{89}PNG"] {
            assert_eq!(head(other.as_bytes()).unwrap_err(), Error::NotOurs);
        }
        let mut newer = with_head(&file, |h| {
            h["cipher"] = json!("something new");
            h["meta"]["app_version"] = json!("9.0.0");
        });
        assert_eq!(head(&sum_again(newer.clone())).unwrap_err(), Error::Newer("9.0.0".into()));
        newer[MAGIC.len()] = 2;
        assert_eq!(head(&newer).unwrap_err(), Error::Newer("9.0.0".into()));
        // (one that has another head altogether)
        assert_eq!(head(&newer[..START]).unwrap_err(), Error::Newer(String::new()));
        // a kind of a later version is no damage
        let kind = with_head(&file, |h| {
            h["kind"] = json!("theme");
            h["meta"]["app_version"] = json!("9.0.0");
        });
        assert_eq!(head(&sum_again(kind)).unwrap_err(), Error::Newer("9.0.0".into()));
        // a key that would take all the memory is not even tried
        let greedy = with_head(&file, |h| h["key"]["memory_kib"] = json!(u32::MAX));
        assert_eq!(read(&sum_again(greedy), PW).unwrap_err(), Error::Damaged("key".into()));
        // a head longer than the file, and no content
        let mut long = file.clone();
        long[MAGIC.len() + 2..START].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(head(&sum_again(long)).unwrap_err(), Error::Damaged("head".into()));
        let mut empty = file[..parts(&file).unwrap().1.start].to_vec();
        empty.extend([0; SUM]);
        assert_eq!(read(&sum_again(empty), PW).unwrap_err(), Error::Password);
        // what would inflate to more than there may be is not taken
        assert!(inflate(&deflate(&[0; 1000]), 999).is_none() && inflate(&deflate(&[0; 1000]), 1000).is_some());
    }

    /// a few blocks can go without a password, the whole settings and a board cannot: not written and not read so
    #[test]
    fn what_needs_a_password_and_what_does_not() {
        let (global, graph) = settings();
        let blocks = Payload::blocks("My blocks", &graph);
        let text = super::write(Content::Snippet, &blocks, None).unwrap();
        assert!(head(&text).unwrap().key.is_none() && std::str::from_utf8(&text).is_err());
        let p = super::read(&text, None).unwrap();
        assert_eq!((p.name.as_str(), &p.graph, p.global.is_empty()), ("My blocks", &graph, true));
        assert_eq!(p.types.unknown_here(), Vec::<String>::new());
        assert_eq!(super::write(Content::Snippet, &blocks, Some("short")).unwrap_err(), Error::PasswordShort);
        let sealed = super::write(Content::Snippet, &blocks, Some(PW)).unwrap();
        assert!(!has(&sealed, "My blocks"));
        assert_eq!(super::read(&sealed, None).unwrap_err(), Error::Password);
        assert_eq!(super::read(&sealed, Some(PW)).unwrap().name, "My blocks");
        for kind in [Content::Settings, Content::Profile] {
            let p = Payload::settings(&global, &graph);
            assert_eq!(super::write(kind, &p, None).unwrap_err(), Error::PasswordShort);
            let other = with_head(&text, |h| h["kind"] = json!(kind.key()));
            assert_eq!(head(&sum_again(other)).unwrap_err(), Error::Damaged("key".into()));
        }
    }

    /// The files of 4.10 and before say less, and what a later version adds is passed over (as 4.10 does with what
    /// this one added).
    #[test]
    fn heads_that_say_less_or_more() {
        let (global, graph) = settings();
        let p = Payload { note: "before the move".into(), pc: "DESK".into(), ..Payload::settings(&global, &graph) };
        let file = super::write(Content::Settings, &p, Some(PW)).unwrap();
        assert!(!has(&inflate(&file[START..parts(&file).unwrap().1.start], MAX_HEAD).unwrap(), "DESK"));
        let back = read(&file, PW).unwrap();
        assert_eq!((back.note.as_str(), back.pc.as_str()), ("before the move", "DESK"));
        let old = with_head(&file, |h| {
            h["meta"] = json!({"app": "RouteDock", "app_version": "4.10.0", "created": 1_798_243_200});
        });
        let meta = head(&sum_again(old)).unwrap().meta;
        assert_eq!((meta.app_version.as_str(), meta.os.as_str(), meta.holds), ("4.10.0", "", None));
        let later = with_head(&file, |h| {
            h["meta"]["color"] = json!("red");
            h["meta"]["holds"]["themes"] = json!(2);
        });
        assert_eq!(head(&sum_again(later)).unwrap().meta.holds, Some(p.counts()));
        // (4.10's own form of the head)
        #[derive(Deserialize)]
        struct Meta410 {
            app: String,
            app_version: String,
            created: i64,
        }
        let h = serde_json::to_value(head(&file).unwrap().meta).unwrap();
        let m = Meta410::deserialize(&h).unwrap();
        assert!(m.app == "RouteDock" && !m.app_version.is_empty() && m.created > 0);
    }

    /// the kept profiles, snippets and prefabs go along, and their values are looked at like the board's
    #[test]
    fn what_is_kept_beside_the_settings() {
        let (global, graph) = settings();
        let named = |name: &str, host: &str| {
            let g = json!({"outbounds": [{"id": "p", "name": "P", "outbound": {"type": "trojan", "host": host,
                "port": 443, "password": "secret-kept"}}],
                "groups": [{"id": "g", "name": "G", "members": ["p"]}]});
            Named { name: name.into(), graph: crate::graph::validate(&g) }
        };
        let mut prefab = Prefab::from_file("lib", "Way", &named("", "old.example").graph).unwrap();
        prefab.take_file(Prefab::from_file("lib", "Way", &named("", "new.example").graph).unwrap());
        let p = Payload::settings(&global, &graph).with_kept(
            vec![named("Work", "work.example")],
            vec![],
            Some(vec![prefab]),
        );
        let text = super::write(Content::Settings, &p, Some(PW)).unwrap();
        assert!(!has(&text, "work.example") && !has(&text, "secret-kept"));
        let back = read(&text, PW).unwrap();
        assert_eq!((&back.profiles, &back.snippets, &back.prefabs), (&p.profiles, &Some(vec![]), &p.prefabs));
        assert_eq!(back.prefabs.unwrap()[0].graphs().count(), 2);
        // (a file without them says nothing of them)
        assert!(read(&write(&global, &graph, PW).unwrap(), PW).unwrap().profiles.is_none());
        let mut bad = p;
        bad.profiles.as_mut().unwrap()[0].graph["outbounds"][0]["outbound"]["port"] = json!("443");
        let text = super::write(Content::Settings, &bad, Some(PW)).unwrap();
        assert_eq!(read(&text, PW).unwrap_err(), Error::Damaged("outbound.port".into()));
    }

    #[test]
    fn a_text_as_a_property_list() {
        let p = plist_text("카드 2");
        assert_eq!(&p[..12], b"bplist00\x6f\x11\x00\x04");
        assert_eq!((&p[12..14], p.len()), (&"카".encode_utf16().next().unwrap().to_be_bytes()[..], 12 + 8 + 1 + 32));
        assert_eq!((p[20], p[p.len() - 1]), (8, 20));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_saved_file_is_labelled() {
        let (global, graph) = settings();
        let path = std::env::temp_dir().join(format!("routedock-label-{}.rdconf", std::process::id()));
        save(&path, &global, &graph, PW).unwrap();
        let mut buf = [0u8; 200];
        let name = std::ffi::CString::new(path.to_str().unwrap()).unwrap();
        let key = c"user.xdg.comment".as_ptr();
        let n = unsafe { libc::getxattr(name.as_ptr(), key, buf.as_mut_ptr().cast(), buf.len()) };
        // (a file system without them: nothing to see)
        if let Ok(n) = usize::try_from(n) {
            let text = std::str::from_utf8(&buf[..n]).unwrap();
            assert!(text.contains(" 2 · ") && !text.contains("h.example"), "{text}");
        }
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn names_of_files() {
        assert_eq!(Content::Prefab.file_name("a/b: \"c\" "), "a_b_ _c_.rdprefab");
        assert_eq!(Content::Snippet.file_name(" .. "), "RouteDock.rdsnippet");
        for k in Content::ALL {
            assert_eq!((Content::of_key(k.key()), serde_json::to_value(k).unwrap()), (Some(k), json!(k.key())));
            assert!(is_path(&k.file_name("x")));
        }
    }

    #[test]
    fn a_broken_file_is_told_from_a_wrong_password() {
        let (global, graph) = settings();
        let text = write(&global, &graph, PW).unwrap();
        // cut off anywhere after its start, or the rest never written
        for part in [MAGIC.len(), START + 3, text.len() / 2, text.len() - 1] {
            let cut = &text[..part];
            assert!(is_ours(cut), "{part}");
            assert_eq!(head(cut).unwrap_err(), Error::Broken, "{part}");
            assert_eq!(head(&[cut, &[0; 50]].concat()).unwrap_err(), Error::Broken, "{part}");
        }
        // opened in a text editor and saved again, in one way or another
        let as_text = String::from_utf8_lossy(&text);
        let latin: String = text.iter().map(|b| char::from(*b)).collect();
        let lines: Vec<u8> = text.iter().copied().filter(|b| *b != b'\r').collect();
        for saved in [as_text.as_bytes(), format!("\u{feff}{as_text}").as_bytes(), latin.as_bytes(), &lines] {
            assert!(is_ours(saved));
            assert_eq!(head(saved).unwrap_err(), Error::Broken);
        }
    }

    #[test]
    fn a_file_is_replaced_only_by_a_good_one() {
        let dir = std::env::temp_dir().join(format!("routedock-setfile-{}", util::hex(&lock::random::<8>())));
        let names = |dir: &Path| {
            let mut names: Vec<_> =
                std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
            names.sort();
            names
        };
        let (mut global, graph) = settings();
        // (the folder is made)
        let path = dir.join("a.rdconf");
        save(&path, &global, &graph, PW).unwrap();
        global["language"] = json!("de");
        save(&path, &global, &graph, PW).unwrap();
        assert_eq!(read(&std::fs::read(&path).unwrap(), PW).unwrap().global["language"], "de");
        // what cannot be put in place leaves everything as it was
        let taken = dir.join("taken.rdconf");
        std::fs::create_dir(&taken).unwrap();
        std::fs::write(taken.join("x"), "x").unwrap();
        assert!(matches!(save(&taken, &global, &graph, PW).unwrap_err(), Error::Disk(_)));
        assert_eq!(save(&path, &global, &graph, "short").unwrap_err(), Error::PasswordShort);
        assert_eq!((names(&dir), names(&taken)), (vec!["a.rdconf".into(), "taken.rdconf".into()], vec!["x".into()]));
        assert!(read(&std::fs::read(&path).unwrap(), PW).is_ok());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_value_of_another_type_is_found() {
        let (global, graph) = settings();
        let head = head(&write(&global, &graph, PW).unwrap()).unwrap();
        let types = Types::of(&global, &[&graph]);
        let read_with = |types: Types, global: Obj, graph: Obj| {
            read(&seal(&head, &Payload { types, ..Payload::settings(&global, &graph) }, PW).unwrap(), PW)
        };
        let mut g = graph.clone();
        g["inbounds"][0]["inbound"]["port"] = json!("1080");
        assert_eq!(read_with(types.clone(), global.clone(), g).unwrap_err(), Error::Damaged("inbound.port".into()));
        let mut g = global.clone();
        g["language"] = Value::Null;
        assert_eq!(read_with(types.clone(), g, graph.clone()).unwrap_err(), Error::Damaged("global.language".into()));
        // a field without a type
        let mut g = global.clone();
        g.insert("surprise".into(), json!(1));
        assert_eq!(read_with(types, g.clone(), graph.clone()).unwrap_err(), Error::Damaged("global.surprise".into()));
        // with one it is a setting of another version: told, not refused
        g["timeout"] = json!("long");
        let p = read_with(Types::of(&g, &[&graph]), g, graph).unwrap();
        assert_eq!(p.types.unknown_here(), ["global.surprise", "global.timeout"]);
    }

    #[test]
    fn types_that_differ_between_blocks() {
        let rows = [
            obj(json!({"a": 1, "b": null, "c": 1, "d": [], "e": null})),
            obj(json!({"a": 1.5, "b": "x", "c": "x", "d": [1], "e": null})),
            obj(json!({"a": 2, "b": null, "c": true, "d": [2]})),
        ];
        let f = fields_of(rows.iter());
        let kinds: Vec<_> = f.values().map(|f| (f.kind, f.optional)).collect();
        use FieldType::*;
        assert_eq!(kinds, [(Number, false), (Text, true), (Any, false), (List, false), (Any, true)]);
        assert_eq!(serde_json::to_value(f["b"]).unwrap(), json!({"type": "text", "optional": true}));
    }
}
