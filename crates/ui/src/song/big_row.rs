//! Die große Spurzeile, die Standardansicht jeder Spur (ADR 0086): Spurkopf mit Knöpfen,
//! Ansicht, Automationsmodus, Regler und Pegel, je fünf Plätze INSERTS und SENDS untereinander
//! und die Zelle I/O. Dazu die Master Zeile im selben Stil.
//!
//! Die Plätze verhalten sich wie die der niedrigen Zeile (`song::slot_widgets`), Pegel kommen
//! aus `song::row_meter`, die Texte und Rechnungen aus `song::big_cells`.

use gpui::{
    AnyElement, Context, DispatchPhase, Div, FocusHandle, Hsla, InteractiveElement, IntoElement,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, SharedString,
    Stateful, StatefulInteractiveElement, Styled, canvas, div, prelude::FluentBuilder, px,
};
use rustdaw_model::{AutoMode, AutoTarget, Project, Slot, Track, TrackId, TrackKind};

use crate::assets::{Icon, icon};
use crate::design::{CHIP_RADIUS, FONT_LABEL, FONT_SMALL, FONT_TRACK, ICON_S, TRACK_BIG_ROW_H};
use crate::fxdrop::{self, FxDrag, FxOwner, FxSource};
use crate::history::TrackFlag;
use crate::instrument;
use crate::mixer::format_db;
use crate::mixer::output::output_label;
use crate::mixer::view::NameTip;
use crate::monitor::has_monitor_button;
use crate::pages::song::SongPage;
use crate::palette::OpenCommandPalette;
use crate::shell::{Redo, ShowMixer, ToggleMixerFull, TogglePage, Undo};
use crate::song::big_cells::{ValueField, input_text, value_text};
use crate::song::lane_rows::LanesShown;
use crate::song::latency;
use crate::song::master_row::{self, MASTER_LABEL};
use crate::song::master_row_view::{self, MasterState};
use crate::song::row_meter::{LevelBars, MeterViews, head_meter_h};
use crate::song::row_view::{mode_of, view_label};
use crate::song::send_overlay::SendUi;
use crate::song::sends::can_have_sends;
use crate::song::slot_widgets;
use crate::song::track_layout::ColumnWidths;
use crate::song::track_list::{self, SlotWindow, VISIBLE_SLOTS};
use crate::song::track_manage_view::{self, RowUi};
use crate::song::track_volume_view;
use crate::theme::Theme;
use crate::timeline::autolane::mode_label;
use crate::timeline::lane_target::LaneOwner;
use crate::timeline::plugin_params::PluginParams;
use crate::transport::TogglePlay;
use crate::widgets::caret::typed;
use crate::widgets::floating::Floating;

/// Breite des Farbstreifens der Spur.
const BAR_W: f32 = 6.0;
/// Breite der Spalte mit dem Pegel rechts im Spurkopf.
const METER_W: f32 = 20.0;
/// Innenabstand des Spurkopfs.
const HEAD_PAD: f32 = 6.0;
/// Senkrechter Abstand der Teile im Spurkopf.
const HEAD_GAP: f32 = 4.0;
/// Höhe der Zeile mit dem Namen.
const NAME_H: f32 = 18.0;
/// Höhe und größte Breite der Knöpfe Aufnahme, I, S und M.
const BUTTON_H: f32 = 21.0;
const BUTTON_W: f32 = 30.0;
const BUTTON_GAP: f32 = 4.0;
/// Höhe der Felder Ansicht, Modus, Eingang, Ausgang und eines Platzes.
const FIELD_H: f32 = 20.0;
/// Abstand der Plätze untereinander.
const SLOT_GAP: f32 = 3.0;
/// Innenabstände einer Spalte.
const CELL_PAD_X: f32 = 5.0;
const CELL_PAD_Y: f32 = 6.0;
/// Breite des Buchstabens eines Platzes.
const LETTER_W: f32 = 8.0;
/// Abstand des Eingangspegels vom unteren Rand der Zeile.
const INPUT_METER_GAP: f32 = 1.0;
/// Höhe einer Zeile Vol oder Pan.
const VALUE_H: f32 = 18.0;
/// Deckkraft des Grunds eines freien Platzes.
const EMPTY_SLOT_OPACITY: f32 = 0.45;
/// Deckkraft der Tönung einer eingefrorenen Zeile und ihrer Chips.
const FROZEN_ROW_TINT: f32 = 0.10;
const FROZEN_CHIP_OPACITY: f32 = 0.4;

/// Was die großen Zeilen über die niedrigen hinaus brauchen.
pub struct BigUi<'a> {
    /// Die Pegel.
    pub views: &'a MeterViews,
    /// Der Wert, der gerade getippt wird: Spur (`None` ist der Master), Feld, Text und Fokus.
    pub typing: Option<(Option<TrackId>, ValueField, &'a str, &'a FocusHandle)>,
    /// Der Wert, an dem gerade gezogen wird.
    pub dragging: Option<(Option<TrackId>, ValueField)>,
    /// Höhe jeder großen Zeile, mit "A-J" höher.
    pub row_h: f32,
}

impl BigUi<'_> {
    /// Wie viel die Zeile über die normale hinausgeht. Was nicht mitwächst, lässt diesen
    /// Platz unten frei und bleibt so oben.
    fn extra(&self) -> f32 {
        (self.row_h - TRACK_BIG_ROW_H).max(0.0)
    }

    /// Freier Platz unter den Plätzen von `window`: zehn füllen die Zeile.
    fn slot_space(&self, window: SlotWindow) -> f32 {
        if window.range().len() > VISIBLE_SLOTS {
            0.0
        } else {
            self.extra()
        }
    }
}

/// Die große Zeile einer Spur, [`BigUi::row_h`] hoch.
// Wie bei der niedrigen Zeile: ein Bündel nur für diesen Aufrufer lohnt nicht.
#[allow(clippy::too_many_arguments)]
pub fn row(
    project: &Project,
    track: &Track,
    theme: &Theme,
    inserts: SlotWindow,
    sends: SlotWindow,
    ui: &RowUi,
    big: &BigUi,
    send_ui: &SendUi,
    cx: &mut Context<SongPage>,
) -> Stateful<Div> {
    let t = *theme;
    let id = track.id;
    let cols = ui.cols;
    let frozen = ui.is_frozen(id);

    let head = head(project, track, &t, ui, big, cx);
    let meter = meter_column(
        format!("track-meter-{}", id.0),
        big.views.track(id),
        big.row_h,
        &t,
    );
    let head_cell = head_cell(format!("track-head-{}", id.0), cols.track, &t)
        .child(color_bar(project, track, &t, ui, cx))
        .child(head)
        .child(meter);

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
        .when(frozen, |d| {
            d.bg(Hsla::from(t.accent).opacity(FROZEN_ROW_TINT))
        })
        .when(ui.selected == Some(id), |d| {
            d.bg(track_manage_view::selected_bg(&t))
        })
        .child(if track.kind == TrackKind::Midi {
            track_list::sample_drop(head_cell, id, &t, cx)
        } else {
            head_cell
        })
        .when(cols.inserts > 0.0, |d| {
            d.child(insert_column(track, inserts, frozen, &t, cols, big, cx))
        })
        .when(cols.sends > 0.0, |d| {
            d.child(send_column(
                project, track, sends, &t, cols, big, send_ui, cx,
            ))
        })
        .when(cols.io > 0.0, |d| {
            d.child(io_column(project, track, &t, ui, big, cx))
        });
    track_manage_view::row_handlers(row, id, &t, cx)
}

/// Der Rahmen des Spurkopfs samt Farbstreifen und Pegel.
fn head_cell(selector: String, width: f32, t: &Theme) -> Div {
    div()
        .debug_selector(move || selector.clone())
        .flex()
        .flex_none()
        .w(px(width))
        .h_full()
        .overflow_hidden()
        .border_r_1()
        .border_color(Hsla::from(t.row_separator))
}

/// Der Farbstreifen links: wie das Farbquadrat der niedrigen Zeile greift man daran die Spur
/// oder öffnet die Farbauswahl.
fn color_bar(
    project: &Project,
    track: &Track,
    t: &Theme,
    ui: &RowUi,
    cx: &mut Context<SongPage>,
) -> Stateful<Div> {
    track_list::swatch(project, track, t, ui, cx)
        .w(px(BAR_W))
        .h_full()
        .rounded(px(0.0))
}

/// Die Spalte mit dem senkrechten Pegel.
fn meter_column(
    selector: String,
    bars: Option<&gpui::Entity<LevelBars>>,
    row_h: f32,
    t: &Theme,
) -> Div {
    div()
        .debug_selector(move || selector.clone())
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .w(px(METER_W))
        .h_full()
        .bg(Hsla::from(t.background))
        .child(
            div()
                .flex_none()
                .debug_selector(|| "track-meter-bars".into())
                .h(px(head_meter_h(row_h)))
                .children(bars.cloned()),
        )
}

/// Ein Feld mit Rahmen, [`FIELD_H`] hoch.
fn field(t: &Theme) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_between()
        .gap(px(4.0))
        .w_full()
        .h(px(FIELD_H))
        .px(px(6.0))
        .overflow_hidden()
        .whitespace_nowrap()
        .rounded(px(CHIP_RADIUS))
        .border_1()
        .border_color(Hsla::from(t.border))
        .bg(Hsla::from(t.control))
        .text_size(px(FONT_SMALL))
        .text_color(Hsla::from(t.text))
}

/// Der Pfeil eines Felds mit Auswahl.
fn field_arrow(t: &Theme) -> impl IntoElement {
    icon(Icon::ChevronDown)
        .size(px(FONT_SMALL))
        .flex_none()
        .text_color(Hsla::from(t.text_muted))
}

/// Farbe des Automationsmodus.
fn mode_color(mode: AutoMode, t: &Theme) -> Hsla {
    Hsla::from(match mode {
        AutoMode::Read => t.status_ok,
        AutoMode::Off => t.text_muted,
        AutoMode::Touch | AutoMode::Latch | AutoMode::Write => t.rec,
    })
}

/// Das Feld "Ansicht". `owner` `None` ist der Master.
fn view_field(
    owner: Option<TrackId>,
    label: String,
    t: &Theme,
    cx: &mut Context<SongPage>,
) -> Stateful<Div> {
    let tc = *t;
    let key = owner_key(owner);
    field(t)
        .id(format!("row-view-{key}"))
        .debug_selector(move || format!("row-view-{}", owner_key(owner)))
        .cursor_pointer()
        .hover(|s| s.border_color(Hsla::from(tc.border_strong)))
        .child(div().min_w_0().truncate().child(label))
        .child(field_arrow(t))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|page, _, _, _| page.mark_row_control()),
        )
        .on_click(cx.listener(move |page, event: &gpui::ClickEvent, _, cx| {
            page.open_view_menu(owner, event.position(), cx);
        }))
}

/// Das Feld Automationsmodus: ein Klick schaltet weiter.
fn mode_field(
    owner: Option<TrackId>,
    mode: AutoMode,
    what: String,
    t: &Theme,
    cx: &mut Context<SongPage>,
) -> Stateful<Div> {
    let tc = *t;
    let key = owner_key(owner);
    let tip = SharedString::from(format!(
        "Automation {what}: Klick schaltet den Modus weiter"
    ));
    field(t)
        .id(format!("row-mode-{key}"))
        .debug_selector(move || format!("row-mode-{}", owner_key(owner)))
        .cursor_pointer()
        .hover(|s| s.border_color(Hsla::from(tc.border_strong)))
        .hint(move || NameTip(tip.clone(), tc))
        .child(
            div()
                .text_color(mode_color(mode, t))
                .child(mode_label(mode)),
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|page, _, _, _| page.mark_row_control()),
        )
        .on_click(cx.listener(move |page, _, _, cx| page.cycle_row_mode(owner, cx)))
}

/// Die Kennung der Zeile in den Bezeichnern: die Spur oder "master".
fn owner_key(owner: Option<TrackId>) -> String {
    owner.map_or_else(|| "master".to_owned(), |id| id.0.to_string())
}

/// Der Spurkopf: Name, Knöpfe, Ansicht, Modus und Lautstärke Regler.
fn head(
    project: &Project,
    track: &Track,
    t: &Theme,
    ui: &RowUi,
    big: &BigUi,
    cx: &mut Context<SongPage>,
) -> Div {
    let id = track.id;
    let tc = *t;
    let menu = div()
        .id(format!("track-menu-button-{}", id.0))
        .flex_none()
        .cursor_pointer()
        .rounded(px(CHIP_RADIUS))
        .hover(|s| s.bg(Hsla::from(tc.control)))
        .child(
            icon(Icon::ChevronDown)
                .size(px(ICON_S))
                .text_color(Hsla::from(t.text_muted)),
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |page, event: &MouseDownEvent, _, cx| {
                page.mark_row_control();
                page.open_menu(id, event.position, cx);
            }),
        );
    let dragging = ui.volume_drag == Some(id);
    let name_row = div()
        .flex()
        .flex_none()
        .items_center()
        .h(px(NAME_H))
        .child(track_list::chevron(id, false, t, cx))
        .child(track_manage_view::name(track, ui, t, cx))
        .when(dragging || ui.volume_hover == Some(id), |d| {
            d.child(track_volume_view::value(track, dragging, t))
        })
        .when(ui.is_frozen(id), |d| d.child(track_list::freeze_mark(t)))
        .child(menu);

    let sized = |b: Stateful<Div>| b.w(px(BUTTON_W)).h(px(BUTTON_H));
    let mut buttons = div().flex().flex_none().gap(px(BUTTON_GAP)).h(px(BUTTON_H));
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
    buttons = buttons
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

    let none = LanesShown::default();
    let shown = ui.lanes.unwrap_or(&none);
    let view = shown.inline_target(track);
    let empty = PluginParams::default();
    let label = view_label(project, ui.params.unwrap_or(&empty), track, view);
    let target = view.unwrap_or(AutoTarget::TrackVolume(id));
    let mode = mode_of(project, LaneOwner::Track(id), target);
    let what = view.map_or_else(|| "Lautstärke".to_owned(), |_| label.clone());

    let width = (ui.cols.track - BAR_W - METER_W - 2.0 * HEAD_PAD).max(0.0);
    let bounds = ui.volume_bounds.cloned().unwrap_or_default();
    // Scharfe und mitgehörte Spuren zeigen unten ihren Eingangspegel.
    let extra = big.extra();
    let input_meter = ui.inputs.and_then(|i| i.meter(id)).map(|meter| {
        div()
            .absolute()
            .bottom(px(INPUT_METER_GAP + extra))
            .left(px(HEAD_PAD))
            .right(px(HEAD_PAD))
            .child(meter)
    });
    head_column(extra)
        .relative()
        .children(input_meter)
        .child(name_row)
        .child(buttons)
        .child(view_field(Some(id), label, t, cx))
        .child(mode_field(Some(id), mode, what, t, cx))
        .child(track_volume_view::slider(
            track, width, dragging, &bounds, t, cx,
        ))
}

/// Die Spalte im Spurkopf, in der die Teile untereinander stehen. `extra` bleibt unten frei.
fn head_column(extra: f32) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .h_full()
        .px(px(HEAD_PAD))
        .pt(px(2.0))
        .pb(px(2.0 + extra))
        .justify_center()
        .gap(px(HEAD_GAP))
}

/// Eine Spalte mit Plätzen untereinander, `below` bleibt unten frei.
fn slot_column(width: f32, below: f32, t: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .justify_center()
        .gap(px(SLOT_GAP))
        .w(px(width))
        .h_full()
        .px(px(CELL_PAD_X))
        .pb(px(below))
        .overflow_hidden()
        .border_r_1()
        .border_color(Hsla::from(t.row_separator))
}

/// Ein Platz mit seinem Buchstaben, `used` heißt belegt.
fn slot_face(slot: usize, used: bool, t: &Theme) -> Div {
    let face = div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(5.0))
        .w_full()
        .h(px(FIELD_H))
        .px(px(5.0))
        .overflow_hidden()
        .whitespace_nowrap()
        .rounded(px(CHIP_RADIUS))
        .border_1()
        .text_size(px(FONT_SMALL));
    let face = if used {
        face.bg(Hsla::from(t.control))
            .border_color(Hsla::from(t.border_strong))
            .text_color(Hsla::from(t.text))
    } else {
        face.bg(Hsla::from(t.control).opacity(EMPTY_SLOT_OPACITY))
            .border_color(gpui::transparent_black())
            .text_color(Hsla::from(t.text_muted))
    };
    face.child(
        div()
            .flex_none()
            .w(px(LETTER_W))
            .text_color(Hsla::from(t.text_dim))
            .child(slot_widgets::letter(slot)),
    )
}

/// Der Name eines belegten Platzes, er nimmt den Rest der Breite.
fn slot_name(name: &str) -> Div {
    div().flex_1().min_w_0().truncate().child(name.to_string())
}

/// Der Ring eines umgangenen Plugins.
fn bypass_mark(t: &Theme) -> Div {
    div()
        .flex_none()
        .size(px(7.0))
        .rounded_full()
        .border_1()
        .border_color(Hsla::from(t.text_dim))
}

/// Die Spalte INSERTS: die Plätze des Fensters untereinander.
fn insert_column(
    track: &Track,
    window: SlotWindow,
    frozen: bool,
    t: &Theme,
    cols: ColumnWidths,
    big: &BigUi,
    cx: &mut Context<SongPage>,
) -> Div {
    let id = track.id;
    let mut column = slot_column(cols.inserts, big.slot_space(window), t)
        .debug_selector(move || format!("insert-cell-{}", id.0))
        // Auch neben einem Platz kein Spurmenü.
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|page, _, _, _| page.mark_row_control()),
        );
    for slot in window.range() {
        column = column.child(match track.inserts.get(slot) {
            Some(Slot::Plugin { name, bypass, .. }) => {
                let mut face = slot_face(slot, true, t).child(slot_name(name));
                if *bypass {
                    face = face
                        .text_color(Hsla::from(t.text_dim))
                        .child(bypass_mark(t));
                }
                slot_widgets::wire_insert_chip(face, id, slot, name, t, cx)
                    // Eingefroren wirken die Inserts nicht (ADR 0043).
                    .when(frozen, |c| c.opacity(FROZEN_CHIP_OPACITY))
            }
            _ => slot_widgets::wire_insert_plus(slot_face(slot, false, t), id, slot, t, cx),
        });
    }
    column
}

/// Die Spalte SENDS: Ziel, Pegel in dB und kleiner Balken. Send Spuren haben keine Sends.
// Projekt, Spur, Fenster, Theme und beide Ansicht Zustände, siehe `row`.
#[allow(clippy::too_many_arguments)]
fn send_column(
    project: &Project,
    track: &Track,
    window: SlotWindow,
    t: &Theme,
    cols: ColumnWidths,
    big: &BigUi,
    send_ui: &SendUi,
    cx: &mut Context<SongPage>,
) -> Div {
    let id = track.id;
    let mut column = slot_column(cols.sends, big.slot_space(window), t)
        .debug_selector(move || format!("send-cell-{}", id.0))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|page, _, _, _| page.mark_row_control()),
        );
    if !can_have_sends(track) {
        return column;
    }
    for slot in window.range() {
        let send = track.sends.get(slot);
        let target = send.and_then(|s| s.target);
        column = column.child(match (send, target) {
            (Some(send), Some(target)) => {
                let name = project.track(target).map_or("?", |t| t.name.as_str());
                let mut face = slot_face(slot, true, t)
                    .child(slot_name(name))
                    .child(
                        div()
                            .flex_none()
                            .text_color(Hsla::from(t.text_muted))
                            .child(format_db(send.level_db)),
                    )
                    .children(big.views.send(id, slot).cloned());
                if send_ui.open == Some((id, slot)) {
                    face = face.border_color(Hsla::from(t.accent));
                }
                if send.mute {
                    face = face.text_color(Hsla::from(t.text_dim));
                }
                slot_widgets::wire_send_chip(face, id, slot, &send_ui.bounds, cx)
            }
            _ => slot_widgets::wire_send_plus(
                slot_face(slot, false, t),
                id,
                slot,
                &send_ui.bounds,
                t,
                cx,
            ),
        });
    }
    column
}

/// Die Spalte I/O: Eingang, Ausgang, darunter Vol und Pan.
fn io_column(
    project: &Project,
    track: &Track,
    t: &Theme,
    ui: &RowUi,
    big: &BigUi,
    cx: &mut Context<SongPage>,
) -> Div {
    let id = track.id;
    let tc = *t;
    let output = field(t)
        .id(format!("io-output-{}", id.0))
        .debug_selector(move || format!("io-output-{}", id.0))
        .cursor_pointer()
        .hover(|s| s.border_color(Hsla::from(tc.border_strong)))
        .hint(move || NameTip("Ausgang der Spur".into(), tc))
        .child(div().min_w_0().truncate().child(output_label(project, id)))
        .child(field_arrow(t))
        .on_click(cx.listener(move |page, event: &gpui::ClickEvent, _, cx| {
            page.open_output_menu(id, event.position(), cx);
        }));
    let values = value_box(t)
        .child(value_row(
            Some(id),
            ValueField::Volume,
            track.volume_db,
            t,
            big,
            cx,
        ))
        .child(value_row(Some(id), ValueField::Pan, track.pan, t, big, cx));
    io_cell(format!("io-cell-{}", id.0), ui.cols.io, big.extra(), t, cx)
        .child(input_field(track, ui, t, cx))
        .child(output)
        .child(values)
        .children(latency_line(Some(id), ui.cols.io, big))
        .children(value_drag_listener(Some(id), big, cx))
}

/// Die Latenz der Effekte unter den Werten, nur wo sie nichts verdrängt.
fn latency_line(
    owner: Option<TrackId>,
    column_w: f32,
    big: &BigUi,
) -> Option<gpui::Entity<latency::LatencyLine>> {
    let fits = latency::fits(column_w, big.row_h);
    big.views.latency.get(owner).filter(|_| fits).cloned()
}

/// Das Feld Eingang. Bei Audio Spuren öffnet ein Klick die Wahl der Shell (ADR 0082), MIDI
/// und Send Spuren haben keinen Audio Eingang.
fn input_field(track: &Track, ui: &RowUi, t: &Theme, cx: &mut Context<SongPage>) -> Stateful<Div> {
    let id = track.id;
    let tc = *t;
    let inputs = ui.inputs.cloned().unwrap_or_default();
    let text = input_text(track, inputs.ports.as_deref());
    let field = field(t)
        .id(format!("io-input-{}", id.0))
        .debug_selector(move || format!("io-input-{}", id.0))
        .child(div().min_w_0().truncate().child(text.clone()));
    if !has_monitor_button(track) {
        return field;
    }
    let tip = gpui::SharedString::from(format!("Eingang: {text}"));
    field
        .cursor_pointer()
        // Der gewählte Eingang fehlt am Gerät, es gilt der globale.
        .when(inputs.missing(track), |f| {
            f.border_color(Hsla::from(tc.meter_warn))
        })
        .hover(|s| s.border_color(Hsla::from(tc.border_strong)))
        .hint(move || NameTip(tip.clone(), tc))
        .child(field_arrow(t))
        .on_click(cx.listener(move |page, event: &gpui::ClickEvent, _, cx| {
            page.choose_input(id, event.position(), cx);
        }))
}

/// Der Rahmen der Zelle I/O, `extra` bleibt unten frei.
fn io_cell(selector: String, width: f32, extra: f32, t: &Theme, cx: &mut Context<SongPage>) -> Div {
    div()
        .debug_selector(move || selector.clone())
        .relative()
        .flex()
        .flex_col()
        .flex_none()
        .justify_center()
        .gap(px(SLOT_GAP))
        .w(px(width))
        .h_full()
        .px(px(CELL_PAD_X))
        .pt(px(CELL_PAD_Y))
        .pb(px(CELL_PAD_Y + extra))
        .overflow_hidden()
        .border_r_1()
        .border_color(Hsla::from(t.row_separator))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|page, _, _, _| page.mark_row_control()),
        )
}

/// Der Kasten um Vol und Pan.
fn value_box(t: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .mt(px(3.0))
        .p(px(3.0))
        .rounded(px(CHIP_RADIUS))
        .border_1()
        .border_color(Hsla::from(t.border))
        .bg(Hsla::from(t.background))
}

/// Eine Zeile Vol oder Pan: ziehen ändert den Wert, ein Doppelklick tippt ihn.
fn value_row(
    owner: Option<TrackId>,
    which: ValueField,
    value: f32,
    t: &Theme,
    big: &BigUi,
    cx: &mut Context<SongPage>,
) -> Stateful<Div> {
    let tc = *t;
    let (short, label) = match which {
        ValueField::Volume => ("vol", "Vol"),
        ValueField::Pan => ("pan", "Pan"),
    };
    let key = owner_key(owner);
    let row = div()
        .id(format!("io-{short}-{key}"))
        .debug_selector(move || format!("io-{short}-{}", owner_key(owner)))
        .flex()
        .flex_none()
        .items_center()
        .justify_between()
        .h(px(VALUE_H))
        .px(px(4.0))
        .rounded(px(CHIP_RADIUS))
        .text_size(px(FONT_LABEL))
        .child(div().text_color(Hsla::from(t.text_muted)).child(label));
    match big.typing {
        Some((o, f, text, focus)) if o == owner && f == which => row.child(
            div()
                .id(format!("io-{short}-input-{key}"))
                .key_context("TrackRename")
                .track_focus(focus)
                .flex()
                .justify_end()
                .flex_1()
                .min_w_0()
                .ml(px(4.0))
                .overflow_hidden()
                .whitespace_nowrap()
                .rounded(px(CHIP_RADIUS))
                .bg(Hsla::from(t.control))
                .child(typed(text.to_owned()))
                .on_key_down(cx.listener(|page, event, _, cx| page.on_value_key(event, cx)))
                // Solange die Eingabe läuft, starten die Kürzel nichts.
                .on_action(cx.listener(|_, _: &TogglePlay, _, _| {}))
                .on_action(cx.listener(|_, _: &TogglePage, _, _| {}))
                .on_action(cx.listener(|_, _: &ShowMixer, _, _| {}))
                .on_action(cx.listener(|_, _: &ToggleMixerFull, _, _| {}))
                .on_action(cx.listener(|_, _: &Undo, _, _| {}))
                .on_action(cx.listener(|_, _: &Redo, _, _| {}))
                .on_action(cx.listener(|_, _: &OpenCommandPalette, _, _| {}))
                .on_action(cx.listener(|_, _: &track_manage_view::RenameTrack, _, _| {}))
                .on_mouse_down_out(cx.listener(|page, _, _, cx| page.commit_value(cx))),
        ),
        _ => row
            .cursor_ns_resize()
            .hover(|s| s.bg(Hsla::from(tc.control)))
            .child(
                div()
                    .text_color(Hsla::from(t.accent))
                    .child(value_text(which, value)),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |page, event: &MouseDownEvent, _, cx| {
                    let y = f32::from(event.position.y);
                    let fine = event.modifiers.shift;
                    page.value_down(owner, which, y, event.click_count, fine, cx);
                }),
            ),
    }
}

/// Solange an einem Wert der Zeile gezogen wird, hört sie im ganzen Fenster auf die Maus.
fn value_drag_listener(
    owner: Option<TrackId>,
    big: &BigUi,
    cx: &mut Context<SongPage>,
) -> Option<AnyElement> {
    big.dragging.filter(|(o, _)| *o == owner)?;
    let page = cx.entity();
    Some(
        canvas(
            |_, _, _| {},
            move |_, (), window, _| {
                let moved = page.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble {
                        let y = f32::from(event.position.y);
                        let pressed = event.pressed_button == Some(MouseButton::Left);
                        moved.update(cx, |page, cx| {
                            page.value_move(y, event.modifiers.shift, pressed, cx);
                        });
                    }
                });
                let released = page.clone();
                window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble {
                        released.update(cx, |page, cx| page.value_up(cx));
                    }
                });
            },
        )
        .absolute()
        .size_0()
        .into_any_element(),
    )
}

/// Die große Master Zeile: Name, Automation, Regler, Pegel, Inserts und in I/O nur Ausgang und
/// Vol.
// Projekt, Zustand, Theme, Fenster, Breiten und beide Ansicht Zustände, siehe `row`.
#[allow(clippy::too_many_arguments)]
pub fn master_row(
    project: &Project,
    state: &MasterState,
    theme: &Theme,
    window: SlotWindow,
    cols: ColumnWidths,
    big: &BigUi,
    chevron: AnyElement,
    cx: &mut Context<SongPage>,
) -> Stateful<Div> {
    let t = *theme;
    let name_row = div()
        .flex()
        .flex_none()
        .items_center()
        .h(px(NAME_H))
        .child(chevron)
        .child(
            div()
                .debug_selector(|| "master-label".into())
                .flex_none()
                .ml(px(4.0))
                .whitespace_nowrap()
                .text_size(px(FONT_TRACK))
                .child(MASTER_LABEL),
        )
        .child(
            div()
                .debug_selector(|| "master-value".into())
                .flex_none()
                .pl(px(4.0))
                .text_size(px(FONT_SMALL))
                .text_color(Hsla::from(t.text_muted))
                .whitespace_nowrap()
                .child(format_db(state.db)),
        );
    let mode = mode_of(project, LaneOwner::Master, AutoTarget::MasterVolume);
    let width = (cols.track - BAR_W - METER_W - 2.0 * HEAD_PAD).max(0.0);
    let column = head_column(big.extra())
        .child(name_row)
        // Ohne Knöpfe, ihr Platz bleibt: so stehen die Felder wie bei den Spuren.
        .child(div().flex_none().h(px(BUTTON_H)))
        .child(view_field(None, "Automation".to_owned(), &t, cx))
        .child(mode_field(None, mode, "Lautstärke".to_owned(), &t, cx))
        .child(master_row_view::slider(state, width, &t, cx));
    let head = head_cell("master-name-cell".to_owned(), cols.track, &t)
        .id("master-name-cell")
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|page, event: &MouseDownEvent, _, cx| {
                page.open_master_auto_menu(event.position, cx);
            }),
        )
        .child(
            div()
                .flex_none()
                .w(px(BAR_W))
                .h_full()
                .bg(Hsla::from(t.text_dim)),
        )
        .child(column)
        .child(meter_column(
            "track-meter-master".to_owned(),
            big.views.master(),
            big.row_h,
            &t,
        ));

    let mut inserts = slot_column(cols.inserts, big.slot_space(window), &t);
    if cols.inserts > 0.0 {
        for cell in master_row::cells(project, window) {
            let slot = cell.slot;
            inserts = inserts.child(match cell.name {
                Some(name) => {
                    let mut face = slot_face(slot, true, &t).child(slot_name(name));
                    if cell.bypassed {
                        face = face
                            .text_color(Hsla::from(t.text_dim))
                            .child(bypass_mark(&t));
                    }
                    let drag = FxDrag {
                        source: FxSource::Slot {
                            owner: FxOwner::Master,
                            slot,
                        },
                        label: name.to_string(),
                    };
                    let chip = face
                        .id(format!("master-insert-chip-{slot}"))
                        .debug_selector(move || format!("master-insert-chip-{slot}"));
                    let chip = fxdrop::drag_source(slot_widgets::name_tip(chip, name, t), drag, t);
                    master_row_view::wire_insert_chip(chip, slot, &t, cx)
                }
                None => {
                    let face = slot_face(slot, false, &t)
                        .id(format!("master-insert-plus-{slot}"))
                        .debug_selector(move || format!("master-insert-plus-{slot}"));
                    master_row_view::wire_insert_plus(face, slot, &t, cx)
                }
            });
        }
    }

    let output = field(&t)
        .debug_selector(|| "io-output-master".into())
        .child(div().min_w_0().truncate().child(state.output.clone()));
    let io = io_cell("io-cell-master".to_owned(), cols.io, big.extra(), &t, cx)
        .child(output)
        .child(value_box(&t).child(value_row(None, ValueField::Volume, state.db, &t, big, cx)))
        .children(latency_line(None, cols.io, big))
        .children(value_drag_listener(None, big, cx));

    div()
        .id("master-row")
        .debug_selector(|| "master-row".into())
        .flex()
        .flex_none()
        .w(px(cols.total()))
        .h(px(big.row_h))
        .border_b_1()
        .border_color(Hsla::from(t.border_strong))
        .text_color(Hsla::from(t.text))
        .child(head)
        .when(cols.inserts > 0.0, |d| d.child(inserts))
        .when(cols.sends > 0.0, |d| {
            d.child(slot_column(cols.sends, 0.0, &t))
        })
        .when(cols.io > 0.0, |d| d.child(io))
}
