//! The window in a browser (docs/design/web-app.md): the same `AppView`, and what only a page needs around it.

use std::rc::Rc;

use gpui::{
    App, AppContext, Context, DispatchPhase, Entity, InteractiveElement, IntoElement, MouseMoveEvent, ParentElement,
    PlatformInput, Render, Role, ScrollEvent, ScrollSource, Styled, TaskExt as _, Window, WindowOptions, canvas, div,
    point, prelude::*, px,
};
use wasm_bindgen::JsCast as _;

use gpui_platform_web::{CanvasFontFallback, WebBackendPreference, WebPlatform};
use routedock_core::i18n::tr;

use crate::{
    app_view::AppView,
    panel::link::{self, Online},
    theme::{self, Theme, look, typescale},
    ui::{self, StyledExt},
};

/// Whether the browser is on a Mac (or an iPad, with a Mac's keyboard).
pub fn mac() -> bool {
    thread_local!(static MAC: bool = web_sys::window()
        .and_then(|w| w.navigator().platform().ok())
        .is_some_and(|p| ["Mac", "iP"].iter().any(|k| p.starts_with(k))));
    MAC.with(|m| *m)
}

/// Has GPUI write its hidden `<textarea>` again when letters of a secret are in it. Nothing else reaches that: it does
/// so after the end of a composition, and this one composed nothing.
pub fn hide_typed() {
    let Some(page) = web_sys::window().and_then(|w| w.document()) else { return };
    let Ok(Some(input)) = page.query_selector("textarea") else { return };
    let Ok(input) = input.dyn_into::<web_sys::HtmlTextAreaElement>() else { return };
    if input.value().chars().all(|c| c == ui::text_field::DOT) {
        return;
    }
    if let Ok(end) = web_sys::CompositionEvent::new("compositionend") {
        let _ = input.dispatch_event(&end);
    }
}

thread_local!(static FINGER: std::cell::Cell<(bool, bool)> = const { std::cell::Cell::new((false, false)) });

/// Whether the pointer was last a finger, and one is on the screen now: GPUI makes a mouse of it.
pub fn finger() -> (bool, bool) {
    FINGER.with(|f| f.get())
}

fn watch_fingers() {
    let Some(w) = web_sys::window() else { return };
    for (event, down) in [("pointerdown", true), ("pointermove", true), ("pointerup", false), ("pointercancel", false)]
    {
        let then =
            wasm_bindgen::prelude::Closure::<dyn FnMut(web_sys::PointerEvent)>::new(move |e: web_sys::PointerEvent| {
                // (index.html sends some of its own, as a mouse)
                if e.is_trusted() && e.is_primary() {
                    let touch = e.pointer_type() == "touch";
                    FINGER.with(|f| f.set((touch, touch && down)));
                }
            });
        let _ = w.add_event_listener_with_callback_and_bool(event, then.as_ref().unchecked_ref(), true);
        // (as long as the page)
        then.forget();
    }
}

struct WebRoot {
    app: Entity<AppView>,
    drawn: bool,
    bar: String,
}

/// The browser's own bars, and an installed page's, in the title bar's colour.
fn tint(colour: &str) {
    let Some(page) = web_sys::window().and_then(|w| w.document()) else { return };
    let Ok(marks) = page.query_selector_all("meta[name=theme-color]") else { return };
    for mark in (0..marks.length()).filter_map(|i| marks.item(i)?.dyn_into::<web_sys::Element>().ok()) {
        let _ = mark.set_attribute("content", colour);
    }
}

impl WebRoot {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let app = cx.new(|cx| AppView::new(window, cx));
        cx.observe_global::<Online>(|_, cx| cx.notify()).detach();
        cx.observe_keystrokes(|_, _, _, cx| link::touch(cx)).detach();
        Self { app, drawn: false, bar: String::new() }
    }
}

impl Render for WebRoot {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !std::mem::replace(&mut self.drawn, true) {
            // (read by the page: when the first frame was asked for)
            window.on_next_frame(|_, _| {
                let _ = web_sys::window().and_then(|w| w.performance()).map(|p| p.mark("routedock-first-frame"));
            });
        }
        let c = *Theme::colors(cx);
        let rgb = gpui::Rgba::from(c.surface);
        let [r, g, b] = [rgb.r, rgb.g, rgb.b].map(|v| (v * 255.).round() as u8);
        let bar = format!("#{r:02x}{g:02x}{b:02x}");
        if self.bar != bar {
            tint(&bar);
            self.bar = bar;
        }
        // (an installed page goes to the screen's edges: under a camera, and the line to swipe at the bottom)
        let edges = window.insets().safe_area;
        let offline = cx.try_global::<Online>() == Some(&Online::No);
        div()
            .id("web")
            .relative()
            .size_full()
            .bg(c.surface)
            .pt(edges.top)
            .pr(edges.right)
            .pb(edges.bottom)
            .pl(edges.left)
            .capture_any_mouse_down(|_, _, cx| link::touch(cx))
            .child(self.app.clone())
            .child(unlit())
            .when(offline, |d| {
                d.child(
                    div()
                        .id("offline")
                        .role(Role::Status)
                        .aria_label(tr("Connecting to RouteDock"))
                        .absolute()
                        .inset_0()
                        .occlude()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(px(24.))
                        .p(px(24.))
                        .bg(c.surface.opacity(0.92))
                        .text_color(c.on_surface)
                        .font_family(look::frame(window, cx))
                        .type_style(typescale::BODY_LARGE)
                        .child(ui::loading::LoadingIndicator::new("offline-wait", tr("Connecting to RouteDock")))
                        .child(tr("Connecting to RouteDock")),
                )
            })
    }
}

/// A finger that scrolls lights nothing under it: GPUI has the pointer where the finger was, also while the page
/// glides on after it.
fn unlit() -> impl IntoElement {
    canvas(
        |_, _, _| {},
        |_, _, window, _| {
            window.on_mouse_event(|e: &ScrollEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture && e.source == ScrollSource::Touch {
                    window.defer(cx, |window, cx| {
                        let away = MouseMoveEvent { position: point(px(-1.), px(-1.)), ..Default::default() };
                        window.dispatch_event(PlatformInput::MouseMove(away), cx);
                    });
                }
            });
        },
    )
    .absolute()
    .size_0()
}

pub fn run() {
    gpui_platform::web_init();
    let platform = WebPlatform::new_with_backend_and_font_fallback(
        false,
        WebBackendPreference::Auto,
        CanvasFontFallback::EmojiAndCjk,
    );
    gpui::Application::with_platform(Rc::new(platform)).with_assets(crate::assets::Assets).run(|cx: &mut App| {
        let theme = theme::Theme::build(theme::ThemeSettings::default(), cx.window_appearance());
        cx.set_global(theme);
        watch_fingers();
        crate::webfonts::load(cx);
        crate::bind_keys(cx);
        ui::text_field::bind_keys(cx);
        ui::text_area::bind_keys(cx);
        crate::pages::canvas::bind_keys(cx);
        ui::menu::bind_keys(cx);
        cx.spawn(async move |cx| {
            crate::weblang::first().await;
            cx.update(|cx| {
                cx.open_window(WindowOptions::default(), |window, cx| cx.new(|cx| WebRoot::new(window, cx)))
                    .detach_and_log_err(cx);
            });
        })
        .detach();
    });
}
