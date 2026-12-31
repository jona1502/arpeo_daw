//! Stückweises Dehnen zwischen Stützpunkten (Warp Marker, ADR 0090), offline.
//!
//! Jeder Abschnitt wird für sich mit den vorhandenen Verfahren gedehnt, so liegt sein Anfang
//! samplegenau und ein Abschnitt klingt unabhängig davon, was vor ihm liegt. An jeder Naht wird
//! das Material selbst kurz übergeblendet: es liegt dort genau an seinem Platz und schließt die
//! beiden Abschnitte ohne Sprung. Abschnitte ohne Dehnung werden nur kopiert.
//!
//! Nur für Hintergrund Threads gedacht. Die Funktion allokiert und darf nie im Audio Thread
//! laufen.

use crate::pitchshift::{self, Quality};
use crate::{timestretch, timestretch_pv};

/// Bis zu dieser Abweichung in Frames zählt ein Abschnitt als ungedehnt.
const COPY_FRAMES: f64 = 4.0;
/// Größtes Verhältnis, das ein Dehner in einem Gang trägt.
const STEP_RATIO: f64 = 4.0;
/// Material vor der Naht, das übergeblendet wird. So weit kann der Dehner einen Anschlag auf der
/// Naht zu früh ein zweites Mal setzen.
const SEAM_PRE_MS: f64 = 40.0;
/// Material nach der Naht, dort käme die Wiederholung zu spät.
const SEAM_POST_MS: f64 = 30.0;
/// Länge der Blende an den beiden Enden des Nahtstücks.
const SEAM_FADE_MS: f64 = 5.0;
/// Material hinter dem Abschnitt, das der Dehner zusätzlich sieht, damit das Ende nicht abfällt.
const TAIL_MS: f64 = 100.0;

/// Ein Stützpunkt: am Ausgabe Frame `out` klingt die Stelle `input` des Materials (Frames,
/// gebrochen; außerhalb des Materials ist Stille).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anchor {
    /// Frame der Ausgabe.
    pub out: usize,
    /// Stelle im Material.
    pub input: f64,
}

/// Dehnt `input` (interleaved) stückweise gerade zwischen den `anchors` und verschiebt die
/// Tonhöhe um `cents`. Die Ausgabe hat so viele Frames, wie der letzte Stützpunkt nennt.
/// Die Stützpunkte müssen in `out` und `input` steigen, der erste liegt bei `out` 0.
#[must_use]
pub fn warp(
    input: &[f32],
    channels: usize,
    sample_rate: f32,
    anchors: &[Anchor],
    cents: i32,
    quality: Quality,
) -> Vec<f32> {
    let ch = channels.max(1);
    let frames = input.len() / ch;
    let Some(last) = anchors.last() else {
        return Vec::new();
    };
    let mut out = vec![0.0f32; last.out * ch];
    // Erst die Tonhöhe durch Umrechnen (verschiebt auch die Länge), dann gleicht das Dehnen
    // beides aus. So wird nur einmal gedehnt.
    let pitch = (f64::from(cents.clamp(-2400, 2400)) / 1200.0).exp2();
    let shifted;
    let material: &[f32] = if cents == 0 || frames == 0 {
        &input[..frames * ch]
    } else {
        let to = (frames as f64 / pitch).round() as usize;
        shifted = pitchshift::resample(&input[..frames * ch], ch, to);
        &shifted
    };
    let scale = if frames == 0 {
        1.0
    } else {
        (material.len() / ch) as f64 / frames as f64
    };
    let points: Vec<Anchor> = anchors
        .iter()
        .map(|a| Anchor {
            out: a.out.min(last.out),
            input: a.input * scale,
        })
        .collect();
    let sr = if sample_rate.is_finite() && sample_rate > 0.0 {
        f64::from(sample_rate)
    } else {
        48_000.0
    };
    let ms = |m: f64| (sr * m / 1000.0) as usize;

    let mut stretched = vec![false; points.len().saturating_sub(1)];
    for (i, pair) in points.windows(2).enumerate() {
        let (a, b) = (pair[0], pair[1]);
        let out_len = b.out.saturating_sub(a.out);
        let in_len = b.input - a.input;
        if out_len == 0 || in_len.is_nan() || in_len <= 0.0 {
            continue;
        }
        let target = &mut out[a.out * ch..b.out * ch];
        let from = a.input.round() as i64;
        if (out_len as f64 - in_len).abs() <= COPY_FRAMES {
            copy(material, ch, from, target);
            continue;
        }
        stretched[i] = true;
        let ratio = out_len as f64 / in_len;
        let take = (in_len.ceil() as usize).max(1) + ms(TAIL_MS);
        let mut piece = vec![0.0f32; take * ch];
        copy(material, ch, from, &mut piece);
        let piece = stretch(piece, ch, sr as f32, ratio, quality);
        let n = piece.len().min(target.len());
        target[..n].copy_from_slice(&piece[..n]);
    }

    // Nähte: das Material genau an seinem Platz.
    let (pre, post, fade) = (ms(SEAM_PRE_MS), ms(SEAM_POST_MS), ms(SEAM_FADE_MS).max(1));
    for i in 1..points.len().saturating_sub(1) {
        if !stretched[i - 1] && !stretched[i] {
            continue;
        }
        let at = points[i];
        // Höchstens die halben Nachbarn, damit sich zwei Nähte nie überschreiben.
        let pre = pre.min(at.out.saturating_sub(points[i - 1].out) / 2);
        let post = post.min(points[i + 1].out.saturating_sub(at.out) / 2);
        let from = at.input.round() as i64 - pre as i64;
        let mut piece = vec![0.0f32; (pre + post) * ch];
        copy(material, ch, from, &mut piece);
        for (n, frame) in piece.chunks_exact(ch).enumerate() {
            let edge = (n + 1).min(pre + post - n) as f32 / fade.min((pre + post) / 2 + 1) as f32;
            let weight = edge.min(1.0);
            let dst = (at.out - pre + n) * ch;
            for (o, s) in out[dst..dst + ch].iter_mut().zip(frame) {
                *o += weight * (s - *o);
            }
        }
    }
    out
}

/// Kopiert `to.len()` Werte ab Frame `from` des Materials, außerhalb davon Stille.
fn copy(material: &[f32], ch: usize, from: i64, to: &mut [f32]) {
    let frames = (material.len() / ch) as i64;
    for (n, frame) in to.chunks_exact_mut(ch).enumerate() {
        let at = from.saturating_add(n as i64);
        if (0..frames).contains(&at) {
            let at = at as usize * ch;
            frame.copy_from_slice(&material[at..at + ch]);
        } else {
            frame.fill(0.0);
        }
    }
}

/// Dehnt um `ratio`, große Verhältnisse in mehreren Gängen.
fn stretch(
    mut piece: Vec<f32>,
    ch: usize,
    sample_rate: f32,
    ratio: f64,
    quality: Quality,
) -> Vec<f32> {
    let mut left = ratio.clamp(1.0 / 64.0, 64.0);
    loop {
        let step = left.clamp(1.0 / STEP_RATIO, STEP_RATIO);
        piece = match quality {
            Quality::Tonal => timestretch_pv::stretch(&piece, ch, sample_rate, step as f32),
            Quality::Beats => timestretch::stretch(&piece, ch, sample_rate, step as f32),
        };
        left /= step;
        if (left - 1.0).abs() < 1e-9 {
            return piece;
        }
    }
}

#[cfg(test)]
mod tests;
