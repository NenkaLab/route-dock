//! A head in words, in one of the app's languages (build.rs takes them from locales/).

use crate::head::Head;

include!(concat!(env!("OUT_DIR"), "/languages.rs"));

fn texts(lang: &str) -> &'static [&'static str; 10] {
    &LANGUAGES.iter().find(|(l, _)| *l == lang).unwrap_or(&LANGUAGES[0]).1
}

/// "Cards 2 · Exits 1": cards and exits always, the others where there are any
pub fn holds(h: &Head, lang: &str) -> Option<String> {
    let shown = h.holds?.into_iter().zip(texts(lang)).enumerate();
    let shown = shown.filter_map(|(i, (n, name))| n.filter(|n| i < 2 || *n > 0).map(|n| format!("{name} {n}")));
    Some(shown.collect::<Vec<_>>().join(" · ")).filter(|t| !t.is_empty())
}

pub fn encrypted(h: &Head, lang: &str) -> String {
    let t = texts(lang);
    match (h.encrypted, h.secrets_left_out) {
        (true, _) => t[7].into(),
        (false, true) => format!("{} · {}", t[8], t[9]),
        (false, false) => t[8].into(),
    }
}
