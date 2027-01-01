//! Der Kern der Kompressoren mit mehreren Baendern (ADR 0095): Kennlinie, Detektor und der
//! Weichenbaum mit vier Baendern.
//!
//! Drei Linkwitz-Riley Weichen 4. Ordnung (je zwei Butterworth Biquads) teilen das Signal als
//! Baum: erst an der mittleren Trennfrequenz, dann jede Haelfte noch einmal. Tief und Hochpass
//! einer Weiche ergeben zusammen einen Allpass 2. Ordnung. Jede Haelfte laeuft deshalb zusaetzlich
//! durch den Allpass der Weiche, die nur die andere Haelfte teilt. So haben alle Baender dieselbe
//! Phase und ihre Summe hat einen flachen Frequenzgang.
//!
//! Je Band misst ein Spitzen Detektor den lauteren Kanal, eine Kennlinie mit weichem Knie macht
//! daraus eine Aenderung in dB, die mit Attack und Release geglaettet wird. Gerechnet wird das in
//! festen Schritten von etwa 0,3 ms, dazwischen gleitet die Verstaerkung linear.
//!
//! Die Regler stehen an festen Stellen ([`THRESHOLD`] und folgende), ein Effekt mit mehr Reglern
//! haengt seine hinter [`CORE_PARAMS`]. Weitere Baender davor bringt er selbst mit und reicht
//! dem Kern ihr Solo ([`FourBands::step`]). Je Sample sieht er in [`FourBands::sum`] die Signale
//! der vier Baender und sagt, was deren Detektor hoert, etwa einen Sidechain, und gibt
//! [`FourBands::finish`] die Summe zurueck, mit seinem Anteil am Solo darin.

use super::BandReading;
use super::util::{Knobs, Steps, aim, compress_db, db_gain, follow, level_db};
use crate::biquad::{Biquad, FilterKind};
use crate::sanitize::{flush_denormal, sanitize};
use crate::smooth::{Ramp, coef};
use std::f32::consts::FRAC_1_SQRT_2;

pub(super) const BANDS: usize = 4;
/// Die drei Trennfrequenzen stehen ab 0, die Schwellen je Band ab hier.
pub(super) const THRESHOLD: usize = 3;
pub(super) const GAIN: usize = 7;
/// Ratio und Tempo fuer alle Baender.
pub(super) const RATIO: usize = 11;
pub(super) const SPEED: usize = 12;
pub(super) const MIX: usize = 13;
/// Ab hier je Band [`PER_BAND`] Regler in der Reihenfolge von [`RANGE`] bis [`BYPASS`].
pub(super) const BAND: usize = 14;
pub(super) const PER_BAND: usize = 7;
pub(super) const RANGE: usize = 0;
pub(super) const ATTACK: usize = 1;
pub(super) const RELEASE: usize = 2;
pub(super) const BAND_RATIO: usize = 3;
pub(super) const KNEE: usize = 4;
pub(super) const SOLO: usize = 5;
pub(super) const BYPASS: usize = 6;
pub(super) const OUTPUT: usize = BAND + PER_BAND * BANDS;
/// Zahl der Regler des Kerns.
pub(super) const CORE_PARAMS: usize = OUTPUT + 1;

/// Der Bereich an seinem unteren Ende deckelt nichts.
pub(super) const OPEN_RANGE_DB: f32 = -60.0;
/// Die Detektoren der vier Baender, tiefe brauchen laenger: Abfallzeit, halbe Periode des
/// tiefsten Tons und Release der Vorgabe, je in Sekunden.
const DETECTORS: [(f32, f32, f32); BANDS] = [
    (0.040, 1.0 / 80.0, 0.250),
    (0.015, 1.0 / 240.0, 0.180),
    (0.008, 1.0 / 600.0, 0.120),
    (0.005, 1.0 / 4_000.0, 0.080),
];
/// Release kuerzer als dieser Teil der Vorgabe: auch bei hoechstem Tempo gilt die Vorgabe nie
/// als kurz.
const SHORT_PART: f32 = 0.25;
/// Mindestabstand zweier Trennfrequenzen als Faktor.
const MIN_SPACING: f32 = 1.5;

/// Wie ein Detektor auf den Pegel reagiert.
#[derive(Clone, Copy, Debug)]
pub(super) struct Settings {
    pub threshold_db: f32,
    /// Grenze der Aenderung: negativ senkt, positiv hebt an, [`OPEN_RANGE_DB`] senkt ohne Grenze.
    pub range_db: f32,
    pub ratio: f32,
    pub knee_db: f32,
    pub attack_s: f32,
    pub release_s: f32,
}

impl Settings {
    /// Verrechnet mit Ratio und Tempo aller Baender: bei der Vorgabe 2 des Bandes gilt die
    /// gemeinsame Ratio, die Zeiten teilt das Tempo.
    pub(super) fn with_common(self, ratio: f32, speed: f32) -> Self {
        Self {
            ratio: (self.ratio * 0.5 * ratio).clamp(1.0, 20.0),
            attack_s: self.attack_s / speed,
            release_s: self.release_s / speed,
            ..self
        }
    }
}

/// Verstaerkung eines Bandes als Faktor aus seiner Aenderung und seinem festen Gain. Im Bypass
/// zaehlt keines von beiden, `mix` mischt mit dem Unbearbeiteten.
pub(super) fn band_gain(change_db: f32, gain_db: f32, bypass: f32, mix: f32) -> f32 {
    let wet = db_gain((change_db + gain_db) * (1.0 - bypass));
    1.0 + mix * (wet - 1.0)
}

/// Aenderung in dB fuer `over` dB ueber der Schwelle. Der Betrag folgt der Kennlinie des
/// Kompressors, der Bereich gibt Richtung und Grenze vor.
pub(super) fn curve_db(over: f32, ratio: f32, knee: f32, range: f32) -> f32 {
    let down = compress_db(over, ratio, knee);
    if range <= OPEN_RANGE_DB {
        down
    } else if range < 0.0 {
        down.max(range)
    } else {
        (-down).min(range)
    }
}

/// Spitzen Detektor mit Kennlinie und Zeiten.
///
/// Die Huellkurve faellt mit fester Zeit ab, damit sie zwischen zwei Spitzen eines tiefen Tons
/// nicht wellt. Das Release folgt ihr und dauert deshalb etwas laenger als eingestellt. Ist es
/// kurz, faellt die Huellkurve schneller und haelt dafuer die Spitze bis zu einer halben Periode.
#[derive(Clone, Copy, Debug)]
pub(super) struct Detector {
    /// Spitze seit dem letzten Schritt.
    peak: f32,
    env: f32,
    level_db: f32,
    change_db: f32,
    decay_s: f32,
    /// Laengstes Halten der Spitze in Sekunden.
    hold_s: f32,
    /// Ab diesem Release wird nicht gehalten.
    short_s: f32,
    /// Schritte, die die Spitze noch gehalten wird.
    held: u32,
}

impl Detector {
    /// Abfallzeit `decay_s`, `half_period_s` des tiefsten Tons und Release der Vorgabe.
    pub(super) fn new(decay_s: f32, half_period_s: f32, release_s: f32) -> Self {
        Self {
            peak: 0.0,
            env: 0.0,
            level_db: level_db(0.0),
            change_db: 0.0,
            decay_s,
            hold_s: half_period_s,
            short_s: release_s * SHORT_PART,
            held: 0,
        }
    }

    /// Neue Zeiten, wenn das Band auf eine andere Tonlage rueckt.
    pub(super) fn retune(&mut self, decay_s: f32, half_period_s: f32) {
        (self.decay_s, self.hold_s) = (decay_s, half_period_s);
    }

    /// Ein Sample des Schluessels als Betrag.
    pub(super) fn feed(&mut self, level: f32) {
        self.peak = self.peak.max(level);
    }

    /// Die Huellkurve einen Schritt weiter.
    fn envelope(&mut self, rate: f32, release_s: f32) {
        let peak = std::mem::take(&mut self.peak);
        let short = (release_s / self.short_s).min(1.0);
        let left = short * short;
        let fallen = flush_denormal(self.env * (1.0 - coef(self.decay_s * left, rate)));
        // `as` saettigt, ein langes Release ergibt 0 Schritte.
        let hold = (self.hold_s * (1.0 - left) * rate).round() as u32;
        self.held = self.held.min(hold);
        if hold == 0 {
            self.env = peak.max(fallen);
        } else if peak >= self.env * 0.99 {
            // Das Raster der Samples trifft die Spitzen eines Tons nie genau gleich hoch.
            self.env = peak.max(self.env);
            self.held = hold;
        } else if self.held > 0 {
            self.held -= 1;
        } else {
            self.env = peak.max(fallen);
        }
    }

    /// Ein Rechenschritt bei `rate` Schritten je Sekunde, liefert die Aenderung in dB.
    pub(super) fn step(&mut self, rate: f32, s: &Settings) -> f32 {
        self.envelope(rate, s.release_s);
        self.level_db = level_db(self.env);
        let over = self.level_db - s.threshold_db;
        let target = curve_db(over, s.ratio, s.knee_db, s.range_db);
        // Attack, wenn die Aenderung waechst, in beide Richtungen.
        let grows = target.abs() > self.change_db.abs();
        let k = coef(if grows { s.attack_s } else { s.release_s }, rate);
        follow(&mut self.change_db, target, k, k);
        // Ein kleiner gestellter Bereich gilt sofort, nicht erst nach dem Release.
        if s.range_db > OPEN_RANGE_DB {
            let (low, high) = (s.range_db.min(0.0), s.range_db.max(0.0));
            self.change_db = self.change_db.max(low).min(high);
        }
        self.change_db
    }

    /// Gemessener Pegel in dB, Stand des letzten Schritts.
    pub(super) fn level_db(&self) -> f32 {
        self.level_db
    }

    /// Aenderung in dB, negativ senkt.
    pub(super) fn change_db(&self) -> f32 {
        self.change_db
    }
}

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
pub(super) struct Tree {
    splits: [Split; 3],
    /// Allpass der oberen Weiche fuer die tiefe Haelfte, der unteren fuer die hohe.
    low_fix: Biquad,
    high_fix: Biquad,
}

impl Tree {
    pub(super) fn new(sr: f32, [f1, f2, f3]: [f32; 3]) -> Self {
        let fix = |hz| Biquad::new(sr, FilterKind::AllPass, hz, FRAC_1_SQRT_2, 0.0);
        Self {
            splits: [f1, f2, f3].map(|hz| Split::new(sr, hz)),
            low_fix: fix(f3),
            high_fix: fix(f1),
        }
    }

    pub(super) fn set(&mut self, [f1, f2, f3]: [f32; 3], jump: bool) {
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

    /// Vergisst, was durchlief.
    pub(super) fn reset(&mut self) {
        let [s1, s2, s3] = &mut self.splits;
        let splits = s1.filters().chain(s2.filters()).chain(s3.filters());
        splits
            .chain([&mut self.low_fix, &mut self.high_fix])
            .for_each(Biquad::reset);
    }

    pub(super) fn run(&mut self, x: f32) -> [f32; BANDS] {
        let [s1, s2, s3] = &mut self.splits;
        let (low, high) = s2.run(x);
        let (b1, b2) = s1.run(self.low_fix.process_sample(low));
        let (b3, b4) = s3.run(self.high_fix.process_sample(high));
        [b1, b2, b3, b4]
    }
}

/// Die drei Trennfrequenzen, immer aufsteigend und mit etwas Abstand.
pub(super) fn crossovers<const N: usize>(knobs: &Knobs<N>) -> [f32; 3] {
    let f1 = knobs.get(0);
    let f2 = knobs.get(1).max(f1 * MIN_SPACING);
    [f1, f2, knobs.get(2).max(f2 * MIN_SPACING)]
}

#[derive(Clone, Copy)]
struct Band {
    detector: Detector,
    gain: Ramp,
    /// Anteil des Bypass, gleitet beim Schalten.
    bypass: f32,
}

impl Band {
    /// Bewegliche Aenderung, soweit sie im Signal ankommt.
    fn change_db(&self) -> f32 {
        self.detector.change_db() * (1.0 - self.bypass)
    }
}

/// Weichenbaum und vier Baender samt Mix und Ausgang.
pub(super) struct FourBands {
    trees: [Tree; 2],
    bands: [Band; BANDS],
    output: Ramp,
}

impl FourBands {
    pub(super) fn new<const N: usize>(sr: f32, steps: Steps, knobs: &Knobs<N>) -> Self {
        let freqs = crossovers(knobs);
        Self {
            trees: [Tree::new(sr, freqs), Tree::new(sr, freqs)],
            bands: DETECTORS.map(|(decay, half, release)| Band {
                detector: Detector::new(decay, half, release),
                gain: steps.ramp(1.0),
                bypass: 0.0,
            }),
            output: steps.ramp(1.0),
        }
    }

    /// Ein Rechenschritt nach dem der Regler, `moved` und `jump` aus [`Knobs::advance`].
    /// `outside_solo` ist das staerkste Solo der Baender ausserhalb des Kerns. Liefert je Band die
    /// Verstaerkung, die ihm das Solo nimmt.
    pub(super) fn step<const N: usize>(
        &mut self,
        knobs: &Knobs<N>,
        rate: f32,
        (moved, jump): (bool, bool),
        outside_solo: f32,
    ) -> [f32; BANDS] {
        if moved {
            let freqs = crossovers(knobs);
            for tree in &mut self.trees {
                tree.set(freqs, jump);
            }
        }
        let (ratio, mix) = (knobs.get(RATIO), knobs.get(MIX));
        let speed = knobs.get(SPEED).max(0.1);
        let of = |band: usize, knob: usize| knobs.get(BAND + PER_BAND * band + knob);
        let solo = (0..BANDS).fold(outside_solo, |most, i| most.max(of(i, SOLO)));
        let mut muted = [0.0; BANDS];
        for (i, (band, muted)) in self.bands.iter_mut().zip(&mut muted).enumerate() {
            let settings = Settings {
                threshold_db: knobs.get(THRESHOLD + i),
                range_db: of(i, RANGE),
                ratio: of(i, BAND_RATIO),
                knee_db: of(i, KNEE),
                attack_s: of(i, ATTACK) / 1_000.0,
                release_s: of(i, RELEASE) / 1_000.0,
            };
            let change = band
                .detector
                .step(rate, &settings.with_common(ratio, speed));
            band.bypass = of(i, BYPASS);
            let gain = band_gain(change, knobs.get(GAIN + i), band.bypass, mix);
            // Ohne Solo sind alle zu hoeren, sonst nur die gewaehlten.
            let heard = 1.0 - solo + of(i, SOLO);
            aim(&mut band.gain, gain * heard, jump);
            *muted = gain * (1.0 - heard);
        }
        aim(&mut self.output, db_gain(knobs.get(OUTPUT)), jump);
        muted
    }

    /// Ein Sample auf beiden Kanaelen: die Summe der hoerbaren Baender vor dem Output. `detect`
    /// bekommt je Band seine Nummer und beide Signale und liefert den Pegel fuer den Detektor.
    pub(super) fn sum(
        &mut self,
        l: f32,
        r: f32,
        mut detect: impl FnMut(usize, f32, f32) -> f32,
    ) -> [f32; 2] {
        let [tree_l, tree_r] = &mut self.trees;
        let (bands_l, bands_r) = (tree_l.run(l), tree_r.run(r));
        let (mut out_l, mut out_r) = (0.0, 0.0);
        let bands = self.bands.iter_mut().zip(bands_l).zip(bands_r);
        for (i, ((band, bl), br)) in bands.enumerate() {
            band.detector.feed(detect(i, bl, br));
            let gain = band.gain.tick();
            out_l += bl * gain;
            out_r += br * gain;
        }
        [out_l, out_r]
    }

    /// Der Output auf die Summe aus [`FourBands::sum`].
    pub(super) fn finish(&mut self, [l, r]: [f32; 2]) -> (f32, f32) {
        let output = self.output.tick();
        (sanitize(l * output), sanitize(r * output))
    }

    /// Pegel und Aenderung der vier Baender, im Bypass ist die Aenderung 0.
    pub(super) fn readings(&self) -> [BandReading; BANDS] {
        self.bands.map(|b| BandReading {
            change_db: b.change_db(),
            level_db: b.detector.level_db(),
        })
    }

    /// Staerkste Absenkung der Baender als positive Zahl in dB, Baender im Bypass zaehlen nicht.
    pub(super) fn reduction_db(&self) -> f32 {
        let deepest = self.bands.iter().fold(0.0f32, |m, b| m.min(b.change_db()));
        -deepest
    }
}
