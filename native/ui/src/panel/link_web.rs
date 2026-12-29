//! The browser's line to the core (app/src/controller/webapp.rs): a WebSocket beside the page, one JSON object a
//! message. A phone drops it whenever the page is out of sight, so it comes back by itself, and shows the core what
//! this tab was given when it signed in.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

use gpui::{App, AsyncApp, Global};
use serde_json::{Value, json};
use wasm_bindgen::{JsCast as _, prelude::Closure};
use web_sys::{Event, MessageEvent, StorageEvent, WebSocket};
use web_time::Instant;

use routedock_core::wipe::{Message, Wiped};

use crate::{webown::Own, websign::Sign};

pub const ENV: &str = "ROUTEDOCK_IPC";
/// (a tab's own, gone with it)
const SESSION: &str = "routedock-session";
const STEP: &str = "routedock-step";
/// (the browser's, for all its tabs)
const OWN: &str = "routedock-own";
/// the core is told at most this often that somebody is here
const TOUCH: Duration = Duration::from_secs(20);
/// the core says something at least each 25 seconds: past this the line is dead, though nobody closed it (a phone that
/// slept, another network)
const SILENCE: Duration = Duration::from_secs(60);
/// the page is looked at again: past this without a word (the core says one each 25) the line is taken for dead, once
/// what was held back meanwhile had a moment to arrive
const STALE: Duration = Duration::from_secs(30);
const MOMENT: Duration = Duration::from_secs(1);
/// how long the page itself is waited for (a line that swallows everything never answers)
const LOOK: Duration = Duration::from_secs(10);

/// Whether the core is there: drawn by `web.rs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Online {
    Yes,
    No,
}

impl Global for Online {}

#[derive(Clone)]
pub struct Sender(async_channel::Sender<Message>);

impl Sender {
    pub fn send(&self, v: &Value) {
        let _ = self.0.try_send(v.clone().into());
    }
}

struct Here {
    core: Sender,
    told: Instant,
}

impl Global for Here {}

/// A key, a press or a finger: the core's own time to sign out starts anew.
pub fn touch(cx: &mut App) {
    if let Some(here) = cx.try_global::<Here>().filter(|h| h.told.elapsed() >= TOUCH) {
        let core = here.core.clone();
        core.send(&json!({"cmd": "web_touch"}));
        cx.set_global(Here { core, told: Instant::now() });
    }
}

pub fn connect(cx: &mut App) -> (Sender, async_channel::Receiver<Message>) {
    let (to_core, commands) = async_channel::unbounded();
    let (to_app, events) = async_channel::unbounded();
    let core = Sender(to_core);
    cx.set_global(Here { core: core.clone(), told: Instant::now() });
    cx.set_global(Online::Yes);
    let own = Rc::new(RefCell::new(Own::read(&owned())));
    follow_tabs(own.clone(), core.clone(), to_app.clone());
    let back = watch_page();
    cx.spawn(async move |cx| {
        let (mut wait, mut build) = (1, None);
        loop {
            let began = Instant::now();
            let opened = talk(&commands, &to_app, &own, &back, &mut build, cx).await;
            if to_app.is_closed() {
                break;
            }
            cx.update(|cx| cx.set_global(Online::No));
            if !opened && elsewhere(cx).await {
                return reload();
            }
            wait = if began.elapsed() > Duration::from_secs(10) { 1 } else { (wait * 2).min(15) };
            if rest(&back, Duration::from_secs(wait), cx).await {
                wait = 1;
            }
            // (what was pressed meanwhile was pressed on an old picture)
            while commands.try_recv().is_ok() {}
        }
    })
    .detach();
    (core, events)
}

fn listen<E: wasm_bindgen::convert::FromWasmAbi + 'static>(
    to: &web_sys::EventTarget,
    event: &str,
    then: impl FnMut(E) + 'static,
) {
    let then = Closure::<dyn FnMut(E)>::new(then);
    let _ = to.add_event_listener_with_callback(event, then.as_ref().unchecked_ref());
    // (as long as the page)
    then.forget();
}

/// Says when the page is in sight again, or the network is back: a hidden page's timers hardly run.
fn watch_page() -> async_channel::Receiver<()> {
    let (tx, back) = async_channel::bounded(1);
    let Some(w) = web_sys::window() else { return back };
    let Some(page) = w.document() else { return back };
    for event in ["online", "pageshow"] {
        let tx = tx.clone();
        listen(&w, event, move |_: Event| {
            let _ = tx.try_send(());
        });
    }
    listen(&page.clone(), "visibilitychange", move |_: Event| {
        if !page.hidden() {
            let _ = tx.try_send(());
        }
    });
    back
}

/// What another tab of this browser chose is taken here too (the browser tells every tab but the one that wrote it).
fn follow_tabs(own: Rc<RefCell<Own>>, core: Sender, to_app: async_channel::Sender<Message>) {
    let Some(w) = web_sys::window() else { return };
    listen(&w, "storage", move |e: StorageEvent| {
        if e.key().is_some_and(|k| k != OWN) {
            return;
        }
        let done = own.borrow_mut().again(&owned());
        done.send.iter().for_each(|v| core.send(v));
        for v in done.show {
            let _ = to_app.try_send(v.into());
        }
    });
}

/// Waits for `time`, or until the page is `back`: whether it was that.
async fn rest(back: &async_channel::Receiver<()>, time: Duration, cx: &mut AsyncApp) -> bool {
    let (tx, first) = async_channel::bounded(2);
    let (late, back) = (tx.clone(), back.clone());
    let _back = cx.spawn(async move |_| {
        if back.recv().await.is_ok() {
            let _ = tx.try_send(true);
        }
    });
    let _late = cx.spawn(async move |cx| {
        cx.background_executor().timer(time).await;
        let _ = late.try_send(false);
    });
    first.recv().await.unwrap_or(false)
}

enum News {
    Open,
    Text(String),
    Closed,
}

fn reload() {
    if let Some(w) = web_sys::window() {
        let _ = w.location().reload();
    }
}

/// Whether the page is no longer the app: the web app was stopped, or has another address.
async fn elsewhere(cx: &mut AsyncApp) -> bool {
    let Some(asked) = web_sys::window().map(|w| w.fetch_with_str("./")) else { return false };
    let (tx, status) = async_channel::bounded(2);
    let late = tx.clone();
    let _ask = cx.spawn(async move |_| {
        let answer = wasm_bindgen_futures::JsFuture::from(asked).await.ok();
        let _ = tx.try_send(answer.and_then(|a| a.dyn_into::<web_sys::Response>().ok()).map(|a| a.status()));
    });
    let _wait = cx.spawn(async move |cx| {
        cx.background_executor().timer(LOOK).await;
        let _ = late.try_send(None);
    });
    matches!(status.recv().await, Ok(Some(404 | 503)))
}

fn say(to: &WebSocket, v: Value) {
    let _ = to.send_with_str(&Wiped::of(format_args!("{}", *Message::from(v))));
}

/// One connection, until it closes. Whether it opened at all. `build`: the page's, as the core told it first.
async fn talk(
    commands: &async_channel::Receiver<Message>,
    to_app: &async_channel::Sender<Message>,
    own: &Rc<RefCell<Own>>,
    back: &async_channel::Receiver<()>,
    build: &mut Option<String>,
    cx: &mut AsyncApp,
) -> bool {
    let Some(url) = address() else { return false };
    let Ok(socket) = WebSocket::new(&url) else { return false };
    let (tx, news) = async_channel::unbounded();
    let (opened, closed, silent) = (tx.clone(), tx.clone(), tx.clone());
    let heard = Rc::new(Cell::new(Instant::now()));
    let (last, back) = (heard.clone(), back.clone());
    let _watch = cx.spawn(async move |cx| {
        while last.get().elapsed() < SILENCE {
            if rest(&back, SILENCE / 4, cx).await && last.get().elapsed() > STALE {
                cx.background_executor().timer(MOMENT).await;
                if last.get().elapsed() > STALE {
                    break;
                }
            }
        }
        let _ = silent.try_send(News::Closed);
    });
    let on_open = Closure::<dyn FnMut()>::new(move || {
        let _ = opened.try_send(News::Open);
    });
    let on_text = Closure::<dyn FnMut(MessageEvent)>::new(move |e: MessageEvent| {
        if let Some(text) = e.data().as_string() {
            let _ = tx.try_send(News::Text(text));
        }
    });
    let on_close = Closure::<dyn FnMut()>::new(move || {
        let _ = closed.try_send(News::Closed);
    });
    socket.set_onopen(Some(on_open.as_ref().unchecked_ref()));
    socket.set_onmessage(Some(on_text.as_ref().unchecked_ref()));
    socket.set_onclose(Some(on_close.as_ref().unchecked_ref()));
    let out = socket.clone();
    let commands = commands.clone();
    let mut sending = None;
    let sign = Rc::new(RefCell::new(Sign::default()));
    while let Ok(n) = news.recv().await {
        heard.set(Instant::now());
        match n {
            // (the core speaks first: what to sign)
            News::Open => {}
            News::Text(text) => {
                let Ok(mut v) = serde_json::from_str::<Value>(&Wiped::from(text)) else { continue };
                match v["ev"].as_str().unwrap_or("") {
                    "web_session" => keep(SESSION, v["session"].as_str().unwrap_or("")),
                    // (what it is in the middle of, to go on with after the line broke)
                    "web_step" => keep(STEP, v["step"].as_str().unwrap_or("")),
                    "web_ping" => {}
                    ev if Sign::mine(ev) => {
                        // (it takes a phone a second: what the screen shows meanwhile is drawn first)
                        cx.background_executor().timer(Duration::from_millis(60)).await;
                        if let Some(answer) = sign.borrow_mut().heard(&v) {
                            let _ = out.send_with_str(&answer.to_string());
                        }
                    }
                    // (it waits for the user, and the line goes on meanwhile)
                    "web_key_do" => {
                        let out = out.clone();
                        cx.spawn(async move |_| {
                            let answer = crate::webkey::passkey(&v).await;
                            let _ = out.send_with_str(&answer.to_string());
                        })
                        .detach();
                    }
                    "web_nonce" => {
                        let device = crate::webkey::device().await;
                        let hello =
                            json!({"cmd": "hello", "session": kept(SESSION), "step": kept(STEP), "device": device});
                        let hello = own.borrow().ask(hello);
                        let hello = crate::webkey::sign(hello, v["nonce"].as_str().unwrap_or("")).await;
                        say(&out, hello);
                        let (out, commands, own, to_app) = (out.clone(), commands.clone(), own.clone(), to_app.clone());
                        let sign = sign.clone();
                        sending = Some(cx.spawn(async move |_| {
                            while let Ok(v) = commands.recv().await {
                                let done = own.borrow_mut().take(&v);
                                if done.keep {
                                    keep_own(&own.borrow().kept());
                                }
                                for v in done.show {
                                    let _ = to_app.try_send(v.into());
                                }
                                for v in done.send.into_iter().filter_map(|v| sign.borrow_mut().out(v)) {
                                    say(&out, v);
                                }
                            }
                        }));
                    }
                    // (the page says itself why it is closed)
                    "web_closed" => {
                        reload();
                        return true;
                    }
                    ev => {
                        // (RouteDock was updated: this page is the old one's)
                        if let Some(now) = v["web"]["build"].as_str()
                            && build.get_or_insert_with(|| now.into()) != now
                        {
                            reload();
                            return true;
                        }
                        if ev == "hello" {
                            cx.update(|cx| cx.set_global(Online::Yes));
                        }
                        own.borrow_mut().dress(&mut v);
                        // (its texts first: the app would be in English until they come)
                        if let Some(code) = v["language"].as_str() {
                            crate::weblang::ready(code).await;
                        }
                        let _ = to_app.try_send(v.into());
                    }
                }
            }
            News::Closed => break,
        }
    }
    let opened = sending.is_some();
    drop(sending);
    socket.set_onopen(None);
    socket.set_onmessage(None);
    socket.set_onclose(None);
    let _ = socket.close();
    opened
}

/// "ws" beside the page: under its secret path.
fn address() -> Option<String> {
    let at = web_sys::window()?.location();
    let scheme = if at.protocol().ok()? == "https:" { "wss" } else { "ws" };
    let path = at.pathname().ok()?;
    let folder = path.rsplit_once('/').map_or("", |(folder, _)| folder);
    Some(format!("{scheme}://{}{folder}/ws", at.host().ok()?))
}

fn shelf() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

fn owned() -> String {
    shelf().and_then(|s| s.get_item(OWN).ok()?).unwrap_or_default()
}

fn keep_own(own: &str) {
    let _ = shelf().map(|s| s.set_item(OWN, own));
}

fn store() -> Option<web_sys::Storage> {
    web_sys::window()?.session_storage().ok()?
}

fn kept(name: &str) -> String {
    store().and_then(|s| s.get_item(name).ok()?).unwrap_or_default()
}

fn keep(name: &str, token: &str) {
    if let Some(s) = store() {
        let _ = if token.is_empty() { s.remove_item(name) } else { s.set_item(name, token) };
    }
}
