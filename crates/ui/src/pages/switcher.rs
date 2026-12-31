//! Umschalter mit den Segmenten SONG und BEAT für die Transportleiste.
//!
//! Maße und Farben vom Entwurf: 34 Pixel hohes Feld mit 1 Pixel Rand und Eckenradius 6,
//! zwei Segmente zu je 94 Pixeln, das aktive in der Akzentfarbe mit dunkler Schrift (im
//! Bild sind die Buchstaben auf Orange fast schwarz), das andere auf Feldfarbe.

use gpui::{
    Context, Div, FontWeight, Hsla, InteractiveElement, IntoElement, ParentElement, Stateful,
    StatefulInteractiveElement, Styled, div, px,
};

use super::Page;
use crate::design::{FIELD_H, FIELD_RADIUS, FONT_LABEL, SEGMENT_W, SEGMENT_W_TIGHT};
use crate::shell::Shell;
use crate::theme::Theme;
use crate::widgets::segmented::round_outer;

/// Zeichnet die Segmente. Das aktive Segment trägt die Akzentfarbe, ein Klick auf ein Segment
/// wählt die Seite in der Shell.
pub fn view(
    active: Page,
    tight: bool,
    theme: &Theme,
    cx: &mut Context<Shell>,
) -> impl IntoElement + use<> {
    let t = *theme;
    let count = Page::ALL.len();
    let mut index = 0;
    let segments = Page::ALL.map(|page| {
        let ix = index;
        index += 1;
        let selected = page == active;
        let segment = div()
            .id(page.label())
            .flex()
            .items_center()
            .justify_center()
            .flex_none()
            .w(px(if tight { SEGMENT_W_TIGHT } else { SEGMENT_W }))
            .h_full()
            .text_size(px(FONT_LABEL))
            .font_weight(FontWeight::SEMIBOLD)
            .cursor_pointer()
            .child(page.label());
        let segment: Stateful<Div> = if selected {
            segment
                .bg(Hsla::from(t.accent))
                .text_color(Hsla::from(t.background))
        } else {
            segment
                .bg(Hsla::from(t.control))
                .text_color(Hsla::from(t.text))
                .hover(|s| s.bg(Hsla::from(t.border)))
        };
        round_outer(segment, ix, count)
            .on_click(cx.listener(move |shell, _, _window, cx| shell.set_page(page, cx)))
    });
    div()
        .flex()
        .flex_none()
        .items_center()
        .h(px(FIELD_H))
        .rounded(px(FIELD_RADIUS))
        .overflow_hidden()
        .border_1()
        .border_color(Hsla::from(t.border))
        .bg(Hsla::from(t.control))
        .children(segments)
}
