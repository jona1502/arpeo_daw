//! Das Zeichen auf Clips mit Rückwärts oder Tonhöhe (ADR 0088): unten links, etwa "◀ +3",
//! mit "…", solange die Fassung noch gerechnet wird.

use gpui::{App, FontWeight, SharedString, Window, fill};
use rustdaw_model::Clip;

use super::{Frame, Rect, TimelineInput, hsla, paint_text};
use crate::design::FONT_SMALL;
use crate::song::pitch::mark_text;

/// Abstand vom Clip Rand in Pixel.
const PAD: f32 = 4.0;
/// Geschätzte Breite eines Zeichens in Pixel, für den Grund hinter dem Text.
const CHAR_W: f32 = 6.5;

pub(super) fn paint_mark(
    input: &TimelineInput,
    clip: &Clip,
    rect: Rect,
    frame: &Frame,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(text) = mark_text(&clip.content, &input.rendering) else {
        return;
    };
    let width = text.chars().count() as f32 * CHAR_W + PAD * 2.0;
    let height = FONT_SMALL + PAD;
    if rect.w < width + PAD * 2.0 || rect.h < height + PAD * 2.0 {
        return;
    }
    let back = Rect::new(rect.x + PAD, rect.y + rect.h - PAD - height, width, height);
    window.paint_quad(fill(
        frame.bounds(back),
        hsla(input.theme.background).opacity(0.7),
    ));
    paint_text(
        &SharedString::from(text),
        FONT_SMALL,
        FontWeight::MEDIUM,
        hsla(input.theme.text),
        frame.pt(back.x + PAD, back.y + height / 2.0),
        window,
        cx,
    );
}
