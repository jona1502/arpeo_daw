//! Zeichnet die Automation eines Clips (ADR 0089): die gewählte Kurve zum Bearbeiten, sonst
//! jede Kurve dünn, damit man sieht, was mit dem Clip wandert.

use gpui::{App, ContentMask, PathBuilder, Window, fill, px};
use rustdaw_model::{Clip, Track};

use super::lanes::paint_curve;
use super::{Frame, Rect, TimelineInput, Viewport, hsla, rgb};
use crate::timeline::autolane::polyline;
use crate::timeline::clip_lane::{plot, view_of};

/// Deckkraft der Linien, die nicht bearbeitet werden.
const FAINT: f32 = 0.6;

#[allow(clippy::too_many_arguments)]
pub(super) fn paint_clip_lanes(
    clip: &Clip,
    track: &Track,
    rect: Rect,
    input: &TimelineInput,
    viewport: &Viewport,
    frame: &Frame,
    window: &mut Window,
    cx: &mut App,
) {
    if clip.lanes.is_empty() {
        return;
    }
    let area = plot(rect);
    let shown = input.clip_lanes.get(&clip.id);
    let view = shown.and_then(|&target| view_of(clip, track.id, target));
    if let Some(base) = view {
        let lanes = &input.lanes;
        let lane = lanes
            .preview
            .as_ref()
            .filter(|p| p.id == base.id)
            .unwrap_or(&base);
        window.paint_quad(fill(
            frame.bounds(area),
            hsla(input.theme.surface).opacity(0.45),
        ));
        paint_curve(
            lane,
            (area, area.h),
            clip.color.unwrap_or(track.color),
            (&input.project, input, viewport),
            frame,
            window,
            cx,
        );
        return;
    }
    let mask = ContentMask {
        bounds: frame.bounds(area),
    };
    window.with_content_mask(Some(mask), |window| {
        for stored in &clip.lanes {
            let Some(lane) = view_of(clip, track.id, stored.target) else {
                continue;
            };
            if lane.points.is_empty() {
                continue;
            }
            let mut path = PathBuilder::stroke(px(1.0));
            let line = polyline(&lane, viewport, area.h, frame.width, 0.0);
            for (i, (x, y)) in line.into_iter().enumerate() {
                let at = frame.pt(x.clamp(-1.0e6, 1.0e6), area.y + y);
                if i == 0 {
                    path.move_to(at);
                } else {
                    path.line_to(at);
                }
            }
            if let Ok(path) = path.build() {
                let color = rgb(clip.color.unwrap_or(track.color));
                window.paint_path(path, hsla(color).opacity(FAINT));
            }
        }
    });
}
