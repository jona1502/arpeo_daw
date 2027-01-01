//! Die Zeile einer Unterspur (ADR 0096): eingerückt unter ihrer Hauptspur, mit einer feinen
//! Linie in deren Farbe, niedriger als sie und ohne Plätze, Sends und Ausgang. Dazu der Pfeil der
//! Hauptspur, der ihre Unterspuren ein- und ausklappt.
//!
//! Die Bausteine der Zeile kommen aus [`crate::song::big_row`], die Texte aus
//! [`crate::song::layer_view`].

use crate::i18n::{SongKey, SongMsg};
use gpui::{
    Context, Div, Hsla, InteractiveElement, MouseButton, ParentElement, SharedString, Stateful,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px,
};
use rustdaw_model::{Project, Track, TrackId};

use crate::assets::{Icon, icon};
use crate::design::{CHIP_RADIUS, FONT_SMALL, ICON_S};
use crate::history::TrackFlag;
use crate::mixer::view::NameTip;
use crate::pages::song::SongPage;
use crate::song::big_cells::ValueField;
use crate::song::big_row::{self, BAR_W, BUTTON_GAP, BUTTON_H, BigUi, HEAD_PAD, METER_W, NAME_H};
use crate::song::layer_view::{LAYER_INDENT, fold_label, is_last_layer, layer_count, over_hint};
use crate::song::track_layout::ColumnWidths;
use crate::song::track_list::{self, rgb_hsla};
use crate::song::track_manage_view::{self, RowUi};
use crate::song::track_volume_view;
use crate::theme::Theme;
use crate::widgets::floating::Floating;

/// Breite der Knöpfe im Spurkopf, schmaler als bei der Hauptspur: die Einrückung nimmt Platz.
const LAYER_BUTTON_W: f32 = 24.0;
/// Senkrechter Abstand der Teile im Spurkopf.
const LAYER_GAP: f32 = 3.0;
/// Ab dieser Höhe stehen Name und Knöpfe untereinander, darunter in einer Reihe.
const TWO_LINES_H: f32 = 48.0;
/// Ab dieser Höhe steht darunter der Lautstärke Regler.
const SLIDER_H: f32 = 64.0;
/// Ab dieser Höhe zeigt I/O Eingang und Vol, darüber auch Pan.
const IO_INPUT_H: f32 = 48.0;
const IO_PAN_H: f32 = 68.0;
/// Dicke der Verbindungslinie.
const LINE_W: f32 = 2.0;
/// Abstand der Linie vom linken Rand: unter dem Farbstreifen der Hauptspur.
const LINE_X: f32 = 2.0;

/// Der Streifen links neben einer Unterspur mit der Linie zur Hauptspur, `width` breit und
/// `row_h` hoch, die Linie bei `line_x`. Bei der letzten Unterspur endet sie in der Mitte.
pub(crate) fn connector(
    project: &Project,
    track: &Track,
    row_h: f32,
    width: f32,
    line_x: f32,
    t: &Theme,
) -> Div {
    let id = track.id;
    let color = track
        .parent
        .and_then(|root| project.track(root))
        .map_or_else(|| Hsla::from(t.border_strong), |main| rgb_hsla(main.color));
    let mid = (row_h / 2.0).floor();
    let down = if is_last_layer(project, id) {
        mid + LINE_W / 2.0
    } else {
        row_h
    };
    div()
        .relative()
        .flex_none()
        .w(px(width))
        .h_full()
        .child(
            div()
                .debug_selector(move || format!("layer-line-{}", id.0))
                .absolute()
                .top_0()
                .left(px(line_x))
                .w(px(LINE_W))
                .h(px(down))
                .bg(color),
        )
        .child(
            div()
                .absolute()
                .top(px(mid - LINE_W / 2.0))
                .left(px(line_x))
                .w(px((width - line_x - 1.0).max(0.0)))
                .h(px(LINE_W))
                .bg(color),
        )
}

/// Der ruhige Hinweis "über <Hauptspur>" statt der Plätze.
pub(crate) fn hint(project: &Project, id: TrackId, t: &Theme) -> Div {
    div()
        .debug_selector(move || format!("layer-hint-{}", id.0))
        .min_w_0()
        .truncate()
        .text_size(px(FONT_SMALL))
        .text_color(Hsla::from(t.text_dim))
        .children(over_hint(project, id))
}

/// Der Pfeil der Hauptspur: klappt ihre Unterspuren ein und aus, eingeklappt mit ihrer Zahl.
/// `None` ohne Unterspuren.
pub(crate) fn fold_chip(
    project: &Project,
    track: &Track,
    ui: &RowUi,
    t: &Theme,
    cx: &mut Context<SongPage>,
) -> Option<Stateful<Div>> {
    let id = track.id;
    let count = layer_count(project, id);
    if count == 0 {
        return None;
    }
    let folded = ui.lanes.is_some_and(|l| l.layers_folded(id));
    let tc = *t;
    let tip = SharedString::from(if folded {
        SongMsg::ExpandSubTracks {
            count: &count.to_string(),
        }
        .text()
    } else {
        SongKey::CollapseSubTracks.t().to_owned()
    });
    let label = fold_label(count, folded);
    Some(
        div()
            // Der Zustand gehört zur Kennung: sonst bliebe nach dem Klick der alte Hinweis
            // stehen.
            .id(format!("layer-fold-{}-{folded}", id.0))
            .debug_selector(move || format!("layer-fold-{}", id.0))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(1.0))
            .h(px(16.0))
            .px(px(2.0))
            .mr(px(2.0))
            .rounded(px(CHIP_RADIUS))
            .border_1()
            .border_color(rgb_hsla(track.color))
            .cursor_pointer()
            .text_size(px(FONT_SMALL))
            .text_color(Hsla::from(t.text))
            .hover(|s| s.bg(Hsla::from(tc.control)))
            .hint(move || NameTip(tip.clone(), tc))
            .child(
                icon(if folded {
                    Icon::ChevronRight
                } else {
                    Icon::ChevronDown
                })
                .size(px(ICON_S))
                .text_color(Hsla::from(t.text_muted)),
            )
            .when(folded, |d| {
                d.child(
                    div()
                        .debug_selector(move || format!("layer-count-{}", id.0))
                        .child(label),
                )
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|page, _, _, _| page.mark_row_control()),
            )
            .on_click(cx.listener(move |page, _, _, cx| page.toggle_layers(id, cx))),
    )
}

/// Die große Zeile einer Unterspur, [`BigUi::row_h`] hoch.
pub(crate) fn row(
    project: &Project,
    track: &Track,
    t: &Theme,
    ui: &RowUi,
    big: &BigUi,
    cx: &mut Context<SongPage>,
) -> Stateful<Div> {
    let id = track.id;
    let cols = ui.cols;
    let head_cell = big_row::head_cell(format!("track-head-{}", id.0), cols.track, t)
        .child(connector(
            project,
            track,
            big.row_h,
            LAYER_INDENT,
            LINE_X,
            t,
        ))
        .child(big_row::color_bar(project, track, t, ui, cx))
        .child(head(track, t, ui, big, cx))
        .child(big_row::meter_column(
            format!("track-meter-{}", id.0),
            big.views.track(id),
            big.row_h,
            t,
        ));
    let row = div()
        .id(format!("track-row-{}", id.0))
        .debug_selector(move || format!("track-row-{}", id.0))
        .flex()
        .flex_none()
        .w(px(cols.total()))
        .h(px(big.row_h))
        .border_b_1()
        .border_color(Hsla::from(t.row_separator))
        .text_color(Hsla::from(t.text))
        .when(ui.selected == Some(id), |d| {
            d.bg(track_manage_view::selected_bg(t))
        })
        .child(head_cell)
        .when(cols.inserts > 0.0, |d| {
            d.child(cell("insert-cell", id, cols.inserts, t).child(hint(project, id, t)))
        })
        .when(cols.sends > 0.0, |d| {
            d.child(cell("send-cell", id, cols.sends, t))
        })
        .when(cols.io > 0.0, |d| d.child(io(track, t, ui, big, cols, cx)));
    track_manage_view::row_handlers(row, id, t, cx)
}

/// Eine leere Spalte im Raster der anderen Zeilen.
fn cell(name: &'static str, id: TrackId, width: f32, t: &Theme) -> Div {
    div()
        .debug_selector(move || format!("{name}-{}", id.0))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .w(px(width))
        .h_full()
        .px(px(6.0))
        .overflow_hidden()
        .border_r_1()
        .border_color(Hsla::from(t.row_separator))
}

/// Die Schneeflocke am Kopf einer Unterspur, deren Familie eingefroren ist (ADR 0043): sie steckt
/// in der Datei der Hauptspur. `None` für jede andere Spur.
pub(crate) fn frozen_mark(track: &Track, t: &Theme, ui: &RowUi) -> Option<Div> {
    let id = track.id;
    track.parent.filter(|&main| ui.is_frozen(main))?;
    let mark = track_list::freeze_mark(t);
    Some(mark.debug_selector(move || format!("layer-frozen-{}", id.0)))
}

/// Name, Knöpfe und Regler.
fn head(track: &Track, t: &Theme, ui: &RowUi, big: &BigUi, cx: &mut Context<SongPage>) -> Div {
    let id = track.id;
    if big.row_h < TWO_LINES_H {
        return big_row::compact_head(None, track, t, ui, big, cx);
    }
    let dragging = ui.volume_drag == Some(id);
    let name_row = div()
        .flex()
        .flex_none()
        .items_center()
        .h(px(NAME_H))
        .line_height(px(NAME_H))
        .child(track_list::chevron(id, false, t, cx))
        .child(track_manage_view::name(track, ui, t, cx))
        .when(dragging || ui.volume_hover == Some(id), |d| {
            d.child(track_volume_view::value(track, dragging, t))
        })
        .children(frozen_mark(track, t, ui))
        .child(big_row::menu_button(id, t, cx));
    let sized = |b: Stateful<Div>| b.w(px(LAYER_BUTTON_W)).h(px(BUTTON_H));
    let buttons = div()
        .flex()
        .flex_none()
        .gap(px(BUTTON_GAP))
        .h(px(BUTTON_H))
        .child(sized(track_list::flag_button(
            track,
            TrackFlag::RecArm,
            t,
            cx,
        )))
        .child(sized(track_list::monitor_button(track, ui, t, cx)))
        .child(sized(track_list::flag_button(
            track,
            TrackFlag::Solo,
            t,
            cx,
        )))
        .child(sized(track_list::flag_button(
            track,
            TrackFlag::Mute,
            t,
            cx,
        )));
    let width = (ui.cols.track - LAYER_INDENT - BAR_W - METER_W - 2.0 * HEAD_PAD).max(0.0);
    let bounds = ui.volume_bounds.cloned().unwrap_or_default();
    // Scharfe und mitgehörte Spuren zeigen unten ihren Eingangspegel.
    let input_meter = ui.inputs.and_then(|i| i.meter(id)).map(|meter| {
        div()
            .absolute()
            .bottom(px(1.0))
            .left(px(HEAD_PAD))
            .right(px(HEAD_PAD))
            .child(meter)
    });
    let column = div()
        .relative()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .h_full()
        .px(px(HEAD_PAD))
        .justify_center()
        .gap(px(LAYER_GAP))
        .children(input_meter)
        .child(name_row)
        .child(buttons);
    if big.row_h < SLIDER_H {
        return column;
    }
    column.child(track_volume_view::slider(
        track, width, dragging, &bounds, t, cx,
    ))
}

/// Die Spalte I/O: Eingang, Vol und Pan.
fn io(
    track: &Track,
    t: &Theme,
    ui: &RowUi,
    big: &BigUi,
    cols: ColumnWidths,
    cx: &mut Context<SongPage>,
) -> Div {
    let id = track.id;
    let mut io = big_row::io_cell(format!("io-cell-{}", id.0), cols.io, big.row_h, 0.0, t, cx);
    if big.row_h >= IO_INPUT_H {
        io = io.child(big_row::input_field(track, ui, t, cx));
        let mut values = big_row::value_box(t)
            .mt(px(0.0))
            .p(px(1.0))
            .child(big_row::value_row(
                Some(id),
                ValueField::Volume,
                track.volume_db,
                t,
                big,
                cx,
            ));
        if big.row_h >= IO_PAN_H {
            values = values.child(big_row::value_row(
                Some(id),
                ValueField::Pan,
                track.pan,
                t,
                big,
                cx,
            ));
        }
        io = io.child(values);
    }
    io.children(big_row::value_drag_listener(Some(id), big, cx))
}
