//! Klare Stimmen: was fuer raue Stimmen dazukam, darf sie nicht anfassen.
//!
//! Die Grenzen liegen ein halbes dB und wenige Millisekunden neben dem, was der Effekt ohne die
//! Behandlung rauer Stimmen liefert.

use super::Tuner;
use super::live::onset_ms;
use super::probe::{db, note_hz, run, voice};
use super::track::Tracker;
use crate::rack::RackEffect;
use crate::testutil::SR;
use std::f64::consts::TAU;

const RATE: f64 = SR as f64;

/// Tiefster Pegel des Ausgangs gegen den Eingang in dB, in Fenstern von 20 ms ab 0.1 s.
/// "Tempo" und "Natuerlich" stehen auf 0, die Korrektur buegelt das Vibrato also ganz weg.
fn deepest_dip(hz: f64, cent: f64, rate: f64, live: bool) -> f64 {
    let x = voice(SR, 2.0, |t| {
        hz * (cent / 1_200.0 * (TAU * rate * t).sin()).exp2()
    });
    let mut fx = Tuner::new(SR);
    for (i, v) in [
        (super::TEMPO, 0.0),
        (super::NATURAL, 0.0),
        (super::LIVE, f32::from(live)),
    ] {
        fx.set_param(i, v);
    }
    let latency = fx.latency_samples();
    let mut long = x.clone();
    long.resize(x.len() + latency, 0.0);
    let y = run(&mut fx, &long).0.split_off(latency);
    let loud = |part: &[f32]| {
        (part.iter().map(|v| f64::from(v * v)).sum::<f64>() / part.len() as f64).sqrt()
    };
    (4_800..x.len() - 3_360)
        .step_by(240)
        .map(|at| db(loud(&y[at..at + 960]) / loud(&x[at..at + 960])))
        .fold(0.0, f64::min)
}

#[test]
fn vibrato_of_a_clear_voice_keeps_its_level() {
    let mut wrong = Vec::new();
    for (hz, cent, rate, live, least) in [
        (98.0, 100.0, 4.5, true, -2.8),
        (82.4, 80.0, 6.0, false, -3.4),
        (123.5, 100.0, 6.0, true, -2.25),
    ] {
        let dip = deepest_dip(hz, cent, rate, live);
        println!("{hz} Hz, {cent} Cent, {rate} Hz, Live {live}: {dip:.2} dB");
        if dip < least {
            wrong.push((hz, live, dip));
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// Am Einsatz eines hohen klaren Tons sitzt die Note gleich. Wird dort eine verschobene Marke auf
/// einmal losgelassen, springt die Phase und die Note sitzt erst viel spaeter.
#[test]
fn a_clear_onset_reaches_the_note_at_once() {
    for midi in [60.0, 67.0] {
        let hard = || {
            let mut fx = Tuner::new(SR);
            fx.set_param(super::MODE, 1.0);
            fx
        };
        let (_, heard) = onset_ms(&hard, midi, 0.0);
        println!("{midi}: nach {heard:.1} ms auf der Note");
        assert!(heard < 35.0, "{midi}: {heard} ms");
    }
}

/// Gesungenes "a", dessen ungerade Teiltoene ab `start` fuer `long` Sekunden schwach sind.
fn thinned(hz: f64, weak: f64, start: f64, long: f64) -> Vec<f32> {
    let level: Vec<f64> = (1..=60)
        .map(|k| {
            let h = hz * f64::from(k);
            let shape = [(700.0, 110.0f64), (1_220.0, 130.0), (2_600.0, 200.0)]
                .iter()
                .map(|(c, w)| 1.0 / (1.0 + ((h - c) / w).powi(2)));
            (shape.sum::<f64>() + 0.03) / f64::from(k).sqrt()
        })
        .collect();
    (0..(RATE * (start + long + 0.8)) as usize)
        .map(|i| {
            let t = i as f64 / RATE;
            let ramp = |from: f64| ((t - from) / 0.01).clamp(0.0, 1.0);
            let odd = 1.0 + (weak - 1.0) * (ramp(start) - ramp(start + long));
            let sum: f64 = (level.iter().enumerate())
                .map(|(i, l)| {
                    let k = (i + 1) as f64;
                    let gain = if i % 2 == 0 { odd } else { 1.0 };
                    gain * l * (TAU * hz * k * t).cos()
                })
                .sum();
            (0.12 * sum) as f32
        })
        .collect()
}

/// Werden die ungeraden Teiltoene kurz schwach, klingt der Ton fast eine Oktave hoeher. Die
/// Erkennung darf dann nicht dorthin springen und dort haengen bleiben.
#[test]
fn weak_odd_partials_do_not_move_the_tone_an_octave_up() {
    let mut wrong = Vec::new();
    for (note, weak, start, long) in [(43.0, 0.1, 0.6, 0.3), (40.0, 0.12, 0.3, 0.8)] {
        let hz = note_hz(note);
        let mut t = Tracker::new(SR, SR);
        let mut off = 0;
        for (i, &v) in thinned(hz, weak, start, long).iter().enumerate() {
            if t.push(v) && i > 4_800 {
                let period = t.period().map_or(0.0, f64::from);
                off += usize::from((RATE / period / hz).log2().abs() > 0.5);
            }
        }
        // Eine Auswertung alle 2 ms.
        println!("{hz:.1} Hz: {} ms daneben", 2 * off);
        if 2 * off > 40 {
            wrong.push((hz, 2 * off));
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}
