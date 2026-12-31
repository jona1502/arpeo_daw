//! Tonhöhe ändern bei gleicher Länge, offline: erst dehnen ([`crate::timestretch_pv`] oder
//! [`crate::timestretch`]), dann mit einem gefensterten Sinc auf die Zieldauer zurück rechnen.
//! Ein Dehnverhältnis für das Tempo geht in denselben Gang.
//!
//! Nur für Hintergrund Threads gedacht. Die Funktion allokiert und darf nie im Audio Thread
//! laufen.

use std::f64::consts::PI;

use crate::{timestretch, timestretch_pv};

/// Größte Verschiebung in Cent je Richtung (zwei Oktaven).
const MAX_CENTS: i32 = 2400;
/// Nulldurchgänge des Sinc je Seite.
const ZEROS: usize = 24;
/// Stützstellen der Tabelle je Nulldurchgang, dazwischen wird gerade interpoliert.
const STEPS: usize = 512;
/// Anteil der halben Zielrate, bis zu dem der Tiefpass beim Herunterrechnen durchlässt.
const PASS: f64 = 0.95;

/// Womit gedehnt wird.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Quality {
    /// Phasen Vocoder, für Töne und Flächen.
    #[default]
    Tonal,
    /// WSOLA, für Schlagzeug.
    Beats,
}

/// Verschiebt die Tonhöhe von interleaved Audio um `cents` und dehnt die Dauer um `time_ratio`
/// (neue durch alte Dauer, 1.0 lässt die Länge). Die Ausgabe hat genau
/// `round(Frames * time_ratio)` Frames. Ohne Änderung (0 Cent, Verhältnis 1) ist sie die
/// Eingabe. `cents` wird auf ±2400 begrenzt, ein ungültiges Verhältnis zählt als 1.
#[must_use]
pub fn shift(
    input: &[f32],
    channels: usize,
    sample_rate: f32,
    cents: i32,
    time_ratio: f64,
    quality: Quality,
) -> Vec<f32> {
    let ch = channels.max(1);
    let frames = input.len() / ch;
    let cents = cents.clamp(-MAX_CENTS, MAX_CENTS);
    let time_ratio = if time_ratio.is_finite() && time_ratio > 0.0 {
        time_ratio
    } else {
        1.0
    };
    let pitch = (f64::from(cents) / 1200.0).exp2();
    // Die Dehner begrenzen selbst auf 0,25 bis 4.
    let ratio = (time_ratio * pitch) as f32;
    let stretched = if frames == 0 || ratio == 1.0 {
        input[..frames * ch].to_vec()
    } else {
        match quality {
            Quality::Tonal => timestretch_pv::stretch(input, ch, sample_rate, ratio),
            Quality::Beats => timestretch::stretch(input, ch, sample_rate, ratio),
        }
    };
    let out_frames = (frames as f64 * time_ratio).round() as usize;
    if stretched.len() == out_frames * ch {
        return stretched;
    }
    resample(&stretched, ch, out_frames)
}

/// Rechnet `input` auf `out_frames` Frames um (gefensterter Sinc, beim Verkürzen mit Tiefpass).
pub(crate) fn resample(input: &[f32], ch: usize, out_frames: usize) -> Vec<f32> {
    let frames = input.len() / ch;
    let mut out = vec![0.0f32; out_frames * ch];
    if frames == 0 || out_frames == 0 {
        return out;
    }
    let step = frames as f64 / out_frames as f64;
    let cutoff = if step > 1.0 { PASS / step } else { 1.0 };
    let half = ZEROS as f64 / cutoff;
    // Sinc mal Blackman Fenster über 0 bis ZEROS Nulldurchgänge.
    let table: Vec<f32> = (0..=ZEROS * STEPS + 1)
        .map(|i| {
            let x = i as f64 / STEPS as f64;
            if x >= ZEROS as f64 {
                return 0.0;
            }
            let sinc = if i == 0 {
                1.0
            } else {
                (PI * x).sin() / (PI * x)
            };
            let w = PI * x / ZEROS as f64;
            (sinc * (0.42 + 0.5 * w.cos() + 0.08 * (2.0 * w).cos())) as f32
        })
        .collect();
    for (n, frame) in out.chunks_exact_mut(ch).enumerate() {
        let at = n as f64 * step;
        let first = (at - half).ceil().max(0.0) as usize;
        let last = ((at + half).floor() as usize).min(frames - 1);
        for k in first..=last {
            let x = (k as f64 - at).abs() * cutoff * STEPS as f64;
            let i = x as usize;
            let (Some(&a), Some(&b)) = (table.get(i), table.get(i + 1)) else {
                continue;
            };
            let weight = (a + (b - a) * (x - i as f64) as f32) * cutoff as f32;
            for (o, s) in frame.iter_mut().zip(&input[k * ch..(k + 1) * ch]) {
                *o += weight * s;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests;
