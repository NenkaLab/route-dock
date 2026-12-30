//! Where on the canvas the view is (`canvas::chunk`): the coordinates of its middle at the top right, a dialog to go
//! to others, and the border the view stays inside.

use std::collections::HashMap;

use gpui::{
    AppContext, ClickEvent, ClipboardItem, Context, Entity, Focusable, IntoElement, ParentElement, Role, Styled,
    Subscription, Window, div, prelude::*, px,
};
use routedock_core::i18n::tr;

use super::CanvasPage;
use crate::{
    canvas::{chunk, geom::P, notes::MAP_H},
    theme::{ColorRoles, color::Custom, typescale},
    ui::{
        IconButton, StyledExt, TextField,
        dialog::Dialog,
        focus_ring, motion,
        ripple::{self, Ripple, RippleExt},
        text_field::TextChanged,
    },
};

/// The widest the coordinates get: what is at the top left leaves this free.
const WIDTH: f32 = 208.0;
/// the widest the zone's name beside them gets
pub(super) const ZONE: f32 = 180.0;
/// A canvas at least this wide has the two beside each other.
const BESIDE: f32 = 640.0;
const HEIGHT: f32 = 32.0;

pub(super) struct Going {
    field: Entity<TextField>,
    _typed: Subscription,
    closing: bool,
}

impl CanvasPage {
    /// the middle of the view (world)
    pub(super) fn middle(&self) -> P {
        let (w, h) = self.size();
        self.view.to_world((w / 2.0, h / 2.0))
    }

    /// Its middle stays on the canvas, however the view was moved.
    pub(super) fn hold_view(&mut self) {
        let at = self.middle();
        let to = chunk::inside(at);
        if to != at {
            self.aim(to);
        }
    }

    /// What the top right takes of the canvas's width.
    pub(super) fn place_width(&self) -> f32 {
        WIDTH + if self.size().0 >= BESIDE { ZONE + 8.0 } else { 0.0 }
    }

    pub(super) fn place_pill(
        &self,
        c: &ColorRoles,
        tints: &HashMap<u32, Custom>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let (c, name) = (*c, chunk::name(self.middle()));
        let id = "canvas-place".into();
        let press = ripple::state(&id, window, cx);
        let ripple = Ripple::new(&id, &press, c.on_surface_variant, cx).radius(px(HEIGHT / 2.0));
        let top = if self.notes.minimap && self.map().is_some() { 56.0 + MAP_H + 8.0 } else { 12.0 };
        let pill = div()
            .id(id)
            .debug_selector(|| "canvas-place".into())
            .role(Role::Button)
            .aria_label(format!("{}: {name}", tr("Coordinates")))
            .aria_description(tr("Go to coordinates"))
            .focusable()
            .tab_stop(true)
            .focus_visible(move |s| s.shadow(focus_ring(&c, c.surface_container_lowest)))
            .relative()
            .h(px(HEIGHT))
            .px(px(12.))
            .flex()
            .items_center()
            .rounded_full()
            .bg(c.surface_container_high)
            .cursor_pointer()
            .type_style(typescale::LABEL_MEDIUM)
            .figures()
            .whitespace_nowrap()
            .text_color(c.on_surface_variant)
            .on_click(cx.listener(|t, _: &ClickEvent, window, cx| t.ask_place(window, cx)))
            .child(name);
        div()
            .absolute()
            .top(px(top))
            .right(px(16.))
            .flex()
            .gap(px(8.))
            .map(|d| if self.size().0 >= BESIDE { d.flex_row_reverse() } else { d.flex_col().items_end() })
            .child(div().occlude().child(ripple::track(pill, press).ripple(ripple)))
            .children(self.zone_here(&c, tints))
    }

    /// Whether a dialog is over the canvas.
    pub(super) fn asks(&self) -> bool {
        self.going.is_some() || self.rename.is_some() || self.picking.is_some() || self.atlas.is_some()
    }

    fn ask_place(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = chunk::name(self.middle());
        let field = cx.new(|cx| {
            let mut f = TextField::new(tr("Coordinates"), cx).supporting(tr("Example: 3 -2 or 3 -2 4.5 -7"));
            f.set_text(&now, cx);
            f.pick_all();
            f
        });
        let _typed = cx.subscribe(&field, |_, _, _: &TextChanged, cx| cx.notify());
        let focus = field.read(cx).focus_handle(cx);
        self.take_keys(focus, window, cx);
        self.going = Some(Going { field, _typed, closing: false });
        cx.notify();
    }

    fn close_place(&mut self, go: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(g) = self.going.as_mut().filter(|g| !g.closing) else { return };
        if go {
            let Some(at) = chunk::typed(g.field.read(cx).text()) else { return };
            g.closing = true;
            self.follow_none();
            self.aim(at);
        }
        if let Some(g) = &mut self.going {
            g.closing = true;
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(motion::EXIT).await;
            let _ = this.update(cx, |p, cx| {
                if p.going.as_ref().is_some_and(|g| g.closing) {
                    p.going = None;
                    cx.notify();
                }
            });
        })
        .detach();
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// (Enter goes, Escape closes)
    pub(super) fn place_dialog(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let g = self.going.as_ref()?;
        let text = g.field.read(cx).text().to_string();
        let page = cx.entity().downgrade();
        let done = move |go: bool| {
            let page = page.clone();
            move |_: &ClickEvent, window: &mut Window, cx: &mut gpui::App| {
                let _ = page.update(cx, |p, cx| p.close_place(go, window, cx));
            }
        };
        let ready = chunk::typed(&text).is_some();
        let copy = IconButton::new("place-copy", "content_copy", tr("Copy"))
            .on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(text.clone())));
        Some(
            div()
                .absolute()
                .inset_0()
                .on_key_down(cx.listener(|t, e: &gpui::KeyDownEvent, window, cx| match e.keystroke.key.as_str() {
                    "enter" if t.going.as_ref().is_some_and(|g| g.field.read(cx).is_focused(window)) => {
                        t.close_place(true, window, cx)
                    }
                    "escape" => t.close_place(false, window, cx),
                    _ => {}
                }))
                .child(
                    Dialog::new("canvas-go", tr("Go to coordinates"))
                        .child(
                            div()
                                .w(px(320.))
                                .flex()
                                .items_start()
                                .gap(px(8.))
                                .child(div().flex_1().min_w(px(0.)).child(g.field.clone()))
                                .child(div().pt(px(8.)).child(copy)),
                        )
                        .action(tr("Cancel"), done(false))
                        .action(tr("Go"), done(true))
                        .ready(ready)
                        .on_dismiss(done(false))
                        .shown(!g.closing),
                ),
        )
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Modifiers, TestAppContext, size};

    use super::*;
    use crate::{canvas::chunk::BORDER, theme::Theme};

    #[gpui::test]
    fn the_view_goes_where_it_is_told_and_stops_at_the_border(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let t = Theme::build(Default::default(), cx.window_appearance());
            cx.set_global(t);
            cx.set_reduce_motion(true);
            crate::ui::text_field::bind_keys(cx);
            super::super::bind_keys(cx);
        });
        let (page, cx) = cx.add_window_view(|_, cx| CanvasPage::new(cx));
        cx.simulate_resize(size(px(800.), px(700.)));
        cx.run_until_parked();
        let near = |a: P, b: P| (a.0 - b.0).abs() < 0.2 && (a.1 - b.1).abs() < 0.2;
        let go = |cx: &mut gpui::VisualTestContext, to: &str| {
            let at = cx.debug_bounds("canvas-place").expect("shown").center();
            cx.simulate_click(at, Modifiers::default());
            cx.simulate_input(to);
            cx.simulate_keystrokes("enter");
            cx.run_until_parked();
        };
        go(cx, "3 -2 4.5 -7");
        page.read_with(cx, |p, _| {
            assert!(near(p.middle(), (1260.0, -936.0)), "{:?}", p.middle());
            assert!(p.going.as_ref().is_some_and(|g| g.closing));
        });
        cx.executor().advance_clock(motion::EXIT * 2);
        cx.run_until_parked();
        // (what is no place leaves it open)
        go(cx, "3");
        page.read_with(cx, |p, _| assert!(p.going.as_ref().is_some_and(|g| !g.closing)));
        cx.simulate_keystrokes("escape");
        cx.executor().advance_clock(motion::EXIT * 2);
        cx.run_until_parked();
        page.update(cx, |p, cx| {
            assert!(p.going.is_none() && near(p.middle(), (1260.0, -936.0)));
            p.aim((BORDER * 3.0, 50.0));
            cx.notify();
        });
        cx.run_until_parked();
        page.read_with(cx, |p, _| assert!(near(p.middle(), (BORDER, 50.0)), "{:?}", p.middle()));
    }
}
