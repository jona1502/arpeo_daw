//! Der Kopf der Spurliste: je Spalte ein Titel, darunter auf der Höhe der Übersichtsleiste die
//! Knöpfe "Pads" und "Abschnitte" und die Wahl der Fenster, neben dem Titel "Spuren" der Knopf
//! des Ansichtsmenüs (`pages::song::view_menu`).

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    Bounds, Context, Div, FontWeight, Hsla, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, ParentElement, Pixels, StatefulInteractiveElement, Styled, canvas, div,
    prelude::FluentBuilder, px,
};

use crate::assets::{Icon, icon};
use crate::design::{
    FONT_LABEL, FONT_SMALL, HEADER_TRACK_PAD_L, ICON_S, INSERTS_PAD_L, SECTION_H, SECTION_TOP,
    SENDS_PAD_L,
};
use crate::mixer::view::NameTip;
use crate::pages::song::SongPage;
use crate::song::slot_choice::SlotColumn;
use crate::song::track_layout::ColumnWidths;
use crate::song::track_list::SlotWindow;
use crate::theme::Theme;
use crate::timeline::arrange::{SECTION_HINT, SECTION_LANE_LABEL};
use crate::widgets::floating::Floating;

/// Titel der Spurspalte.
const TITLE_TRACKS: &str = "Spuren";
/// Titel der Insert Spalte.
const TITLE_INSERTS: &str = "Inserts";
/// Titel der Send Spalte.
const TITLE_SENDS: &str = "Sends";
/// Titel der Spalte der Ein- und Ausgänge.
const TITLE_IO: &str = "I/O";
/// Knopf der Pad Ansicht.
const PADS_LABEL: &str = "Pads";
/// Schalter des Ansichtsmenüs für die Insert Spalte.
pub(crate) const ITEM_INSERTS: &str = TITLE_INSERTS;
/// Schalter des Ansichtsmenüs für die Send Spalte.
pub(crate) const ITEM_SENDS: &str = TITLE_SENDS;
/// Schalter des Ansichtsmenüs für die Seitenleiste.
pub(crate) const ITEM_SIDEBAR: &str = "Seitenleiste";
/// Hinweis am Knopf des Ansichtsmenüs.
const VIEW_HINT: &str = "Ansicht der Spurliste";

/// Höhe der zweiten Reihe: das Band der Übersichtsleiste ohne die Trennlinie des Kopfs.
const ROW_H: f32 = SECTION_H - 1.0;
/// Obere Kante der Titelzeile im Kopf.
const TITLE_TOP: f32 = 18.0;
/// Höhe der Titelzeile.
const TITLE_H: f32 = 26.0;
/// Kantenlänge des Knopfs für das Ansichtsmenü.
const VIEW_BUTTON: f32 = 26.0;
/// Abstand des Knopfs vom rechten Rand der Spurspalte.
const VIEW_BUTTON_PAD_R: f32 = 10.0;
/// Abstand zwischen den Fenstern der Wahl.
const WINDOW_GAP: f32 = 10.0;
/// Durchmesser des Punkts "gemischt" unter der Wahl.
const MIXED_DOT: f32 = 4.0;

/// Was der Kopf zeigt.
pub struct Header {
    /// Höhe des ganzen Kopfs, Platz neben dem Lineal eingeschlossen.
    pub height: f32,
    /// Fenster aller Insert Spalten, `None` heißt gemischt.
    pub inserts: Option<SlotWindow>,
    /// Fenster aller Send Spalten, `None` heißt gemischt.
    pub sends: Option<SlotWindow>,
    /// Breiten der Spalten, eine 0 breite hat keinen Kopf.
    pub cols: ColumnWidths,
    /// Ob gerade ein Pad spielt.
    pub playing: bool,
    /// Knopf des Ansichtsmenüs und wo er liegt. `None` in der kompakten Ansicht.
    pub view_button: Option<Rc<Cell<Bounds<Pixels>>>>,
}

/// Zeichnet den Kopf der Spurliste.
pub fn header(theme: &Theme, head: Header, cx: &mut Context<SongPage>) -> Div {
    let t = *theme;
    let cols = head.cols;
    let column = |key: &'static str, w: f32, title: &'static str, pad_l: f32| {
        div()
            .debug_selector(move || format!("header-column-{key}"))
            .relative()
            .flex_none()
            .w(px(w))
            .h_full()
            .overflow_hidden()
            .child(
                div()
                    .absolute()
                    .top(px(TITLE_TOP))
                    .left(px(pad_l))
                    .h(px(TITLE_H))
                    .flex()
                    .items_center()
                    .whitespace_nowrap()
                    .text_size(px(FONT_LABEL))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(Hsla::from(t.text))
                    .debug_selector(move || format!("header-title-{key}"))
                    .child(title),
            )
    };
    let tracks = column("tracks", cols.track, TITLE_TRACKS, HEADER_TRACK_PAD_L)
        .children(head.view_button.map(|bounds| view_button(&t, bounds, cx)))
        .child(section_lane_label(&t, head.playing, cx));
    div()
        .debug_selector(|| "list-header".into())
        .flex()
        .flex_none()
        .w(px(cols.total()))
        .h(px(head.height))
        .bg(Hsla::from(t.surface))
        .border_b_1()
        .border_color(Hsla::from(t.border))
        .child(tracks)
        .when(cols.inserts > 0.0, |d| {
            d.child(
                column("inserts", cols.inserts, TITLE_INSERTS, INSERTS_PAD_L).child(window_toggle(
                    SlotColumn::Inserts,
                    "inserts-window",
                    head.inserts,
                    INSERTS_PAD_L,
                    &t,
                    cx,
                    SongPage::set_insert_window,
                )),
            )
        })
        .when(cols.sends > 0.0, |d| {
            d.child(
                column("sends", cols.sends, TITLE_SENDS, SENDS_PAD_L).child(window_toggle(
                    SlotColumn::Sends,
                    "sends-window",
                    head.sends,
                    SENDS_PAD_L,
                    &t,
                    cx,
                    SongPage::set_send_window,
                )),
            )
        })
        .when(cols.io > 0.0, |d| {
            d.child(column("io", cols.io, TITLE_IO, SENDS_PAD_L))
        })
}

/// Der Regler Knopf rechts neben dem Titel "Spuren".
fn view_button(
    t: &Theme,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    cx: &mut Context<SongPage>,
) -> impl IntoElement {
    let t = *t;
    div()
        .id("view-menu-button")
        .debug_selector(|| "view-menu-button".into())
        .absolute()
        .top(px(TITLE_TOP))
        .right(px(VIEW_BUTTON_PAD_R))
        .size(px(VIEW_BUTTON))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.0))
        .cursor_pointer()
        .hover(move |s| s.bg(Hsla::from(t.control)))
        .child(
            canvas(move |b, _, _| bounds.set(b), |_, _, _, _| {})
                .absolute()
                .size_full(),
        )
        .child(
            icon(Icon::ViewOptions)
                .size(px(ICON_S))
                .text_color(Hsla::from(t.text_muted)),
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|page, _: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                page.toggle_view_menu(cx);
            }),
        )
        .hint(move || NameTip(VIEW_HINT.into(), t))
}

/// "Pads" und "Abschnitte" auf der Höhe der Übersichtsleiste. Der Hinweis zum Doppelklick steht
/// im Tooltip.
fn section_lane_label(
    theme: &Theme,
    playing: bool,
    cx: &mut Context<SongPage>,
) -> impl IntoElement {
    let t = *theme;
    let pads = div()
        .id("pad-toggle")
        .px(px(4.0))
        .rounded(px(4.0))
        .border_1()
        .border_color(Hsla::from(if playing { t.accent } else { t.border }))
        .when(playing, |d| d.text_color(Hsla::from(t.accent)))
        .child(PADS_LABEL)
        .when(playing, |d| d.child(" \u{25CF}"))
        .flex()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|page, event: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                page.toggle_pad_panel(event.position, cx);
            }),
        );
    div()
        .id("section-lane-label")
        .debug_selector(|| "section-lane-label".into())
        .absolute()
        .top(px(SECTION_TOP))
        .left(px(HEADER_TRACK_PAD_L))
        .h(px(ROW_H))
        .flex()
        .items_center()
        .gap(px(8.0))
        .whitespace_nowrap()
        .text_size(px(FONT_SMALL))
        .text_color(Hsla::from(t.text_muted))
        .child(pads)
        .child(SECTION_LANE_LABEL)
        .hint(move || NameTip(SECTION_HINT.into(), t))
}

/// Die Wahl "A-E F-J A-J": das aktive Fenster in Akzentfarbe und unterstrichen, die anderen
/// gedämpft. Ohne aktives ("gemischt") steht darunter ein kleiner Punkt. `pick` setzt das
/// Fenster in der Seite.
fn window_toggle(
    column: SlotColumn,
    id: &'static str,
    active: Option<SlotWindow>,
    pad_l: f32,
    t: &Theme,
    cx: &mut Context<SongPage>,
    pick: fn(&mut SongPage, SlotWindow, &mut Context<SongPage>),
) -> Div {
    let t = *t;
    let mut row = div()
        .debug_selector(move || id.to_string())
        .absolute()
        .top(px(SECTION_TOP))
        .left(px(pad_l))
        .flex()
        .items_center()
        .h(px(ROW_H))
        .text_size(px(FONT_SMALL))
        .gap(px(WINDOW_GAP));
    for window in SlotWindow::ALL {
        let selected = Some(window) == active;
        let item = div()
            .id(format!("{id}-{}", window.label()))
            .debug_selector(move || format!("{id}-{}", window.label()))
            .cursor_pointer()
            .whitespace_nowrap()
            .pb(px(1.0))
            .child(window.text(column));
        let item = if selected {
            item.text_color(Hsla::from(t.accent))
                .border_b_2()
                .border_color(Hsla::from(t.accent))
        } else {
            item.text_color(Hsla::from(t.text_dim))
                .border_b_2()
                .border_color(gpui::transparent_black())
                .hover(|s| s.text_color(Hsla::from(t.text)))
        };
        row = row.child(item.on_click(cx.listener(move |page, _, _window, cx| {
            pick(page, window, cx);
        })));
    }
    row.when(active.is_none(), |row| {
        row.child(
            div()
                .debug_selector(move || format!("{id}-mixed"))
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .flex()
                .justify_center()
                .child(
                    div()
                        .size(px(MIXED_DOT))
                        .rounded_full()
                        .bg(Hsla::from(t.accent)),
                ),
        )
    })
}
