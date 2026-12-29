//! This browser's own key (core/src/webkey.rs): made here once, kept in IndexedDB, and not to be taken out, not even by
//! this page. It signs what the core says when a line opens.

use js_sys::{Array, Object, Promise, Reflect, Uint8Array};
use serde_json::{Value, json};
use wasm_bindgen::{JsCast as _, JsValue, prelude::Closure};
use wasm_bindgen_futures::JsFuture;
use web_sys::{CryptoKey, CryptoKeyPair, IdbDatabase, IdbOpenDbRequest, IdbRequest, IdbTransactionMode, SubtleCrypto};

const DB: &str = "routedock";
const STORE: &str = "keys";
const NAME: &str = "browser";

type Js<T> = Result<T, JsValue>;

thread_local!(static KEY: std::cell::RefCell<Option<CryptoKeyPair>> = const { std::cell::RefCell::new(None) });

fn subtle() -> Js<SubtleCrypto> {
    Ok(web_sys::window().ok_or(JsValue::NULL)?.crypto()?.subtle())
}

fn options(all: &[(&str, JsValue)]) -> Object {
    let o = Object::new();
    for (k, v) in all {
        let _ = Reflect::set(&o, &(*k).into(), v);
    }
    o
}

/// What `asked` comes to.
async fn done(asked: &IdbRequest) -> Js<JsValue> {
    let promise = Promise::new(&mut |yes, no| {
        let from = asked.clone();
        let ok = Closure::once_into_js(move || {
            let _ = yes.call1(&JsValue::NULL, &from.result().unwrap_or(JsValue::NULL));
        });
        asked.set_onsuccess(Some(ok.unchecked_ref()));
        asked.set_onerror(Some(&no));
    });
    JsFuture::from(promise).await
}

async fn shelf() -> Js<IdbDatabase> {
    let all = web_sys::window().ok_or(JsValue::NULL)?.indexed_db()?.ok_or(JsValue::NULL)?;
    let open: IdbOpenDbRequest = all.open_with_u32(DB, 1)?;
    let new = open.clone();
    let made = Closure::once_into_js(move || {
        if let Some(db) = new.result().ok().and_then(|r| r.dyn_into::<IdbDatabase>().ok()) {
            let _ = db.create_object_store(STORE);
        }
    });
    open.set_onupgradeneeded(Some(made.unchecked_ref()));
    done(&open).await?.dyn_into()
}

async fn kept(db: &IdbDatabase) -> Js<Option<CryptoKeyPair>> {
    let found = done(&db.transaction_with_str(STORE)?.object_store(STORE)?.get(&NAME.into())?).await?;
    // (a plain object with the two keys)
    Ok((!found.is_undefined()).then(|| found.unchecked_into()))
}

async fn make() -> Js<CryptoKeyPair> {
    let kind = options(&[("name", "ECDSA".into()), ("namedCurve", "P-256".into())]);
    let uses = Array::of2(&"sign".into(), &"verify".into());
    Ok(JsFuture::from(subtle()?.generate_key_with_object(&kind, false, &uses)?).await?.unchecked_into())
}

async fn key() -> Js<CryptoKeyPair> {
    if let Some(key) = KEY.with(|k| k.borrow().clone()) {
        return Ok(key);
    }
    let of_browser = async {
        let db = shelf().await?;
        if let Some(key) = kept(&db).await? {
            return Ok(key);
        }
        let new = make().await?;
        let store = db.transaction_with_str_and_mode(STORE, IdbTransactionMode::Readwrite)?.object_store(STORE)?;
        // (refused where another tab was quicker: that one's is taken)
        let _ = done(&store.add_with_key(&new, &NAME.into())?).await;
        kept(&db).await?.ok_or(JsValue::NULL)
    };
    // (one that keeps nothing has a key for as long as the page is open)
    let key: CryptoKeyPair = match of_browser.await {
        Ok(key) => key,
        Err::<_, JsValue>(_) => make().await?,
    };
    KEY.with(|k| *k.borrow_mut() = Some(key.clone()));
    Ok(key)
}

fn part(key: &CryptoKeyPair, which: &str) -> Js<CryptoKey> {
    Ok(Reflect::get(key, &which.into())?.unchecked_into())
}

fn b64(buffer: &JsValue) -> String {
    let all: String = Uint8Array::new(buffer).to_vec().iter().map(|b| char::from(*b)).collect();
    web_sys::window().and_then(|w| w.btoa(&all).ok()).unwrap_or_default()
}

async fn signed(nonce: &str) -> Js<(String, String)> {
    let (key, subtle) = (key().await?, subtle()?);
    let origin = web_sys::window().ok_or(JsValue::NULL)?.location().origin()?;
    // (as core/src/webkey.rs `words`)
    let words = format!("routedock browser key 1\n{nonce}\n{origin}");
    let kind = options(&[("name", "ECDSA".into()), ("hash", "SHA-256".into())]);
    let made = subtle.sign_with_object_and_u8_array(&kind, &part(&key, "privateKey")?, words.as_bytes())?;
    let public = JsFuture::from(subtle.export_key("raw", &part(&key, "publicKey")?)?).await?;
    Ok((b64(&public), b64(&JsFuture::from(made).await?)))
}

/// `hello` with this browser's key and its signature over `nonce` (as it was where there can be none).
pub async fn sign(mut hello: Value, nonce: &str) -> Value {
    if let Ok((key, proof)) = signed(nonce).await {
        (hello["key"], hello["proof"]) = (json!(key), json!(proof));
    }
    hello
}

/// What the browser says of the device, where it does (Chromium's, over HTTPS): its system's version, model, processor.
pub async fn device() -> Value {
    let asked = async {
        let nav = web_sys::window().ok_or(JsValue::NULL)?.navigator();
        let data = Reflect::get(&nav, &"userAgentData".into())?;
        let ask: js_sys::Function = Reflect::get(&data, &"getHighEntropyValues".into())?.dyn_into()?;
        let what = Array::of4(&"platformVersion".into(), &"model".into(), &"architecture".into(), &"bitness".into());
        let told = JsFuture::from(ask.call1(&data, &what)?.dyn_into::<Promise>()?).await?;
        let text = |k: &str| Reflect::get(&told, &k.into()).ok().and_then(|v| v.as_string()).unwrap_or_default();
        let (name, version) = (text("platform"), text("platformVersion"));
        let system = match version.split('.').next().and_then(|v| v.parse::<u32>().ok()) {
            // (Windows counts its API's versions there)
            Some(13..) if name == "Windows" => "Windows 11".into(),
            Some(1..) if name == "Windows" => "Windows 10".into(),
            _ => format!("{name} {version}"),
        };
        let cpu = [text("architecture"), text("bitness")].join(" ");
        Ok::<_, JsValue>(json!({"system": system.trim(), "model": text("model"), "cpu": cpu.trim()}))
    };
    asked.await.unwrap_or_default()
}

fn unb64u(s: &str) -> Uint8Array {
    let text = s.replace('-', "+").replace('_', "/");
    let bytes = web_sys::window().and_then(|w| w.atob(&text).ok()).unwrap_or_default();
    Uint8Array::from(&bytes.chars().map(|c| c as u8).collect::<Vec<_>>()[..])
}

fn b64u(buffer: &JsValue) -> String {
    b64(buffer).replace('+', "-").replace('/', "_").trim_end_matches('=').into()
}

/// "web_key_do" (core/src/webauthn.rs): a passkey is made, or signs. What to answer; nothing in it when the user, or
/// the browser, would not.
pub async fn passkey(v: &Value) -> Value {
    let make = v["make"] == json!(true);
    let text = |k: &str| v[k].as_str().unwrap_or("").to_string();
    let run = async {
        let known = Array::new();
        for id in v["keys"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            known.push(&options(&[("type", "public-key".into()), ("id", unb64u(id).into())]));
        }
        let mut ask = vec![("challenge", unb64u(&text("challenge")).into()), ("timeout", 120_000.into())];
        if make {
            let kinds = Array::new();
            for alg in [-7, -257] {
                kinds.push(&options(&[("type", "public-key".into()), ("alg", alg.into())]));
            }
            let id = Uint8Array::from(text("account").as_bytes());
            let user = options(&[
                ("id", id.into()),
                ("name", text("user").as_str().into()),
                ("displayName", text("user").as_str().into()),
            ]);
            // (kept on the device with whose it is: signing in then asks for no name)
            let how = options(&[
                ("residentKey", "required".into()),
                ("requireResidentKey", true.into()),
                ("userVerification", "required".into()),
            ]);
            ask.extend([
                ("rp", options(&[("id", text("site").as_str().into()), ("name", "RouteDock".into())]).into()),
                ("user", user.into()),
                ("pubKeyCredParams", kinds.into()),
                ("authenticatorSelection", how.into()),
                ("excludeCredentials", known.into()),
                ("attestation", "none".into()),
            ]);
        } else {
            ask.extend([
                ("rpId", text("site").as_str().into()),
                ("allowCredentials", known.into()),
                ("userVerification", "required".into()),
            ]);
        }
        let nav = web_sys::window().ok_or(JsValue::NULL)?.navigator();
        let all = Reflect::get(&nav, &"credentials".into())?;
        let call: js_sys::Function = Reflect::get(&all, &if make { "create" } else { "get" }.into())?.dyn_into()?;
        let asked = call.call1(&all, &options(&[("publicKey", options(&ask).into())]))?;
        let made = JsFuture::from(asked.dyn_into::<Promise>()?).await?;
        let said = Reflect::get(&made, &"response".into())?;
        let part = |k: &str| Reflect::get(&said, &k.into()).map(|p| b64u(&p));
        if make {
            let read: js_sys::Function = Reflect::get(&said, &"getAuthenticatorData".into())?.dyn_into()?;
            let auth = b64u(&read.call0(&said)?);
            return Ok(json!({"cmd": "web_key_made", "client": part("clientDataJSON")?, "auth": auth}));
        }
        let id = b64u(&Reflect::get(&made, &"rawId".into())?);
        Ok::<_, JsValue>(json!({"cmd": "web_key_proof", "id": id, "client": part("clientDataJSON")?,
            "auth": part("authenticatorData")?, "sig": part("signature")?}))
    };
    run.await.unwrap_or_else(|_| json!({"cmd": if make { "web_key_made" } else { "web_key_proof" }}))
}
