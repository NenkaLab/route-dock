//! What the steps of a new card check as it is typed. Also built into the web app (web-core).

use serde_json::Value;

use crate::i18n::tr;

/// The types a server can be typed in as (the others have too much to type: their share links do it).
pub const TYPED: [&str; 3] = ["socks5", "http", "https"];

/// Whether what `exit` types in can be used, for the step it is typed in (nothing is made): the exit's name, or what
/// is wrong. Empty fields are no error yet: None. `link` reads a share link.
pub fn look(exit: &Value, link: impl Fn(&str) -> Result<String, String>) -> Option<Result<String, String>> {
    let s = |k: &str| exit[k].as_str().unwrap_or("").trim().to_string();
    match exit["kind"].as_str().unwrap_or("") {
        "link" => (!s("text").is_empty()).then(|| link(&s("text"))),
        "subscription" => {
            let url = s("url");
            let low = url.to_lowercase();
            (!url.is_empty()).then(|| match low.strip_prefix("https://").or(low.strip_prefix("http://")) {
                Some(rest) if !rest.is_empty() => Ok(String::new()),
                _ => Err(tr("Enter the subscription address (https://...)")),
            })
        }
        "server" => (!s("host").is_empty() && !exit["port"].is_null()).then(|| {
            if (1..=65535).contains(&exit["port"].as_i64().unwrap_or(0)) {
                Ok(String::new())
            } else {
                Err(tr("Enter the outbound server address and port"))
            }
        }),
        _ => Some(Ok(String::new())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// As in a browser, where the link itself is left to the PC.
    #[test]
    fn a_card_can_be_filled_in_without_reading_links() {
        let look = |v| look(&v, |_| Ok(String::new()));
        assert_eq!(look(json!({"kind": "direct"})), Some(Ok(String::new())));
        assert_eq!(look(json!({"kind": "link", "text": "trojan://x@a:1"})), Some(Ok(String::new())));
        assert!(look(json!({"kind": "link", "text": " "})).is_none());
        assert!(look(json!({"kind": "server", "host": "a", "port": 0})).unwrap().is_err());
    }
}
