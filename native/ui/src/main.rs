//! routedock-ui: the RouteDock window, or the tray's status panel. Started by routedock (the tray and the core).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// the design tokens and component options are a full set; the pages do not use all of them
#![allow(dead_code)]
#![cfg_attr(target_family = "wasm", allow(unused_imports))]

/// The keys of a shortcut with the system's own modifier: Cmd on macOS, Ctrl elsewhere.
macro_rules! secondary {
    ($key:literal) => {
        if crate::mac() { concat!("cmd-", $key) } else { concat!("ctrl-", $key) }
    };
}

/// in a browser: what only the PC can do is not offered
pub const WEB: bool = cfg!(target_family = "wasm");

/// The keyboard is a Mac's. (in a browser: of the device it is on)
pub fn mac() -> bool {
    #[cfg(target_family = "wasm")]
    return web::mac();
    #[cfg(not(target_family = "wasm"))]
    cfg!(target_os = "macos")
}

mod app_view;
#[cfg(not(target_family = "wasm"))]
mod ask;
mod asks;
mod assets;
mod canvas;
mod colorpick;
mod curve;
mod form;
mod gamut;
mod layout;
mod lock;
mod myaccount;
#[cfg(not(target_family = "wasm"))]
mod notice;
mod pages;
#[cfg(not(target_family = "wasm"))]
mod panel;
mod progress_geom;
mod ripple_geom;
mod text_edit;
#[cfg(test)]
mod texts;
mod theme;
mod typing;
mod ui;
mod win;
mod work;

/// the window in a browser (docs/design/web-app.md)
#[cfg(target_family = "wasm")]
mod web;
#[cfg(target_family = "wasm")]
mod webfonts;
#[cfg(target_family = "wasm")]
mod webkey;
#[cfg(target_family = "wasm")]
mod weblang;
#[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
mod webown;
#[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
mod websign;
#[cfg(target_family = "wasm")]
mod panel {
    #[path = "link_web.rs"]
    pub mod link;
    pub mod state;
}
use gpui::{App, KeyBinding, actions};
#[cfg(not(target_family = "wasm"))]
use gpui::{AppContext, Bounds, TaskExt as _, TitlebarOptions, WindowBounds, WindowOptions, point, px, size};
#[cfg(not(target_family = "wasm"))]
use gpui_platform::application;

actions!(routedock, [FocusNext, FocusPrev, Find, SaveNow, Quit, CloseWindow]);

/// Alt+1 … Alt+9: a page, by its place in the navigation.
#[derive(Clone, PartialEq, Debug, gpui::Action)]
#[action(namespace = routedock, no_json)]
pub struct GoTo(pub usize);

/// A setting for trying the window out, which only debug builds listen to.
pub fn debug_env(name: &str) -> Option<String> {
    if cfg!(debug_assertions) { std::env::var(name).ok() } else { None }
}

/// The keys that work on every page.
fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("tab", FocusNext, None),
        KeyBinding::new("shift-tab", FocusPrev, None),
        KeyBinding::new(secondary!("f"), Find, None),
        KeyBinding::new(secondary!("s"), SaveNow, None),
        KeyBinding::new(secondary!("q"), Quit, None),
    ]);
    let pages = ["alt-1", "alt-2", "alt-3", "alt-4", "alt-5", "alt-6", "alt-7", "alt-8", "alt-9"];
    cx.bind_keys(pages.iter().enumerate().map(|(i, key)| KeyBinding::new(key, GoTo(i + 1), None)));
}

#[cfg(target_family = "wasm")]
fn main() {
    web::run();
}

#[cfg(not(target_family = "wasm"))]
fn main() {
    if std::env::args().nth(1).is_some_and(|a| routedock_core::cli::is_help(&a)) {
        return routedock_core::cli::show_help(&routedock_core::cli::WINDOW);
    }
    if !cfg!(debug_assertions) && std::env::var_os(panel::link::ENV).is_none() {
        // (the tray starts it, and tells it where the core is)
        eprintln!("the window is started by RouteDock");
        std::process::exit(2);
    }
    application().with_assets(assets::Assets).run(|cx: &mut App| {
        let theme = theme::Theme::build(theme::ThemeSettings::default(), cx.window_appearance());
        cx.set_global(theme);
        theme::look::load_fonts(cx);
        bind_keys(cx);
        cx.on_action(|_: &Quit, cx| {
            win::WindowLook::moved(true, cx);
            cx.quit()
        });
        ui::text_field::bind_keys(cx);
        ui::text_area::bind_keys(cx);
        pages::canvas::bind_keys(cx);
        ui::menu::bind_keys(cx);

        // started by the tray as its status panel (ROUTEDOCK_PANEL="x y")
        if panel::place::anchor().is_some() {
            panel::open(cx);
            return;
        }

        // started for a desktop shortcut while the app is locked (ROUTEDOCK_ASK)
        if ask::wanted() {
            ask::open(cx);
            return;
        }

        // started when a browser of the web app asks for something (ROUTEDOCK_NOTICE)
        if notice::wanted() {
            notice::open(cx);
            return;
        }

        // ROUTEDOCK_PROTO_SIZE=WxH opens at that size (to try the size classes)
        let asked = debug_env("ROUTEDOCK_PROTO_SIZE");
        // (then where it was last time does not count)
        let place = asked.is_none();
        let (w, h) = asked
            .and_then(|s| s.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?))))
            .unwrap_or((1100.0, 760.0));
        let bounds = Bounds::centered(None, size(px(w), px(h)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("RouteDock".into()),
                appears_transparent: true,
                // (macOS: its buttons in the middle of our bar's height)
                traffic_light_position: Some(point(px(18.), px(17.))),
            }),
            window_min_size: Some(size(px(360.), px(480.))),
            // (Linux: the bar and the edges are ours, `ui::title`)
            window_decorations: Some(gpui::WindowDecorations::Client),
            app_id: Some("routedock".into()),
            ..Default::default()
        };
        cx.open_window(options, move |window, cx| {
            win::WindowLook::init(window, place, cx);
            let view = cx.new(|cx| app_view::AppView::new(window, cx));
            let app = view.downgrade();
            window.on_window_should_close(cx, move |_, cx| {
                if let Some(app) = app.upgrade() {
                    app.update(cx, |app, cx| app.closing(cx));
                }
                true
            });
            view
        })
        .detach_and_log_err(cx);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        cx.activate(true);
    });
}
