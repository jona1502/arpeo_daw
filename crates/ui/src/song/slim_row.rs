//! Die schmale Spurzeile neben den Kanalzügen (ADR 0103): Farbe, Name, die Knöpfe M, S, R und I
//! und darunter der Lautstärke Regler mit seinem Wert. Alles Weitere zeigen die Kanalzüge.
//!
//! In einer schmalen Liste steht der Name allein in der ersten Reihe, damit er lesbar bleibt,
//! die Knöpfe rücken neben den Regler und sein Wert entfällt. Die Master Zeile hat dieselbe Form.

use gpui::{
    Context, Div, Hsla, InteractiveElement, MouseButton, MouseDownEvent, ParentElement, Stateful,
    Styled, div, prelude::FluentBuilder, px,
};
use rustdaw_model::{Project, Track, TrackKind};

use crate::design::{FONT_SMALL, FONT_TRACK, TRACK_NAME_GAP, TRACK_SLIM_ROW_H};
use crate::history::TrackFlag;
use crate::instrument;
use crate::mixer::format_db;
use crate::monitor::has_monitor_button;
use crate::pages::song::SongPage;
use crate::song::master_row::MASTER_LABEL;
use crate::song::master_row_view::MasterState;
use crate::song::track_list;
use crate::song::track_manage_view::RowUi;
use crate::song::{big_row, layer_row, master_row_view, track_manage_view, track_volume_view};
use crate::theme::Theme;

/// Innenabstand des Kopfs links und rechts.
const PAD: f32 = 8.0;
/// Höhe der beiden Reihen.
const LINE_H: f32 = 22.0;
/// Breite eines Knopfs, in der schmalen Liste etwas weniger.
const BUTTON_W: f32 = 22.0;
const NARROW_BUTTON_W: f32 = 20.0;
/// Abstand zwischen den Knöpfen.
const GAP: f32 = 3.0;
const NARROW_GAP: f32 = 2.0;
/// So breit bleibt der Name neben den Knöpfen mindestens (etwa acht Zeichen), sonst bekommt
/// er die erste Reihe für sich.
const MIN_NAME_W: f32 = 80.0;
/// Platz einer Marke hinter dem Namen (eingefroren, Unterspuren).
const MARK_W: f32 = 24.0;
/// Breite des Werts neben dem Regler.
const VALUE_W: f32 = 40.0;

/// Ob der Name in einer `width` breiten Liste nicht neben die vier Knöpfe passt.
fn is_narrow(width: f32, marks: usize) -> bool {
    let fixed = big_row::BAR_W
        + 2.0 * PAD
        + track_list::CHEVRON_W
        + track_list::CHEVRON_GAP
        + 4.0 * BUTTON_W
        + 5.0 * GAP
        + TRACK_NAME_GAP;
    width - fixed - marks as f32 * MARK_W < MIN_NAME_W
}

/// Der Kopf einer Zeile: zwei Reihen übereinander.
fn lines(top: Div, bottom: Div) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .h_full()
        .justify_center()
        .gap(px(GAP))
        .px(px(PAD))
        .child(top)
        .child(bottom)
}

/// Eine Reihe fester Höhe.
fn line() -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .h(px(LINE_H))
        .line_height(px(LINE_H))
}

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
    let frozen = ui.is_frozen(id);
    let chip = layer_row::fold_chip(project, track, ui, t, cx);
    // Eine Unterspur steckt in der Datei der eingefrorenen Hauptspur.
    let layer_frozen = layer_row::frozen_mark(track, t, ui);
    let marks = usize::from(frozen || layer_frozen.is_some()) + usize::from(chip.is_some());
    let narrow = is_narrow(width, marks);
    let (button_w, gap) = if narrow {
        (NARROW_BUTTON_W, NARROW_GAP)
    } else {
        (BUTTON_W, GAP)
    };
    let sized = |b: Stateful<Div>| b.w(px(button_w)).h(px(LINE_H - 2.0));
    let mut buttons = div()
        .flex()
        .flex_none()
        .gap(px(gap))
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
    let names = line()
        .gap(px(GAP))
        .child(track_list::chevron(id, false, t, cx))
        .child(track_manage_view::name(track, ui, t, cx))
        .when(frozen, |d| d.child(track_list::freeze_mark(t)))
        .children(layer_frozen)
        .children(chip);
    let dragging = ui.volume_drag == Some(id);
    let bounds = ui.volume_bounds.cloned().unwrap_or_default();
    let inner = width - big_row::BAR_W - 2.0 * PAD;
    let (top, bottom) = if narrow {
        let taken = 4.0 * button_w + 3.0 * gap + 2.0 * GAP;
        let slider =
            track_volume_view::slider(track, (inner - taken).max(0.0), dragging, &bounds, t, cx);
        let bottom = line().gap(px(2.0 * GAP)).child(buttons).child(slider);
        (names, bottom)
    } else {
        let slider_w = (inner - VALUE_W).max(0.0);
        let slider = track_volume_view::slider(track, slider_w, dragging, &bounds, t, cx);
        let value = value_cell().child(track_volume_view::value(track, dragging, t));
        (names.child(buttons), line().child(slider).child(value))
    };
    let cell = big_row::head_cell(format!("track-head-{}", id.0), width, t)
        .child(big_row::color_bar(project, track, t, ui, cx))
        .child(lines(top, bottom));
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

/// Rechts neben dem Regler der Platz für seinen Wert.
fn value_cell() -> Div {
    div().flex().flex_none().justify_end().w(px(VALUE_W))
}

/// Die Master Zeile in derselben Form: Farbbalken, Name an der Kante der Spurnamen und der
/// Regler über die ganze Breite mit seinem Wert.
pub fn master_row(
    state: &MasterState,
    t: &Theme,
    width: f32,
    cx: &mut Context<SongPage>,
) -> Stateful<Div> {
    let slider_w = (width - big_row::BAR_W - 2.0 * PAD - VALUE_W).max(0.0);
    let name = line()
        .gap(px(GAP))
        // Statt des Pfeils, damit der Name unter denen der Spuren steht.
        .child(
            div()
                .flex_none()
                .w(px(track_list::CHEVRON_W))
                .mr(px(track_list::CHEVRON_GAP)),
        )
        .child(
            div()
                .debug_selector(|| "master-label".into())
                .ml(px(TRACK_NAME_GAP))
                .text_size(px(FONT_TRACK))
                .child(MASTER_LABEL.t()),
        );
    let volume = line()
        .child(master_row_view::slider(state, slider_w, t, cx))
        .child(
            value_cell().child(
                div()
                    .debug_selector(|| "master-value".into())
                    .text_size(px(FONT_SMALL))
                    .text_color(Hsla::from(t.text_muted))
                    .whitespace_nowrap()
                    .child(format!("{} dB", format_db(state.db))),
            ),
        );
    let cell = div()
        .id("master-name-cell")
        .debug_selector(|| "master-name-cell".into())
        .flex()
        .w(px(width))
        .h_full()
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|page, event: &MouseDownEvent, _, cx| {
                page.open_master_auto_menu(event.position, cx);
            }),
        )
        .child(
            div()
                .flex_none()
                .w(px(big_row::BAR_W))
                .h_full()
                .bg(Hsla::from(t.text_dim)),
        )
        .child(lines(name, volume));
    div()
        .id("master-row")
        .debug_selector(|| "master-row".into())
        .flex()
        .flex_none()
        .w(px(width))
        .h(px(TRACK_SLIM_ROW_H))
        .border_b_1()
        .border_color(Hsla::from(t.border_strong))
        .text_color(Hsla::from(t.text))
        .child(cell)
}
