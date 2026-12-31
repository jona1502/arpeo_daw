//! Warp Marker beim Zeichnen (ADR 0090): ein Strich je Marker und sein Griff im oberen Streifen.

use gpui::{Window, fill};
use rustdaw_model::Clip;

use super::{Frame, Rect, TimelineInput, hsla};
use crate::timeline::viewport::Viewport;
use crate::timeline::warpmarkers::{STRIP, handle_x, handles};

/// Breite und Höhe eines Griffs in Pixel.
const HANDLE_W: f32 = 9.0;
const HANDLE_H: f32 = 9.0;

pub(super) fn paint_warp(
    input: &TimelineInput,
    clip: &Clip,
    rect: Rect,
    viewport: &Viewport,
    frame: &Frame,
    window: &mut Window,
) {
    if !input.warp_shown.contains(&clip.id) {
        return;
    }
    let t = &input.theme;
    let strip = STRIP.min(rect.h);
    window.paint_quad(fill(
        frame.bounds(Rect::new(rect.x, rect.y, rect.w, strip)),
        hsla(t.background).opacity(0.35),
    ));
    let view_w = viewport.width_px() as f32;
    for (_, tick) in handles(clip) {
        let x = viewport.tick_to_x(tick) as f32;
        if x < -HANDLE_W || x > view_w + HANDLE_W {
            continue;
        }
        window.paint_quad(fill(
            frame.bounds(Rect::new(
                x.round().min(rect.x + rect.w - 1.0),
                rect.y,
                1.0,
                rect.h,
            )),
            hsla(t.accent).opacity(0.8),
        ));
        let at = handle_x(rect, x);
        window.paint_quad(fill(
            frame.bounds(Rect::new(
                at - HANDLE_W / 2.0,
                rect.y + 2.0,
                HANDLE_W,
                HANDLE_H,
            )),
            hsla(t.accent),
        ));
        // Weicht der Griff vom Rand weg, verbindet ihn ein kurzer Strich mit seiner Stelle.
        if (at - x).abs() > HANDLE_W / 2.0 {
            let (from, to) = if x < at { (x, at) } else { (at, x) };
            window.paint_quad(fill(
                frame.bounds(Rect::new(from, rect.y + 2.0, to - from, 1.0)),
                hsla(t.accent),
            ));
        }
    }
}
