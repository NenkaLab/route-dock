//! The head of a RouteDock file (core/src/setfile.rs has the layout): what can be read without its password. The
//! content is not looked at and the checksum not made, so that a folder of big files stays quick.

use serde_json::Value;
use std::io::Read;

const MAGIC: &[u8] = b"\x89ROUTEDOCK\r\n\x1a\n";
/// the magic bytes, the layout's version and the head's length
const START: usize = MAGIC.len() + 6;
/// as setfile.rs: a file from somebody else must not fill the memory
const MAX: u64 = 64 * 1024;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Head {
    /// "RouteDock 4.11.0 (Windows)"
    pub app: String,
    /// seconds since 1970, UTC
    pub created: Option<i64>,
    pub encrypted: bool,
    pub secrets_left_out: bool,
    /// cards, exits, other blocks, routines, profiles, snippets, prefabs (None: up to 4.10 no file said it)
    pub holds: Option<[Option<u64>; 7]>,
}

/// None: no file of RouteDock's, or one that cannot be read
pub fn read(file: &mut impl Read) -> Option<Head> {
    let mut start = [0; START];
    file.read_exact(&mut start).ok()?;
    if !start.starts_with(MAGIC) {
        return None;
    }
    let len = u32::from_le_bytes(start[MAGIC.len() + 2..].try_into().ok()?);
    let mut text = vec![];
    let head = file.take(u64::from(len).min(MAX));
    flate2::read::DeflateDecoder::new(head).take(MAX + 1).read_to_end(&mut text).ok()?;
    let v: Value = serde_json::from_slice(&text).ok()?;
    let meta = &v["meta"];
    let word = |k: &str| -> String {
        let text = meta[k].as_str().unwrap_or("");
        text.chars().filter(|c| !c.is_control()).take(40).collect()
    };
    let os = match meta["os"].as_str() {
        Some("windows") => " (Windows)",
        Some("macos") => " (macOS)",
        Some("linux") => " (Linux)",
        _ => "",
    };
    let holds = meta["holds"].as_object().map(|h| {
        ["cards", "exits", "others", "routines", "profiles", "snippets", "prefabs"]
            .map(|k| h.get(k).and_then(Value::as_u64))
    });
    Some(Head {
        app: format!("{} {}{os}", word("app"), word("app_version")).trim().into(),
        created: meta["created"].as_i64(),
        encrypted: v["key"].is_object(),
        secrets_left_out: meta["secrets_left_out"] == true,
        holds,
    })
}
