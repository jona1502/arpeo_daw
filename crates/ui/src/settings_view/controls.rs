//! Bausteine des Einstellungsfensters: Überschrift, Zeile mit Beschriftung und Bedienung, Knopf,
//! Farbfeld und Kästchen. Alle Knöpfe sind per Tab erreichbar, Eingabe und Leertaste drücken sie.

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, FontWeight, Hsla, InteractiveElement, IntoElement, ParentElement, Styled, div, px,
};

use crate::audio_settings::view::{LABEL_GAP, LABEL_W};
use crate::design::{FIELD_RADIUS, FONT_CHIP, FONT_LABEL};
use crate::settings::accent_label;
use crate::theme::{Accent, Color, Theme};

/// Höhe der Knöpfe in Pixeln.
pub(super) const BUTTON_H: f32 = 28.0;
/// Kantenlänge der Farbe in einem Farbfeld.
const SWATCH_SIZE: f32 = 16.0;
/// Kantenlänge eines Kästchens.
const BOX_SIZE: f32 = 16.0;

/// Ein Stück des Inhalts: die Kennung aus dem Suchverzeichnis, falls es eine Einstellung ist.
pub(super) struct Item {
    pub id: Option<&'static str>,
    pub element: AnyElement,
}

/// Überschrift einer Gruppe.
pub(super) fn heading(title: &str, t: &Theme) -> Item {
    Item {
        id: None,
        element: div()
            .flex_none()
            .pt(px(12.0))
            .pb(px(4.0))
            .border_b_1()
            .border_color(Hsla::from(t.border))
            .text_size(px(FONT_LABEL))
            .font_weight(FontWeight::SEMIBOLD)
            .debug_selector(|| format!("settings-section-{title}"))
            .child(title.to_owned())
            .into_any_element(),
    }
}

/// Zeile mit Beschriftung links und der Bedienung rechts. Knöpfe, die nicht in eine Zeile
/// passen, brechen in ihrer Spalte um. `marked`: die Suche ist hierher gesprungen.
pub(super) fn row(
    id: &'static str,
    label: &str,
    controls: Vec<AnyElement>,
    marked: bool,
    t: &Theme,
) -> Item {
    let mark = Hsla::from(t.control);
    let element = div()
        .debug_selector(|| format!("settings-row-{id}"))
        .flex()
        .flex_none()
        .items_start()
        .gap(px(LABEL_GAP))
        .py(px(4.0))
        .rounded(px(FIELD_RADIUS))
        .when(marked, |d| d.bg(mark))
        .text_size(px(FONT_CHIP))
        .child(
            div()
                .debug_selector(|| format!("settings-label-{label}"))
                .flex()
                .items_center()
                .w(px(LABEL_W))
                .min_h(px(BUTTON_H))
                .flex_none()
                .text_color(Hsla::from(t.text_muted))
                .child(
                    div()
                        .debug_selector(|| format!("settings-text-{label}"))
                        .min_w_0()
                        .child(label.to_owned()),
                ),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(6.0))
                .min_h(px(BUTTON_H))
                .flex_1()
                .min_w_0()
                .children(controls),
        )
        .into_any_element();
    Item {
        id: Some(id),
        element,
    }
}

/// Ein Knopf zur Auswahl, der gewählte ist hervorgehoben.
pub(super) fn chip(
    id: impl Into<gpui::ElementId>,
    label: &str,
    selected: bool,
    t: &Theme,
) -> gpui::Stateful<gpui::Div> {
    let id = id.into();
    let focus = Hsla::from(t.text);
    let base = div()
        .debug_selector(|| id.to_string())
        .id(id)
        .tab_index(0)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .h(px(BUTTON_H))
        .px(px(12.0))
        .rounded(px(FIELD_RADIUS))
        .text_size(px(FONT_CHIP))
        .cursor_pointer()
        .border_1()
        .child(label.to_owned());
    let base = if selected {
        base.bg(Hsla::from(t.accent))
            .border_color(Hsla::from(t.accent))
            .text_color(Hsla::from(t.on_accent))
    } else {
        base.bg(Hsla::from(t.control))
            .border_color(Hsla::from(t.border_strong))
            .text_color(Hsla::from(t.text))
    };
    base.focus(move |style| style.border_color(focus))
}

/// Ein Farbfeld mit Namen. Das gewählte trägt einen Haken und einen kräftigen Rahmen, der
/// Tastaturfokus einen Rahmen in gedämpfter Textfarbe.
pub(super) fn swatch(
    id: impl Into<gpui::ElementId>,
    accent: Accent,
    color: Color,
    selected: bool,
    t: &Theme,
) -> gpui::Stateful<gpui::Div> {
    let focus = Hsla::from(t.text_muted);
    let square = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(SWATCH_SIZE))
        .rounded(px(3.0))
        .bg(Hsla::from(color))
        .text_color(Hsla::from(t.on_accent))
        .children(selected.then_some("✓"));
    chip(id, "", false, t)
        // Links weniger, der Abstand hinter dem leeren Text kommt dazu.
        .pl(px(4.0))
        .gap(px(8.0))
        .border_2()
        .border_color(Hsla::from(if selected { t.text } else { t.border }))
        .focus(move |style| style.border_color(focus).bg(focus.opacity(0.25)))
        .child(square)
        .child(accent_label(accent))
}

/// Ein Kästchen in der Spalte der Bedienung, die Beschriftung steht links daneben.
pub(super) fn check(id: &'static str, on: bool, t: &Theme) -> gpui::Stateful<gpui::Div> {
    let focus = Hsla::from(t.text);
    div()
        .debug_selector(|| id.into())
        .id(id)
        .tab_index(0)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(BUTTON_H))
        .rounded(px(FIELD_RADIUS))
        .border_1()
        .border_color(Hsla::from(t.panel))
        .focus(move |style| style.border_color(focus))
        .cursor_pointer()
        .child(
            div()
                .debug_selector(|| format!("{id}-box"))
                .flex()
                .items_center()
                .justify_center()
                .size(px(BOX_SIZE))
                .rounded(px(3.0))
                .border_1()
                .border_color(Hsla::from(if on { t.accent } else { t.border_strong }))
                .bg(Hsla::from(if on { t.accent } else { t.control }))
                .text_color(Hsla::from(t.on_accent))
                .children(on.then_some("✓")),
        )
}

/// Gedämpfter Text in der Spalte der Bedienung.
pub(super) fn note(text: impl Into<String>, t: &Theme) -> gpui::Div {
    div()
        .text_color(Hsla::from(t.text_muted))
        .child(text.into())
}

/// Mehrere Zeilen untereinander in der Spalte der Bedienung.
pub(super) fn list(lines: Vec<AnyElement>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .w_full()
        .children(lines)
        .into_any_element()
}

/// Eine Zeile einer Liste: Text links, Knopf oder Hinweis rechts.
pub(super) fn line() -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap(px(10.0))
        .min_h(px(BUTTON_H))
        .w_full()
}

/// Ein Pfad, der in der Zeile gekürzt wird.
pub(super) fn path_cell(text: String) -> gpui::Div {
    div()
        .debug_selector(|| format!("settings-path-{text}"))
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .child(text)
}
