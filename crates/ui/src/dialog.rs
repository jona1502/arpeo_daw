//! Rückfragen (`cx.prompt`) als eigener Dialog. Er sperrt die App dahinter: Die Fläche schluckt
//! Maus, Mausrad und Ablegen, und der Fokus bleibt bei ihm, so erreicht kein Kürzel die App.
//!
//! Tastatur: Enter drückt den gewählten Knopf, anfangs die Hauptaktion. Tab, Umschalt+Tab und
//! die Pfeile wechseln, Escape bricht ab und verwirft nie.
//!
//! [`install`] macht ihn zum Zeichner aller Rückfragen. Ohne das zeigt gpui seinen Ersatz, der
//! Klicks durchlässt.

use gpui::prelude::FluentBuilder;
use gpui::{
    App, AppContext as _, Context, EventEmitter, FocusHandle, Focusable, FontWeight, Global, Hsla,
    InteractiveElement, IntoElement, KeyDownEvent, ParentElement, PromptButton, PromptHandle,
    PromptLevel, PromptResponse, Render, RenderablePromptHandle, StatefulInteractiveElement,
    Styled, Window, div, px,
};

use crate::design::{FIELD_RADIUS, FONT_STATUS, FONT_TITLE};
use crate::theme::{Theme, ThemeMode};

/// Breite der Karte.
const CARD_W: f32 = 460.0;
/// Anteil der Fensterhöhe, ab dem die Einzelheiten scrollen.
const DETAIL_SHARE: f32 = 0.45;

struct DialogTheme(Theme);

impl Global for DialogTheme {}

/// Zeichnet ab jetzt alle Rückfragen mit diesem Dialog.
pub fn install(cx: &mut App) {
    cx.set_prompt_builder(build);
}

/// Merkt die Farben der Oberfläche für den nächsten Dialog.
pub(crate) fn use_theme(theme: Theme, cx: &mut App) {
    if cx.try_global::<DialogTheme>().map(|t| t.0) != Some(theme) {
        cx.set_global(DialogTheme(theme));
    }
}

/// Die Hauptaktion: der Ok Knopf, sonst der erste, der nicht abbricht.
fn primary(buttons: &[PromptButton]) -> usize {
    buttons
        .iter()
        .position(|b| matches!(b, PromptButton::Ok(_)))
        .or_else(|| buttons.iter().position(|b| !b.is_cancel()))
        .unwrap_or(0)
}

/// Reihenfolge von links nach rechts: übrige Knöpfe, Abbrechen, Hauptaktion.
fn order(buttons: &[PromptButton]) -> Vec<usize> {
    let main = primary(buttons);
    let mut order: Vec<usize> = (0..buttons.len()).filter(|ix| *ix != main).collect();
    order.sort_by_key(|ix| buttons[*ix].is_cancel());
    if !buttons.is_empty() {
        order.push(main);
    }
    order
}

/// Die Antwort auf Escape: Abbrechen. Ohne diesen Knopf zählt nur eine einzige Antwort, sonst
/// gilt die Frage als unbeantwortet (kein Index eines Knopfs).
fn escape_answer(buttons: &[PromptButton]) -> usize {
    match buttons.iter().position(PromptButton::is_cancel) {
        Some(ix) => ix,
        None if buttons.len() == 1 => 0,
        None => usize::MAX,
    }
}

fn build(
    level: PromptLevel,
    message: &str,
    detail: Option<&str>,
    answers: &[PromptButton],
    handle: PromptHandle,
    window: &mut Window,
    cx: &mut App,
) -> RenderablePromptHandle {
    let order = order(answers);
    let view = cx.new(|cx| Dialog {
        critical: matches!(level, PromptLevel::Critical),
        message: message.to_owned(),
        detail: detail.map(str::to_owned),
        buttons: answers.to_vec(),
        selected: order.len().saturating_sub(1),
        order,
        focus: cx.focus_handle(),
    });
    handle.with_view(view, window, cx)
}

struct Dialog {
    critical: bool,
    message: String,
    detail: Option<String>,
    buttons: Vec<PromptButton>,
    /// Indizes in `buttons` von links nach rechts.
    order: Vec<usize>,
    /// Stelle in `order`, auf der der Fokus steht.
    selected: usize,
    focus: FocusHandle,
}

impl Dialog {
    fn on_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let count = self.order.len().max(1);
        let back = event.keystroke.modifiers.shift;
        match event.keystroke.key.as_str() {
            // Eine gehaltene Taste, die die Frage ausgelöst hat, beantwortet sie nicht.
            "enter" | "escape" if event.is_held => {}
            "enter" => {
                if let Some(&ix) = self.order.get(self.selected) {
                    cx.emit(PromptResponse(ix));
                }
            }
            "escape" => cx.emit(PromptResponse(escape_answer(&self.buttons))),
            "tab" if !back => self.selected = (self.selected + 1) % count,
            "right" => self.selected = (self.selected + 1) % count,
            "tab" | "left" => self.selected = (self.selected + count - 1) % count,
            _ => return,
        }
        cx.notify();
    }

    fn button(&self, slot: usize, ix: usize, t: &Theme, cx: &mut Context<Self>) -> gpui::Div {
        let selected = slot == self.selected;
        let main = slot + 1 == self.order.len();
        let (bg, fg, border) = if main {
            (t.accent, t.on_accent, t.accent)
        } else {
            (t.control, t.text, t.border_strong)
        };
        let label = self.buttons[ix].label().clone();
        // Der Ring um den gewählten Knopf, ohne Fokus unsichtbar, damit nichts springt.
        let ring = if selected {
            Hsla::from(t.text)
        } else {
            gpui::transparent_black()
        };
        div()
            .when(selected, |d| d.debug_selector(|| "dialog-focus".into()))
            .p(px(2.0))
            .rounded(px(FIELD_RADIUS + 3.0))
            .border_2()
            .border_color(ring)
            .child(
                div()
                    .id(("dialog-button", ix))
                    .debug_selector(|| format!("dialog-button-{ix}"))
                    .cursor_pointer()
                    .px(px(14.0))
                    .py(px(6.0))
                    .rounded(px(FIELD_RADIUS))
                    .border_1()
                    .border_color(Hsla::from(border))
                    .bg(Hsla::from(bg))
                    .text_color(Hsla::from(fg))
                    .hover(|s| s.opacity(0.85))
                    .child(label)
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(PromptResponse(ix)))),
            )
    }
}

impl EventEmitter<PromptResponse> for Dialog {}

impl Focusable for Dialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Dialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Was in der App den Fokus an sich zieht (ein fertiger Import etwa), bekommt ihn nicht.
        if !self.focus.contains_focused(window, cx) {
            window.focus(&self.focus, cx);
        }
        let t = cx
            .try_global::<DialogTheme>()
            .map_or_else(|| Theme::for_mode(ThemeMode::default()), |t| t.0);
        let detail_h = window.viewport_size().height * DETAIL_SHARE;
        let buttons: Vec<_> = self
            .order
            .clone()
            .into_iter()
            .enumerate()
            .map(|(slot, ix)| self.button(slot, ix, &t, cx))
            .collect();
        let detail = self.detail.clone().filter(|d| !d.is_empty()).map(|text| {
            div()
                .id("dialog-detail")
                .debug_selector(|| "dialog-detail".into())
                .max_h(detail_h)
                .overflow_y_scroll()
                .text_color(Hsla::from(t.text_muted))
                .child(div().debug_selector(|| "dialog-text".into()).child(text))
        });
        let card = div()
            .debug_selector(|| "dialog-card".into())
            .flex()
            .flex_col()
            .gap(px(12.0))
            .w(px(CARD_W))
            .p(px(20.0))
            .rounded(px(FIELD_RADIUS + 4.0))
            .bg(Hsla::from(t.panel))
            .border_1()
            .border_color(Hsla::from(if self.critical {
                t.meter_clip
            } else {
                t.border_strong
            }))
            .shadow_lg()
            .child(
                div()
                    .text_size(px(FONT_TITLE))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.message.clone()),
            )
            .children(detail)
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(6.0))
                    .mt(px(4.0))
                    .children(buttons),
            );
        div()
            .track_focus(&self.focus)
            .on_key_down(
                cx.listener(|dialog, event: &KeyDownEvent, _, cx| dialog.on_key(event, cx)),
            )
            .occlude()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(Hsla::from(t.background).opacity(0.72))
            .font_family(crate::assets::FONT_FAMILY)
            .text_size(px(FONT_STATUS))
            .text_color(Hsla::from(t.text))
            .child(card)
    }
}
