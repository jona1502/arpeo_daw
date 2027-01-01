//! Die Seitenleiste mit Inserts und Sends einer Spur.
//!
//! Die Logik steht ohne gpui in [`crate::song::track_view`], die Plätze zeichnen die Bausteine
//! aus [`crate::song::slot_widgets`]. Hier steht auch, wie die Song Seite deren Klicks umsetzt
//! ([`SlotHost`]): mit denselben Menüs, Fenstern und Edits wie die Spalten der Spurliste.

use gpui::{
    AnyElement, Context, Div, FontWeight, Hsla, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Pixels, Point, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder, px,
};
use rustdaw_model::TrackId;

use crate::assets::{Icon, icon};
use crate::design::{
    CHIP_RADIUS, FONT_CHIP, FONT_LABEL, FONT_SMALL, ICON_S, RULER_H, TRACK_SWATCH,
};
use crate::fxdrop::{FxDrag, FxTarget};
use crate::pages::song::SongEvent;
use crate::pages::song::SongPage;
use crate::popup::effect_logic::InsertOwner;
use crate::song::inserts::{self, ChipAction};
use crate::song::layer_row;
use crate::song::send_overlay::SendUi;
use crate::song::sends::Rect;
use crate::song::slot_widgets::{self, SlotHost};
use crate::song::track_list::rgb_hsla;
use crate::song::track_view::{SIDEBAR_W, insert_rows, send_rows};
use crate::theme::Theme;

/// Innenabstand der Seitenleiste.
const SIDEBAR_PAD: f32 = 10.0;

impl SlotHost for SongPage {
    fn drop_fx(&mut self, target: FxTarget, drag: &FxDrag, copy: bool, cx: &mut Context<Self>) {
        cx.emit(SongEvent::FxDrop {
            target,
            drag: drag.clone(),
            copy,
        });
    }

    fn open_insert_effect(
        &mut self,
        track: TrackId,
        slot: usize,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_effect(track, slot, cx);
    }

    fn open_insert_menu_at(
        &mut self,
        track: TrackId,
        slot: usize,
        at: Point<Pixels>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_insert_menu(track, slot, at, cx);
    }

    fn open_insert_context(
        &mut self,
        track: TrackId,
        slot: usize,
        at: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let owner = InsertOwner::Track(track);
        cx.emit(SongEvent::InsertContext { owner, slot, at });
    }

    fn insert_slot_action(
        &mut self,
        track: TrackId,
        slot: usize,
        action: ChipAction,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(edit) = inserts::action_edit(&self.project, track, slot, action) {
            self.close_insert_menu(cx);
            self.apply_insert(edit, cx);
        }
    }

    fn open_send_window(
        &mut self,
        track: TrackId,
        slot: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_send_popup(track, slot, window, cx);
    }

    fn open_send_menu_at(
        &mut self,
        track: TrackId,
        slot: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let at = Rect {
            x: f32::from(at.x),
            y: f32::from(at.y),
            w: 0.0,
            h: 0.0,
        };
        self.open_send_chip_menu(track, slot, at, window, cx);
    }

    fn open_send_add(
        &mut self,
        track: TrackId,
        slot: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let at = Rect {
            x: f32::from(at.x),
            y: f32::from(at.y),
            w: 0.0,
            h: 0.0,
        };
        self.open_send_menu(track, slot, at, window, cx);
    }

    fn remove_send(&mut self, track: TrackId, slot: usize, cx: &mut Context<Self>) {
        self.remove_send_slot(track, slot, cx);
    }
}

/// Titel eines Abschnitts der Seitenleiste.
fn section_title(text: &'static str, t: &Theme) -> Div {
    div()
        .pt(px(10.0))
        .pb(px(4.0))
        .text_size(px(FONT_SMALL))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(Hsla::from(t.text_muted))
        .child(text)
}

/// Die Seitenleiste für die Spur `track`: Kopf mit Farbe, Name und Kreuz, darunter alle zehn
/// Inserts und alle zehn Sends. `None`, wenn es die Spur nicht gibt.
pub fn sidebar(
    page: &SongPage,
    track: TrackId,
    send_ui: &SendUi,
    cx: &mut Context<SongPage>,
) -> Option<AnyElement> {
    let t = page.theme;
    let tr = page.project.track(track)?;
    // Eine Unterspur klingt durch die Kette ihrer Hauptspur, sie hat weder Plätze noch Sends.
    let layer = tr.parent.is_some();
    let mut inserts = div().flex().flex_col();
    if layer {
        inserts = inserts.child(layer_row::hint(&page.project, track, &t));
    } else {
        for row in insert_rows(tr) {
            inserts = inserts.child(slot_widgets::insert_slot_row(track, &row, &t, cx));
        }
    }
    let sends = send_rows(&page.project, tr);
    let mut send_list = div().flex().flex_col();
    if sends.is_empty() && !layer {
        send_list = send_list.child(
            div()
                .text_size(px(FONT_CHIP))
                .text_color(Hsla::from(t.text_muted))
                .child("Send Spuren haben keine Sends"),
        );
    }
    for (slot, chip) in sends.iter().filter(|_| !layer) {
        let selected = send_ui.open == Some((track, *slot));
        send_list = send_list.child(slot_widgets::send_slot_row(
            track,
            *slot,
            chip.as_ref(),
            selected,
            &send_ui.bounds,
            &t,
            cx,
        ));
    }
    let head = div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(8.0))
        .h(px(RULER_H))
        .px(px(SIDEBAR_PAD))
        .bg(Hsla::from(t.ruler))
        .border_b_1()
        .border_color(Hsla::from(t.border))
        .child(
            div()
                .flex_none()
                .size(px(TRACK_SWATCH))
                .rounded(px(CHIP_RADIUS))
                .bg(rgb_hsla(tr.color)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(FONT_LABEL))
                .text_color(Hsla::from(t.text))
                .child(tr.name.clone()),
        )
        .child(
            div()
                .id("track-sidebar-close")
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(22.0))
                .rounded(px(CHIP_RADIUS))
                .cursor_pointer()
                .hover(move |s| s.bg(Hsla::from(t.control)))
                .child(
                    icon(Icon::Close)
                        .size(px(ICON_S))
                        .text_color(Hsla::from(t.text_muted)),
                )
                .on_click(cx.listener(|page, _, _, cx| page.close_sidebar(cx))),
        );
    Some(
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(SIDEBAR_W))
            .h_full()
            .bg(Hsla::from(t.surface))
            .border_r_1()
            .border_color(Hsla::from(t.border_strong))
            // Ein Klick in die Leiste gibt der Spurliste den Fokus, dann schließt Escape sie.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|page, _, window, cx| page.focus_list(window, cx)),
            )
            .child(head)
            .child(
                div()
                    .id("track-sidebar-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(SIDEBAR_PAD))
                    .pb(px(SIDEBAR_PAD))
                    .child(section_title("INSERTS", &t))
                    .child(inserts)
                    .when(!layer, |d| {
                        d.child(section_title("SENDS", &t)).child(send_list)
                    }),
            )
            .into_any_element(),
    )
}
