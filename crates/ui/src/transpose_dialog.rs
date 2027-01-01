//! Das Fenster "Tonhöhe" eines Audio Clips als gpui Ansicht (ADR 0088).
//!
//! Modal wie [`crate::stretch_dialog`]: ein Feld für Halbtöne und eins für Cent. Die Ansicht
//! zeichnet nur und meldet [`TransposeDialogEvent`]. Escape bricht ab, Enter bestätigt, Tab
//! wechselt das Feld.

use crate::i18n::{CommonKey, WindowsKey};
use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, FontWeight, Hsla, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, ParentElement, Render, StatefulInteractiveElement,
    Styled, Window, div, px,
};

use crate::design::{FIELD_RADIUS, FONT_LABEL, FONT_POPUP_TITLE, POPUP_PAD_X, POPUP_RADIUS};
use crate::song::pitch::{parse_cents, split_cents};
use crate::theme::Theme;

const WINDOW_W: f32 = 420.0;
const BUTTON_H: f32 = 30.0;
pub(crate) const BUTTON_W: f32 = 116.0;
const FIELD_W: f32 = 84.0;

/// Was das Fenster seinem Besitzer meldet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransposeDialogEvent {
    /// OK oder Zurücksetzen: die Tonhöhe in Cent.
    Accept(i32),
    /// Abgebrochen.
    Cancel,
}

/// Das Fenster mit den beiden Feldern.
pub struct TransposeDialog {
    /// Halbtöne und Cent als Text.
    fields: [String; 2],
    /// Das Feld, in das getippt wird.
    active: usize,
    /// Die Vorgabe ist noch unberührt: die erste Taste ersetzt sie.
    fresh: [bool; 2],
    theme: Theme,
    focus: FocusHandle,
}

impl TransposeDialog {
    /// Neues Fenster, die Felder mit `cents` belegt.
    pub fn new(cents: i32, theme: Theme, cx: &mut Context<Self>) -> Self {
        let (semitones, rest) = split_cents(cents);
        Self {
            fields: [semitones.to_string(), rest.to_string()],
            active: 0,
            fresh: [true; 2],
            theme,
            focus: cx.focus_handle(),
        }
    }

    fn value(&self) -> Option<i32> {
        parse_cents(&self.fields[0], &self.fields[1])
    }

    fn accept(&mut self, cx: &mut Context<Self>) {
        if let Some(cents) = self.value() {
            cx.emit(TransposeDialogEvent::Accept(cents));
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        let at = self.active;
        match k.key.as_str() {
            "escape" => cx.emit(TransposeDialogEvent::Cancel),
            "enter" => self.accept(cx),
            "tab" => self.active = 1 - at,
            "backspace" => {
                self.fields[at].pop();
                self.fresh[at] = false;
            }
            _ => {
                if !(k.modifiers.control || k.modifiers.alt || k.modifiers.platform)
                    && let Some(text) = &k.key_char
                {
                    for c in text
                        .chars()
                        .filter(|c| c.is_ascii_digit() || *c == '-' || *c == '+')
                    {
                        if std::mem::take(&mut self.fresh[at]) {
                            self.fields[at].clear();
                        }
                        if self.fields[at].len() < 4 {
                            self.fields[at].push(c);
                        }
                    }
                }
            }
        }
        cx.stop_propagation();
        cx.notify();
    }
}

impl EventEmitter<TransposeDialogEvent> for TransposeDialog {}

impl Focusable for TransposeDialog {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

fn button(id: &'static str, label: &str, primary: bool, t: &Theme) -> gpui::Stateful<gpui::Div> {
    let base = div()
        .id(id)
        .debug_selector(|| id.into())
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .w(px(BUTTON_W))
        .h(px(BUTTON_H))
        .rounded(px(FIELD_RADIUS))
        .text_size(px(FONT_LABEL))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .child(label.to_owned());
    if primary {
        base.bg(Hsla::from(t.accent))
            .text_color(Hsla::from(t.on_accent))
    } else {
        base.bg(Hsla::from(t.control))
            .border_1()
            .border_color(Hsla::from(t.border_strong))
            .text_color(Hsla::from(t.text))
    }
}

impl Render for TransposeDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let valid = self.value().is_some();
        let field =
            |i: usize, id: &'static str, label: &str, this: &Self, cx: &mut Context<Self>| {
                let active = this.active == i;
                let border = if !valid || active {
                    t.accent
                } else {
                    t.border_strong
                };
                let caret = if active { "|" } else { "" };
                let input = div()
                    .id(id)
                    .debug_selector(|| id.into())
                    .flex()
                    .items_center()
                    .px(px(8.0))
                    .h(px(BUTTON_H))
                    .w(px(FIELD_W))
                    .rounded(px(FIELD_RADIUS))
                    .border_1()
                    .border_color(Hsla::from(border))
                    .bg(Hsla::from(t.control))
                    .child(format!("{}{caret}", this.fields[i]))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.active = i;
                        cx.notify();
                    }));
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .text_size(px(FONT_LABEL))
                    .child(label.to_owned())
                    .child(input)
            };
        let semitones = field(
            0,
            "transpose-semitones",
            WindowsKey::Semitones.t(),
            self,
            cx,
        );
        let cents = field(1, "transpose-cents", WindowsKey::Cent.t(), self, cx);
        let ok = button("transpose-ok", CommonKey::Ok.t(), true, &t).on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| this.accept(cx)),
        );
        let reset = button("transpose-reset", WindowsKey::Reset.t(), false, &t).on_mouse_down(
            MouseButton::Left,
            cx.listener(|_, _, _, cx| cx.emit(TransposeDialogEvent::Accept(0))),
        );
        let cancel = button("transpose-cancel", CommonKey::Cancel.t(), false, &t).on_mouse_down(
            MouseButton::Left,
            cx.listener(|_, _, _, cx| cx.emit(TransposeDialogEvent::Cancel)),
        );
        let panel = div()
            .id("transpose-dialog")
            .debug_selector(|| "transpose-dialog".into())
            .key_context("TransposeDialog")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event, _window, cx| this.on_key(event, cx)))
            .occlude()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .w(px(WINDOW_W))
            .p(px(POPUP_PAD_X))
            .rounded(px(POPUP_RADIUS))
            .border_1()
            .border_color(Hsla::from(t.border_strong))
            .bg(Hsla::from(t.panel))
            .shadow_lg()
            .text_color(Hsla::from(t.text))
            .child(
                div()
                    .text_size(px(FONT_POPUP_TITLE))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(WindowsKey::Pitch.t()),
            )
            .child(
                div()
                    .text_size(px(FONT_LABEL))
                    .child(WindowsKey::PitchNote.t()),
            )
            .child(div().flex().gap(px(18.0)).child(semitones).child(cents))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .child(reset)
                    .child(div().flex().gap(px(10.0)).child(cancel).child(ok)),
            );
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .occlude()
                    .bg(Hsla::from(t.background).opacity(0.55))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| window.focus(&this.focus, cx)),
                    ),
            )
            .child(panel)
    }
}

#[cfg(test)]
mod tests;
