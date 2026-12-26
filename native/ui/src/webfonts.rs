//! The browser's fonts: the letters of the app's own texts come with the wasm, the rest in pieces fetched when a text
//! has them (web/fonts.py cuts them). Until its piece is here, a letter is drawn in the browser's own font.

use std::{borrow::Cow, collections::HashSet};

use gpui::{App, Global};
use serde_json::Value;
use wasm_bindgen::JsCast as _;
use wasm_bindgen_futures::JsFuture;

macro_rules! cut {
    ($name:literal) => {
        include_bytes!(concat!("../target/web-fonts/", $name)).as_slice()
    };
}

struct Pieces {
    base: HashSet<char>,
    common: HashSet<char>,
    common_files: Vec<&'static str>,
    /// by the last letter of each
    rest: Vec<(char, Vec<&'static str>)>,
    asked: HashSet<&'static str>,
}

impl Global for Pieces {}

impl Pieces {
    fn read(text: &'static str) -> Self {
        let mut lines = text.lines();
        let base = lines.next().unwrap_or_default().chars().collect();
        let row = |l: &'static str| {
            let (key, files) = l.split_once('\t').unwrap_or((l, ""));
            (key, files.split(' ').collect::<Vec<_>>())
        };
        let (common, common_files) = lines.next().map(row).unwrap_or_default();
        let rest = lines
            .map(row)
            .filter_map(|(last, files)| Some((char::from_u32(u32::from_str_radix(last, 16).ok()?)?, files)))
            .collect();
        Self { base, common: common.chars().collect(), common_files, rest, asked: HashSet::new() }
    }

    fn files(&self, c: char) -> &[&'static str] {
        // (Pretendard has no Chinese characters)
        let han = matches!(c, '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..);
        if c <= ' ' || han || self.base.contains(&c) {
            &[]
        } else if self.common.contains(&c) {
            &self.common_files
        } else {
            self.rest.get(self.rest.partition_point(|(last, _)| *last < c)).map_or(&[], |(_, files)| files)
        }
    }

    /// The files the text needs that nobody asked for yet.
    fn ask(&mut self, v: &Value) -> Vec<&'static str> {
        let mut found: Vec<&'static str> = vec![];
        letters(v, &mut |c| found.extend(self.files(c)));
        found.retain(|f| self.asked.insert(f));
        found
    }
}

fn letters(v: &Value, f: &mut dyn FnMut(char)) {
    match v {
        Value::String(s) => s.chars().for_each(f),
        Value::Array(a) => a.iter().for_each(|v| letters(v, f)),
        Value::Object(o) => o.values().for_each(|v| letters(v, f)),
        _ => {}
    }
}

pub fn load(cx: &mut App) {
    let fonts = [cut!("base-400.ttf"), cut!("base-500.ttf"), cut!("base-700.ttf"), cut!("base-mono.ttf")];
    if let Err(e) = cx.text_system().add_fonts(fonts.map(Cow::Borrowed).to_vec()) {
        warn(&format!("the app's fonts: {e}"));
    }
    cx.set_global(Pieces::read(include_str!("../target/web-fonts/pieces.txt")));
}

/// Fetches what the texts of `v`, a message of the core, lack.
pub fn need(v: &Value, cx: &mut App) {
    let files = cx.global_mut::<Pieces>().ask(v);
    for file in files {
        cx.spawn(async move |cx| {
            let got = fetch(&format!("fonts/{file}")).await;
            cx.update(|cx| match got.and_then(|b| cx.text_system().add_fonts(vec![Cow::Owned(b)])) {
                Ok(()) => cx.refresh_windows(),
                Err(e) => {
                    // (the next text with such a letter tries again)
                    cx.global_mut::<Pieces>().asked.remove(file);
                    warn(&format!("{file}: {e}"));
                }
            });
        })
        .detach();
    }
}

/// A file of the page's server.
pub async fn fetch(file: &str) -> anyhow::Result<Vec<u8>> {
    let js = |e: wasm_bindgen::JsValue| anyhow::anyhow!("{e:?}");
    let window = web_sys::window().ok_or_else(|| anyhow::anyhow!("no window"))?;
    let answer = JsFuture::from(window.fetch_with_str(file)).await.map_err(js)?;
    let answer: web_sys::Response = answer.dyn_into().map_err(js)?;
    anyhow::ensure!(answer.ok(), "HTTP {}", answer.status());
    let body = JsFuture::from(answer.array_buffer().map_err(js)?).await.map_err(js)?;
    Ok(js_sys::Uint8Array::new(&body).to_vec())
}

pub fn warn(text: &str) {
    web_sys::console::warn_1(&text.into());
}
