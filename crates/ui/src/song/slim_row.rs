//! Die schmale Spurzeile neben den Kanalzügen (ADR 0103): Farbe, Name, die Knöpfe M, S, R und I
//! und darunter der Lautstärke Regler mit seinem Wert. Alles Weitere zeigen die Kanalzüge.

use gpui::{
    Context, Div, Hsla, InteractiveElement, ParentElement, Stateful, Styled, div,
    prelude::FluentBuilder, px,
};
use rustdaw_model::{Project, Track, TrackKind};

use crate::history::TrackFlag;
use crate::instrument;
use crate::monitor::has_monitor_button;
use crate::pages::song::SongPage;
use crate::song::track_list;
use crate::song::track_manage_view::RowUi;
use crate::song::{big_row, layer_row, track_manage_view, track_volume_view};
use crate::theme::Theme;

/// Innenabstand des Kopfs links und rechts.
const PAD: f32 = 8.0;
/// Höhe der beiden Reihen.
const LINE_H: f32 = 22.0;
/// Breite eines Knopfs.
const BUTTON_W: f32 = 22.0;
/// Abstand zwischen den Knöpfen.
const GAP: f32 = 3.0;
/// Breite des Werts neben dem Regler.
const VALUE_W: f32 = 40.0;

/// Eine schmale Zeile der Höhe `height`.
pub fn row(
    project: &Project,
    track: &Track,
    t: &Theme,
    ui: &RowUi,
    height: f32,
    cx: &mut Context<SongPage>,
) -> Stateful<Div> {
    let id = track.id;
    let width = ui.cols.total();
    let sized = |b: Stateful<Div>| b.w(px(BUTTON_W)).h(px(LINE_H - 2.0));
    let mut buttons = div()
        .flex()
        .flex_none()
        .gap(px(GAP))
        .child(sized(track_list::flag_button(
            track,
            TrackFlag::Mute,
            t,
            cx,
        )))
        .child(sized(track_list::flag_button(
            track,
            TrackFlag::Solo,
            t,
            cx,
        )));
    if track_list::has_rec_button(track) {
        buttons = buttons.child(sized(track_list::flag_button(
            track,
            TrackFlag::RecArm,
            t,
            cx,
        )));
    }
    if has_monitor_button(track) {
        buttons = buttons.child(sized(track_list::monitor_button(track, ui, t, cx)));
    } else if let Some(name) = instrument::name(track) {
        buttons = buttons.child(sized(track_list::instrument_button(track, name, t, cx)));
    }
    let names = div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(GAP))
        .h(px(LINE_H))
        .line_height(px(LINE_H))
        .child(track_list::chevron(id, false, t, cx))
        .child(track_manage_view::name(track, ui, t, cx))
        .when(ui.is_frozen(id), |d| d.child(track_list::freeze_mark(t)))
        .children(layer_row::fold_chip(project, track, ui, t, cx))
        .child(buttons);
    let dragging = ui.volume_drag == Some(id);
    let bounds = ui.volume_bounds.cloned().unwrap_or_default();
    let slider_w = (width - big_row::BAR_W - 2.0 * PAD - VALUE_W).max(0.0);
    let volume = div()
        .flex()
        .flex_none()
        .items_center()
        .h(px(LINE_H))
        .child(track_volume_view::slider(
            track, slider_w, dragging, &bounds, t, cx,
        ))
        .child(
            div()
                .flex()
                .flex_none()
                .justify_end()
                .w(px(VALUE_W))
                .child(track_volume_view::value(track, dragging, t)),
        );
    let head = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .h_full()
        .justify_center()
        .gap(px(GAP))
        .px(px(PAD))
        .child(names)
        .child(volume);
    let cell = big_row::head_cell(format!("track-head-{}", id.0), width, t)
        .child(big_row::color_bar(project, track, t, ui, cx))
        .child(head);
    let row = div()
        .id(format!("track-row-{}", id.0))
        .debug_selector(move || format!("track-row-{}", id.0))
        .flex()
        .flex_none()
        .w(px(width))
        .h(px(height))
        .border_b_1()
        .border_color(Hsla::from(t.row_separator))
        .text_color(Hsla::from(t.text))
        .when(ui.selected == Some(id), |d| {
            d.bg(track_manage_view::selected_bg(t))
        })
        .child(if track.kind == TrackKind::Midi {
            track_list::sample_drop(cell, id, t, cx)
        } else {
            cell
        });
    track_manage_view::row_handlers(row, id, t, cx)
}
