//! Das Ansichtsmenü der Spurliste: die Schalter Inserts und Sends (nur bei den Spalten) und
//! Master Spur. Es bleibt beim
//! Umschalten offen und schließt mit Escape, dem Knopf oder einem Klick daneben.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    Anchor, AnyElement, Bounds, InteractiveElement, MouseDownEvent, Pixels, anchored, deferred,
    point,
};

use super::*;
use crate::design::{CHECKBOX, FIELD_RADIUS, FONT_CHIP, INSERT_MENU_ITEM_H, INSERT_MENU_PAD_X};
use crate::song::list_header::{ITEM_INSERTS, ITEM_MASTER, ITEM_SENDS};

/// Breite des Menüs.
const MENU_W: f32 = 180.0;

/// Zustand des Menüs.
#[derive(Default)]
pub(super) struct ViewMenu {
    open: bool,
    /// Lage des Knopfs, beim Zeichnen gemessen.
    pub(super) button: Rc<Cell<Bounds<Pixels>>>,
}

impl SongPage {
    /// Ob das Ansichtsmenü offen ist. Die Shell blendet dann die Hinweise aus.
    pub(crate) fn view_menu_open(&self) -> bool {
        self.view_menu.open
    }

    /// Öffnet oder schließt das Menü (Knopf im Kopf der Spurliste).
    pub(crate) fn toggle_view_menu(&mut self, cx: &mut Context<Self>) {
        self.view_menu.open = !self.view_menu.open;
        cx.notify();
    }

    /// Schließt das Menü.
    pub(crate) fn close_view_menu(&mut self, cx: &mut Context<Self>) {
        if self.view_menu.open {
            self.view_menu.open = false;
            cx.notify();
        }
    }

    /// Das offene Menü unter seinem Knopf.
    pub(super) fn view_menu_view(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.view_menu.open || self.compact {
            return None;
        }
        let t = self.theme;
        let view = self.toggle_view();
        let button = self.view_menu.button.get();
        let row = |id: &'static str, label: &'static str, on: bool| {
            div()
                .id(id)
                .debug_selector(move || id.into())
                .flex()
                .items_center()
                .gap(px(8.0))
                .h(px(INSERT_MENU_ITEM_H))
                .px(px(INSERT_MENU_PAD_X))
                .text_size(px(FONT_CHIP))
                .text_color(Hsla::from(t.text))
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .size(px(CHECKBOX))
                        .rounded(px(3.0))
                        .border(px(1.5))
                        .border_color(Hsla::from(t.text_dim))
                        .when(on, |d| {
                            d.child(
                                div()
                                    .size(px(CHECKBOX - 7.0))
                                    .rounded(px(2.0))
                                    .bg(Hsla::from(t.accent)),
                            )
                        }),
                )
                .child(label)
                .cursor_pointer()
                .hover(move |s| s.bg(Hsla::from(t.control)))
        };
        let inserts = row("view-menu-inserts", ITEM_INSERTS.t(), view.inserts).on_mouse_down(
            MouseButton::Left,
            cx.listener(|page, _: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                page.toggle_inserts_column(cx);
            }),
        );
        let sends = row("view-menu-sends", ITEM_SENDS.t(), view.sends).on_mouse_down(
            MouseButton::Left,
            cx.listener(|page, _: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                page.toggle_sends_column(cx);
            }),
        );
        let columns = view.toggles_active();
        let master = row("view-menu-master", ITEM_MASTER.t(), view.master()).on_mouse_down(
            MouseButton::Left,
            cx.listener(|page, _: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                let view = page.track_view();
                page.change_track_view(view.with_master(!view.master()), cx);
            }),
        );
        let panel = div()
            .id("view-menu")
            .debug_selector(|| "view-menu".into())
            .flex()
            .flex_col()
            .w(px(MENU_W))
            .py_1()
            .occlude()
            .rounded(px(FIELD_RADIUS))
            .border_1()
            .border_color(Hsla::from(t.border_strong))
            .bg(Hsla::from(t.panel))
            .on_mouse_down_out(cx.listener(|page, event: &MouseDownEvent, _, cx| {
                // Der Knopf schaltet selbst um.
                if !page.view_menu.button.get().contains(&event.position) {
                    page.close_view_menu(cx);
                }
            }))
            .when(columns, |d| d.child(inserts).child(sends))
            .child(master);
        Some(
            deferred(
                anchored()
                    .position(point(button.left(), button.bottom()))
                    .anchor(Anchor::TopLeft)
                    .snap_to_window_with_margin(px(8.0))
                    .child(panel),
            )
            .with_priority(4)
            .into_any_element(),
        )
    }
}
