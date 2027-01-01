//! Kompressor mit sechs Baendern: die vier von Multi 4 und zwei freie davor.
//!
//! Die freien Baender liegen hintereinander vor den Weichen. Ein Bandpass nimmt heraus, worauf
//! das Band hoert, und gibt es mit der Verstaerkung des Bandes zurueck: `x + bp * (g - 1)`. In
//! Ruhe ist `g` genau 1 und das Signal bleibt unberuehrt, Multi 6 klingt dann Bit fuer Bit wie
//! Multi 4. Ratio, Tempo, Mix und Output gelten fuer alle sechs. Die Latenz ist 0.
//!
//! Ein Solo eines freien Bandes holt seinen Bereich aus dem, was die Baender der Weichen ohne
//! dieses Solo stumm liessen. So klingt er genau einmal: allein oder neben dem Solo anderer
//! Baender, ohne Ausloeschung, weil die Baender der Weichen untereinander phasengleich sind.
//!
//! Mit dem Schalter "Extern" hoert der Detektor eines Bandes statt des eigenen Signals den
//! Sidechain, durch dieselben Weichen oder denselben Bandpass. Ohne Kabel hoert er intern, und
//! ohne Schalter rechnet der Sidechain nichts.

use super::band_dynamics::{
    BANDS, CORE_PARAMS, Detector, FourBands, MIX, RATIO, SPEED, Settings, Tree, band_gain,
    crossovers,
};
use super::multiband::{self, attack, gain, knee, range, ratio, release, threshold};
use super::util::{Knobs, Steps, aim, linked_peak, valid_rate};
use super::{BandReading, BandReadings, MAX_BANDS, Param, RackEffect, Unit};
use crate::biquad::{Biquad, FilterKind};
use crate::effect::Effect;
use crate::smooth::Ramp;

/// Zahl der freien Baender.
const FREE: usize = 2;
/// Regler je freies Band, in der Reihenfolge von [`FREQ`] bis [`BYPASS`].
const PER_FREE: usize = 11;
const FREQ: usize = 0;
const Q: usize = 1;
const THRESHOLD: usize = 2;
const RANGE: usize = 3;
const GAIN: usize = 4;
const ATTACK: usize = 5;
const RELEASE: usize = 6;
const BAND_RATIO: usize = 7;
const KNEE: usize = 8;
const SOLO: usize = 9;
const BYPASS: usize = 10;
/// Die freien Baender folgen auf die Regler von Multi 4.
const FREE_AT: usize = CORE_PARAMS;
/// Danach je Band der Schalter fuer den Sidechain.
const EXTERN_AT: usize = FREE_AT + FREE * PER_FREE;
const ALL_BANDS: usize = BANDS + FREE;
const COUNT: usize = EXTERN_AT + ALL_BANDS;
/// Release der Vorgabe in Millisekunden.
const RELEASE_MS: f32 = 120.0;

const fn free_band(names: [&'static str; PER_FREE], hz: f32, q: f32) -> [Param; PER_FREE] {
    let [
        freq_name,
        q_name,
        threshold_name,
        range_name,
        gain_name,
        rest @ ..,
    ] = names;
    let [
        attack_name,
        release_name,
        ratio_name,
        knee_name,
        solo,
        bypass,
    ] = rest;
    // Der Bereich ruht bei 0, die freien Baender tun also erst etwas, wenn man sie stellt.
    let resting = Param {
        default: 0.0,
        ..range(range_name)
    };
    [
        Param::log(freq_name, (20.0, 20_000.0), hz, Unit::Hz),
        Param::log(q_name, (0.3, 10.0), q, Unit::None),
        threshold(threshold_name, -24.0),
        resting,
        gain(gain_name, 0.0),
        attack(attack_name, 8.0),
        release(release_name, RELEASE_MS),
        ratio(ratio_name),
        knee(knee_name),
        Param::toggle(solo, false),
        Param::toggle(bypass, false),
    ]
}

const fn table() -> [Param; COUNT] {
    let five = free_band(
        [
            "5 Freq",
            "5 Q",
            "5 Schwelle",
            "5 Bereich",
            "5 Gain",
            "5 Attack",
            "5 Release",
            "5 Ratio",
            "5 Knie",
            "5 Solo",
            "5 Bypass",
        ],
        250.0,
        1.0,
    );
    let six = free_band(
        [
            "6 Freq",
            "6 Q",
            "6 Schwelle",
            "6 Bereich",
            "6 Gain",
            "6 Attack",
            "6 Release",
            "6 Ratio",
            "6 Knie",
            "6 Solo",
            "6 Bypass",
        ],
        4_000.0,
        1.4,
    );
    let external = [
        Param::toggle("1 Extern", false),
        Param::toggle("2 Extern", false),
        Param::toggle("3 Extern", false),
        Param::toggle("4 Extern", false),
        Param::toggle("5 Extern", false),
        Param::toggle("6 Extern", false),
    ];
    let parts: [&[Param]; 4] = [&multiband::PARAMS, &five, &six, &external];
    let mut out = [Param::toggle("", false); COUNT];
    let (mut at, mut part) = (0, 0);
    while part < parts.len() {
        let mut i = 0;
        while i < parts[part].len() {
            out[at] = parts[part][i];
            (at, i) = (at + 1, i + 1);
        }
        part += 1;
    }
    out
}

/// Regler von [`Multi6`], die ersten wie bei [`multiband::Multiband`].
pub const PARAMS: [Param; COUNT] = table();

/// Halbe Periode und Abfallzeit des Detektors eines freien Bandes bei `hz`.
fn detector_times(hz: f32) -> (f32, f32) {
    ((5.0 / hz).clamp(0.005, 0.040), 0.5 / hz)
}

/// Ein Bandpass je Kanal.
struct Pass([Biquad; 2]);

impl Pass {
    fn new(sr: f32, hz: f32, q: f32) -> Self {
        let filter = || Biquad::new(sr, FilterKind::BandPass, hz, q, 0.0);
        Self([filter(), filter()])
    }

    fn tune(&mut self, hz: f32, q: f32, jump: bool) {
        for filter in &mut self.0 {
            filter.set_params(hz, q, 0.0);
            if jump {
                filter.snap();
            }
        }
    }

    fn run(&mut self, x: [f32; 2]) -> [f32; 2] {
        let [left, right] = &mut self.0;
        [left.process_sample(x[0]), right.process_sample(x[1])]
    }

    fn reset(&mut self) {
        self.0.iter_mut().for_each(Biquad::reset);
    }
}

/// Was der Detektor eines Bandes hoert: das eigene Signal, mit `share` 1 den Schluessel.
fn detected(own: f32, key: Option<f32>, share: f32) -> f32 {
    key.map_or(own, |key| own + (key - own) * share)
}

/// Ein freies Band.
struct Free {
    main: Pass,
    /// Derselbe Bandpass fuer den Sidechain.
    key: Pass,
    /// Und fuer das Solo.
    heard: Pass,
    /// Ob das Solo gerade nichts hoert, sein Filter ist dann geloescht.
    resting: bool,
    detector: Detector,
    gain: Ramp,
    /// Anteil am Ausgang beim Solo.
    solo: Ramp,
    bypass: f32,
}

impl Free {
    fn new(sr: f32, steps: Steps, hz: f32, q: f32) -> Self {
        let (decay, half) = detector_times(hz);
        Self {
            main: Pass::new(sr, hz, q),
            key: Pass::new(sr, hz, q),
            heard: Pass::new(sr, hz, q),
            resting: true,
            detector: Detector::new(decay, half, RELEASE_MS / 1_000.0),
            gain: steps.ramp(1.0),
            solo: steps.ramp(0.0),
            bypass: 0.0,
        }
    }

    /// `keyed`: ob der Sidechain gerade durch seinen Filter laeuft. Filter, durch die nichts
    /// laeuft, springen zum Ziel, statt spaeter von der alten Stellung loszugleiten.
    fn tune(&mut self, hz: f32, q: f32, jump: bool, keyed: bool) {
        self.main.tune(hz, q, jump);
        self.key.tune(hz, q, jump || !keyed);
        self.heard.tune(hz, q, jump || self.resting);
        let (decay, half) = detector_times(hz);
        self.detector.retune(decay, half);
    }

    /// Ein Sample: veraendert `x`. `key` ist der Pegel des Sidechains im Band.
    fn run(&mut self, x: &mut [f32; 2], key: Option<f32>, share: f32) {
        let band = self.main.run(*x);
        self.detector
            .feed(detected(linked_peak(band[0], band[1]), key, share));
        let gain = self.gain.tick();
        // In Ruhe bleibt das Signal unberuehrt.
        if gain != 1.0 {
            x[0] += band[0] * (gain - 1.0);
            x[1] += band[1] * (gain - 1.0);
        }
    }

    /// Nimmt beim Solo seinen Bereich aus `rest` und legt ihn zu `out`.
    fn take_solo(&mut self, rest: &mut [f32; 2], out: &mut [f32; 2]) {
        let solo = self.solo.tick();
        if solo > 0.0 {
            self.resting = false;
            let band = self.heard.run(*rest);
            for ((rest, out), band) in rest.iter_mut().zip(out).zip(band) {
                *rest -= band * solo;
                *out += band * solo;
            }
        } else if !self.resting {
            self.resting = true;
            self.heard.reset();
        }
    }

    /// Bewegliche Aenderung, soweit sie im Signal ankommt.
    fn change_db(&self) -> f32 {
        self.detector.change_db() * (1.0 - self.bypass)
    }
}

/// Kompressor mit sechs Baendern.
pub struct Multi6 {
    sr: f32,
    steps: Steps,
    knobs: Knobs<COUNT>,
    core: FourBands,
    free: [Free; FREE],
    /// Die Weichen noch einmal fuer den Sidechain.
    key_trees: [Tree; 2],
    /// Je Band, wie weit der Detektor auf den Sidechain hoert, gleitet beim Schalten.
    share: [f32; ALL_BANDS],
    /// Ob ein Band ihn hoeren will.
    listening: bool,
    /// Ob der Sidechain gerade durch die Filter laeuft.
    keyed: bool,
    /// Ob ein freies Band im Solo ist.
    soloing: bool,
    /// Je Band der Weichen, was ihm ein Solo nimmt.
    muted: [Ramp; BANDS],
}

impl Multi6 {
    #[must_use]
    pub fn new(sample_rate: f32) -> Self {
        let sr = valid_rate(sample_rate).unwrap_or(48_000.0);
        let steps = Steps::new(sr);
        let knobs = Knobs::new(&PARAMS, steps.rate(sr));
        let core = FourBands::new(sr, steps, &knobs);
        let free = std::array::from_fn(|band| {
            let at = FREE_AT + PER_FREE * band;
            Free::new(sr, steps, knobs.get(at + FREQ), knobs.get(at + Q))
        });
        let tree = || Tree::new(sr, crossovers(&knobs));
        Self {
            sr,
            steps,
            key_trees: [tree(), tree()],
            knobs,
            core,
            free,
            share: [0.0; ALL_BANDS],
            listening: false,
            keyed: false,
            soloing: false,
            muted: [steps.ramp(0.0); BANDS],
        }
    }

    fn restart(&mut self, sr: f32) {
        let mut next = Self::new(sr);
        next.knobs.restart(&self.knobs);
        *self = next;
    }

    /// Ein Rechenschritt: Regler, Detektoren und Verstaerkungen.
    fn step(&mut self) {
        let turned = self.knobs.advance();
        let (moved, jump) = turned;
        let rate = self.steps.rate(self.sr);
        for (i, share) in self.share.iter_mut().enumerate() {
            *share = self.knobs.get(EXTERN_AT + i);
        }
        self.listening = self.share.iter().any(|&share| share > 0.0);
        if !self.listening {
            self.drop_key();
        }
        let knobs = &self.knobs;
        let of = |band: usize, knob: usize| knobs.get(FREE_AT + PER_FREE * band + knob);
        if moved {
            let freqs = crossovers(knobs);
            for tree in &mut self.key_trees {
                tree.set(freqs, jump || !self.keyed);
            }
        }
        let solo = (0..FREE).fold(0.0f32, |most, i| most.max(of(i, SOLO)));
        let muted = self.core.step(knobs, rate, turned, solo);
        for (ramp, muted) in self.muted.iter_mut().zip(muted) {
            aim(ramp, muted, jump || !self.soloing);
        }
        let (common, speed) = (knobs.get(RATIO), knobs.get(SPEED).max(0.1));
        let mix = knobs.get(MIX);
        for (i, band) in self.free.iter_mut().enumerate() {
            if moved {
                band.tune(of(i, FREQ), of(i, Q), jump, self.keyed);
            }
            let settings = Settings {
                threshold_db: of(i, THRESHOLD),
                range_db: of(i, RANGE),
                ratio: of(i, BAND_RATIO),
                knee_db: of(i, KNEE),
                attack_s: of(i, ATTACK) / 1_000.0,
                release_s: of(i, RELEASE) / 1_000.0,
            };
            let change = band
                .detector
                .step(rate, &settings.with_common(common, speed));
            band.bypass = of(i, BYPASS);
            let gain = band_gain(change, of(i, GAIN), band.bypass, mix);
            aim(&mut band.gain, gain, jump);
            aim(&mut band.solo, of(i, SOLO), jump);
        }
        self.soloing =
            (self.free.iter()).any(|band| band.solo.get() > 0.0 || band.solo.target() > 0.0);
    }

    /// Vergisst, was vom Sidechain in den Filtern steht, sie fangen beim naechsten Mal leer an.
    fn drop_key(&mut self) {
        if std::mem::take(&mut self.keyed) {
            self.key_trees.iter_mut().for_each(Tree::reset);
            self.free.iter_mut().for_each(|band| band.key.reset());
        }
    }

    /// Der Pegel des Sidechains je Band, `None` ohne Kabel oder ohne Schalter.
    fn key_levels(&mut self, key: Option<[f32; 2]>) -> Option<[f32; ALL_BANDS]> {
        let Some(key) = key.filter(|_| self.listening) else {
            self.drop_key();
            return None;
        };
        self.keyed = true;
        let [tree_l, tree_r] = &mut self.key_trees;
        let (left, right) = (tree_l.run(key[0]), tree_r.run(key[1]));
        let mut levels = [0.0; ALL_BANDS];
        for ((level, l), r) in levels.iter_mut().zip(left).zip(right) {
            *level = linked_peak(l, r);
        }
        for (level, band) in levels.iter_mut().skip(BANDS).zip(&mut self.free) {
            let [l, r] = band.key.run(key);
            *level = linked_peak(l, r);
        }
        Some(levels)
    }

    fn run(&mut self, left: &mut [f32], right: &mut [f32], key: Option<(&[f32], &[f32])>) {
        for (n, (l, r)) in left.iter_mut().zip(right).enumerate() {
            if self.steps.tick() {
                self.step();
            }
            if self.listening || self.soloing {
                // Ein zu kurzer Schluessel ist am Ende still.
                let at = |k: &[f32]| k.get(n).copied().unwrap_or(0.0);
                let key = key.map(|(kl, kr)| [at(kl), at(kr)]);
                (*l, *r) = self.tick_wired([*l, *r], key);
            } else {
                // Der gewoehnliche Weg, ohne Sidechain und ohne freies Solo.
                let mut x = [*l, *r];
                for band in &mut self.free {
                    band.run(&mut x, None, 0.0);
                }
                let sum = self.core.sum(x[0], x[1], |_, bl, br| linked_peak(bl, br));
                (*l, *r) = self.core.finish(sum);
            }
        }
    }

    /// Ein Sample mit Sidechain oder freiem Solo.
    fn tick_wired(&mut self, mut x: [f32; 2], key: Option<[f32; 2]>) -> (f32, f32) {
        let levels = self.key_levels(key);
        let level = |band: usize| levels.and_then(|all| all.get(band).copied());
        for (i, band) in self.free.iter_mut().enumerate() {
            let share = self.share.get(BANDS + i).copied().unwrap_or(0.0);
            band.run(&mut x, level(BANDS + i), share);
        }
        let mut rest = [0.0f32; 2];
        let (muted, share) = (&mut self.muted, &self.share);
        let mut sum = self.core.sum(x[0], x[1], |i, bl, br| {
            let own = linked_peak(bl, br);
            let (Some(muted), Some(&share)) = (muted.get_mut(i), share.get(i)) else {
                return own;
            };
            let gain = muted.tick();
            rest = [rest[0] + bl * gain, rest[1] + br * gain];
            detected(own, level(i), share)
        });
        for band in &mut self.free {
            band.take_solo(&mut rest, &mut sum);
        }
        self.core.finish(sum)
    }
}

impl Effect for Multi6 {
    fn reset(&mut self) {
        self.restart(self.sr);
    }

    fn set_sample_rate(&mut self, sr: f32) {
        if let Some(sr) = valid_rate(sr) {
            self.restart(sr);
        }
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.run(left, right, None);
    }
}

impl RackEffect for Multi6 {
    fn params(&self) -> &'static [Param] {
        &PARAMS
    }

    fn set_param(&mut self, index: usize, value: f32) {
        self.knobs.set(index, value);
    }

    fn process_keyed(&mut self, left: &mut [f32], right: &mut [f32], key: (&[f32], &[f32])) {
        self.run(left, right, Some(key));
    }

    fn reduction_db(&self) -> Option<f32> {
        let free = self.free.iter().map(|b| -b.change_db());
        Some(free.fold(self.core.reduction_db(), f32::max))
    }

    fn band_readings(&self) -> Option<BandReadings> {
        let mut out = BandReadings {
            len: ALL_BANDS as u8,
            bands: [BandReading::default(); MAX_BANDS],
        };
        let free = self.free.iter().map(|b| BandReading {
            change_db: b.change_db(),
            level_db: b.detector.level_db(),
        });
        for (to, from) in out
            .bands
            .iter_mut()
            .zip(self.core.readings().into_iter().chain(free))
        {
            *to = from;
        }
        Some(out)
    }
}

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

    /// Je Band ein Ton mitten darin: die vier der Weichen, dann die freien bei ihrer Vorgabe.
    const CENTRES: [f32; 6] = [60.0, 350.0, 2_500.0, 11_000.0, 250.0, 4_000.0];

    fn external(band: usize) -> usize {
        65 + band
    }

    /// Alle Schwellen bei -30 ohne Knie, die freien Baender mit offenem Bereich. Mit `only` ruhen
    /// die freien Baender, wenn eines der Weichen geprueft wird, sonst die der Weichen.
    fn keyed_band(band: usize) -> Multi6 {
        let mut m = Multi6::new(SR);
        for i in 0..4 {
            m.set_param(3 + i, -30.0);
            m.set_param(7 + i, 0.0);
            m.set_param(crossover(i, 4), 0.0);
            if band >= 4 {
                m.set_param(crossover(i, CROSS_BYPASS), 1.0);
            }
        }
        if let Some(free) = band.checked_sub(4) {
            m.set_param(at(free, SCHWELLE), -30.0);
            m.set_param(at(free, BEREICH), -60.0);
            m.set_param(at(free, KNIE), 0.0);
        }
        m
    }

    fn run_keyed(m: &mut Multi6, input: &[f32], key: &[f32]) -> Vec<f32> {
        let (mut l, mut r) = (input.to_vec(), input.to_vec());
        m.process_keyed(&mut l, &mut r, (key, key));
        assert_eq!(l, r);
        l
    }

    #[test]
    fn only_multi_6_takes_a_key() {
        use crate::rack::RackKind;
        assert!(RackKind::Multi6.takes_key());
        assert!(!RackKind::Multiband.takes_key());
    }

    #[test]
    fn every_band_hears_the_key_in_its_own_range() {
        for (band, freq) in CENTRES.into_iter().enumerate() {
            // Der eigene Ton liegt unter der Schwelle, der Schluessel 24 dB darueber.
            let own = tone(freq, -40.0, secs(0.6));
            let key = tone(freq, -6.0, secs(0.6));
            let mut m = keyed_band(band);
            run_keyed(&mut m, &own, &key);
            assert_eq!(change(&m, band), 0.0, "Band {band} ohne Schalter");
            let mut m = keyed_band(band);
            m.set_param(external(band), 1.0);
            let out = run_keyed(&mut m, &own, &key);
            let got = m.band_readings().unwrap().bands[band];
            assert!((got.change_db + 12.0).abs() < 1.5, "Band {band}: {got:?}");
            assert!((got.level_db + 6.0).abs() < 1.5, "Band {band}: {got:?}");
            assert!(tail_gain(&own, &out) < -8.0, "Band {band}");
            // Ein Schluessel weit neben dem Band erreicht den Detektor nicht.
            let far = tone(if freq < 1_000.0 { 9_000.0 } else { 60.0 }, -6.0, secs(0.6));
            let mut m = keyed_band(band);
            m.set_param(external(band), 1.0);
            run_keyed(&mut m, &own, &far);
            assert!(change(&m, band) > -0.5, "Band {band}: {}", change(&m, band));
        }
    }

    #[test]
    fn an_external_band_no_longer_hears_itself() {
        for (band, freq) in CENTRES.into_iter().enumerate() {
            let loud = tone(freq, -6.0, secs(0.5));
            let mut m = keyed_band(band);
            m.set_param(external(band), 1.0);
            let out = run_keyed(&mut m, &loud, &vec![0.0; loud.len()]);
            assert_eq!(change(&m, band), 0.0, "Band {band}");
            assert!(tail_gain(&loud, &out).abs() < 0.5, "Band {band}");
        }
    }

    #[test]
    fn the_key_follows_a_moved_band() {
        let own = tone(350.0, -40.0, secs(0.5));
        let key = tone(350.0, -6.0, secs(0.5));
        // Trennung 1 ueber den Ton: er gehoert jetzt zu Band 1.
        let mut m = keyed_band(0);
        m.set_param(0, 500.0);
        m.set_param(external(0), 1.0);
        run_keyed(&mut m, &own, &key);
        assert!(change(&m, 0) < -8.0, "{}", change(&m, 0));
        let mut m = keyed_band(4);
        m.set_param(at(0, FREQ), 2_000.0);
        m.set_param(external(4), 1.0);
        run_keyed(
            &mut m,
            &tone(2_000.0, -40.0, secs(0.5)),
            &tone(2_000.0, -6.0, secs(0.5)),
        );
        assert!(change(&m, 4) < -8.0, "{}", change(&m, 4));
    }

    #[test]
    fn without_a_cable_or_without_the_switch_nothing_changes() {
        let input = noise(20_000, 4);
        let key = noise(20_000, 5);
        let edits = [(3, -40.0), (at(0, BEREICH), -12.0), (at(1, GAIN), 3.0)];
        let build = |switches: bool| {
            let mut m = Multi6::new(SR);
            for (knob, value) in edits {
                m.set_param(knob, value);
            }
            for band in 0..6 {
                m.set_param(external(band), f32::from(u8::from(switches)));
            }
            m
        };
        let plain = run(&mut build(false), &input);
        let bits = |x: &[f32]| x.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
        // Ein Kabel ohne Schalter, und Schalter ohne Kabel.
        assert!(bits(&run_keyed(&mut build(false), &input, &key)) == bits(&plain));
        assert!(bits(&run(&mut build(true), &input)) == bits(&plain));
        // Mit beidem ist es anders.
        assert!(max_diff(&run_keyed(&mut build(true), &input, &key), &plain) > 0.01);
    }

    fn max_diff(a: &[f32], b: &[f32]) -> f32 {
        a.iter().zip(b).fold(0.0, |m, (a, b)| m.max((a - b).abs()))
    }

    #[test]
    fn switching_extern_and_pulling_the_cable_does_not_click() {
        let own = tone(350.0, -20.0, secs(0.6));
        let key = tone(350.0, -3.0, secs(0.6));
        let mut m = keyed_band(1);
        let calm = max_step(&own) * 1.3;
        let (mut l, mut r) = (own.clone(), own.clone());
        let chunks = l
            .chunks_mut(331)
            .zip(r.chunks_mut(331))
            .zip(key.chunks(331));
        for (i, ((l, r), key)) in chunks.enumerate() {
            m.set_param(external(1), f32::from(u8::from(i / 5 % 2 == 1)));
            // Das Kabel kommt und geht.
            if i / 13 % 3 == 2 {
                m.process(l, r);
            } else {
                m.process_keyed(l, r, (key, key));
            }
        }
        let step = max_step(&l);
        assert!(step < calm, "{step} {calm}");
        assert!(max_diff(&l, &own) > 0.01, "der Schluessel wirkte");
    }

    #[test]
    fn wild_keys_stay_harmless() {
        let mut m = Multi6::new(SR);
        for band in 0..6 {
            m.set_param(external(band), 1.0);
        }
        m.set_param(at(0, BEREICH), 24.0);
        m.set_param(at(1, BEREICH), -60.0);
        for sr in [8_000.0, 768_000.0, 48_000.0] {
            m.set_sample_rate(sr);
            let mut l = noise(4_000, 5);
            let mut r = l.clone();
            let mut key = noise(4_000, 6);
            (key[1], key[2], key[3]) = (f32::NAN, f32::INFINITY, 1e30);
            // Ein zu kurzer Schluessel zaehlt am Ende als Stille.
            m.process_keyed(&mut l, &mut r, (&key[..3_000], &key));
            assert!(l.iter().chain(&r).all(|v| v.is_finite()), "{sr}");
            let readings = m.band_readings().unwrap();
            assert!(readings.bands.iter().all(|b| b.change_db.is_finite()));
        }
        // Nach dem Loeschen klingt nichts nach.
        m.reset();
        let (mut l, mut r) = (vec![0.0; 4_000], vec![0.0; 4_000]);
        m.process_keyed(&mut l, &mut r, (&vec![0.0; 4_000], &vec![0.0; 4_000]));
        assert!(l.iter().chain(&r).all(|v| *v == 0.0));
    }

    /// Multi 6 ohne Dynamik und Gain, mit den Schaltern aus `solo`, gemessen bei `freq`.
    fn soloed(solo: &[usize], edits: &[(usize, f32)], freq: f32) -> f32 {
        let mut m = Multi6::new(SR);
        m.set_param(MASTER_RATIO, 1.0);
        for band in 0..4 {
            m.set_param(7 + band, 0.0);
        }
        for &(knob, value) in edits {
            m.set_param(knob, value);
        }
        for &knob in solo {
            m.set_param(knob, 1.0);
        }
        gain_db_at(&mut m, freq)
    }

    #[test]
    fn a_solo_of_free_and_split_bands_sounds_like_the_signal_where_it_is_heard() {
        let (five, six) = (at(0, SOLO), at(1, SOLO));
        let cross = |band| crossover(band, CROSS_SOLO);
        // Freie Baender, Baender der Weichen, Frequenzen mitten im Gehoerten.
        let cases: [(&[usize], [f32; 3]); 4] = [
            (&[five, cross(1)], [250.0, 320.0, 500.0]),
            (&[five, cross(2)], [250.0, 1_900.0, 2_400.0]),
            (&[five, cross(0)], [50.0, 70.0, 250.0]),
            (&[five, six, cross(0)], [60.0, 250.0, 4_000.0]),
        ];
        for gain in [0.0, 9.0] {
            let edits = [(at(0, GAIN), gain)];
            for (solo, freqs) in cases {
                for freq in freqs {
                    let (got, want) = (soloed(solo, &edits, freq), soloed(&[], &edits, freq));
                    assert!(
                        (got - want).abs() < 1.0,
                        "{solo:?} {freq} Hz Gain {gain}: {got} statt {want}"
                    );
                }
            }
        }
    }

    /// Nirgends loescht der Anteil des freien Bandes etwas aus oder zaehlt doppelt: es klingt
    /// mindestens wie das Solo der Weichen allein und hoechstens wie ohne Solo.
    #[test]
    fn a_shared_solo_neither_cancels_nor_adds_twice() {
        let five = at(0, SOLO);
        for band in 0..4 {
            let cross = crossover(band, CROSS_SOLO);
            for freq in [
                40.0, 90.0, 120.0, 250.0, 500.0, 800.0, 1_000.0, 1_500.0, 2_500.0, 5_000.0, 9_000.0,
            ] {
                let both = soloed(&[five, cross], &[], freq);
                let alone = soloed(&[cross], &[], freq);
                assert!(
                    both > alone - 0.5,
                    "Band {band} {freq} Hz: {both} unter {alone}"
                );
                assert!(both < 1.2, "Band {band} {freq} Hz: {both}");
            }
        }
    }
}
