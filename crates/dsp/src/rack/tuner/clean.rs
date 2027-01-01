//! Klare Stimmen: was fuer raue Stimmen dazukam, darf sie nicht anfassen.
//!
//! Die Grenzen liegen ein halbes dB und wenige Millisekunden neben dem, was der Effekt ohne die
//! Behandlung rauer Stimmen liefert.

use super::Tuner;
use super::probe::{db, run, voice};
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
