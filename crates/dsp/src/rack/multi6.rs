#[cfg(test)]
mod tests {
    use super::super::util::probe::{assert_no_clicks, gain_at, run, secs, tail_gain, tone};
    use super::super::{Map, Unit, multiband};
    use super::*;
    use crate::rack::checks;
    use crate::testutil::{SR, gain_db_at, max_step, noise};

    /// Index des Reglers `knob` im freien Band `band` (0 ist Band 5).
    fn at(band: usize, knob: usize) -> usize {
        43 + 11 * band + knob
    }
    const FREQ: usize = 0;
    const Q: usize = 1;
    const SCHWELLE: usize = 2;
    const BEREICH: usize = 3;
    const GAIN: usize = 4;
    const ATTACK: usize = 5;
    const RELEASE: usize = 6;
    const RATIO: usize = 7;
    const KNIE: usize = 8;
    const SOLO: usize = 9;
    const BYPASS: usize = 10;

    /// Index eines Reglers der vier Baender mit Weichen.
    fn crossover(band: usize, knob: usize) -> usize {
        14 + 7 * band + knob
    }
    const CROSS_SOLO: usize = 5;
    const CROSS_BYPASS: usize = 6;
    const MASTER_RATIO: usize = 11;
    const SPEED: usize = 12;
    const MIX: usize = 13;
    const OUTPUT: usize = 42;

    /// Die vier Baender mit Weichen im Bypass: uebrig bleiben die freien.
    fn flat() -> Multi6 {
        let mut m = Multi6::new(SR);
        for band in 0..4 {
            m.set_param(crossover(band, CROSS_BYPASS), 1.0);
        }
        m
    }

    /// Band 6 bei 4 kHz mit Schwelle -30 ohne Knie.
    fn dynamic(edits: &[(usize, f32)]) -> Multi6 {
        let mut m = flat();
        m.set_param(at(1, SCHWELLE), -30.0);
        m.set_param(at(1, BEREICH), -60.0);
        m.set_param(at(1, KNIE), 0.0);
        for &(knob, value) in edits {
            m.set_param(knob, value);
        }
        m
    }

    fn change(m: &Multi6, band: usize) -> f32 {
        m.band_readings().unwrap().bands[band].change_db
    }

    #[test]
    fn the_table_starts_with_multi_4_and_adds_two_free_bands() {
        assert_eq!(PARAMS.len(), 71);
        assert_eq!(PARAMS[..43], multiband::PARAMS);
        assert!(PARAMS.iter().all(|p| !p.latency && !p.track));
        for (band, (freq, q)) in [(250.0, 1.0), (4_000.0, 1.4)].into_iter().enumerate() {
            let want = [
                ("Freq", 20.0, 20_000.0, freq, Map::Log, Unit::Hz),
                ("Q", 0.3, 10.0, q, Map::Log, Unit::None),
                ("Schwelle", -60.0, 0.0, -24.0, Map::Linear, Unit::Db),
                ("Bereich", -60.0, 24.0, 0.0, Map::Linear, Unit::Db),
                ("Gain", -12.0, 12.0, 0.0, Map::Linear, Unit::Db),
                ("Attack", 0.5, 500.0, 8.0, Map::Log, Unit::Ms),
                ("Release", 5.0, 5_000.0, 120.0, Map::Log, Unit::Ms),
                ("Ratio", 1.0, 20.0, 2.0, Map::Log, Unit::None),
                ("Knie", 0.0, 24.0, 6.0, Map::Linear, Unit::Db),
                ("Solo", 0.0, 1.0, 0.0, Map::Toggle, Unit::None),
                ("Bypass", 0.0, 1.0, 0.0, Map::Toggle, Unit::None),
            ];
            for (knob, (name, min, max, default, map, unit)) in want.into_iter().enumerate() {
                let p = PARAMS.get(at(band, knob)).unwrap();
                assert_eq!(p.name, format!("{} {name}", band + 5));
                assert_eq!(
                    (p.min, p.max, p.default, p.map, p.unit),
                    (min, max, default, map, unit),
                    "{}",
                    p.name
                );
            }
        }
        for band in 0..6 {
            let p = PARAMS.get(65 + band).unwrap();
            assert_eq!(p.name, format!("{} Extern", band + 1));
            assert_eq!((p.map, p.default), (Map::Toggle, 0.0));
        }
    }

    #[test]
    fn passes_the_common_checks() {
        checks::check(|sr| Box::new(Multi6::new(sr)));
    }

    #[test]
    fn knobs_do_not_click() {
        assert_no_clicks(|| Multi6::new(SR));
    }

    /// Ruhende freie Baender lassen das Signal Bit fuer Bit unberuehrt, auch wenn ihre Filter
    /// anders gestellt sind, und "Extern" aendert ohne Quelle nichts.
    #[test]
    fn at_rest_it_sounds_exactly_like_multi_4() {
        let shared = [(3, -40.0), (11, 6.0), (13, 0.8), (14, -12.0), (42, 2.0)];
        let resting = [
            (at(0, FREQ), 60.0),
            (at(0, Q), 8.0),
            (at(0, ATTACK), 1.0),
            (at(1, SCHWELLE), -60.0),
            (at(1, RATIO), 20.0),
            (65, 1.0),
            (70, 1.0),
        ];
        for sr in [44_100.0, 48_000.0, 96_000.0] {
            let mut six = Multi6::new(sr);
            let mut four = multiband::Multiband::new(sr);
            for (knob, value) in shared {
                six.set_param(knob, value);
                four.set_param(knob, value);
            }
            for (knob, value) in resting {
                six.set_param(knob, value);
            }
            let (mut l, mut r) = (noise(20_000, 1), noise(20_000, 2));
            let (mut want_l, mut want_r) = (l.clone(), r.clone());
            six.process(&mut l, &mut r);
            four.process(&mut want_l, &mut want_r);
            let bits = |x: &[f32]| x.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
            assert!(
                bits(&l) == bits(&want_l) && bits(&r) == bits(&want_r),
                "{sr}"
            );
            assert_eq!(six.reduction_db(), four.reduction_db());
        }
    }

    #[test]
    fn a_free_band_raises_and_lowers_around_its_frequency() {
        for gain in [12.0, -12.0] {
            let mut m = flat();
            m.set_param(at(0, GAIN), gain);
            assert!((gain_db_at(&mut m, 250.0) - gain).abs() < 0.3, "{gain}");
            assert!(gain_db_at(&mut m, 8_000.0).abs() < 0.3, "{gain}");
        }
        let at_500 = |q| {
            let mut m = flat();
            m.set_param(at(0, GAIN), 12.0);
            m.set_param(at(0, Q), q);
            gain_db_at(&mut m, 500.0)
        };
        assert!(at_500(0.3) > at_500(10.0) + 6.0);
    }

    #[test]
    fn a_free_band_moves_its_level_by_the_curve_and_the_range() {
        let settled = |level: f32, edits: &[(usize, f32)]| {
            let mut m = dynamic(edits);
            m.set_param(at(1, RELEASE), 2_000.0);
            let input = tone(4_000.0, level, secs(1.0));
            tail_gain(&input, &run(&mut m, &input))
        };
        let range = |r| (at(1, BEREICH), r);
        for (name, level, edits, want) in [
            ("senkt", -10.0, vec![], -10.0),
            ("unter der Schwelle", -45.0, vec![], 0.0),
            ("Bereich deckelt", -10.0, vec![range(-6.0)], -6.0),
            ("hebt an", -10.0, vec![range(24.0)], 10.0),
            ("ruht", -10.0, vec![range(0.0)], 0.0),
            ("gemeinsame Ratio", -10.0, vec![(MASTER_RATIO, 4.0)], -15.0),
            ("Ratio des Bandes", -10.0, vec![(at(1, RATIO), 4.0)], -15.0),
        ] {
            let got = settled(level, &edits);
            assert!((got - want).abs() < 0.7, "{name}: {got} statt {want}");
        }
        // Weit neben dem Band hoert es den Ton nicht.
        let mut m = dynamic(&[]);
        let input = tone(100.0, -10.0, secs(0.5));
        assert!(tail_gain(&input, &run(&mut m, &input)).abs() < 0.1);
        assert_eq!(change(&m, 5), 0.0);
    }

    /// Sekunden, bis die Aenderung von Band 6 aus `from` 63 % des Wegs nach `to` geschafft hat.
    fn time_to(m: &mut Multi6, input: &[f32], from: f32, to: f32) -> f32 {
        let goal = from + (to - from) * (1.0 - (-1.0f32).exp());
        for (i, chunk) in input.chunks(16).enumerate() {
            m.process(&mut chunk.to_vec(), &mut chunk.to_vec());
            if (change(m, 5) - goal) * (to - from) >= 0.0 {
                return (i * 16) as f32 / SR;
            }
        }
        panic!("Ziel {goal} nicht erreicht: {}", change(m, 5));
    }

    /// Attack und Release von Band 6 in Sekunden.
    fn times(attack_ms: f32, release_ms: f32, speed: f32) -> (f32, f32) {
        let mut m = dynamic(&[
            (at(1, ATTACK), attack_ms),
            (at(1, RELEASE), release_ms),
            (SPEED, speed),
        ]);
        run(&mut m, &tone(4_000.0, -60.0, secs(0.3)));
        let loud = tone(4_000.0, -6.0, secs(3.0));
        let mut settled = dynamic(&[(at(1, ATTACK), 5.0)]);
        run(&mut settled, &loud);
        let full = change(&settled, 5);
        assert!(full < -9.0, "{full}");
        let attack = time_to(&mut m, &loud, 0.0, full);
        run(&mut m, &loud);
        let from = change(&m, 5);
        let release = time_to(&mut m, &tone(4_000.0, -80.0, secs(3.0)), from, 0.0);
        (attack, release)
    }

    #[test]
    fn attack_and_release_of_a_free_band_take_their_time() {
        for attack in [40.0, 160.0] {
            let got = times(attack, 300.0, 1.0).0 * 1_000.0;
            assert!((got - attack).abs() < 0.2 * attack + 4.0, "{got} {attack}");
        }
        let mut off = Vec::new();
        for (set, most) in [(5.0, 10.0), (20.0, 31.0), (100.0, 115.0), (900.0, 920.0)] {
            let got = times(5.0, set, 1.0).1 * 1_000.0;
            if !(0.9 * set..=most).contains(&got) {
                off.push((set, got));
            }
        }
        assert!(off.is_empty(), "Soll, gemessen in ms: {off:?}");
        let (a, r) = times(100.0, 800.0, 1.0);
        let (fast_a, fast_r) = times(100.0, 800.0, 4.0);
        assert!((a / fast_a - 4.0).abs() < 0.8, "{a} {fast_a}");
        assert!(r / fast_r > 3.0, "{r} {fast_r}");
    }

    #[test]
    fn a_short_release_does_not_make_a_low_free_band_waver() {
        for freq in [40.0, 60.0] {
            let mut m = dynamic(&[
                (at(1, FREQ), freq),
                (at(1, ATTACK), 5.0),
                (at(1, RELEASE), 5.0),
            ]);
            run(&mut m, &tone(freq, -6.0, secs(1.0)));
            let steady = tone(freq, -6.0, secs(1.5));
            let (mut low, mut high) = (0.0f32, f32::MIN);
            for chunk in steady[secs(1.0)..].chunks(16) {
                m.process(&mut chunk.to_vec(), &mut chunk.to_vec());
                (low, high) = (low.min(change(&m, 5)), high.max(change(&m, 5)));
            }
            assert!(high < -8.0 && high - low < 0.25, "{freq}: {low} bis {high}");
        }
    }

    #[test]
    fn a_bypassed_free_band_has_neither_dynamics_nor_gain() {
        let mut m = dynamic(&[(at(1, GAIN), 9.0), (at(1, BYPASS), 1.0)]);
        let input = tone(4_000.0, -10.0, secs(0.4));
        assert!(tail_gain(&input, &run(&mut m, &input)).abs() < 0.05);
        let got = m.band_readings().unwrap().bands[5];
        assert_eq!(got.change_db, 0.0);
        assert!((got.level_db + 10.0).abs() < 1.0, "{got:?}");
        assert_eq!(m.reduction_db(), Some(0.0));
    }

    #[test]
    fn solo_of_a_free_band_hears_only_its_band() {
        let level = |edits: &[(usize, f32)], freq| {
            let mut m = Multi6::new(SR);
            for band in 0..4 {
                m.set_param(crossover(band, CROSS_BYPASS), 1.0);
            }
            for &(knob, value) in edits {
                m.set_param(knob, value);
            }
            gain_db_at(&mut m, freq)
        };
        let five = (at(0, SOLO), 1.0);
        assert!(level(&[five], 250.0).abs() < 0.3);
        assert!(level(&[five], 5_000.0) < -20.0);
        // Mit seinem Gain und dem Output.
        let raised = [five, (at(0, GAIN), 6.0), (OUTPUT, 3.0)];
        assert!((level(&raised, 250.0) - 9.0).abs() < 0.3);
        // Mit einem Band der Weichen zusammen sind beide zu hoeren.
        let both = [five, (crossover(3, CROSS_SOLO), 1.0)];
        assert!(level(&both, 11_000.0).abs() < 0.5);
        assert!(level(&both, 250.0).abs() < 0.3);
        assert!(level(&both, 1_500.0) < -12.0);
        // Ein Solo der Weichen allein hoert die freien Baender weiter in der Reihe davor.
        let cross = [(crossover(1, CROSS_SOLO), 1.0), (at(0, GAIN), 6.0)];
        assert!((level(&cross, 250.0) - 6.0).abs() < 1.0);
    }

    #[test]
    fn mix_leaves_the_free_bands_dry() {
        let mut m = flat();
        m.set_param(at(0, GAIN), 12.0);
        m.set_param(MIX, 0.0);
        assert!(gain_db_at(&mut m, 250.0).abs() < 0.05);
    }

    #[test]
    fn six_bands_report_their_level_and_change() {
        let mut m = Multi6::new(SR);
        let first = m.band_readings().unwrap();
        assert_eq!(usize::from(first.len), 6);
        assert!(
            first
                .bands
                .iter()
                .all(|b| b.change_db == 0.0 && b.level_db < -100.0)
        );
        m.set_param(at(1, BEREICH), -12.0);
        run(&mut m, &tone(4_000.0, -8.0, secs(0.5)));
        let got = m.band_readings().unwrap();
        assert!((got.bands[5].level_db + 8.0).abs() < 1.0, "{got:?}");
        assert!(got.bands[5].change_db < -6.0, "{got:?}");
        assert!(got.bands[4].level_db < -25.0, "{got:?}");
        assert_eq!(got.bands[4].change_db, 0.0, "{got:?}");
        assert!(m.reduction_db().unwrap() >= -got.bands[5].change_db);
        m.reset();
        assert_eq!(m.band_readings(), Some(first), "nach reset");
    }

    #[test]
    fn switching_and_sweeping_the_free_bands_does_not_click() {
        let mut m = Multi6::new(SR);
        m.set_param(at(0, GAIN), 12.0);
        let mut l = tone(250.0, -20.0, secs(0.6));
        let calm = max_step(&l) * 6.0;
        let mut r = l.clone();
        for (i, (l, r)) in l.chunks_mut(331).zip(r.chunks_mut(331)).enumerate() {
            let on = |k: usize| i / k % 2 == 1;
            let value = |k, yes, no| if on(k) { yes } else { no };
            m.set_param(at(0, SOLO), value(3, 1.0, 0.0));
            m.set_param(at(0, BYPASS), value(7, 1.0, 0.0));
            m.set_param(at(0, FREQ), value(5, 2_000.0, 40.0));
            m.set_param(at(0, Q), value(4, 10.0, 0.3));
            m.set_param(at(0, BEREICH), value(6, 24.0, -60.0));
            m.process(l, r);
        }
        let step = max_step(&l);
        assert!(step < calm, "{step} {calm}");
    }

    #[test]
    fn extreme_free_knobs_survive_a_change_of_the_sample_rate() {
        let mut m = Multi6::new(SR);
        for band in 0..2 {
            m.set_param(at(band, FREQ), 1e9);
            m.set_param(at(band, Q), 1e9);
            m.set_param(at(band, GAIN), 1e9);
            m.set_param(at(band, BEREICH), 24.0);
            m.set_param(at(band, SOLO), 1.0);
            m.set_param(at(band, RELEASE), f32::NAN);
        }
        for sr in [8_000.0, 768_000.0, f32::NAN, 44_100.0] {
            m.set_sample_rate(sr);
            let mut l = noise(4_000, 5);
            (l[10], l[20], l[30]) = (f32::NAN, 1e30, f32::MAX);
            let mut r = l.clone();
            m.process(&mut l, &mut r);
            assert!(l.iter().chain(&r).all(|v| v.is_finite()), "{sr}");
        }
        let input = tone(1_000.0, -20.0, secs(0.4));
        assert!(gain_at(&input, &run(&mut m, &input), 1_000.0).is_finite());
    }

    /// Zeit je Sample bei den Vorgaben, zum Vergleich mit Multi 4 (`--release -- --ignored`).
    #[test]
    #[ignore = "Messung, kein Test"]
    fn measure_the_load() {
        let input = noise(512, 9);
        let time = |fx: &mut dyn RackEffect| {
            let mut best = f64::MAX;
            for _ in 0..15 {
                let start = std::time::Instant::now();
                for _ in 0..4_000 {
                    let (mut l, mut r) = (input.clone(), input.clone());
                    fx.process(&mut l, &mut r);
                    std::hint::black_box((l, r));
                }
                best = best.min(start.elapsed().as_secs_f64() * 1e9 / (4_000.0 * 512.0));
            }
            best
        };
        let four = time(&mut multiband::Multiband::new(SR));
        let six = time(&mut Multi6::new(SR));
        println!("Multi 4: {four:.2} ns je Sample, Multi 6: {six:.2} ns je Sample");
    }
}
