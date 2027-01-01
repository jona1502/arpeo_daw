//! Die Übersicht der Tastenkürzel mit Filter, Reiter "Shortcuts" des Einstellungsfensters (F1).

use gpui::{
    App, Context, FocusHandle, Focusable, Hsla, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Render, StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::commands::CommandRegistry;
use crate::design::FIELD_RADIUS;
use crate::i18n::{CommonKey, SettingsKey};
use crate::shortcuts::ShortcutsState;
use crate::theme::Theme;
use crate::widgets::caret::typed;

/// Höhe einer Zeile.
const ROW_HEIGHT: f32 = 26.0;
/// Breite der Spalte mit den Kürzeln.
const KEYS_WIDTH: f32 = 250.0;

/// Gpui Ansicht der Übersicht: Filterfeld oben, darunter die Kürzel nach Bereich.
pub struct ShortcutsPage {
    state: ShortcutsState,
    theme: Theme,
    focus: FocusHandle,
}

impl ShortcutsPage {
    /// Erzeugt die Übersicht über dem Befehlsregister.
    pub fn new(registry: &CommandRegistry, theme: Theme, cx: &mut Context<Self>) -> Self {
        Self {
            state: ShortcutsState::new(registry),
            theme,
            focus: cx.focus_handle(),
        }
    }

    /// Der getippte Filter.
    pub fn query(&self) -> &str {
        self.state.query()
    }

    /// Setzt das Theme, damit die Übersicht zum Modus der Shell passt.
    pub fn set_theme(&mut self, theme: Theme) {
        self.theme = theme;
    }

    fn on_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        let m = &k.modifiers;
        // Escape und F1 gehören dem Fenster, sie steigen weiter auf.
        match k.key.as_str() {
            "backspace" => self.state.backspace(),
            "escape" | "f1" | "tab" => return,
            _ => {
                if !(m.control || m.alt || m.platform)
                    && let Some(text) = &k.key_char
                {
                    self.state.push_text(text);
                }
            }
        }
        cx.notify();
    }
}

impl Focusable for ShortcutsPage {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for ShortcutsPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let muted = Hsla::from(t.text_muted);
        let query = if self.state.query().is_empty() {
            div()
                .text_color(muted)
                .child(SettingsKey::FilterShortcuts.t())
        } else {
            div().child(typed(self.state.query().to_owned()))
        };
        let mut list = div().flex().flex_col().pb_2();
        self.state.sync_language();
        let groups = self.state.visible();
        if groups.is_empty() {
            list = list.child(
                div()
                    .px_3()
                    .h(px(ROW_HEIGHT))
                    .flex()
                    .items_center()
                    .text_color(muted)
                    .child(CommonKey::NoMatch.t()),
            );
        }
        for group in groups {
            list = list.child(
                div()
                    .px_3()
                    .pt_2()
                    .h(px(ROW_HEIGHT + 8.0))
                    .flex()
                    .items_center()
                    .text_xs()
                    .text_color(muted)
                    .child(group.title.to_uppercase()),
            );
            for row in group.rows {
                list = list.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_3()
                        .px_3()
                        .min_h(px(ROW_HEIGHT))
                        .child(
                            div()
                                .w(px(KEYS_WIDTH))
                                .flex_none()
                                .text_color(Hsla::from(t.accent))
                                .child(row.keys),
                        )
                        .child(div().flex_1().child(row.text)),
                );
            }
        }
        let focus = Hsla::from(t.accent);
        div()
            .debug_selector(|| "settings-row-shortcuts-list".into())
            .key_context("Shortcuts")
            .flex()
            .flex_col()
            .size_full()
            .gap(px(8.0))
            .child(
                div()
                    .id("shortcuts-filter")
                    .debug_selector(|| "shortcuts-filter".into())
                    .track_focus(&self.focus.clone().tab_stop(true))
                    .on_key_down(cx.listener(|this, event, _window, cx| this.on_key(event, cx)))
                    .px_3()
                    .h(px(ROW_HEIGHT + 4.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .rounded(px(FIELD_RADIUS))
                    .border_1()
                    .border_color(Hsla::from(t.border_strong))
                    .focus(move |style| style.border_color(focus))
                    .child(query),
            )
            .child(
                div()
                    .id("shortcuts-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(list),
            )
    }
}
