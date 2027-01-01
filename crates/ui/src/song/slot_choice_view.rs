//! Die Wahl A-E, F-J oder A-J einer Zeile (ADR 0092): die kleine Wahl oben in der Spalte, die
//! Marke einer abweichenden Zeile und die Zeilen in den Menüs.
//!
//! Beides in der Spalte liegt über den Plätzen und nimmt ihnen keine Höhe. Die Wahl erscheint
//! beim Überfahren der Spalte, die Marke nennt sonst nur ein Fenster, das vom Kopf abweicht.

use crate::i18n::SongKey;
use gpui::{
    Context, Div, Hsla, InteractiveElement, MouseButton, ParentElement, SharedString, Styled, div,
    prelude::FluentBuilder, px,
};
use rustdaw_model::TrackId;

use crate::design::{CHIP_RADIUS, FONT_CHIP};
use crate::pages::song::SongPage;
use crate::song::slot_choice::SlotColumn;
use crate::song::track_list::SlotWindow;
use crate::theme::Theme;

/// Niedrigere Zeilen bekommen weder Wahl noch Marke, dort bleibt nur das Menü.
const MIN_CHOICE_ROW_H: f32 = 72.0;
/// Schrift der Wahl und der Marke in der Spalte.
const FONT_CHOICE: f32 = 9.0;
/// Höhe der Wahl in der Spalte.
const CHOICE_H: f32 = 13.0;

/// Was eine Spalte einer Zeile zur Wahl zeigt.
#[derive(Clone, Copy)]
pub struct RowChoice {
    /// INSERTS oder SENDS.
    pub column: SlotColumn,
    /// Die Spur, `None` ist der Master.
    pub owner: Option<TrackId>,
    /// Das gezeigte Fenster.
    pub active: SlotWindow,
    /// Es weicht vom Kopf ab.
    pub deviates: bool,
}

fn owner_key(owner: Option<TrackId>) -> String {
    owner.map_or_else(|| "master".to_owned(), |id| id.0.to_string())
}

/// Hängt Marke und Wahl an die Spalte `cell` einer `row_h` hohen Zeile.
pub fn attach(
    cell: Div,
    choice: RowChoice,
    row_h: f32,
    t: &Theme,
    cx: &mut Context<SongPage>,
) -> Div {
    if row_h < MIN_CHOICE_ROW_H {
        return cell;
    }
    let key = format!("{}-{}", choice.column.key(), owner_key(choice.owner));
    let group = SharedString::from(format!("slot-choice-{key}"));
    let cell = cell.relative().group(group.clone());
    let cell = cell.when(choice.deviates, |cell| {
        let mark = format!("slot-window-mark-{key}");
        cell.child(
            div()
                .debug_selector(move || mark.clone())
                .absolute()
                .top_0()
                .right(px(3.0))
                .px(px(2.0))
                .rounded(px(CHIP_RADIUS))
                .bg(Hsla::from(t.surface))
                .text_size(px(FONT_CHOICE))
                .line_height(px(FONT_CHOICE))
                .text_color(Hsla::from(t.text_muted))
                .child(choice.active.text(choice.column)),
        )
    });
    // Beim Ziehen läge sie über dem obersten Platz, auf den man ablegen will.
    if cx.has_active_drag() {
        return cell;
    }
    let strip_id = format!("slot-window-{key}");
    let mut strip = items(&strip_id, choice.owner, choice.column, choice.active, t, cx)
        .debug_selector(move || strip_id.clone())
        .absolute()
        .top_0()
        .right(px(2.0))
        .h(px(CHOICE_H))
        .px(px(3.0))
        .gap(px(3.0))
        .rounded(px(CHIP_RADIUS))
        .border_1()
        .border_color(Hsla::from(t.border_strong))
        .bg(Hsla::from(t.panel))
        .text_size(px(FONT_CHOICE))
        .line_height(px(FONT_CHOICE))
        .invisible()
        .group_hover(group, |s| s.visible());
    // Kein Klick auf der Wahl darf den Platz oder die Zeile darunter treffen.
    for button in [MouseButton::Left, MouseButton::Right] {
        strip = strip.on_mouse_down(button, |_, _, cx| cx.stop_propagation());
    }
    cell.child(strip)
}

/// "A-E | F-J | A-J" wie im Kopf: das gezeigte Fenster in Akzentfarbe und unterstrichen. Die
/// Einträge heißen `{id}-{Fenster}`, ein Druck darauf wählt.
fn items(
    id: &str,
    owner: Option<TrackId>,
    column: SlotColumn,
    active: SlotWindow,
    t: &Theme,
    cx: &mut Context<SongPage>,
) -> Div {
    let t = *t;
    let mut row = div().flex().flex_none().items_center();
    for (i, window) in SlotWindow::ALL.into_iter().enumerate() {
        if i > 0 {
            row = row.child(
                div()
                    .w(px(1.0))
                    .h(px(FONT_CHOICE))
                    .bg(Hsla::from(t.border_strong)),
            );
        }
        let name = format!("{id}-{}", window.label());
        let item = div()
            .debug_selector(move || name.clone())
            .cursor_pointer()
            .whitespace_nowrap()
            .border_b_1()
            .child(window.text(column));
        let item = if window == active {
            item.text_color(Hsla::from(t.accent))
                .border_color(Hsla::from(t.accent))
        } else {
            item.text_color(Hsla::from(t.text_dim))
                .border_color(gpui::transparent_black())
                .hover(|s| s.text_color(Hsla::from(t.text)))
        };
        row = row.child(item.on_mouse_down(
            MouseButton::Left,
            cx.listener(move |page, _, _, cx| {
                cx.stop_propagation();
                page.pick_slot_window(column, owner, window, cx);
            }),
        ));
    }
    row
}

/// Die Zeile "Inserts zeigen" oder "Sends zeigen" eines Menüs.
pub fn menu_row(
    owner: Option<TrackId>,
    column: SlotColumn,
    active: SlotWindow,
    t: &Theme,
    cx: &mut Context<SongPage>,
) -> Div {
    let label = match column {
        SlotColumn::Inserts => SongKey::ShowInserts.t(),
        SlotColumn::Sends => SongKey::ShowSends.t(),
    };
    let id = format!("menu-slots-{}", column.key());
    div()
        .flex()
        .items_center()
        .justify_between()
        .h(px(MENU_ROW_H))
        .px_3()
        .text_size(px(FONT_CHIP))
        .text_color(Hsla::from(t.text))
        .child(div().whitespace_nowrap().child(label))
        .child(items(&id, owner, column, active, t, cx).gap(px(6.0)))
}

/// Höhe einer Zeile im Menü.
const MENU_ROW_H: f32 = 28.0;
