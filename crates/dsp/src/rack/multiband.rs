//! Kompressor mit vier Baendern.
//!
//! Drei Linkwitz-Riley Weichen 4. Ordnung (je zwei Butterworth Biquads) teilen das Signal als
//! Baum: erst an der mittleren Trennfrequenz, dann jede Haelfte noch einmal. Tief und Hochpass
//! einer Weiche ergeben zusammen einen Allpass 2. Ordnung. Jede Haelfte laeuft deshalb zusaetzlich
//! durch den Allpass der Weiche, die nur die andere Haelfte teilt. So haben alle Baender dieselbe
//! Phase und ihre Summe hat einen flachen Frequenzgang.
//!
//! Je Band misst ein Spitzen Detektor den lauteren Kanal, eine Kennlinie mit weichem Knie macht
//! daraus eine Absenkung in dB, die mit Zeiten passend zur Tonlage des Bandes geglaettet wird.
//! Gerechnet wird das in festen Schritten von etwa 0,3 ms, dazwischen gleitet die Verstaerkung
//! linear. Der Mix mischt mit der unbearbeiteten Summe derselben Baender, die Phase passt also
//! immer. Die Latenz ist 0.

use super::util::{
    Knobs, Steps, aim, compress_db, db_gain, follow, level_db, linked_peak, valid_rate,
};
use super::{Param, RackEffect, Unit};
use crate::biquad::{Biquad, FilterKind};
use crate::effect::Effect;
use crate::sanitize::{flush_denormal, sanitize};
use crate::smooth::{Ramp, coef};
use std::f32::consts::FRAC_1_SQRT_2;

const BANDS: usize = 4;
const THRESHOLD: usize = 3;
const GAIN: usize = 7;
const RATIO: usize = 11;
const SPEED: usize = 12;
const MIX: usize = 13;

const KNEE_DB: f32 = 6.0;
/// Attack und Release je Band in Sekunden, tiefe Baender brauchen laenger.
const TIMES: [(f32, f32); BANDS] = [
    (0.030, 0.250),
    (0.015, 0.180),
    (0.008, 0.120),
    (0.004, 0.080),
];
/// Abfallzeit der Detektoren in Sekunden.
const DETECTOR_SECS: [f32; BANDS] = [0.040, 0.015, 0.008, 0.005];
/// Mindestabstand zweier Trennfrequenzen als Faktor.
const MIN_SPACING: f32 = 1.5;

const fn threshold(name: &'static str, default: f32) -> Param {
    Param::linear(name, (-60.0, 0.0), default, Unit::Db)
}

const fn gain(name: &'static str, default: f32) -> Param {
    Param::linear(name, (-12.0, 12.0), default, Unit::Db)
}

/// Regler von [`Multiband`].
pub const PARAMS: [Param; 14] = [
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
];

/// Eine Weiche: Tiefpass und Hochpass 4. Ordnung.
struct Split {
    low: [Biquad; 2],
    high: [Biquad; 2],
}

impl Split {
    fn new(sr: f32, hz: f32) -> Self {
        let filter = |kind| Biquad::new(sr, kind, hz, FRAC_1_SQRT_2, 0.0);
        Self {
            low: [filter(FilterKind::LowPass), filter(FilterKind::LowPass)],
            high: [filter(FilterKind::HighPass), filter(FilterKind::HighPass)],
        }
    }

    fn run(&mut self, x: f32) -> (f32, f32) {
        let pass = |pair: &mut [Biquad; 2]| pair.iter_mut().fold(x, |v, f| f.process_sample(v));
        (pass(&mut self.low), pass(&mut self.high))
    }

    fn filters(&mut self) -> impl Iterator<Item = &mut Biquad> {
        self.low.iter_mut().chain(&mut self.high)
    }
}

/// Der Baum aus drei Weichen fuer einen Kanal, mit den Allpaessen fuer den Phasenausgleich.
struct Tree {
    splits: [Split; 3],
    /// Allpass der oberen Weiche fuer die tiefe Haelfte, der unteren fuer die hohe.
    low_fix: Biquad,
    high_fix: Biquad,
}

impl Tree {
    fn new(sr: f32, [f1, f2, f3]: [f32; 3]) -> Self {
        let fix = |hz| Biquad::new(sr, FilterKind::AllPass, hz, FRAC_1_SQRT_2, 0.0);
        Self {
            splits: [f1, f2, f3].map(|hz| Split::new(sr, hz)),
            low_fix: fix(f3),
            high_fix: fix(f1),
        }
    }

    fn set(&mut self, [f1, f2, f3]: [f32; 3], jump: bool) {
        let [s1, s2, s3] = &mut self.splits;
        let tune = |f: &mut Biquad, hz| {
            f.set_params(hz, FRAC_1_SQRT_2, 0.0);
            if jump {
                f.snap();
            }
        };
        s1.filters().for_each(|f| tune(f, f1));
        s2.filters().for_each(|f| tune(f, f2));
        s3.filters().for_each(|f| tune(f, f3));
        tune(&mut self.low_fix, f3);
        tune(&mut self.high_fix, f1);
    }

    fn run(&mut self, x: f32) -> [f32; BANDS] {
        let [s1, s2, s3] = &mut self.splits;
        let (low, high) = s2.run(x);
        let (b1, b2) = s1.run(self.low_fix.process_sample(low));
        let (b3, b4) = s3.run(self.high_fix.process_sample(high));
        [b1, b2, b3, b4]
    }
}

#[derive(Clone, Copy)]
struct Band {
    /// Spitze seit dem letzten Schritt.
    peak: f32,
    env: f32,
    /// Absenkung in dB, 0 oder negativ.
    reduction: f32,
    gain: Ramp,
}

/// Kompressor mit vier Baendern.
pub struct Multiband {
    sr: f32,
    steps: Steps,
    knobs: Knobs<14>,
    trees: [Tree; 2],
    bands: [Band; BANDS],
}

impl Multiband {
    #[must_use]
    pub fn new(sample_rate: f32) -> Self {
        let sr = valid_rate(sample_rate).unwrap_or(48_000.0);
        let steps = Steps::new(sr);
        let knobs = Knobs::new(&PARAMS, steps.rate(sr));
        let freqs = crossovers(&knobs);
        let band = Band {
            peak: 0.0,
            env: 0.0,
            reduction: 0.0,
            gain: steps.ramp(1.0),
        };
        Self {
            sr,
            steps,
            knobs,
            trees: [Tree::new(sr, freqs), Tree::new(sr, freqs)],
            bands: [band; BANDS],
        }
    }

    fn restart(&mut self, sr: f32) {
        let mut next = Self::new(sr);
        next.knobs.restart(&self.knobs);
        *self = next;
    }

    /// Ein Rechenschritt: Regler, Detektoren und Verstaerkungen.
    fn step(&mut self) {
        let (moved, jump) = self.knobs.advance();
        if moved {
            let freqs = crossovers(&self.knobs);
            for tree in &mut self.trees {
                tree.set(freqs, jump);
            }
        }
        let rate = self.steps.rate(self.sr);
        let (ratio, mix) = (self.knobs.get(RATIO), self.knobs.get(MIX));
        let speed = self.knobs.get(SPEED).max(0.1);
        for (i, ((band, (attack, release)), decay)) in self
            .bands
            .iter_mut()
            .zip(TIMES)
            .zip(DETECTOR_SECS)
            .enumerate()
        {
            let peak = std::mem::take(&mut band.peak);
            band.env = peak.max(flush_denormal(band.env * (1.0 - coef(decay, rate))));
            let over = level_db(band.env) - self.knobs.get(THRESHOLD + i);
            let target = compress_db(over, ratio, KNEE_DB);
            let (down, up) = (coef(attack / speed, rate), coef(release / speed, rate));
            follow(&mut band.reduction, target, down, up);
            let wet = db_gain(band.reduction + self.knobs.get(GAIN + i));
            aim(&mut band.gain, 1.0 + mix * (wet - 1.0), jump);
        }
    }
}

/// Die drei Trennfrequenzen, immer aufsteigend und mit etwas Abstand.
fn crossovers(knobs: &Knobs<14>) -> [f32; 3] {
    let f1 = knobs.get(0);
    let f2 = knobs.get(1).max(f1 * MIN_SPACING);
    [f1, f2, knobs.get(2).max(f2 * MIN_SPACING)]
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
                self.step();
            }
            let [tree_l, tree_r] = &mut self.trees;
            let (bands_l, bands_r) = (tree_l.run(*l), tree_r.run(*r));
            let (mut out_l, mut out_r) = (0.0, 0.0);
            for ((band, bl), br) in self.bands.iter_mut().zip(bands_l).zip(bands_r) {
                band.peak = band.peak.max(linked_peak(bl, br));
                let gain = band.gain.tick();
                out_l += bl * gain;
                out_r += br * gain;
            }
            (*l, *r) = (sanitize(out_l), sanitize(out_r));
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
        let deepest = self.bands.iter().fold(0.0f32, |m, b| m.min(b.reduction));
        Some(-deepest)
    }
}

#[cfg(test)]
mod tests {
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
                let p = PARAMS.iter().nth(at(band, knob)).unwrap();
                assert_eq!(p.name, format!("{} {name}", band + 1));
                assert_eq!((p.min, p.max, p.default, p.map), (min, max, default, map));
            }
        }
        let out = PARAMS.iter().nth(OUTPUT_DB).unwrap();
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
    fn attack_and_release_of_every_band_take_their_time() {
        for band in 0..4 {
            for (attack, release) in [(40.0, 300.0), (160.0, 900.0)] {
                let (a, r) = times(band, attack, release, 1.0);
                let (attack, release) = (attack / 1_000.0, release / 1_000.0);
                assert!(
                    (a - attack).abs() < 0.2 * attack + 0.004,
                    "Band {band}: Attack {a} statt {attack}"
                );
                // Dazu kommt, bis der Detektor unter die Schwelle gefallen ist.
                assert!(
                    r > 0.9 * release && r < 1.1 * release + 0.15,
                    "Band {band}: Release {r} statt {release}"
                );
            }
        }
    }

    #[test]
    fn a_short_release_is_not_held_back_by_the_detector() {
        for band in 0..4 {
            let (_, release) = times(band, 5.0, 5.0, 1.0);
            assert!(release < 0.045, "Band {band}: {release}");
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

    #[test]
    fn the_curve_follows_knee_range_and_ratio_in_both_directions() {
        let knee = |k| (at(1, KNIE), k);
        let range = |r| (at(1, BEREICH), r);
        let ratio = |r| (at(1, BAND_RATIO), r);
        // Name, Pegel, Regler, erwartete Aenderung in dB.
        let cases: [(&str, f32, Vec<(usize, f32)>, f32); 14] = [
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
}
