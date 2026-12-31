//! Bausteine für Insert und Send Plätze: Chips, "+" Felder und ganze Zeilen eines Platzes.
//!
//! Die Spalten der Spurliste, die Seitenleiste der Song Seite und der Insert Stack im Kanal
//! Inspektor des Vollbild Mixers (`mixer::full::inspector`) zeichnen damit. Wer sie
//! zeigt, setzt [`SlotHost`] um und entscheidet, was ein Klick bewirkt: die Song Seite wendet
//! Edits direkt an, der Mixer meldet `MixerEvent`s an die Shell.

use gpui::{
    ClickEvent, Context, Div, Hsla, InteractiveElement, MouseButton, MouseDownEvent, ParentElement,
    Pixels, Point, Stateful, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder, px,
};
use rustdaw_model::TrackId;

use crate::assets::{Icon, icon};
use crate::design::{
    CHIP_GAP, CHIP_H, CHIP_PAD_X, CHIP_RADIUS, FONT_CHIP, FONT_SMALL, ICON_S, PLUS_MIN_W, PLUS_W,
    SEND_CHIP_GAP, SEND_CHIP_H, SEND_CHIP_PAD_X,
};
use crate::fxdrop::{self, FxDrag, FxOwner, FxSource, FxTarget, SlotTip};
use crate::song::insert_fit::{self, Fit};
use crate::song::inserts::ChipAction;
use crate::song::send_overlay::ChipBounds;
use crate::song::track_list::SendChip;
use crate::song::track_view::InsertRow;
use crate::theme::Theme;
use crate::widgets::floating::Floating;

/// Buchstaben der Plätze A bis J, ohne Allokation beim Zeichnen.
const LETTERS: [&str; 10] = ["A", "B", "C", "D", "E", "F", "G", "H", "I", "J"];
/// Kleinste Breite eines Insert Chips, schmale Spalten kürzen den Namen darauf.
const CHIP_MIN_W: f32 = 28.0;
/// Kleinste Breite eines Send Chips in einer schmalen Spalte.
const SEND_CHIP_MIN_W: f32 = 44.0;
/// Breite der Spalte mit dem Buchstaben des Platzes in einer Zeile.
const LETTER_W: f32 = 14.0;
/// Seitenlänge der kleinen Knöpfe Bypass und Entfernen in einer Zeile.
const ROW_BUTTON: f32 = 20.0;
/// Durchmesser des Bypass Rings.
const RING: f32 = 10.0;

/// Wer Insert und Send Plätze zeigt, setzt ihre Klicks um.
pub trait SlotHost: Sized + 'static {
    /// Linksklick auf einen belegten Insert Platz: das Effektfenster öffnen.
    fn open_insert_effect(
        &mut self,
        track: TrackId,
        slot: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    );
    /// Klick auf einen freien Insert Platz: die Effektauswahl an der Stelle `at` öffnen.
    fn open_insert_menu_at(
        &mut self,
        track: TrackId,
        slot: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    );
    /// Rechtsklick auf einen Insert Platz an der Stelle `at`: das Menü des Effekts öffnen.
    fn open_insert_context(
        &mut self,
        track: TrackId,
        slot: usize,
        at: Point<Pixels>,
        cx: &mut Context<Self>,
    );
    /// Eine Aktion direkt am Insert Platz (Knöpfe Bypass und Entfernen einer Zeile).
    fn insert_slot_action(
        &mut self,
        track: TrackId,
        slot: usize,
        action: ChipAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    );
    /// Linksklick auf einen Send Chip: das Send Fenster (Pegel, Pan, Ziel) öffnen.
    fn open_send_window(
        &mut self,
        track: TrackId,
        slot: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    );
    /// Rechtsklick auf einen Send Chip: das Menü an der Stelle `at` öffnen.
    fn open_send_menu_at(
        &mut self,
        track: TrackId,
        slot: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    );
    /// Klick auf das "+" eines freien Send Platzes: die Auswahl der Send Spuren öffnen.
    fn open_send_add(
        &mut self,
        track: TrackId,
        slot: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    );
    /// Ein Send direkt entfernen (Knopf Entfernen einer Zeile).
    fn remove_send(&mut self, track: TrackId, slot: usize, cx: &mut Context<Self>);
    /// Ein Effekt wurde auf einen Insert Platz gezogen, `copy` heißt kopieren statt verschieben.
    fn drop_fx(&mut self, target: FxTarget, drag: &FxDrag, copy: bool, cx: &mut Context<Self>);
}

/// Der Buchstabe des Platzes, `?` außerhalb von A bis J.
pub fn letter(slot: usize) -> &'static str {
    LETTERS.get(slot).copied().unwrap_or("?")
}

/// Ein Insert Chip mit dem Namen des Plugins.
pub fn chip(name: &str, t: &Theme) -> Div {
    div()
        .flex()
        .flex_shrink_1()
        .min_w(px(CHIP_MIN_W))
        .overflow_hidden()
        .items_center()
        .h(px(CHIP_H))
        .px(px(CHIP_PAD_X))
        .rounded(px(CHIP_RADIUS))
        .border_1()
        .border_color(Hsla::from(t.border))
        .bg(Hsla::from(t.control))
        .text_size(px(FONT_CHIP))
        .text_color(Hsla::from(t.text))
        .child(div().min_w_0().truncate().child(name.to_string()))
}

/// Der Chip eines Platzes der Spurliste. Mit `fit` ist er so breit wie sein Platz, zeigt
/// notfalls das Kürzel und schneidet hart ab statt mit drei Punkten.
pub fn chip_in(name: &str, fit: Option<Fit>, t: &Theme) -> Div {
    let Some(fit) = fit else {
        return chip(name, t);
    };
    let (text, size) = insert_fit::label(name, fit);
    div()
        .flex()
        .flex_none()
        .w(px(fit.cell))
        .overflow_hidden()
        .items_center()
        .justify_center()
        .h(px(CHIP_H))
        .px(px(fit.chip_pad))
        .rounded(px(CHIP_RADIUS))
        .border_1()
        .border_color(Hsla::from(t.border))
        .bg(Hsla::from(t.control))
        .whitespace_nowrap()
        .text_size(px(size))
        .text_color(Hsla::from(t.text))
        .child(text)
}

/// Das Plus Feld eines Platzes der Spurliste, mit `fit` so breit wie die Chips daneben.
pub fn size_plus(plus: Stateful<Div>, fit: Option<Fit>) -> Stateful<Div> {
    match fit {
        Some(fit) => plus.flex_none().w(px(fit.cell)).min_w(px(0.0)),
        None => plus,
    }
}

/// Der volle Name am Chip, er bleibt lesbar, wenn dort nur das Kürzel steht.
pub fn name_tip(chip: Stateful<Div>, name: &str, t: Theme) -> Stateful<Div> {
    let name = name.to_string();
    let tip = gpui::SharedString::from(format!("{name} · Rechtsklick: Menü"));
    chip.hint(move || SlotTip(tip.clone(), t))
}

/// Das Plus Feld für einen freien Platz. Es schrumpft, wenn die Chips den Platz brauchen.
pub fn plus(t: &Theme) -> Div {
    div()
        .flex()
        .flex_shrink_1()
        .items_center()
        .justify_center()
        .w(px(PLUS_W))
        .min_w(px(PLUS_MIN_W))
        .h(px(CHIP_H))
        .overflow_hidden()
        .child(
            icon(Icon::Plus)
                .size(px(ICON_S))
                .flex_none()
                .text_color(Hsla::from(t.text_muted)),
        )
}

/// Macht einen Insert Platz zum Ziel für gezogene Effekte.
fn slot_drop_zone<H: SlotHost>(
    el: Stateful<Div>,
    track: TrackId,
    slot: usize,
    occupied: bool,
    t: &Theme,
    cx: &mut Context<H>,
) -> Stateful<Div> {
    let this = cx.entity().downgrade();
    let target = FxTarget::Slot(track, slot);
    fxdrop::drop_zone(el, t, target, occupied, move |drag, copy, _, cx| {
        let drag = drag.clone();
        this.update(cx, |host, cx| host.drop_fx(target, &drag, copy, cx))
            .ok();
    })
}

/// Ein anklickbarer Insert Chip: Linksklick öffnet das Effektfenster, Rechtsklick das Menü des
/// Effekts. Ein umgangenes Plugin (Bypass) ist gedimmt.
pub fn insert_chip<H: SlotHost>(
    track: TrackId,
    slot: usize,
    name: &str,
    bypassed: bool,
    fit: Option<Fit>,
    t: &Theme,
    cx: &mut Context<H>,
) -> Stateful<Div> {
    let mut c = chip_in(name, fit, t);
    if bypassed {
        c = c.text_color(Hsla::from(t.text_dim));
    }
    wire_insert_chip(c, track, slot, name, t, cx)
}

/// Hängt Klicks, Ziehen und Ablegen eines belegten Insert Platzes an `face`.
pub fn wire_insert_chip<H: SlotHost>(
    face: Div,
    track: TrackId,
    slot: usize,
    name: &str,
    t: &Theme,
    cx: &mut Context<H>,
) -> Stateful<Div> {
    let tc = *t;
    let c = face
        .id(format!("insert-chip-{}-{slot}", track.0))
        .debug_selector(move || format!("insert-chip-{}-{slot}", track.0))
        .cursor_pointer()
        .hover(|s| s.border_color(Hsla::from(tc.border_strong)));
    let drag = FxDrag {
        source: FxSource::Slot {
            owner: FxOwner::Track(track),
            slot,
        },
        label: name.to_string(),
    };
    let c = fxdrop::drag_source(name_tip(c, name, tc), drag, tc);
    let c = slot_drop_zone(c, track, slot, true, &tc, cx);
    c.on_click(cx.listener(move |host, _: &ClickEvent, window, cx| {
        host.open_insert_effect(track, slot, window, cx);
    }))
    .on_mouse_down(
        MouseButton::Right,
        cx.listener(move |host, e: &MouseDownEvent, _, cx| {
            // Sonst öffnet die Zeile darunter das Spurmenü.
            cx.stop_propagation();
            host.open_insert_context(track, slot, e.position, cx);
        }),
    )
}

/// Das anklickbare Plus Feld eines freien Insert Platzes, es öffnet die Effektauswahl.
pub fn insert_plus<H: SlotHost>(
    track: TrackId,
    slot: usize,
    t: &Theme,
    cx: &mut Context<H>,
) -> Stateful<Div> {
    wire_insert_plus(plus(t), track, slot, t, cx)
}

/// Hängt Klick und Ablegen eines freien Insert Platzes an `face`.
pub fn wire_insert_plus<H: SlotHost>(
    face: Div,
    track: TrackId,
    slot: usize,
    t: &Theme,
    cx: &mut Context<H>,
) -> Stateful<Div> {
    let tc = *t;
    let zone = face
        .id(format!("insert-plus-{}-{slot}", track.0))
        .debug_selector(move || format!("insert-plus-{}-{slot}", track.0))
        .cursor_pointer()
        .hover(|s| s.bg(Hsla::from(tc.control)));
    slot_drop_zone(zone, track, slot, false, &tc, cx)
        .on_click(cx.listener(move |host, e: &ClickEvent, window, cx| {
            host.open_insert_menu_at(track, slot, e.position(), window, cx);
        }))
        // Auch ein freier Platz öffnet nie das Spurmenü.
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |host, e: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                host.open_insert_context(track, slot, e.position, cx);
            }),
        )
}

/// Ein Send Chip: Name des Ziels und der Pegel in kleiner Schrift. Ein Klick öffnet das Send
/// Fenster, ein Rechtsklick das Menü zum Entfernen. Solange das Fenster offen ist, hat der
/// Chip einen Akzentrahmen (`selected`). Der Chip legt seine Lage in `bounds` ab, dort setzt
/// das Send Fenster an.
pub fn send_chip<H: SlotHost>(
    track: TrackId,
    send: &SendChip,
    selected: bool,
    bounds: &ChipBounds,
    t: &Theme,
    cx: &mut Context<H>,
) -> Stateful<Div> {
    let slot = send.slot;
    let face = div()
        .flex()
        .flex_shrink_1()
        .min_w(px(SEND_CHIP_MIN_W))
        .overflow_hidden()
        .items_center()
        .gap(px(SEND_CHIP_GAP))
        .h(px(SEND_CHIP_H))
        .px(px(SEND_CHIP_PAD_X))
        .rounded(px(CHIP_RADIUS))
        .border_1()
        .border_color(Hsla::from(if selected { t.accent } else { t.border }))
        .bg(Hsla::from(t.control))
        .whitespace_nowrap()
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_size(px(FONT_CHIP))
                .text_color(Hsla::from(t.text))
                .child(send.name.clone()),
        )
        .child(
            div()
                .text_size(px(FONT_SMALL))
                .text_color(Hsla::from(t.text_muted))
                .child(send.level.clone()),
        );
    wire_send_chip(face, track, slot, bounds, cx)
}

/// Hängt Lagemessung und Klicks eines belegten Send Platzes an `face`.
pub fn wire_send_chip<H: SlotHost>(
    face: Div,
    track: TrackId,
    slot: usize,
    bounds: &ChipBounds,
    cx: &mut Context<H>,
) -> Stateful<Div> {
    face.id(format!("send-chip-{}-{slot}", track.0))
        .debug_selector(move || format!("send-chip-{}-{slot}", track.0))
        .relative()
        .cursor_pointer()
        .child(bounds.measure(track, slot))
        .on_click(cx.listener(move |host, _, window, cx| {
            host.open_send_window(track, slot, window, cx);
        }))
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |host, event: &MouseDownEvent, window, cx| {
                host.open_send_menu_at(track, slot, event.position, window, cx);
            }),
        )
}

/// Das "+" eines freien Send Platzes: ein Klick öffnet die Auswahl der Send Spuren.
pub fn send_plus<H: SlotHost>(
    track: TrackId,
    slot: usize,
    bounds: &ChipBounds,
    t: &Theme,
    cx: &mut Context<H>,
) -> Stateful<Div> {
    wire_send_plus(plus(t), track, slot, bounds, t, cx)
}

/// Hängt Lagemessung und Klick eines freien Send Platzes an `face`.
pub fn wire_send_plus<H: SlotHost>(
    face: Div,
    track: TrackId,
    slot: usize,
    bounds: &ChipBounds,
    t: &Theme,
    cx: &mut Context<H>,
) -> Stateful<Div> {
    let t = *t;
    face.id(format!("send-plus-{}-{slot}", track.0))
        .debug_selector(move || format!("send-plus-{}-{slot}", track.0))
        .relative()
        .cursor_pointer()
        .hover(|s| s.bg(Hsla::from(t.control)))
        .child(bounds.measure(track, slot))
        .on_click(cx.listener(move |host, event: &ClickEvent, window, cx| {
            host.open_send_add(track, slot, event.position(), window, cx);
        }))
}

/// Gerüst einer Zeile: Buchstabe des Platzes, dann der Inhalt.
fn slot_row(id: String, slot: usize, t: &Theme) -> Stateful<Div> {
    let selector = id.clone();
    div()
        .id(id)
        .debug_selector(move || selector)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(CHIP_GAP))
        .w_full()
        .h(px(SEND_CHIP_H + 4.0))
        .child(
            div()
                .flex_none()
                .w(px(LETTER_W))
                .text_size(px(FONT_SMALL))
                .text_color(Hsla::from(t.text_muted))
                .child(letter(slot)),
        )
}

/// Ein kleiner Knopf am Ende einer Zeile. Er hält den Klick bei sich, damit der Chip darunter
/// nichts davon merkt.
fn row_button(id: String, t: &Theme) -> Stateful<Div> {
    let t = *t;
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(ROW_BUTTON))
        .rounded(px(CHIP_RADIUS))
        .cursor_pointer()
        .hover(move |s| s.bg(Hsla::from(t.control)))
}

/// Eine ganze Zeile eines Insert Platzes für Listen mit allen zehn Plätzen (Seitenleiste,
/// Inspektor): Buchstabe, Chip oder "+" in voller Breite, dazu bei belegtem Platz die Knöpfe
/// Bypass (Ring, voll im Akzent solange das Plugin wirkt) und Entfernen.
pub fn insert_slot_row<H: SlotHost>(
    track: TrackId,
    row: &InsertRow<'_>,
    t: &Theme,
    cx: &mut Context<H>,
) -> Stateful<Div> {
    let slot = row.slot;
    let base = slot_row(format!("insert-row-{}-{slot}", track.0), slot, t);
    let Some(name) = row.name else {
        return base.child(insert_plus(track, slot, t, cx).flex_1().justify_start());
    };
    let active = !row.bypassed;
    let ring = div()
        .size(px(RING))
        .rounded_full()
        .border_2()
        .border_color(Hsla::from(if active { t.accent } else { t.text_dim }))
        .when(active, |d| d.bg(Hsla::from(t.accent)));
    base.child(insert_chip(track, slot, name, row.bypassed, None, t, cx).flex_1())
        .child(
            row_button(format!("insert-bypass-{}-{slot}", track.0), t)
                .child(ring)
                .on_click(cx.listener(move |host, _, window, cx| {
                    host.insert_slot_action(track, slot, ChipAction::ToggleBypass, window, cx);
                })),
        )
        .child(
            row_button(format!("insert-remove-{}-{slot}", track.0), t)
                .child(
                    icon(Icon::Close)
                        .size(px(ICON_S))
                        .text_color(Hsla::from(t.text_muted)),
                )
                .on_click(cx.listener(move |host, _, window, cx| {
                    host.insert_slot_action(track, slot, ChipAction::Remove, window, cx);
                })),
        )
}

/// Eine ganze Zeile eines Send Platzes für Listen mit allen zehn Plätzen: Buchstabe, Chip oder
/// "+" in voller Breite, bei belegtem Platz dazu der Knopf Entfernen.
pub fn send_slot_row<H: SlotHost>(
    track: TrackId,
    slot: usize,
    send: Option<&SendChip>,
    selected: bool,
    bounds: &ChipBounds,
    t: &Theme,
    cx: &mut Context<H>,
) -> Stateful<Div> {
    let base = slot_row(format!("send-row-{}-{slot}", track.0), slot, t);
    let Some(send) = send else {
        return base.child(
            send_plus(track, slot, bounds, t, cx)
                .flex_1()
                .justify_start(),
        );
    };
    base.child(send_chip(track, send, selected, bounds, t, cx).flex_1())
        .child(
            row_button(format!("send-remove-{}-{slot}", track.0), t)
                .child(
                    icon(Icon::Close)
                        .size(px(ICON_S))
                        .text_color(Hsla::from(t.text_muted)),
                )
                .on_click(cx.listener(move |host, _, _, cx| {
                    host.remove_send(track, slot, cx);
                })),
        )
}
