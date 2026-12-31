//! Kompressor mit vier Baendern.
//!
//! Weichen, Detektoren und Summe stehen im Kern `band_dynamics`, den die Kompressoren
//! mit mehreren Baendern teilen. Jedes Band hat Schwelle, Bereich, Gain, Attack, Release, Ratio
//! und Knie, dazu Solo und Bypass. Der Bereich deckelt die Aenderung: negativ senkt laute
//! Stellen, positiv hebt sie an, ganz unten ist er offen. Die Ratio eines Bandes gilt mal der
//! gemeinsamen durch 2, die Zeiten durch das Tempo. Mit den Vorgaben der Regler je Band klingt
//! der Effekt wie ohne sie (ADR 0095). Die Latenz ist 0.

use super::band_dynamics::{CORE_PARAMS, FourBands, OPEN_RANGE_DB};
use super::util::{Knobs, Steps, linked_peak, valid_rate};
use super::{BandReading, BandReadings, MAX_BANDS, Param, RackEffect, Unit};
use crate::effect::Effect;

pub(super) const fn threshold(name: &'static str, default: f32) -> Param {
    Param::linear(name, (-60.0, 0.0), default, Unit::Db)
}

pub(super) const fn gain(name: &'static str, default: f32) -> Param {
    Param::linear(name, (-12.0, 12.0), default, Unit::Db)
}

pub(super) const fn range(name: &'static str) -> Param {
    Param::linear(name, (OPEN_RANGE_DB, 24.0), OPEN_RANGE_DB, Unit::Db)
}

pub(super) const fn attack(name: &'static str, default: f32) -> Param {
    Param::log(name, (0.5, 500.0), default, Unit::Ms)
}

pub(super) const fn release(name: &'static str, default: f32) -> Param {
    Param::log(name, (5.0, 5_000.0), default, Unit::Ms)
}

pub(super) const fn ratio(name: &'static str) -> Param {
    Param::log(name, (1.0, 20.0), 2.0, Unit::None)
}

pub(super) const fn knee(name: &'static str) -> Param {
    Param::linear(name, (0.0, 24.0), 6.0, Unit::Db)
}

/// Regler von [`Multiband`].
pub const PARAMS: [Param; CORE_PARAMS] = [
    Param::log("Trenn 1", (40.0, 500.0), 120.0, Unit::Hz),
    Param::log("Trenn 2", (300.0, 4_000.0), 1_000.0, Unit::Hz),
    Param::log("Trenn 3", (2_000.0, 16_000.0), 5_000.0, Unit::Hz),
    threshold("1 Schwelle", -20.0),
    threshold("2 Schwelle", -20.0),
    threshold("3 Schwelle", -22.0),
    threshold("4 Schwelle", -26.0),
    gain("1 Gain", 2.0),
    gain("2 Gain", 2.0),
    gain("3 Gain", 2.0),
    gain("4 Gain", 2.0),
    Param::log("Ratio", (1.0, 20.0), 2.0, Unit::None),
    Param::log("Tempo", (0.25, 4.0), 1.0, Unit::None),
    Param::percent("Mix", 1.0),
    range("1 Bereich"),
    attack("1 Attack", 30.0),
    release("1 Release", 250.0),
    ratio("1 Ratio"),
    knee("1 Knie"),
    Param::toggle("1 Solo", false),
    Param::toggle("1 Bypass", false),
    range("2 Bereich"),
    attack("2 Attack", 15.0),
    release("2 Release", 180.0),
    ratio("2 Ratio"),
    knee("2 Knie"),
    Param::toggle("2 Solo", false),
    Param::toggle("2 Bypass", false),
    range("3 Bereich"),
    attack("3 Attack", 8.0),
    release("3 Release", 120.0),
    ratio("3 Ratio"),
    knee("3 Knie"),
    Param::toggle("3 Solo", false),
    Param::toggle("3 Bypass", false),
    range("4 Bereich"),
    attack("4 Attack", 4.0),
    release("4 Release", 80.0),
    ratio("4 Ratio"),
    knee("4 Knie"),
    Param::toggle("4 Solo", false),
    Param::toggle("4 Bypass", false),
    gain("Output", 0.0),
];

/// Kompressor mit vier Baendern.
pub struct Multiband {
    sr: f32,
    steps: Steps,
    knobs: Knobs<CORE_PARAMS>,
    core: FourBands,
}

impl Multiband {
    #[must_use]
    pub fn new(sample_rate: f32) -> Self {
        let sr = valid_rate(sample_rate).unwrap_or(48_000.0);
        let steps = Steps::new(sr);
        let knobs = Knobs::new(&PARAMS, steps.rate(sr));
        let core = FourBands::new(sr, steps, &knobs);
        Self {
            sr,
            steps,
            knobs,
            core,
        }
    }

    fn restart(&mut self, sr: f32) {
        let mut next = Self::new(sr);
        next.knobs.restart(&self.knobs);
        *self = next;
    }
}

impl Effect for Multiband {
    fn reset(&mut self) {
        self.restart(self.sr);
    }

    fn set_sample_rate(&mut self, sr: f32) {
        if let Some(sr) = valid_rate(sr) {
            self.restart(sr);
        }
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right) {
            if self.steps.tick() {
                let turned = self.knobs.advance();
                self.core
                    .step(&self.knobs, self.steps.rate(self.sr), turned, 0.0);
            }
            let sum = self.core.sum(*l, *r, |_, bl, br| linked_peak(bl, br));
            (*l, *r) = self.core.finish(sum);
        }
    }
}

impl RackEffect for Multiband {
    fn params(&self) -> &'static [Param] {
        &PARAMS
    }

    fn set_param(&mut self, index: usize, value: f32) {
        self.knobs.set(index, value);
    }

    fn reduction_db(&self) -> Option<f32> {
        Some(self.core.reduction_db())
    }

    fn band_readings(&self) -> Option<BandReadings> {
        let readings = self.core.readings();
        let mut out = BandReadings {
            len: readings.len() as u8,
            bands: [BandReading::default(); MAX_BANDS],
        };
        for (to, from) in out.bands.iter_mut().zip(readings) {
            *to = from;
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::super::band_dynamics::{BANDS, GAIN, MIX, RATIO, SPEED, THRESHOLD};
    use super::super::util::probe::{self, assert_no_clicks, run, secs, tail_gain, tone};
    use super::*;
    use crate::rack::{Map, checks};
    use crate::testutil::{SR, gain_db_at, power_at, rms, to_db};

    fn neutral() -> Multiband {
        let mut m = Multiband::new(SR);
        m.set_param(RATIO, 1.0);
        for band in 0..BANDS {
            m.set_param(GAIN + band, 0.0);
        }
        m
    }

    #[test]
    fn passes_the_common_checks() {
        checks::check(|sr| Box::new(Multiband::new(sr)));
    }

    #[test]
    fn knobs_do_not_click() {
        assert_no_clicks(|| Multiband::new(SR));
    }

    #[test]
    fn neutral_bands_sum_to_a_flat_response() {
        for freqs in [
            [120.0, 1_000.0, 5_000.0],
            [40.0, 300.0, 2_000.0],
            [500.0, 750.0, 16_000.0],
        ] {
            let mut m = neutral();
            for (i, f) in freqs.into_iter().enumerate() {
                m.set_param(i, f);
            }
            // Impulsantwort: ihr Betrag ist auf der ganzen Achse 1, auch an den Weichen.
            let mut input = vec![0.0; secs(0.5)];
            input[0] = 0.5;
            let out = run(&mut m, &input);
            for f in [
                30.0, 40.0, 80.0, 120.0, 300.0, 500.0, 1_000.0, 2_500.0, 5_000.0, 16_000.0,
            ] {
                let db = to_db((power_at(&out, f) / power_at(&input, f)).sqrt());
                assert!(db.abs() < 0.05, "{f} Hz {freqs:?}: {db}");
            }
        }
    }

    #[test]
    fn nothing_arrives_early_and_the_highs_pass_at_once() {
        let mut input = vec![0.0; 2_000];
        input[1_000] = 0.5;
        let out = run(&mut neutral(), &input);
        assert!(out[..1_000].iter().all(|v| *v == 0.0));
        assert!(out[1_000].abs() > 0.05, "{}", out[1_000]);
        assert_eq!(neutral().latency_samples(), 0);
    }

    #[test]
    fn only_the_loud_band_is_reduced() {
        let mut m = neutral();
        m.set_param(RATIO, 4.0);
        // Der tiefe Ton liegt weit unter der Weiche und kommt nur in Band 1 an.
        m.set_param(0, 250.0);
        for band in 0..BANDS {
            m.set_param(THRESHOLD + band, -20.0);
        }
        let n = secs(1.0);
        let input: Vec<f32> = tone(60.0, -4.0, n)
            .iter()
            .zip(tone(2_500.0, -30.0, n))
            .map(|(a, b)| a + b)
            .collect();
        let out = run(&mut m, &input);
        let low = probe::gain_at(&input, &out, 60.0);
        let mid = probe::gain_at(&input, &out, 2_500.0);
        // 16 dB ueber der Schwelle bei 4:1 sind 12 dB Absenkung.
        assert!((low + 12.0).abs() < 1.5, "{low}");
        assert!(mid.abs() < 0.3, "{mid}");
    }

    #[test]
    fn band_gain_and_mix_work() {
        let mut m = neutral();
        m.set_param(GAIN + 1, 6.0);
        assert!((gain_db_at(&mut m, 350.0) - 6.0).abs() < 0.2);
        let mut m = neutral();
        m.set_param(GAIN + 1, 6.0);
        m.set_param(MIX, 0.0);
        assert!(gain_db_at(&mut m, 350.0).abs() < 0.05);
    }

    #[test]
    fn a_higher_speed_reacts_faster() {
        let early = |speed| {
            let mut m = neutral();
            m.set_param(RATIO, 8.0);
            m.set_param(SPEED, speed);
            let input = tone(400.0, -4.0, secs(0.02));
            tail_gain(&input, &run(&mut m, &input))
        };
        assert!(early(4.0) < early(0.25) - 3.0);
    }

    #[test]
    fn default_keeps_the_level() {
        let input = tone(400.0, -14.0, secs(0.8));
        let db = tail_gain(&input, &run(&mut Multiband::new(SR), &input));
        assert!(db.abs() < 3.0, "{db}");
        // Breites Material, dessen Hoehen wie in Musik abfallen: Rauschen durch mehrere Tiefpaesse
        // 1. Ordnung, auf einen Effektivwert von -16 dB gebracht.
        let mut state = [0.0f32; 4];
        let pink: Vec<f32> = crate::testutil::noise(secs(0.8), 3)
            .into_iter()
            .map(|x| {
                let ks = [0.01, 0.05, 0.25, 1.0];
                state.iter_mut().zip(ks).fold(0.0, |sum, (z, k)| {
                    *z += k * (x - *z);
                    sum + *z
                })
            })
            .collect();
        let input = probe::scaled(&pink, -16.0 - to_db(rms(&pink)));
        let db = tail_gain(&input, &run(&mut Multiband::new(SR), &input));
        assert!(db.abs() < 3.0, "{db}");
    }

    /// Signale fuer die Goldwerte, je zwei ungleiche Kanaele.
    #[cfg(target_os = "linux")]
    fn golden_signals(sr: f32) -> [(Vec<f32>, Vec<f32>); 3] {
        let n = (sr * 0.4) as usize;
        let at = |i: usize| i as f32 / sr;
        let step = |i: usize| [0.03, 0.5, 0.01, 1.0][(at(i) * 20.0) as usize % 4];
        let noisy = |seed| {
            let noise = crate::testutil::noise(n, seed);
            noise
                .into_iter()
                .enumerate()
                .map(|(i, v)| v * step(i))
                .collect::<Vec<_>>()
        };
        let wave = |i: usize, f: f32| (std::f32::consts::TAU * f * at(i)).sin();
        let tones: Vec<f32> = (0..n)
            .map(|i| (0.6 * wave(i, 60.0) + 0.3 * wave(i, 2_500.0)) * step(i))
            .collect();
        let half = tones.iter().map(|v| v * 0.5).collect();
        // Bis +12 dBFS, damit auch Absenkungen ueber 60 dB vorkommen.
        let hot: Vec<f32> = (0..n)
            .map(|i| 4.0 * wave(i, 400.0) * step(i) + if i % 3_000 == 0 { 2.0 } else { 0.0 })
            .collect();
        let low = hot.iter().map(|v| v * -0.25).collect();
        [(noisy(1), noisy(2)), (tones, half), (hot, low)]
    }

    /// FNV-1a ueber die Bits von Ausgang und Absenkung fuer alle Raten und Signale. `edits` je
    /// Zeitpunkt (Drittel des Signals): Regler und Werte.
    #[cfg(target_os = "linux")]
    fn golden_hash(edits: &[&[(usize, f32)]; 3], rate_change: bool) -> u64 {
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        let mut add = |v: f32| {
            for b in v.to_bits().to_le_bytes() {
                hash = (hash ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
            }
        };
        for sr in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
            for (mut l, mut r) in golden_signals(sr) {
                let mut m = Multiband::new(sr);
                let third = l.len().div_ceil(3);
                for (part, (l, r)) in l.chunks_mut(third).zip(r.chunks_mut(third)).enumerate() {
                    for &(index, value) in edits[part] {
                        m.set_param(index, value);
                    }
                    if rate_change && part == 2 {
                        m.set_sample_rate(sr * 0.5);
                    }
                    for (l, r) in l.chunks_mut(441).zip(r.chunks_mut(441)) {
                        m.process(l, r);
                        add(m.reduction_db().unwrap_or(-1.0));
                    }
                }
                l.into_iter().chain(r).for_each(&mut add);
            }
        }
        hash
    }

    /// Mit den Vorgaben aller spaeteren Regler klingt Multi 4 wie vor ihnen (ADR 0095). Die Werte
    /// stammen vom Stand davor. Sie gelten fuer die Mathe Bibliothek von Linux.
    #[test]
    #[cfg(target_os = "linux")]
    fn the_first_fourteen_knobs_sound_as_before() {
        let heavy: &[(usize, f32)] = &[
            (3, -60.0),
            (4, -60.0),
            (5, -60.0),
            (6, -60.0),
            (7, 12.0),
            (8, -12.0),
            (9, 5.0),
            (10, -3.0),
            (11, 20.0),
            (12, 4.0),
        ];
        let odd: &[(usize, f32)] = &[
            (0, 500.0),
            (1, 750.0),
            (2, 16_000.0),
            (3, -35.0),
            (6, -48.0),
            (11, 8.0),
            (12, 0.25),
            (13, 0.4),
        ];
        let later: &[(usize, f32)] = &[(0, 60.0), (3, -45.0), (11, 6.0), (12, 2.5), (8, -6.0)];
        let last: &[(usize, f32)] = &[(2, 9_000.0), (13, 0.7), (11, 1.0), (4, -5.0)];
        let got = [
            golden_hash(&[&[], &[], &[]], false),
            golden_hash(&[heavy, &[], &[]], false),
            golden_hash(&[odd, &[], &[]], false),
            golden_hash(&[&[(11, 1.0)], &[], &[]], false),
            golden_hash(&[&[], later, last], false),
            golden_hash(&[heavy, later, last], true),
        ];
        assert_eq!(got, GOLDEN, "{got:#018x?}");
    }

    #[cfg(target_os = "linux")]
    const GOLDEN: [u64; 6] = [
        0x0447_4a60_1552_4910,
        0x4fa9_5616_09ab_9ba1,
        0x36d5_5fd2_ad69_8149,
        0x464b_d7b3_d6b0_29c7,
        0x6192_2126_416e_34c3,
        0x973a_b98f_1c25_7cb3,
    ];

    /// Projekte, Presets und Automation Lanes nennen Regler am Index: die ersten 14 bleiben.
    #[test]
    fn the_first_fourteen_knobs_keep_their_place_and_range() {
        let want = [
            ("Trenn 1", 40.0, 500.0, 120.0, Map::Log),
            ("Trenn 2", 300.0, 4_000.0, 1_000.0, Map::Log),
            ("Trenn 3", 2_000.0, 16_000.0, 5_000.0, Map::Log),
            ("1 Schwelle", -60.0, 0.0, -20.0, Map::Linear),
            ("2 Schwelle", -60.0, 0.0, -20.0, Map::Linear),
            ("3 Schwelle", -60.0, 0.0, -22.0, Map::Linear),
            ("4 Schwelle", -60.0, 0.0, -26.0, Map::Linear),
            ("1 Gain", -12.0, 12.0, 2.0, Map::Linear),
            ("2 Gain", -12.0, 12.0, 2.0, Map::Linear),
            ("3 Gain", -12.0, 12.0, 2.0, Map::Linear),
            ("4 Gain", -12.0, 12.0, 2.0, Map::Linear),
            ("Ratio", 1.0, 20.0, 2.0, Map::Log),
            ("Tempo", 0.25, 4.0, 1.0, Map::Log),
            ("Mix", 0.0, 1.0, 1.0, Map::Linear),
        ];
        let got: Vec<_> = PARAMS
            .iter()
            .take(14)
            .map(|p| (p.name, p.min, p.max, p.default, p.map))
            .collect();
        assert_eq!(got, want);
    }

    /// Zeit je Sample bei den Vorgaben, zum Vergleich von Hand (`--release -- --ignored`).
    #[test]
    #[ignore = "Messung, kein Test"]
    fn measure_the_load() {
        let noise = crate::testutil::noise(512, 9);
        let mut m = Multiband::new(SR);
        let mut best = f64::MAX;
        for _ in 0..15 {
            let start = std::time::Instant::now();
            for _ in 0..4_000 {
                let (mut l, mut r) = (noise.clone(), noise.clone());
                m.process(&mut l, &mut r);
                std::hint::black_box((l, r));
            }
            best = best.min(start.elapsed().as_secs_f64() * 1e9 / (4_000.0 * 512.0));
        }
        println!("Multi 4: {best:.2} ns je Sample");
    }

    /// Index des Reglers `knob` je Band: Bereich, Attack, Release, Ratio, Knie, Solo, Bypass.
    fn at(band: usize, knob: usize) -> usize {
        14 + 7 * band + knob
    }
    const BEREICH: usize = 0;
    const ATTACK_MS: usize = 1;
    const RELEASE_MS: usize = 2;
    const BAND_RATIO: usize = 3;
    const KNIE: usize = 4;
    const SOLO: usize = 5;
    const BYPASS: usize = 6;
    const OUTPUT_DB: usize = 42;
    /// Je Band ein Ton mitten darin, bei den Trennfrequenzen der Vorgabe.
    const CENTRES: [f32; 4] = [60.0, 350.0, 2_500.0, 11_000.0];

    #[test]
    fn the_band_knobs_have_their_ranges_and_defaults() {
        assert_eq!(PARAMS.len(), 43);
        let times = [(30.0, 250.0), (15.0, 180.0), (8.0, 120.0), (4.0, 80.0)];
        for (band, (attack, release)) in times.into_iter().enumerate() {
            let want = [
                ("Bereich", -60.0, 24.0, -60.0, Map::Linear),
                ("Attack", 0.5, 500.0, attack, Map::Log),
                ("Release", 5.0, 5_000.0, release, Map::Log),
                ("Ratio", 1.0, 20.0, 2.0, Map::Log),
                ("Knie", 0.0, 24.0, 6.0, Map::Linear),
                ("Solo", 0.0, 1.0, 0.0, Map::Toggle),
                ("Bypass", 0.0, 1.0, 0.0, Map::Toggle),
            ];
            for (knob, (name, min, max, default, map)) in want.into_iter().enumerate() {
                let p = PARAMS.get(at(band, knob)).unwrap();
                assert_eq!(p.name, format!("{} {name}", band + 1));
                assert_eq!((p.min, p.max, p.default, p.map), (min, max, default, map));
            }
        }
        let out = PARAMS.get(OUTPUT_DB).unwrap();
        assert_eq!(
            (out.name, out.min, out.max, out.default),
            ("Output", -12.0, 12.0, 0.0)
        );
    }

    /// Alle Baender ausser `band` im Bypass.
    fn only(band: usize) -> Multiband {
        let mut m = Multiband::new(SR);
        for other in 0..4 {
            m.set_param(GAIN + other, 0.0);
            if other != band {
                m.set_param(at(other, BYPASS), 1.0);
            }
        }
        m.set_param(THRESHOLD + band, -30.0);
        m.set_param(at(band, KNIE), 0.0);
        m
    }

    /// Sekunden, bis die Absenkung von `from` aus 63 % des Wegs nach `to` geschafft hat.
    fn time_to(m: &mut Multiband, input: &[f32], from: f32, to: f32) -> f32 {
        let goal = from + (to - from) * (1.0 - (-1.0f32).exp());
        for (i, chunk) in input.chunks(16).enumerate() {
            m.process(&mut chunk.to_vec(), &mut chunk.to_vec());
            let now = m.reduction_db().unwrap();
            if (now - goal) * (to - from) >= 0.0 {
                return (i * 16) as f32 / SR;
            }
        }
        panic!("Ziel {goal} nicht erreicht: {:?}", m.reduction_db());
    }

    /// Attack und Release in Sekunden eines Sprungs von 30 dB an der Schwelle und zurueck.
    fn times(band: usize, attack_ms: f32, release_ms: f32, speed: f32) -> (f32, f32) {
        let mut m = only(band);
        m.set_param(at(band, ATTACK_MS), attack_ms);
        m.set_param(at(band, RELEASE_MS), release_ms);
        m.set_param(SPEED, speed);
        let freq = CENTRES[band];
        let quiet = tone(freq, -60.0, secs(0.5));
        run(&mut m, &quiet);
        let loud = tone(freq, -6.0, secs(3.0));
        let mut settled = only(band);
        settled.set_param(at(band, ATTACK_MS), 5.0);
        run(&mut settled, &loud);
        let full = settled.reduction_db().unwrap();
        assert!(full > 9.0, "{full}");
        let attack = time_to(&mut m, &loud, 0.0, full);
        run(&mut m, &loud);
        let from = m.reduction_db().unwrap();
        let release = time_to(&mut m, &tone(freq, -80.0, secs(3.0)), from, 0.0);
        (attack, release)
    }

    #[test]
    fn attack_of_every_band_takes_its_time() {
        for band in 0..4 {
            for attack in [40.0, 160.0] {
                let (a, _) = times(band, attack, 300.0, 1.0);
                let attack = attack / 1_000.0;
                assert!(
                    (a - attack).abs() < 0.2 * attack + 0.004,
                    "Band {band}: Attack {a} statt {attack}"
                );
            }
        }
    }

    /// Bis 63 % vergeht mindestens die eingestellte Zeit und hoechstens die je Band genannte
    /// (ADR 0095). Was darueber liegt, kommt vom Detektor, der die Spitzen des Bandes halten muss.
    #[test]
    fn release_of_every_band_takes_about_its_time() {
        // Eingestellt und hoechstens gemessen, in ms.
        let cases: [[(f32, f32); 6]; 4] = [
            // Band 1: bis 40 Hz eine halbe Periode von 12,5 ms, ab 62,5 ms fester Abfall 40 ms.
            [
                (5.0, 20.0),
                (20.0, 40.0),
                (40.0, 80.0),
                (100.0, 170.0),
                (250.0, 320.0),
                (900.0, 975.0),
            ],
            [
                (5.0, 13.0),
                (20.0, 33.0),
                (40.0, 68.0),
                (100.0, 128.0),
                (250.0, 280.0),
                (900.0, 935.0),
            ],
            [
                (5.0, 10.0),
                (20.0, 31.0),
                (40.0, 56.0),
                (100.0, 118.0),
                (250.0, 270.0),
                (900.0, 925.0),
            ],
            [
                (5.0, 9.0),
                (20.0, 31.0),
                (40.0, 51.0),
                (100.0, 113.0),
                (250.0, 264.0),
                (900.0, 918.0),
            ],
        ];
        let mut off = Vec::new();
        for (band, cases) in cases.into_iter().enumerate() {
            for (set, most) in cases {
                let got = times(band, 5.0, set, 1.0).1 * 1_000.0;
                if !(0.9 * set..=most).contains(&got) {
                    off.push((band + 1, set, got));
                }
            }
        }
        assert!(off.is_empty(), "Band, Soll, gemessen in ms: {off:?}");
    }

    #[test]
    fn a_short_release_does_not_make_low_bass_waver() {
        for freq in [40.0, 60.0] {
            for release in [5.0, 10.0, 20.0, 40.0] {
                let mut m = only(0);
                m.set_param(at(0, ATTACK_MS), 5.0);
                m.set_param(at(0, RELEASE_MS), release);
                run(&mut m, &tone(freq, -6.0, secs(1.0)));
                let (mut low, mut high) = (0.0f32, f32::MIN);
                let steady = tone(freq, -6.0, secs(2.0));
                for chunk in steady[secs(1.0)..secs(1.5)].chunks(16) {
                    m.process(&mut chunk.to_vec(), &mut chunk.to_vec());
                    let change = m.band_readings().unwrap().bands[0].change_db;
                    (low, high) = (low.min(change), high.max(change));
                }
                assert!(
                    high - low < 0.25,
                    "{freq} Hz, Release {release}: {low} bis {high}"
                );
            }
        }
    }

    #[test]
    fn the_common_speed_divides_the_band_times() {
        let (a, r) = times(1, 100.0, 800.0, 1.0);
        let (fast_a, fast_r) = times(1, 100.0, 800.0, 4.0);
        assert!((a / fast_a - 4.0).abs() < 0.8, "{a} {fast_a}");
        assert!(r / fast_r > 2.5, "{r} {fast_r}");
    }

    /// Verstaerkung in dB eines Tons mit `level` dB in Band 2, Schwelle -30.
    fn settled_gain(level: f32, edits: &[(usize, f32)]) -> f32 {
        let mut m = only(1);
        m.set_param(0, 40.0);
        m.set_param(1, 4_000.0);
        m.set_param(2, 16_000.0);
        m.set_param(at(1, RELEASE_MS), 2_000.0);
        m.set_param(at(1, ATTACK_MS), 5.0);
        for &(index, value) in edits {
            m.set_param(index, value);
        }
        let input = tone(400.0, level, secs(1.0));
        tail_gain(&input, &run(&mut m, &input))
    }

    /// Name, Pegel, Regler, erwartete Aenderung in dB.
    type Case = (&'static str, f32, Vec<(usize, f32)>, f32);

    #[test]
    fn the_curve_follows_knee_range_and_ratio_in_both_directions() {
        let knee = |k| (at(1, KNIE), k);
        let range = |r| (at(1, BEREICH), r);
        let ratio = |r| (at(1, BAND_RATIO), r);
        let cases: [Case; 14] = [
            ("unter der Schwelle", -45.0, vec![], 0.0),
            ("2:1", -10.0, vec![], -10.0),
            ("Band 4:1", -10.0, vec![ratio(4.0)], -15.0),
            ("gemeinsam 4:1", -10.0, vec![(RATIO, 4.0)], -15.0),
            (
                "beide ergeben 8:1",
                -10.0,
                vec![(RATIO, 4.0), ratio(4.0)],
                -17.5,
            ),
            ("Ratio 1", -10.0, vec![ratio(1.0)], 0.0),
            ("im Knie", -30.0, vec![knee(24.0)], -1.5),
            ("ohne Knie", -30.0, vec![], 0.0),
            ("Bereich deckelt", -10.0, vec![range(-6.0)], -6.0),
            ("Bereich 0 ruht", -10.0, vec![range(0.0)], 0.0),
            ("hebt an", -10.0, vec![range(24.0)], 10.0),
            ("hebt bis zum Bereich", -10.0, vec![range(4.0)], 4.0),
            ("hebt nur Lautes", -45.0, vec![range(24.0)], 0.0),
            ("hebt im Knie", -30.0, vec![range(24.0), knee(24.0)], 1.5),
        ];
        for (name, level, edits, want) in cases {
            let got = settled_gain(level, &edits);
            assert!((got - want).abs() < 0.7, "{name}: {got} statt {want}");
        }
    }

    #[test]
    fn a_raised_band_reports_no_reduction() {
        let mut m = only(1);
        m.set_param(at(1, BEREICH), 12.0);
        run(&mut m, &tone(350.0, -10.0, secs(0.3)));
        assert_eq!(m.reduction_db(), Some(0.0));
    }

    #[test]
    fn solo_lets_only_the_chosen_bands_through() {
        let level = |solo: &[usize], freq| {
            let mut m = neutral();
            for &band in solo {
                m.set_param(at(band, SOLO), 1.0);
            }
            gain_db_at(&mut m, freq)
        };
        assert!(level(&[1], CENTRES[1]).abs() < 0.5);
        assert!(level(&[1], CENTRES[2]) < -20.0);
        assert!(level(&[1, 2], CENTRES[2]).abs() < 0.5);
        assert!(level(&[1, 2], CENTRES[0]) < -20.0);
        assert!(level(&[0, 1, 2, 3], 1_000.0).abs() < 0.05);
    }

    #[test]
    fn a_bypassed_band_has_neither_dynamics_nor_gain() {
        let mut m = Multiband::new(SR);
        for band in 0..4 {
            m.set_param(THRESHOLD + band, -60.0);
            m.set_param(GAIN + band, 6.0);
            m.set_param(at(band, BYPASS), 1.0);
        }
        // Die Summe aller Baender im Bypass ist flach, auch an den Weichen.
        for freq in [60.0, 120.0, 350.0, 1_000.0, 2_500.0, 5_000.0, 11_000.0] {
            let db = gain_db_at(&mut m, freq);
            assert!(db.abs() < 0.05, "{freq}: {db}");
        }
        assert_eq!(m.reduction_db(), Some(0.0));
    }

    #[test]
    fn the_output_knob_turns_the_whole_signal() {
        let mut m = neutral();
        m.set_param(OUTPUT_DB, 6.0);
        m.set_param(MIX, 0.0);
        assert!((gain_db_at(&mut m, 350.0) - 6.0).abs() < 0.05);
    }

    #[test]
    fn switching_solo_and_bypass_back_and_forth_does_not_click() {
        let mut m = Multiband::new(SR);
        let mut l = tone(350.0, -10.0, secs(0.6));
        let calm = crate::testutil::max_step(&l) * 2.0;
        let mut r = l.clone();
        for (i, (l, r)) in l.chunks_mut(331).zip(r.chunks_mut(331)).enumerate() {
            let on = |k: usize| f32::from(u8::from(i / k % 2 == 1));
            m.set_param(at(1, SOLO), on(3));
            m.set_param(at(2, SOLO), on(5));
            m.set_param(at(1, BYPASS), on(7));
            m.set_param(at(1, BEREICH), if on(4) > 0.5 { 24.0 } else { -60.0 });
            m.process(l, r);
        }
        let step = crate::testutil::max_step(&l);
        assert!(step < calm, "{step} {calm}");
    }

    #[test]
    fn extreme_knobs_survive_a_change_of_the_sample_rate() {
        let mut m = Multiband::new(SR);
        for band in 0..4 {
            m.set_param(at(band, BEREICH), 24.0);
            m.set_param(at(band, ATTACK_MS), 0.0);
            m.set_param(at(band, RELEASE_MS), f32::NAN);
            m.set_param(at(band, BAND_RATIO), 1e9);
            m.set_param(at(band, KNIE), -1e9);
        }
        for sr in [8_000.0, 768_000.0, f32::NAN, 44_100.0] {
            m.set_sample_rate(sr);
            let mut l = crate::testutil::noise(4_000, 5);
            (l[10], l[20]) = (f32::NAN, 1e30);
            let mut r = l.clone();
            m.process(&mut l, &mut r);
            assert!(l.iter().chain(&r).all(|v| v.is_finite()), "{sr}");
        }
    }

    #[test]
    fn every_band_reports_its_level_and_its_change_without_the_fixed_gain() {
        let mut m = Multiband::new(SR);
        let first = m.band_readings().unwrap();
        assert_eq!(usize::from(first.len), 4);
        for band in &first.bands[..4] {
            assert_eq!(band.change_db, 0.0, "vor dem ersten Ton");
            assert!(band.level_db < -100.0);
        }
        // Gain zaehlt nicht zur Aenderung, die Ratio 1 senkt nichts.
        m.set_param(RATIO, 1.0);
        m.set_param(GAIN + 1, 9.0);
        run(&mut m, &tone(350.0, -8.0, secs(0.4)));
        let got = m.band_readings().unwrap();
        assert!((got.bands[1].level_db + 8.0).abs() < 1.0, "{got:?}");
        assert!(got.bands[..4].iter().all(|b| b.change_db == 0.0), "{got:?}");
        assert!(got.bands[3].level_db < -30.0, "{got:?}");
        // 12 dB ueber der Schwelle bei 2:1 sind 6 dB weniger, angehoben ebenso viel mehr.
        for (range, want) in [(-60.0, -6.0), (24.0, 6.0)] {
            let mut m = Multiband::new(SR);
            m.set_param(at(1, BEREICH), range);
            run(&mut m, &tone(350.0, -8.0, secs(0.6)));
            let got = m.band_readings().unwrap().bands[1];
            assert!((got.change_db - want).abs() < 0.5, "{range}: {got:?}");
        }
        m.reset();
        assert_eq!(m.band_readings(), Some(first), "nach reset");
    }

    #[test]
    fn a_bypassed_band_reports_no_change_but_still_its_level() {
        let mut m = Multiband::new(SR);
        m.set_param(at(1, BYPASS), 1.0);
        run(&mut m, &tone(350.0, -8.0, secs(0.4)));
        let got = m.band_readings().unwrap().bands[1];
        assert_eq!(got.change_db, 0.0, "{got:?}");
        assert!((got.level_db + 8.0).abs() < 1.0, "{got:?}");
    }

    /// Groesste und kleinste Aenderung aller Baender, waehrend `input` laeuft.
    fn changes(m: &mut Multiband, input: &[f32]) -> (f32, f32) {
        let (mut low, mut high) = (0.0f32, 0.0f32);
        for chunk in input.chunks(16) {
            m.process(&mut chunk.to_vec(), &mut chunk.to_vec());
            for band in &m.band_readings().unwrap().bands[..4] {
                (low, high) = (low.min(band.change_db), high.max(band.change_db));
            }
        }
        (low, high)
    }

    #[test]
    fn a_band_never_moves_further_than_its_range() {
        // Alle Baender hoeren etwas, die Kennlinie will weit mehr als jeder Bereich.
        let loud: Vec<f32> = {
            let mixed = CENTRES.map(|f| tone(f, -6.0, secs(0.4)));
            (0..secs(0.4))
                .map(|i| mixed.iter().map(|t| t[i]).sum())
                .collect()
        };
        let all = |range: f32| {
            let mut m = Multiband::new(SR);
            for band in 0..4 {
                m.set_param(THRESHOLD + band, -60.0);
                m.set_param(at(band, BEREICH), range);
                m.set_param(at(band, BAND_RATIO), 20.0);
                m.set_param(at(band, ATTACK_MS), 0.5);
                m.set_param(at(band, RELEASE_MS), 5_000.0);
            }
            m
        };
        for range in [1.0, 6.0, 24.0, -6.0] {
            let (low, high) = changes(&mut all(range), &loud);
            assert!(low >= range.min(0.0) - 1e-3, "{range}: {low}");
            assert!(high <= range.max(0.0) + 1e-3, "{range}: {high}");
            assert!(
                (high - low - range.abs()).abs() < 0.01,
                "{range}: {low} {high}"
            );
        }
        // Ein kleiner gestellter Bereich gilt gleich, auch bei langem Release.
        for (from, to) in [(24.0, 3.0), (24.0, 0.0), (24.0, -12.0), (-24.0, -3.0)] {
            let mut m = all(from);
            run(&mut m, &loud);
            for band in 0..4 {
                m.set_param(at(band, BEREICH), to);
            }
            run(&mut m, &loud[..secs(0.25)]);
            let (low, high) = changes(&mut m, &loud);
            assert!(low >= f32::min(to, 0.0) - 1e-3, "{from} auf {to}: {low}");
            assert!(high <= f32::max(to, 0.0) + 1e-3, "{from} auf {to}: {high}");
        }
    }
}
