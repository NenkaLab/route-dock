//! The browser's translations: only the language in use is fetched, once (web/build.py names the files by content, so
//! the browser keeps them until they change).

use routedock_core::i18n;
use serde_json::json;

/// (index.html opens in it the next time, before the core is asked)
const REMEMBERED: &str = "routedock-language";

/// The texts index.html is fetching already, for the lock screen before the core says which language it is in.
pub async fn first() {
    let page = web_sys::window().and_then(|w| w.document()).and_then(|d| d.document_element());
    let code = page.and_then(|p| p.get_attribute("lang")).unwrap_or_default().replace('-', "_");
    ready(&code).await;
    i18n::apply(&json!({"language": code}));
}

/// The texts of `code` are here (or did not come: it is English until the core tells the language again).
pub async fn ready(code: &str) {
    match load(code).await {
        Ok(()) => remember(code),
        Err(e) => crate::webfonts::warn(&format!("the texts of {code}: {e}")),
    }
}

async fn load(code: &str) -> anyhow::Result<()> {
    if i18n::has_source(code) {
        return Ok(());
    }
    let list = include_str!("../target/web-locales/files.txt");
    let file = list.lines().filter_map(|l| l.split_once('\t')).find(|(c, _)| *c == code);
    let (_, file) = file.ok_or_else(|| anyhow::anyhow!("no such language"))?;
    i18n::add_source(code, String::from_utf8(crate::webfonts::fetch(file).await?)?);
    Ok(())
}

fn remember(code: &str) {
    let Some(window) = web_sys::window() else { return };
    if let Some(page) = window.document().and_then(|d| d.document_element()) {
        let _ = page.set_attribute("lang", &code.replace('_', "-"));
    }
    if let Ok(Some(store)) = window.local_storage() {
        let _ = store.set_item(REMEMBERED, code);
    }
}
