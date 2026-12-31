//! Schleife und Stumm beim Zeichnen (ADR 0087): die Wellenform je Durchlauf, eine feine Marke
//! an jeder Naht und die Dämpfung stummer Clips.

use gpui::{Corners, Window, fill, px, quad};
use rustdaw_model::{Clip, ClipContent, Tick};

use super::{Frame, hsla};
use crate::design::CLIP_RADIUS;
use crate::song::warp_curve::markers_of;
use crate::theme::Theme;
use crate::timeline::cliploop::passes;
use crate::timeline::geometry::Rect;

/// Schmalere Durchläufe zeigen weder Wellenform noch Marke, bei sehr kurzen Schleifen wäre das
/// nur Rauschen und kostet je Bild.
const MIN_PASS_W: f32 = 3.0;
/// Deckkraft der Schicht über einem stummen Clip.
const MUTED_ALPHA: f32 = 0.68;
/// Deckkraft der Marke an einer Naht.
const SEAM_ALPHA: f32 = 0.55;
/// Kantenlänge der Kerbe am oberen Rand einer Naht.
const NOTCH: f32 = 5.0;

/// Die sichtbaren Durchläufe von `clip` in `rect` bei `ppt` Pixeln pro Tick und `view_w` Breite
/// der Ansicht, je als eigener Clip ohne Schleife, so wie ihn die Wellenform braucht.
pub(super) fn parts(clip: &Clip, rect: Rect, ppt: f64, view_w: f32) -> Vec<(Rect, Clip)> {
    passes(clip)
        .filter_map(|pass| {
            let x = rect.x + (pass.at.0 as f64 * ppt) as f32;
            let w = (pass.length.0 as f64 * ppt) as f32;
            if w < MIN_PASS_W || x + w < 0.0 || x > view_w {
                return None;
            }
            let part = Clip {
                start: clip.start.saturating_add(pass.at),
                length: pass.length,
                offset: match clip.content {
                    ClipContent::Audio { .. } => clip.offset.saturating_add(pass.from),
                    ClipContent::Midi { .. } => clip.offset,
                },
                // Warp Marker stehen in Inhaltszeit: der Durchlauf behält seine Lage darin.
                loop_len: markers_of(clip).and(clip.loop_len),
                loop_phase: markers_of(clip).map_or(Tick::ZERO, |_| pass.from),
                ..clip.clone()
            };
            Some((Rect::new(x, rect.y, w, rect.h), part))
        })
        .collect()
}

/// Die x Stellen der sichtbaren Nähte.
pub(super) fn seams(clip: &Clip, rect: Rect, ppt: f64, view_w: f32) -> Vec<f32> {
    let Some(pass) = clip.loop_len else {
        return Vec::new();
    };
    if ((pass.0 as f64 * ppt) as f32) < MIN_PASS_W {
        return Vec::new();
    }
    passes(clip)
        .skip(1)
        .map(|p| rect.x + (p.at.0 as f64 * ppt) as f32)
        .filter(|&x| x >= 0.0 && x <= view_w)
        .collect()
}

/// Zeichnet an jeder Naht eine dünne Linie mit einer Kerbe oben.
pub(super) fn paint_seams(xs: &[f32], rect: Rect, t: &Theme, frame: &Frame, window: &mut Window) {
    for &x in xs {
        let color = hsla(t.text).opacity(SEAM_ALPHA);
        window.paint_quad(fill(
            frame.bounds(Rect::new(x.round(), rect.y, 1.0, rect.h)),
            color,
        ));
        window.paint_quad(fill(
            frame.bounds(Rect::new(x.round() - NOTCH / 2.0, rect.y, NOTCH, 2.0)),
            color,
        ));
    }
}

/// Legt über einen stummen Clip eine Schicht in der Hintergrundfarbe.
pub(super) fn paint_muted(rect: Rect, t: &Theme, frame: &Frame, window: &mut Window) {
    window.paint_quad(quad(
        frame.bounds(rect),
        Corners::all(px(CLIP_RADIUS)),
        hsla(t.background).opacity(MUTED_ALPHA),
        gpui::Edges::default(),
        gpui::transparent_black(),
        gpui::BorderStyle::Solid,
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustdaw_model::{AssetId, ClipId, Fades};

    fn clip() -> Clip {
        Clip {
            id: ClipId(1),
            start: Tick(100),
            length: Tick(1000),
            offset: Tick(50),
            name: "c".to_owned(),
            color: None,
            content: ClipContent::Audio {
                asset: AssetId(1),
                gain_db: 0.0,
                fades: Fades::NONE,
                warp: None,
                reversed: false,
                transpose_cents: 0,
                markers: Vec::new(),
            },
            comp_of: None,
            muted: false,
            loop_len: Some(Tick(400)),
            loop_phase: Tick(100),
            lanes: Vec::new(),
        }
    }

    #[test]
    fn each_visible_pass_shows_its_own_material() {
        let rect = Rect::new(10.0, 0.0, 1000.0, 40.0);
        let got: Vec<_> = parts(&clip(), rect, 1.0, 2000.0)
            .iter()
            .map(|(r, c)| (r.x, r.w, c.start.0, c.offset.0, c.loop_len))
            .collect();
        assert_eq!(
            got,
            [
                (10.0, 300.0, 100, 150, None),
                (310.0, 400.0, 400, 50, None),
                (710.0, 300.0, 800, 50, None),
            ]
        );
        assert_eq!(seams(&clip(), rect, 1.0, 2000.0), [310.0, 710.0]);
        // Nur was im Bild ist.
        assert_eq!(parts(&clip(), rect, 1.0, 300.0).len(), 1);
        assert!(seams(&clip(), rect, 0.001, 2000.0).is_empty());
    }
}
