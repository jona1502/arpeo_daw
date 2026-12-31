//! Rückfragen (`cx.prompt`) als eigener Dialog. Er sperrt die App dahinter: Die Fläche schluckt
//! Maus, Mausrad und Ablegen, und der Fokus bleibt bei ihm, so erreicht kein Kürzel die App.
//!
//! [`install`] macht ihn zum Zeichner aller Rückfragen. Ohne das zeigt gpui seinen Ersatz, der
//! Klicks durchlässt.

use gpui::{
    App, AppContext as _, Context, EventEmitter, FocusHandle, Focusable, Global, Hsla,
    InteractiveElement, IntoElement, ParentElement, PromptButton, PromptHandle, PromptLevel,
    PromptResponse, Render, RenderablePromptHandle, StatefulInteractiveElement, Styled, Window,
    div, px,
};

use crate::theme::{Theme, ThemeMode};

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

fn build(
    _level: PromptLevel,
    message: &str,
    detail: Option<&str>,
    answers: &[PromptButton],
    handle: PromptHandle,
    window: &mut Window,
    cx: &mut App,
) -> RenderablePromptHandle {
    let view = cx.new(|cx| Dialog {
        message: message.to_owned(),
        detail: detail.map(str::to_owned),
        buttons: answers.to_vec(),
        focus: cx.focus_handle(),
    });
    handle.with_view(view, window, cx)
}

struct Dialog {
    message: String,
    detail: Option<String>,
    buttons: Vec<PromptButton>,
    focus: FocusHandle,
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
        let buttons = self.buttons.iter().enumerate().map(|(ix, button)| {
            div()
                .id(("dialog-button", ix))
                .cursor_pointer()
                .px(px(12.0))
                .py(px(6.0))
                .child(button.label().clone())
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(PromptResponse(ix))))
        });
        div()
            .track_focus(&self.focus)
            .occlude()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .font_family(crate::assets::FONT_FAMILY)
            .text_color(Hsla::from(t.text))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .w(px(440.0))
                    .p(px(20.0))
                    .bg(Hsla::from(t.panel))
                    .child(self.message.clone())
                    .children(self.detail.clone())
                    .child(div().flex().justify_end().children(buttons)),
            )
    }
}
