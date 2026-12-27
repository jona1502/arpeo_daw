//! Kistigen Klang einer Stimme zugeben oder wegnehmen.
//!
//! Noch ohne Wirkung, nur die Reglertabelle steht fest.

use super::{Param, RackEffect, Unit};
use crate::effect::Effect;
use crate::sanitize::sanitize;

/// Regler, die Reihenfolge ist Teil der Projektdatei.
pub const PARAMS: [Param; 8] = [
    // Unter 0 nimmt der Effekt Kistigkeit weg, darueber gibt er sie dazu.
    Param::linear("Boxig", (-1.0, 1.0), 0.5, Unit::Percent),
    Param::log("Frequenz", (200.0, 1_200.0), 450.0, Unit::Hz),
    Param::percent("Breite", 0.5),
    Param::percent("Wände", 0.3),
    Param::percent("Größe", 0.4),
    Param::percent("Dämpfung", 0.5),
    Param::linear("Ausgang", (-24.0, 12.0), 0.0, Unit::Db),
    Param::percent("Mix", 1.0),
];

/// Siehe Moduldoku.
pub struct Boxy;

impl Boxy {
    #[must_use]
    pub fn new(_sample_rate: f32) -> Self {
        Self
    }
}

impl Effect for Boxy {
    fn reset(&mut self) {}

    fn set_sample_rate(&mut self, _sample_rate: f32) {}

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for v in left.iter_mut().chain(right) {
            *v = sanitize(*v);
        }
    }
}

impl RackEffect for Boxy {
    fn params(&self) -> &'static [Param] {
        &PARAMS
    }

    fn set_param(&mut self, _index: usize, _value: f32) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::biquad::{Biquad, FilterKind};
    use crate::rack::checks;
    use crate::testutil::{SR, gain_db_at, max_step, noise, rms, sine, to_db};
    use std::f64::consts::TAU;

    const BOX: usize = 0;
    const FREQ: usize = 1;
    const WIDTH: usize = 2;
    const WALLS: usize = 3;
    const SIZE: usize = 4;
    const DAMP: usize = 5;
    const OUTPUT: usize = 6;
    const MIX: usize = 7;

    fn build(values: &[(usize, f32)]) -> Boxy {
        let mut fx = Boxy::new(SR);
        for &(i, v) in values {
            fx.set_param(i, v);
        }
        fx
    }

    fn run(values: &[(usize, f32)], input: &[f32]) -> [Vec<f32>; 2] {
        let (mut l, mut r) = (input.to_vec(), input.to_vec());
        build(values).process(&mut l, &mut r);
        [l, r]
    }

    /// Glocke nach dem RBJ Cookbook, Betrag in dB bei `at`.
    fn bell_db(at: f32, freq: f32, q: f32, gain_db: f32) -> f32 {
        let w0 = TAU * f64::from(freq) / f64::from(SR);
        let a = 10f64.powf(f64::from(gain_db) / 40.0);
        let alpha = w0.sin() / (2.0 * f64::from(q));
        let w = TAU * f64::from(at) / f64::from(SR);
        let power = |c: [f64; 3]| {
            let re = c[0] + c[1] * w.cos() + c[2] * (2.0 * w).cos();
            let im = c[1] * w.sin() + c[2] * (2.0 * w).sin();
            re * re + im * im
        };
        let top = power([1.0 + alpha * a, -2.0 * w0.cos(), 1.0 - alpha * a]);
        let bottom = power([1.0 + alpha / a, -2.0 * w0.cos(), 1.0 - alpha / a]);
        (10.0 * (top / bottom).log10()) as f32
    }

    fn quality(width: f32) -> f32 {
        2.5 * 0.2f32.powf(width)
    }

    /// Leistung um `freq`, gemessen mit einem schmalen Bandpass, in der zweiten Haelfte.
    fn band_rms(x: &[f32], freq: f32) -> f32 {
        let mut f = Biquad::new(SR, FilterKind::BandPass, freq, 4.0, 0.0);
        let y: Vec<f32> = x.iter().map(|v| f.process_sample(*v)).collect();
        rms(&y[y.len() / 2..])
    }

    /// Aenderung in dB um `freq`.
    fn band_change(values: &[(usize, f32)], input: &[f32], freq: f32) -> f32 {
        let [out, _] = run(values, input);
        to_db(band_rms(&out, freq) / band_rms(input, freq))
    }

    /// Weisses Rauschen mit einer deutlichen Resonanz bei `freq`, wie aus einer Kiste.
    fn boxy_noise(freq: f32, len: usize) -> Vec<f32> {
        let mut f = Biquad::new(SR, FilterKind::Peak, freq, 2.5, 18.0);
        noise(len, 5)
            .iter()
            .map(|v| f.process_sample(v * 0.1))
            .collect()
    }

    /// Kuenstlicher Vokal: Obertoene von 130 Hz mit drei Formanten.
    fn voice(len: usize) -> Vec<f32> {
        let formants = [(650.0, 1.0), (1_200.0, 0.5), (2_600.0, 0.25)];
        let mut x = vec![0.0; len];
        for k in 1..40u16 {
            let f = 130.0 * f32::from(k);
            let shape: f32 = formants
                .iter()
                .map(|(at, g)| g / (1.0 + ((f - at) / 120.0).powi(2)))
                .sum();
            let amp = 0.3 * (shape + 0.3 / f32::from(k));
            let phase = f32::from(k) * f32::from(k) * 0.7;
            for (n, v) in x.iter_mut().enumerate() {
                let t = (n as f64 * f64::from(f) / f64::from(SR)).fract() as f32;
                *v += amp * (t * std::f32::consts::TAU + phase).sin();
            }
        }
        x
    }

    /// Antwort auf einen Impuls, links und rechts.
    fn impulse(values: &[(usize, f32)]) -> [Vec<f32>; 2] {
        let mut x = vec![0.0; 9_600];
        x[0] = 1.0;
        run(values, &x)
    }

    /// Betrag der Uebertragung bei `freq` in dB aus einer Impulsantwort.
    fn response_db(x: &[f32], freq: f32) -> f32 {
        let w = TAU * f64::from(freq) / f64::from(SR);
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (n, v) in x.iter().enumerate() {
            re += f64::from(*v) * (w * n as f64).cos();
            im += f64::from(*v) * (w * n as f64).sin();
        }
        (10.0 * (re * re + im * im).max(1e-20).log10()) as f32
    }

    /// Frequenzen von 30 Hz bis 18 kHz in feinen Schritten.
    fn grid() -> impl Iterator<Item = f32> {
        (0..800).map(|i| 30.0 * 600f32.powf(i as f32 / 799.0))
    }

    fn mono([l, r]: &[Vec<f32>; 2]) -> Vec<f32> {
        l.iter().zip(r).map(|(a, b)| 0.5 * (a + b)).collect()
    }

    #[test]
    fn passes_the_common_checks() {
        checks::check(|sr| Box::new(Boxy::new(sr)));
    }

    #[test]
    fn every_knob_turns_both_ways_without_a_click() {
        for start in [
            vec![],
            vec![(BOX, -1.0), (WALLS, 1.0)],
            vec![(BOX, 1.0), (WALLS, 1.0), (WIDTH, 0.0), (SIZE, 1.0)],
        ] {
            checks::turn_every_knob(|| Box::new(build(&start)));
        }
    }

    #[test]
    fn has_no_latency() {
        let mut x = vec![0.0; 2_000];
        x[1_000] = 0.5;
        let [l, r] = run(&[(WALLS, 1.0)], &x);
        assert_eq!(Boxy::new(SR).latency_samples(), 0);
        for out in [l, r] {
            assert!(out[..1_000].iter().all(|v| *v == 0.0));
            assert!(out[1_000] > 0.5, "{}", out[1_000]);
        }
    }

    #[test]
    fn the_boost_follows_the_bell_formula() {
        for (amount, freq, width) in [
            (1.0, 450.0, 0.5),
            (0.5, 200.0, 0.0),
            (0.25, 1_200.0, 1.0),
            (0.8, 700.0, 0.3),
        ] {
            let values = [(BOX, amount), (FREQ, freq), (WIDTH, width), (WALLS, 0.0)];
            for at in [
                freq * 0.25,
                freq * 0.7,
                freq,
                freq * 1.4,
                freq * 4.0,
                8_000.0,
            ] {
                let got = gain_db_at(&mut build(&values), at);
                let want = bell_db(at, freq, quality(width), 12.0 * amount);
                assert!(
                    (got - want).abs() < 0.1,
                    "{amount} {freq} {width} bei {at}: {got} statt {want}"
                );
            }
        }
    }

    #[test]
    fn a_boxy_signal_gets_the_full_cut() {
        for freq in [250.0, 450.0, 1_000.0] {
            for amount in [-1.0, -0.5] {
                let x: Vec<f32> = sine(freq, 48_000).iter().map(|v| v * 0.25).collect();
                let [out, _] = run(&[(BOX, amount), (FREQ, freq), (WALLS, 0.0)], &x);
                let db = to_db(rms(&out[24_000..]) / rms(&x[24_000..]));
                assert!((db - 12.0 * amount).abs() < 0.3, "{freq} {amount}: {db}");
            }
            let x = boxy_noise(freq, 96_000);
            let db = band_change(&[(BOX, -1.0), (FREQ, freq), (WALLS, 0.0)], &x, freq);
            assert!(db < -8.0, "{freq}: {db}");
        }
    }

    #[test]
    fn a_balanced_signal_is_hardly_cut() {
        for freq in [250.0, 450.0, 1_000.0] {
            let values = [(BOX, -1.0), (FREQ, freq), (WALLS, 0.0)];
            let white: Vec<f32> = noise(96_000, 3).iter().map(|v| v * 0.2).collect();
            let db = band_change(&values, &white, freq);
            assert!((-3.0..=0.1).contains(&db), "Rauschen {freq}: {db}");
            // Saegezahn: faellt gleichmaessig ab, keine Stelle sticht heraus.
            let saw: Vec<f32> = (0..96_000)
                .map(|n| ((n as f32 * 110.0 / SR).fract() - 0.5) * 0.4)
                .collect();
            let db = band_change(&values, &saw, freq);
            assert!((-3.5..=0.1).contains(&db), "Saege {freq}: {db}");
        }
    }

    #[test]
    fn the_cut_never_goes_below_its_limit_and_moves_smoothly() {
        // Erst ausgewogen, dann kistig, dann wieder ausgewogen.
        let mut x: Vec<f32> = noise(24_000, 3).iter().map(|v| v * 0.1).collect();
        x.extend(sine(450.0, 24_000).iter().map(|v| v * 0.4));
        x.extend(noise(24_000, 4).iter().map(|v| v * 0.1));
        for amount in [-1.0f32, -0.5, -0.25] {
            let [out, _] = run(&[(BOX, amount), (WALLS, 0.0)], &x);
            let tone = 24_000..48_000;
            for (a, b) in x[tone.clone()].chunks(480).zip(out[tone].chunks(480)) {
                let db = to_db(rms(b) / rms(a));
                assert!(db > 12.0 * amount - 0.1, "{amount}: {db}");
            }
            let calm = max_step(&x[24_000..48_000]);
            assert!(max_step(&out[24_000..48_000]) < calm * 1.05 + 1e-3);
        }
    }

    #[test]
    fn neutral_returns_the_input_bit_for_bit() {
        let (a, b) = (noise(9_600, 1), noise(9_600, 2));
        for mix in [1.0, 0.3] {
            let (mut l, mut r) = (a.clone(), b.clone());
            build(&[(BOX, 0.0), (WALLS, 0.0), (SIZE, 1.0), (MIX, mix)]).process(&mut l, &mut r);
            assert!(l == a && r == b, "{mix}");
        }
    }

    #[test]
    fn output_and_mix_work_as_labelled() {
        let x = sine(450.0, 9_600);
        let db =
            |values: &[(usize, f32)]| to_db(rms(&run(values, &x)[0][4_800..]) / rms(&x[4_800..]));
        let flat = [(BOX, 0.0), (WALLS, 0.0), (OUTPUT, -6.0)];
        assert!((db(&flat) + 6.0).abs() < 0.01, "{}", db(&flat));
        assert!(db(&[(BOX, 1.0), (WALLS, 1.0), (MIX, 0.0)]).abs() < 0.001);
        // Halb gemischt liegt in der Mitte der Glocke der Mittelwert der Faktoren.
        let half = db(&[(BOX, 1.0), (WALLS, 0.0), (MIX, 0.5)]);
        let want = to_db(0.5 * (1.0 + 10f32.powf(12.0 / 20.0)));
        assert!((half - want).abs() < 0.1, "{half} statt {want}");
    }

    #[test]
    fn the_block_size_does_not_change_the_result() {
        let values = [(BOX, -0.7), (WALLS, 1.0), (SIZE, 0.8)];
        let input = boxy_noise(450.0, 24_000);
        let [whole_l, whole_r] = {
            let mut fx = build(&values);
            let (mut l, mut r) = (input.clone(), input.clone());
            let (l1, l2) = l.split_at_mut(12_000);
            let (r1, r2) = r.split_at_mut(12_000);
            fx.process(l1, r1);
            fx.set_param(SIZE, 0.1);
            fx.set_param(BOX, 0.4);
            fx.process(l2, r2);
            [l, r]
        };
        let mut fx = build(&values);
        let (mut l, mut r) = (input.clone(), input.clone());
        let (mut done, mut sizes) = (0, [1, 7, 64, 13, 500].into_iter().cycle());
        while done < l.len() {
            if done == 12_000 {
                fx.set_param(SIZE, 0.1);
                fx.set_param(BOX, 0.4);
            }
            let stop = if done < 12_000 { 12_000 } else { l.len() };
            let end = (done + sizes.next().unwrap()).min(stop);
            fx.process(&mut l[done..end], &mut r[done..end]);
            done = end;
        }
        assert!(l == whole_l && r == whole_r);
    }

    #[test]
    fn the_reflections_are_short_and_differ_between_the_sides() {
        let flat = |size: f32| [(BOX, 0.0), (WALLS, 1.0), (SIZE, size), (DAMP, 0.0)];
        let first = |x: &[f32]| 1 + x[1..].iter().position(|v| v.abs() > 0.02).unwrap();
        for size in [0.0, 1.0] {
            let [l, r] = impulse(&flat(size));
            // Frueheste Wand ab 0,5 ms, nach 60 ms ist nichts mehr zu hoeren.
            assert!(first(&l) >= 24 && first(&r) >= 24, "{size}");
            assert!(rms(&l[1..600]) > 0.01);
            assert!(l[2_880..].iter().chain(&r[2_880..]).all(|v| v.abs() < 1e-3));
            assert!(l.iter().zip(&r).any(|(a, b)| (a - b).abs() > 0.05));
        }
        let [small, _] = impulse(&flat(0.0));
        let [large, _] = impulse(&flat(1.0));
        assert!(
            first(&large) > 2 * first(&small),
            "{} {}",
            first(&small),
            first(&large)
        );
    }

    #[test]
    fn damping_dulls_the_reflections() {
        let high = |damping: f32| {
            let [mut l, _] = impulse(&[(BOX, 0.0), (WALLS, 1.0), (DAMP, damping)]);
            l[0] = 0.0;
            band_energy(&l, 8_000.0) / band_energy(&l, 800.0)
        };
        fn band_energy(x: &[f32], freq: f32) -> f32 {
            let mut f = Biquad::new(SR, FilterKind::BandPass, freq, 1.0, 0.0);
            x.iter().map(|v| f.process_sample(*v).powi(2)).sum()
        }
        assert!(high(1.0) < 0.2 * high(0.0), "{} {}", high(1.0), high(0.0));
    }

    #[test]
    fn no_mode_of_the_box_rings_out() {
        // Nur die Kiste, ohne Glocke: bei der Vorgabe hoechstens 9 dB, ganz auf 12 dB.
        for (walls, limit) in [(0.3, 9.0), (1.0, 12.0)] {
            for size in [0.0, 0.4, 1.0] {
                for damping in [0.0, 0.5] {
                    let values = [(BOX, 0.0), (WALLS, walls), (SIZE, size), (DAMP, damping)];
                    for side in impulse(&values) {
                        let top = grid()
                            .map(|f| response_db(&side, f))
                            .fold(f32::MIN, f32::max);
                        assert!(top > 1.0 && top < limit, "{walls} {size} {damping}: {top}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_mono_sum_has_no_deep_holes() {
        let sum = mono(&impulse(&[]));
        for f in grid() {
            let db = response_db(&sum, f) - bell_db(f, 450.0, quality(0.5), 6.0);
            assert!(db > -12.0, "{f}: {db}");
        }
    }

    #[test]
    fn defaults_keep_the_level_of_a_voice_roughly() {
        let x = voice(48_000);
        for amount in [0.5, -0.5] {
            for side in run(&[(BOX, amount)], &x) {
                let db = to_db(rms(&side[24_000..]) / rms(&x[24_000..]));
                assert!((-4.0..4.0).contains(&db), "{amount}: {db}");
            }
        }
    }

    #[test]
    fn the_tail_ends_at_every_extreme() {
        for extreme in 0..32u32 {
            let pick = |bit: u32, i: usize| {
                let p = PARAMS[i];
                (
                    i,
                    if extreme & (1 << bit) == 0 {
                        p.min
                    } else {
                        p.max
                    },
                )
            };
            let values = [
                pick(0, BOX),
                pick(1, FREQ),
                pick(2, WIDTH),
                pick(3, SIZE),
                pick(4, DAMP),
                (WALLS, 1.0),
            ];
            let mut fx = build(&values);
            let mut l = noise(9_600, 7);
            let mut r = noise(9_600, 8);
            fx.process(&mut l, &mut r);
            assert!(l.iter().chain(&r).all(|v| v.abs() < 20.0), "{extreme}");
            let (mut l, mut r) = (vec![0.0; 48_000], vec![0.0; 48_000]);
            fx.process(&mut l, &mut r);
            let rest = l[24_000..].iter().chain(&r[24_000..]);
            assert!(rest.clone().all(|v| v.abs() < 1e-6), "{extreme}");
            assert!(rest.clone().all(|v| !v.is_subnormal()), "{extreme}");
        }
    }

    #[test]
    fn reports_no_reduction_and_the_gap_of_its_walls() {
        let fx = build(&[(BOX, -1.0)]);
        assert_eq!(fx.reduction_db(), None);
        assert!((12.0..30.0).contains(&fx.silent_gap_ms()));
    }
}
