//! Mono und Dim des Abhörens in der Oberfläche (ADR 0098): der Zustand der Sitzung und seine
//! Anzeige in der Titelleiste.
//!
//! Der Zustand ist ein [`Global`]: die Knöpfe der Master Spalte und die Anzeige ändern ihn, die
//! Shell beobachtet ihn und reicht ihn an die Engine. Er gehört nicht zum Projekt, ist kein Undo
//! Schritt und beginnt nach dem Start aus.

use gpui::{
    AnyElement, App, BorrowAppContext, Global, Hsla, InteractiveElement, IntoElement,
    ParentElement, StatefulInteractiveElement, Styled, div, px,
};

use crate::design::{CHIP_RADIUS, FONT_STATUS};
use crate::i18n::CommonKey;
use crate::theme::Theme;

/// Ob Mono und Dim an sind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Listen {
    /// Beide Seiten als Mittel aus links und rechts.
    pub mono: bool,
    /// Um 20 dB leiser.
    pub dim: bool,
}

impl Global for Listen {}

/// Der Zustand, aus ohne Shell.
pub fn current(cx: &App) -> Listen {
    cx.try_global::<Listen>().copied().unwrap_or_default()
}

/// Ändert den Zustand, die Shell erfährt davon.
pub fn change(cx: &mut App, f: impl FnOnce(&mut Listen)) {
    if cx.has_global::<Listen>() {
        cx.update_global::<Listen, _>(|listen, _| f(listen));
    }
}

/// Je ein kleines Feld für Mono und Dim, solange es an ist. Ein Klick schaltet aus.
pub fn indicator(t: &Theme, cx: &App) -> Vec<AnyElement> {
    let listen = current(cx);
    let t = *t;
    let chip = move |id: &'static str, label: &'static str, off: fn(&mut Listen)| {
        div()
            .id(id)
            .debug_selector(move || id.into())
            .flex_none()
            .mr(px(8.0))
            .px(px(7.0))
            .py(px(1.0))
            .rounded(px(CHIP_RADIUS))
            .bg(Hsla::from(t.accent))
            .text_color(Hsla::from(t.on_accent))
            .text_size(px(FONT_STATUS))
            .cursor_pointer()
            .child(label)
            .on_click(move |_, _, cx| change(cx, off))
            .into_any_element()
    };
    let mono = listen
        .mono
        .then(|| chip("listen-mono", CommonKey::Mono.t(), |l| l.mono = false));
    let dim = listen
        .dim
        .then(|| chip("listen-dim", CommonKey::Dim.t(), |l| l.dim = false));
    mono.into_iter().chain(dim).collect()
}
