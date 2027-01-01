//! Raue Stimmen: Knarren am Einsatz, Aufrauen mitten im Ton, Jitter, Shimmer und Rauschen.
//!
//! Die Signale bestehen aus einzelnen Stimmbandimpulsen. Beim Knarren ist jeder zweite schwaecher
//! und etwas verspaetet, die Wellenform wiederholt sich dann erst nach zwei Impulsen. Gemessen wird
//! wie bei echten Aufnahmen: je 50 ms, wie periodisch der Ausgang im Vergleich zum Eingang ist.

use super::Tuner;
use super::probe::{cents_off, note_hz, run, voice};
use super::track::Tracker;
use crate::effect::Effect;
use crate::rack::RackEffect;
use crate::testutil::{SR, noise};
use std::f64::consts::TAU;

const RATE: f64 = SR as f64;
/// Periode eines Impulses, 217 Hz, zwischen G# und A.
const PERIOD: f64 = 221.0;

/// Ein Impuls: Abstand zum vorigen in Samples und Staerke.
type Pulse = (f64, f64);

/// Fluss durch die Stimmbaender ueber eine Periode.
fn flow(phase: f64) -> f64 {
    if phase < 0.4 {
        0.5 - 0.5 * (TAU * 0.5 * phase / 0.4).cos()
    } else if phase < 0.58 {
        (TAU * 0.25 * (phase - 0.4) / 0.18).cos()
    } else {
        0.0
    }
}

/// Vokal "a" aus Impulsen. `pulse` bekommt die Zeit in Sekunden und die Nummer des Impulses.
/// `hiss` ist der Anteil von Rauschen.
fn sung(secs: f64, hiss: f64, mut pulse: impl FnMut(f64, usize) -> Pulse) -> Vec<f32> {
    let len = (secs * RATE) as usize;
    let dirt = noise(len, 7);
    let mut source = vec![0.0f64; len];
    let (mut start, mut n) = (0.0, 0);
    while (start as usize) < len {
        let (length, strength) = pulse(start / RATE, n);
        let mut before = 0.0;
        for i in 0..length as usize {
            let at = start as usize + i;
            if at >= len {
                break;
            }
            let open = flow(i as f64 / length);
            source[at] = strength
                * ((open - before) * length / 6.0 + hiss * f64::from(dirt[at]) * (0.3 + open));
            before = open;
        }
        start += length;
        n += 1;
    }
    let mut state = [[0.0f64; 2]; 4];
    let formants = [
        (730.0, 80.0),
        (1_090.0, 100.0),
        (2_440.0, 130.0),
        (3_400.0, 200.0),
    ];
    let start = (0.05 * RATE) as usize;
    let mut out = vec![0.0f32; start];
    out.extend(source.iter().enumerate().map(|(i, &x)| {
        let mut y = x * (i as f64 / (0.02 * RATE)).min(1.0);
        for (s, (f, w)) in state.iter_mut().zip(formants) {
            let r = (-TAU * 0.5 * w / RATE).exp();
            let (b, c) = (2.0 * r * (TAU * f / RATE).cos(), -r * r);
            y = (1.0 - b - c) * y + b * s[0] + c * s[1];
            *s = [y, s[0]];
        }
        (0.25 * y) as f32
    }));
    out
}

/// Knarren mit Tiefe `depth` von 0 bis 1: der zweite Impuls jedes Paars ist schwaecher und spaeter.
fn creak(n: usize, depth: f64) -> Pulse {
    let late = 0.05 * depth * PERIOD;
    if n % 2 == 1 {
        (PERIOD + late, 1.0 - 0.6 * depth)
    } else {
        (PERIOD - late, 1.0)
    }
}

/// Einsatz knarrend (109 Hz), dann ueber 100 ms in den klaren Ton bei 217 Hz.
fn creaky_onset() -> Vec<f32> {
    sung(1.0, 0.004, |t, n| {
        creak(n, (1.0 - (t - 0.2) / 0.1).clamp(0.0, 1.0))
    })
}

/// Klarer Ton, der mitten drin fuer 150 ms aufraut.
fn creaky_middle() -> Vec<f32> {
    sung(1.0, 0.004, |t, n| {
        creak(n, if (0.4..0.55).contains(&t) { 1.0 } else { 0.0 })
    })
}

/// Raue Stimme: unruhige Perioden und Staerken, dazu Rauschen.
fn raspy() -> Vec<f32> {
    let dice = noise(4_000, 23);
    sung(1.0, 0.05, move |t, n| {
        let (length, strength) = creak(n, 0.3 + 0.3 * (TAU * 1.7 * t).sin());
        let (a, b) = (f64::from(dice[2 * n]), f64::from(dice[2 * n + 1]));
        (length * (1.0 + 0.012 * a), strength * (1.0 + 0.15 * b))
    })
}

/// Wie periodisch je 50 ms (alle 10 ms) von 0 bis 1, Perioden von 100 bis 640 Samples.
fn periodicity(x: &[f32]) -> Vec<f64> {
    const WIDTH: usize = 2_400;
    (0..x.len().saturating_sub(WIDTH))
        .step_by(480)
        .map(|at| {
            let part = &x[at..at + WIDTH];
            let mean = part.iter().sum::<f32>() / WIDTH as f32;
            let s: Vec<f64> = part.iter().map(|v| f64::from(v - mean)).collect();
            if s.iter().map(|v| v * v).sum::<f64>() < 1.0e-4 * WIDTH as f64 {
                return 0.0;
            }
            (100..640)
                .map(|lag| {
                    let (a, b) = (&s[..WIDTH - lag], &s[lag..]);
                    let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
                    for (p, q) in a.iter().zip(b) {
                        ab += p * q;
                        aa += p * p;
                        bb += q * q;
                    }
                    ab / (aa * bb + 1.0e-12).sqrt()
                })
                .fold(0.0, f64::max)
        })
        .collect()
}

/// G Dur mit den Einstellungen des Nutzers: Tempo 0 und "Natuerlich" 0.
fn build(hard: bool, live: bool) -> Tuner {
    let mut fx = Tuner::new(SR);
    for (i, v) in [
        (super::ROOT, 7.0),
        (super::SCALE, 1.0),
        (super::TEMPO, 0.0),
        (super::NATURAL, 0.0),
        (super::MODE, f32::from(hard)),
        (super::LIVE, f32::from(live)),
    ] {
        fx.set_param(i, v);
    }
    fx
}

/// Ausgang ohne Latenz.
fn tuned(x: &[f32], hard: bool, live: bool) -> Vec<f32> {
    let mut fx = build(hard, live);
    let latency = fx.latency_samples();
    let mut x = x.to_vec();
    x.resize(x.len() + latency, 0.0);
    let mut y = run(&mut fx, &x).0;
    y.drain(..latency);
    y
}

/// Zahl der Fenster, die roh sauber sind (ueber 0.93) und am Ausgang unter 0.8 fallen.
fn chopped(x: &[f32], y: &[f32]) -> usize {
    (periodicity(x).into_iter())
        .zip(periodicity(y))
        .filter(|&(a, b)| a > 0.93 && b < 0.8)
        .count()
}

/// Alle vier Arten.
const WAYS: [(bool, bool); 4] = [(false, false), (false, true), (true, false), (true, true)];

/// Prueft, dass kein sauberes Stueck zerfaellt und der klare Ton am Ende auf der Note liegt.
fn stays_whole(x: &[f32], allowed: usize) {
    let mut wrong = Vec::new();
    for (hard, live) in WAYS {
        let y = tuned(x, hard, live);
        let bad = chopped(x, &y);
        // Die letzten 200 ms: A3, die naechste Note zu 217 Hz.
        let end = y.len() - 12_000;
        let off = cents_off(&y[end..end + 9_600], SR, note_hz(57.0));
        println!("Hart {hard} Live {live}: {bad} Fenster zerhackt, am Ende {off:.1} Cent");
        if bad > allowed || off.abs() > 6.0 {
            wrong.push((hard, live, bad, off));
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
fn a_creaky_onset_stays_whole() {
    stays_whole(&creaky_onset(), 1);
}

#[test]
fn creak_in_the_middle_of_a_tone_stays_whole() {
    stays_whole(&creaky_middle(), 1);
}

#[test]
fn a_raspy_voice_stays_whole() {
    stays_whole(&raspy(), 1);
}

/// Nach dem Knarren ist der Ton klar, die Erkennung darf nicht bei der doppelten Periode bleiben.
#[test]
fn the_clear_tone_after_creak_is_heard_at_its_own_pitch() {
    let x = creaky_onset();
    let mut t = Tracker::new(SR, SR);
    let mut late = Vec::new();
    for (i, &v) in x.iter().enumerate() {
        // Ab 0.45 s ist der Ton 100 ms lang klar.
        if t.push(v) && i > (0.45 * RATE) as usize {
            let period = t.period().map_or(0.0, f64::from);
            if (period - PERIOD).abs() > 0.05 * PERIOD {
                late.push((i * 1_000 / 48_000, period.round()));
            }
        }
    }
    assert!(late.is_empty(), "{late:?}");
}

/// Springt die Stimme oder die Erkennung um eine Oktave, ist die Note dieselbe: nie darf die
/// Korrektur zwischenzeitlich zwoelf Halbtoene verlangen.
#[test]
fn an_octave_jump_never_asks_for_an_octave_of_correction() {
    for (from, to) in [(57.2, 69.2), (69.2, 57.2)] {
        for hard in [false, true] {
            let x = voice(SR, 1.0, |t| note_hz(if t < 0.5 { from } else { to }));
            let mut fx = build(hard, false);
            let mut worst = 0.0f32;
            let (mut l, mut r) = (x.clone(), x);
            for (l, r) in l.chunks_mut(48).zip(r.chunks_mut(48)) {
                fx.process(l, r);
                if let Some(tone) = fx.reading().tone {
                    worst = worst.max(tone.cents.abs());
                }
            }
            assert!(worst < 150.0, "{from} -> {to}, Hart {hard}: {worst} Cent");
        }
    }
}
