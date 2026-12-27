//! Stimme wie aus dem Telefon, dem Handy, dem Funkgeraet oder dem Megafon.
//!
//! Noch ohne Wirkung, nur die Reglertabelle steht fest.

use super::{Param, RackEffect, Unit};
use crate::effect::Effect;
use crate::sanitize::sanitize;

/// Regler, die Reihenfolge ist Teil der Projektdatei.
pub const PARAMS: [Param; 9] = [
    Param::choice("Gerät", &["Telefon", "Handy", "Funk", "Megafon"], 0),
    Param::log("Hochpass", (80.0, 1_200.0), 300.0, Unit::Hz),
    Param::log("Tiefpass", (1_500.0, 10_000.0), 3_400.0, Unit::Hz),
    Param::percent("Nasal", 0.4),
    Param::percent("Zerre", 0.25),
    Param::percent("Körnung", 0.2),
    Param::percent("Rauschen", 0.0),
    Param::linear("Ausgang", (-24.0, 12.0), 0.0, Unit::Db),
    Param::percent("Mix", 1.0),
];

/// Siehe Moduldoku.
pub struct Phone;

impl Phone {
    #[must_use]
    pub fn new(_sample_rate: f32) -> Self {
        Self
    }
}

impl Effect for Phone {
    fn reset(&mut self) {}

    fn set_sample_rate(&mut self, _sample_rate: f32) {}

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for v in left.iter_mut().chain(right) {
            *v = sanitize(*v);
        }
    }
}

impl RackEffect for Phone {
    fn params(&self) -> &'static [Param] {
        &PARAMS
    }

    fn set_param(&mut self, _index: usize, _value: f32) {}
}

#[cfg(test)]
mod tests {
    use super::super::amp::tests::{measured_latency, render, scaled};
    use super::super::tuner::probe::voice;
    use super::super::util::{db_gain, probe};
    use super::*;
    use crate::rack::checks;
    use crate::testutil::{SR, noise, power_at, rms, sine, to_db};
    use std::f64::consts::TAU;

    const DEVICE: usize = 0;
    const HIGH: usize = 1;
    const LOW: usize = 2;
    const NASAL: usize = 3;
    const DRIVE: usize = 4;
    const GRAIN: usize = 5;
    const NOISE: usize = 6;
    const OUTPUT: usize = 7;
    const MIX: usize = 8;

    /// Mitte und Guete der Glocke je Geraet, die Oberflaeche zeichnet dieselben Werte.
    const BELLS: [(f64, f64); 4] = [
        (1_700.0, 1.2),
        (2_400.0, 1.5),
        (1_400.0, 2.0),
        (1_100.0, 2.5),
    ];

    fn phone(values: &[(usize, f32)]) -> Phone {
        let mut fx = Phone::new(SR);
        for (index, value) in values {
            fx.set_param(*index, *value);
        }
        fx
    }

    /// Ohne Zerre, Koernung und Rauschen.
    fn clean(values: &[(usize, f32)]) -> Phone {
        let mut fx = phone(&[(DRIVE, 0.0), (GRAIN, 0.0), (NOISE, 0.0)]);
        for (index, value) in values {
            fx.set_param(*index, *value);
        }
        fx
    }

    fn peak(x: &[f32]) -> f32 {
        x.iter().fold(0.0, |m, v| m.max(v.abs()))
    }

    /// Betrag eines Biquads nach dem RBJ Kochbuch bei `f`, unabhaengig von `crate::biquad`.
    fn biquad(b: [f64; 3], a: [f64; 3], f: f64) -> f64 {
        let w = TAU * f / f64::from(SR);
        let size = |c: [f64; 3]| {
            let re = c[0] + c[1] * w.cos() + c[2] * (2.0 * w).cos();
            let im = c[1] * w.sin() + c[2] * (2.0 * w).sin();
            re.hypot(im)
        };
        size(b) / size(a)
    }

    /// Sollwert des linearen Wegs in dB.
    fn response_db(device: usize, high: f64, low: f64, nasal: f64, f: f64) -> f64 {
        let parts = |hz: f64, q: f64| {
            let w = TAU * hz / f64::from(SR);
            (w.cos(), w.sin() / (2.0 * q))
        };
        let mut gain = 1.0;
        for q in [0.5412, 1.3066] {
            let (cos, alpha) = parts(high, q);
            let a = [1.0 + alpha, -2.0 * cos, 1.0 - alpha];
            let side = (1.0 + cos) / 2.0;
            gain *= biquad([side, -2.0 * side, side], a, f);
            let (cos, alpha) = parts(low, q);
            let a = [1.0 + alpha, -2.0 * cos, 1.0 - alpha];
            let side = (1.0 - cos) / 2.0;
            gain *= biquad([side, 2.0 * side, side], a, f);
        }
        let (hz, q) = BELLS[device];
        let (cos, alpha) = parts(hz, q);
        let top = 10.0f64.powf(12.0 * nasal / 40.0);
        gain *= biquad(
            [1.0 + alpha * top, -2.0 * cos, 1.0 - alpha * top],
            [1.0 + alpha / top, -2.0 * cos, 1.0 - alpha / top],
            f,
        );
        20.0 * gain.log10()
    }

    /// Stimme mit der Spitze -6 dBFS.
    fn singer() -> Vec<f32> {
        let x = voice(SR, 1.5, |t| 130.0 + 40.0 * t);
        let top = peak(&x);
        x.iter().map(|v| v * db_gain(-6.0) / top).collect()
    }

    #[test]
    fn passes_the_rack_checks() {
        checks::check(|sr| Box::new(Phone::new(sr)));
    }

    #[test]
    fn no_knob_clicks() {
        checks::turn_every_knob(|| Box::new(Phone::new(SR)));
        probe::assert_no_clicks(|| Phone::new(SR));
    }

    #[test]
    fn the_latency_is_fixed_short_and_reported() {
        for sr in [8_000.0, 44_100.0, 48_000.0, 192_000.0] {
            let fx = Phone::new(sr);
            let d = fx.latency_samples();
            assert!(d > 0 && d as f32 <= 0.004 * sr, "{sr}: {d}");
            assert_eq!(d, fx.max_latency_samples());
        }
        let d = Phone::new(SR).latency_samples();
        assert_eq!(measured_latency(&mut clean(&[(MIX, 0.0)])), d);
    }

    #[test]
    fn mix_zero_is_the_delayed_input_bit_for_bit() {
        let x = scaled(&noise(9_600, 3), 0.9);
        let mut fx = phone(&[(MIX, 0.0), (DRIVE, 1.0), (GRAIN, 1.0), (NOISE, 1.0)]);
        let d = fx.latency_samples();
        assert_eq!(render(&mut fx, &x)[d..], x[..x.len() - d]);
    }

    #[test]
    fn the_linear_response_matches_the_formula_for_every_device() {
        let bands = [
            (300.0, 3_400.0, 0.4),
            (90.0, 9_000.0, 1.0),
            (900.0, 1_600.0, 0.0),
        ];
        for device in 0..4 {
            for (high, low, nasal) in bands {
                for f in [
                    60.0, 150.0, 300.0, 700.0, 1_100.0, 1_400.0, 1_700.0, 2_400.0, 3_400.0,
                    6_000.0, 12_000.0,
                ] {
                    let want = response_db(device, f64::from(high), f64::from(low), nasal, f);
                    if want < -50.0 {
                        continue;
                    }
                    let mut fx = clean(&[
                        (DEVICE, device as f32),
                        (HIGH, high),
                        (LOW, low),
                        (NASAL, nasal as f32),
                    ]);
                    let x = scaled(&sine(f as f32, 24_000), 0.1);
                    let out = render(&mut fx, &x);
                    let got = probe::gain_at(&x, &out, f as f32);
                    assert!(
                        (f64::from(got) - want).abs() < 0.1,
                        "{device} {high} {low} {nasal} bei {f}: {got} statt {want}"
                    );
                }
            }
        }
    }

    #[test]
    fn without_drive_the_effect_is_linear_and_output_scales_it() {
        let x = scaled(&noise(9_600, 5), 0.2);
        let loud = scaled(&x, 4.0);
        for device in 0..4 {
            let quiet = render(&mut clean(&[(DEVICE, device as f32)]), &x);
            let big = render(&mut clean(&[(DEVICE, device as f32)]), &loud);
            let off = quiet.iter().zip(&big).map(|(a, b)| (4.0 * a - b).abs());
            assert!(off.fold(0.0, f32::max) < 1e-5, "{device}");
            assert!(rms(&quiet) > 0.01, "{device}");
        }
        let quiet = render(&mut clean(&[(OUTPUT, 0.0)]), &x);
        let up = render(&mut clean(&[(OUTPUT, 6.0)]), &x);
        let gain = to_db(rms(&up) / rms(&quiet));
        assert!((gain - 6.0).abs() < 0.01, "{gain}");
    }

    /// Oberton `n` von 1 kHz gegen den Grundton in dB, dazu der Mittelwert.
    fn harmonics(device: usize, drive: f32) -> ([f32; 6], f32) {
        let mut fx = clean(&[
            (DEVICE, device as f32),
            (HIGH, 80.0),
            (LOW, 10_000.0),
            (NASAL, 0.0),
            (DRIVE, drive),
        ]);
        let x = scaled(&sine(1_000.0, 28_800), 0.5);
        let out = render(&mut fx, &x);
        let tail = &out[out.len() - 9_600..];
        let level =
            |n: usize| to_db((power_at(tail, 1_000.0 * n as f32) / power_at(tail, 1_000.0)).sqrt());
        let mean = tail.iter().sum::<f32>() / tail.len() as f32;
        (std::array::from_fn(|i| level(i + 2)), mean)
    }

    #[test]
    fn drive_adds_harmonics_in_a_different_colour_and_no_dc() {
        for device in 0..4 {
            let (clean, _) = harmonics(device, 0.0);
            assert!(clean.iter().all(|db| *db < -80.0), "{device}: {clean:?}");
            let (dirty, mean) = harmonics(device, 1.0);
            println!("Geraet {device}: Obertoene 2 bis 7 {dirty:.0?}, Mittel {mean:.6}");
            assert!(dirty.iter().any(|db| *db > -30.0), "{device}: {dirty:?}");
            assert!(mean.abs() < 1e-3, "{device}: {mean}");
        }
        // Kohlemikrofon und Megafon sind schief, der Funk kappt gleich auf beiden Seiten.
        let even = |device| harmonics(device, 1.0).0[0];
        assert!(even(0) > -30.0 && even(3) > -30.0);
        assert!(
            even(2) < -60.0 && even(1) < -60.0,
            "{} {}",
            even(1),
            even(2)
        );
        // Das Handy bleibt am saubersten.
        let third = |device| harmonics(device, 0.4).0[1];
        assert!(third(1) < third(2) - 6.0, "{} {}", third(1), third(2));
    }

    #[test]
    fn drive_keeps_aliases_low() {
        for device in 0..4 {
            let mut fx = clean(&[(DEVICE, device as f32), (LOW, 10_000.0), (DRIVE, 1.0)]);
            let out = render(&mut fx, &scaled(&sine(5_100.0, 24_000), 0.5));
            let tail = &out[out.len() - 9_600..];
            let level = |f| to_db((power_at(tail, f) / power_at(tail, 5_100.0)).sqrt());
            let worst = (1..180)
                .map(|k| k as f32 * 100.0)
                .filter(|f| f % 5_100.0 != 0.0)
                .map(level)
                .fold(f32::MIN, f32::max);
            println!("Geraet {device}: staerkste Spiegelung {worst:.1} dB");
            assert!(worst < -26.0, "{device}: {worst}");
        }
    }

    #[test]
    fn grain_is_off_at_zero_and_adds_dirt_when_turned_up() {
        let x = scaled(&sine(700.0, 24_000), 0.5);
        let dirt = |grain: f32| {
            let out = render(&mut clean(&[(GRAIN, grain)]), &x);
            let tail = &out[out.len() - 9_600..];
            let tone = 2.0 * power_at(tail, 700.0);
            let all = rms(tail).powi(2);
            to_db(((all - tone).max(1e-20) / all).sqrt())
        };
        let (off, some, full) = (dirt(0.0), dirt(0.2), dirt(1.0));
        println!("Koernung 0, 0,2, 1: {off:.1} {some:.1} {full:.1} dB");
        assert!(off < -60.0 && some > -45.0 && full > some + 6.0 && full < -3.0);
    }

    #[test]
    fn noise_follows_the_input_and_is_silent_in_silence() {
        let mut x = scaled(&sine(700.0, 24_000), 0.5);
        x.resize(96_000, 0.0);
        let without = render(&mut clean(&[]), &x);
        let with = render(&mut clean(&[(NOISE, 1.0)]), &x);
        let added: Vec<f32> = with.iter().zip(&without).map(|(a, b)| a - b).collect();
        let loud = rms(&added[12_000..24_000]);
        assert!((0.005..0.15).contains(&loud), "{loud}");
        assert!(rms(&added[28_800..33_600]) < loud);
        assert!(peak(&with[72_000..]) < 1e-4, "{}", peak(&with[72_000..]));
        // Leise Eingaenge rauschen entsprechend leiser.
        let soft = scaled(&x, 0.1);
        let base = render(&mut clean(&[]), &soft);
        let hiss = render(&mut clean(&[(NOISE, 1.0)]), &soft);
        let quiet: Vec<f32> = hiss.iter().zip(&base).map(|(a, b)| a - b).collect();
        let drop = to_db(rms(&quiet[12_000..24_000]) / loud);
        assert!((drop + 20.0).abs() < 3.0, "{drop}");
    }

    #[test]
    fn a_voice_keeps_roughly_its_level_and_stays_below_full_scale() {
        let x = singer();
        for device in 0..4 {
            let out = render(&mut phone(&[(DEVICE, device as f32)]), &x);
            let change = to_db(rms(&out) / rms(&x));
            println!(
                "Geraet {device}: RMS {change:+.1} dB, Spitze {:.1} dBFS",
                to_db(peak(&out))
            );
            assert!(change.abs() < 4.0, "{device}: {change}");
            assert!(peak(&out) <= 1.0, "{device}: {}", peak(&out));
        }
    }

    #[test]
    fn switching_the_device_does_not_click() {
        let x = scaled(&sine(900.0, 28_800), 0.4);
        for from in 0..4 {
            for to in (0..4).filter(|to| *to != from) {
                let mut fx = phone(&[(DEVICE, from as f32), (NASAL, 1.0), (DRIVE, 0.6)]);
                fx.set_param(GRAIN, 0.0);
                let out = crate::testutil::run_with_change(&mut fx, &x, 14_437, |fx| {
                    fx.set_param(DEVICE, to as f32);
                });
                let calm = crate::testutil::max_step(&out[9_600..14_437])
                    .max(crate::testutil::max_step(&out[24_000..]));
                let turn = crate::testutil::max_step(&out[14_436..24_000]);
                assert!(turn < 1.3 * calm + 1e-3, "{from} auf {to}: {turn} {calm}");
            }
        }
    }

    #[test]
    fn blocks_do_not_matter_and_reset_equals_a_new_instance() {
        let build = || phone(&[(DEVICE, 3.0), (DRIVE, 0.7), (GRAIN, 0.5), (NOISE, 0.8)]);
        let x = scaled(&noise(12_000, 4), 0.5);
        let whole = render(&mut build(), &x);
        let mut fx = build();
        let mut parts = x.clone();
        for part in parts.chunks_mut(37) {
            fx.process(part, &mut part.to_vec());
        }
        assert_eq!(whole, parts);
        render(&mut fx, &noise(5_000, 9));
        fx.reset();
        assert_eq!(render(&mut fx, &x), whole);
    }

    #[test]
    #[ignore = "Messung, siehe probe::block_load"]
    fn block_load() {
        super::super::tuner::probe::block_load(|sr| Box::new(Phone::new(sr)));
    }
}
