//! Kistigen Klang einer Stimme zugeben oder wegnehmen: wie aus Karton, Schrank, kleinem Raum.
//!
//! Glocke: ein Zustandsvariablen Filter (TPT) mit derselben Uebertragung wie die Glocke des RBJ
//! Cookbooks ([`crate::biquad::FilterKind::Peak`]), Gain 12 dB mal `Boxig`, Guete 2,5 mal
//! 0,2 hoch `Breite`. Sein Gain laesst sich je Sample aendern, ohne dass etwas springt, und bei
//! 0 dB kommt der Eingang unveraendert heraus.
//!
//! Unter 0 senkt die Glocke nur, was heraussticht: drei Bandpaesse messen das Band und je eines
//! darunter und darueber (Faktor 2,5). Verglichen wird mit dem Mittel der Nachbarn in dB, ein
//! gleichmaessiges Gefaelle hebt sich so auf. Bis 1 dB Ueberstand passiert nichts, ab 9 dB wirkt
//! die ganze Senkung von 12 dB mal `|Boxig|`, mehr nie. Gefiltert wird je Seite und erst die
//! Leistung gemittelt, in einer Monosumme fiele Gegenphasiges weg. Die Senkung gilt fuer beide
//! Seiten gleich, damit das Stereobild steht.
//!
//! Waende: je Kanal fuenf Reflexionen einer Kiste aus einer kurzen Leitung (0,5 bis 11,5 ms, von
//! der `Groesse` gestreckt), dazu eine schwache Rueckkopplung, ein Hochpass, der Tiefpass der
//! `Daempfung` und zwei Allpaesse. Die Seiten haben leicht andere Laufzeiten. Alles kommt zum
//! Trockensignal hinzu, die Latenz ist 0.

use super::util::{Knobs, Steps, aim, db_gain, follow, smoothstep, valid_rate};
use super::{Param, RackEffect, Unit};
use crate::biquad::{Biquad, FilterKind};
use crate::effect::{Effect, prefaulted_line};
use crate::sanitize::{flush_denormal, sanitize};
use crate::smooth::{Ramp, coef};
use std::f32::consts::{PI, TAU};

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

const BOX: usize = 0;
const FREQ: usize = 1;
const WIDTH: usize = 2;
const WALLS: usize = 3;
const SIZE: usize = 4;
const DAMP: usize = 5;
const OUTPUT: usize = 6;
const MIX: usize = 7;

const INPUT_LIMIT: f32 = 1_000.0;
/// Groesster Gain der Glocke in dB.
const RANGE_DB: f32 = 12.0;
/// Guete der Glocke bei Breite 0 und ihr Faktor bis Breite 1.
const MAX_Q: f32 = 2.5;
const Q_SPAN: f32 = 0.2;

/// Guete der Messfilter und Abstand der Nachbarbaender als Faktor.
const PROBE_Q: f32 = 1.4;
const PROBE_SPREAD: f32 = 2.5;
/// Zeitkonstante der Leistungsmessung, der Senkung beim Zunehmen und beim Nachlassen.
const POWER_SECS: f32 = 0.025;
const ATTACK_SECS: f32 = 0.02;
const RELEASE_SECS: f32 = 0.15;
/// Ueberstand in dB, ab dem gesenkt wird und ab dem die ganze Senkung wirkt.
const EXCESS_DB: (f32, f32) = (1.0, 9.0);
/// Ein Nachbar zaehlt hoechstens so viel leiser als der andere, sonst gilt ein Band als
/// herausstechend, nur weil auf einer Seite gar nichts liegt.
const NEIGHBOUR_DB: f32 = 9.0;
/// Leistung, unter der alles als gleich leise gilt (-100 dB).
const FLOOR: f32 = 1e-10;

/// Laufzeiten der Reflexionen in ms bei voller Groesse, je Seite, und ihre Staerken (Summe der
/// Betraege 1).
const TAP_MS: [[f32; 5]; 2] = [[1.5, 2.7, 4.1, 6.3, 8.9], [1.7, 3.1, 4.5, 5.9, 9.5]];
const TAPS: [f32; 5] = [0.3, 0.24, -0.2, 0.15, -0.11];
/// Laufzeit der Rueckkopplung in ms bei voller Groesse.
const LOOP_MS: [f32; 2] = [11.3, 10.7];
const MAX_MS: f32 = 11.5;
/// Anteil der Laufzeiten bei Groesse 0.
const MIN_SCALE: f32 = 0.35;
/// Pegel der Reflexionen und Rueckkopplung bei Waende 1. Bei der Vorgabe bleibt die Kiste damit
/// zwischen etwa -5 und +3 dB, tiefere Loecher und klingende Moden kann es nicht geben.
const WALL_LEVEL: f32 = 1.3;
const FEEDBACK: f32 = 0.35;
/// Allpaesse je Seite in ms und ihre Rueckkopplung.
const ALLPASS_MS: [[f32; 2]; 2] = [[0.83, 0.57], [0.91, 0.63]];
const ALLPASS: f32 = 0.5;
/// Hochpass der Reflexionen und Tiefpass bei Daempfung 0 und 1, in Hz.
const LOW_CUT_HZ: f32 = 150.0;
const DAMP_HZ: (f32, f32) = (16_000.0, 1_200.0);
/// Zeitkonstante, mit der die Laufzeiten einer neuen Groesse folgen.
const SIZE_SECS: f32 = 0.05;
/// Laengste Reflexion in ms samt Allpaessen und Reserve.
const GAP_MS: f32 = 15.0;

/// Zustand der Glocke je Kanal.
#[derive(Clone, Copy, Default)]
struct Bell {
    s1: f32,
    s2: f32,
}

impl Bell {
    /// Ein Sample. `g` folgt aus der Frequenz, `k` aus der Guete, `lift` hebt das Band an.
    fn tick(&mut self, x: f32, g: f32, k: f32, lift: f32) -> f32 {
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let v3 = x - self.s2;
        let v1 = a1 * self.s1 + a2 * v3;
        let v2 = self.s2 + a2 * self.s1 + g * a2 * v3;
        self.s1 = flush_denormal(2.0 * v1 - self.s1);
        self.s2 = flush_denormal(2.0 * v2 - self.s2);
        if lift == 0.0 { x } else { x + lift * v1 }
    }
}

/// Leistung in einem Band, gemessen je Seite mit zwei Bandpaessen in Reihe.
struct Probe {
    filters: [[Biquad; 2]; 2],
    /// Mittel beider Seiten.
    power: f32,
}

impl Probe {
    fn new(sr: f32) -> Self {
        let filter = || Biquad::new(sr, FilterKind::BandPass, 450.0, PROBE_Q, 0.0);
        Self {
            filters: [0, 1].map(|_| [filter(), filter()]),
            power: 0.0,
        }
    }

    fn tune(&mut self, hz: f32, jump: bool) {
        for f in self.filters.iter_mut().flatten() {
            f.set_params(hz, PROBE_Q, 0.0);
            if jump {
                f.snap();
            }
        }
    }

    fn feed(&mut self, input: [f32; 2], k: f32) {
        let mut sum = 0.0;
        for (x, filters) in input.into_iter().zip(&mut self.filters) {
            let y = filters.iter_mut().fold(x, |v, f| f.process_sample(v));
            sum += y * y;
        }
        self.power = flush_denormal(self.power + k * (0.5 * sum - self.power));
    }

    fn db(&self) -> f32 {
        10.0 * (self.power + FLOOR).log10()
    }

    fn clear(&mut self) {
        self.filters.iter_mut().flatten().for_each(Biquad::reset);
        self.power = 0.0;
    }
}

fn samples(ms: f32, sr: f32) -> usize {
    ((ms * 0.001 * sr).round() as usize).max(1)
}

/// Pol und Faktor des Hochpasses der Reflexionen.
fn low_cut(sr: f32) -> (f32, f32) {
    let pole = (-TAU * LOW_CUT_HZ / sr).exp();
    (pole, 0.5 * (1.0 + pole))
}

/// Ring mit fester Laenge.
struct Ring {
    buf: Vec<f32>,
    pos: usize,
}

impl Ring {
    fn new(len: usize) -> Self {
        Self {
            buf: prefaulted_line(len.max(1)),
            pos: 0,
        }
    }

    /// Wert vor `back` Samples, 1 ist der zuletzt geschriebene.
    fn get(&self, back: usize) -> f32 {
        let len = self.buf.len();
        let i = (self.pos + len).saturating_sub(back.min(len));
        let i = if i >= len { i - len } else { i };
        self.buf.get(i).copied().unwrap_or(0.0)
    }

    /// Wert vor `back` Samples, zwischen zweien gerade verbunden.
    fn between(&self, back: f32) -> f32 {
        let whole = back as usize;
        let near = self.get(whole);
        near + (self.get(whole + 1) - near) * (back - whole as f32)
    }

    fn push(&mut self, x: f32) {
        if let Some(slot) = self.buf.get_mut(self.pos) {
            *slot = x;
        }
        self.pos += 1;
        if self.pos >= self.buf.len() {
            self.pos = 0;
        }
    }

    fn clear(&mut self) {
        self.buf.fill(0.0);
        self.pos = 0;
    }
}

/// Werte, die alle Teile einer Seite in diesem Sample teilen.
#[derive(Clone, Copy)]
struct Walls {
    /// Samples je ms, mal dem Anteil der Groesse.
    stretch: f32,
    feedback: f32,
    pole: f32,
    /// Pol und Faktor des Hochpasses.
    low: (f32, f32),
}

/// Die Kiste einer Seite.
struct Side {
    line: Ring,
    allpass: [Ring; 2],
    /// Laenge der Allpaesse in Samples bei der laufenden Rate.
    lengths: [usize; 2],
    allpass_ms: [f32; 2],
    tap_ms: [f32; 5],
    loop_ms: f32,
    /// Speicher: Tiefpass der Rueckkopplung, Ein und Ausgang des Hochpasses, Tiefpass.
    looped: f32,
    high: (f32, f32),
    low: f32,
}

impl Side {
    /// Legt die Leitungen an, lang genug fuer `sr` und jede kleinere Rate.
    fn new(side: usize, sr: f32) -> Self {
        let pick = usize::from(side != 0);
        let allpass_ms = ALLPASS_MS.get(pick).copied().unwrap_or_default();
        let lengths = allpass_ms.map(|ms| samples(ms, sr));
        Self {
            line: Ring::new(samples(MAX_MS, sr) + 4),
            allpass: lengths.map(Ring::new),
            lengths,
            allpass_ms,
            tap_ms: TAP_MS.get(pick).copied().unwrap_or_default(),
            loop_ms: LOOP_MS.get(pick).copied().unwrap_or_default(),
            looped: 0.0,
            high: (0.0, 0.0),
            low: 0.0,
        }
    }

    fn set_rate(&mut self, sr: f32) {
        self.lengths = self.allpass_ms.map(|ms| samples(ms, sr));
        self.clear();
    }

    /// Ein Sample hinein, die Reflexionen heraus.
    fn tick(&mut self, x: f32, w: Walls) -> f32 {
        // Vor dem Schreiben liegt der Wert vor 1 Sample hinten, also genau die Laufzeit.
        let back = self.loop_ms * w.stretch;
        let echo = self.line.between(back.max(1.0));
        self.looped = flush_denormal(echo + (self.looped - echo) * w.pole);
        self.line.push(sanitize(x + w.feedback * self.looped));
        let mut sum = 0.0;
        for (ms, level) in self.tap_ms.iter().zip(TAPS) {
            sum += level * self.line.between((ms * w.stretch + 1.0).max(1.0));
        }
        let (pole, gain) = w.low;
        let high = flush_denormal(gain * (sum - self.high.0) + pole * self.high.1);
        self.high = (sum, high);
        self.low = flush_denormal(high + (self.low - high) * w.pole);
        let mut v = self.low;
        for (ring, length) in self.allpass.iter_mut().zip(self.lengths) {
            let held = ring.get(length);
            let inner = flush_denormal(v + ALLPASS * held);
            ring.push(inner);
            v = held - ALLPASS * inner;
        }
        v
    }

    fn clear(&mut self) {
        self.line.clear();
        self.allpass.iter_mut().for_each(Ring::clear);
        (self.looped, self.high, self.low) = (0.0, (0.0, 0.0), 0.0);
    }
}

/// Kistigkeit zugeben oder wegnehmen, siehe Moduldoku.
pub struct Boxy {
    sr: f32,
    /// Rate vom Bau, dafuer reichen die Leitungen.
    max_sr: f32,
    steps: Steps,
    knobs: Knobs<8>,
    /// Werte der Glocke: Frequenz als `g`, Daempfung `k`, Anhebung.
    g: Ramp,
    k: Ramp,
    lift: Ramp,
    bells: [Bell; 2],
    /// Messung: darunter, Band, darueber.
    probes: [Probe; 3],
    /// Anteil der dynamischen Senkung, 0 bis 1.
    amount: f32,
    sides: [Side; 2],
    /// Anteil der Groesse je Sample, gleitet zum Ziel.
    scale: f32,
    scale_to: f32,
    wall: Ramp,
    feedback: Ramp,
    pole: Ramp,
    low_cut: (f32, f32),
    output: Ramp,
    mix: Ramp,
}

impl Boxy {
    /// Baut den Effekt und legt die Leitungen fuer `sample_rate` an.
    #[must_use]
    pub fn new(sample_rate: f32) -> Self {
        let sr = valid_rate(sample_rate).unwrap_or(48_000.0);
        let steps = Steps::new(sr);
        let ramp = steps.ramp(0.0);
        Self {
            sr,
            max_sr: sr,
            steps,
            knobs: Knobs::new(&PARAMS, steps.rate(sr)),
            g: ramp,
            k: ramp,
            lift: ramp,
            bells: [Bell::default(); 2],
            probes: [0, 1, 2].map(|_| Probe::new(sr)),
            amount: 0.0,
            sides: [0, 1].map(|side| Side::new(side, sr)),
            scale: 1.0,
            scale_to: 1.0,
            wall: ramp,
            feedback: ramp,
            pole: ramp,
            low_cut: low_cut(sr),
            output: ramp,
            mix: ramp,
        }
    }

    /// Rechnet die Werte des naechsten Schritts.
    fn step(&mut self) {
        let (moved, jump) = self.knobs.advance();
        let freq = self.knobs.get(FREQ).min(self.sr * 0.4);
        if moved {
            let [below, band, above] = &mut self.probes;
            below.tune(freq / PROBE_SPREAD, jump);
            band.tune(freq, jump);
            above.tune(freq * PROBE_SPREAD, jump);
        }

        let [below, band, above] = self.probes.each_ref().map(Probe::db);
        let neighbours = (0.5 * (below + above)).max(below.max(above) - NEIGHBOUR_DB);
        let (from, to) = EXCESS_DB;
        let target = smoothstep((band - neighbours - from) / (to - from));
        let rate = self.steps.rate(self.sr);
        let (attack, release) = (coef(ATTACK_SECS, rate), coef(RELEASE_SECS, rate));
        follow(&mut self.amount, target, release, attack);

        let amount = self.knobs.get(BOX);
        let db = RANGE_DB * amount * if amount < 0.0 { self.amount } else { 1.0 };
        let root = db_gain(0.5 * db);
        let k = 1.0 / (MAX_Q * Q_SPAN.powf(self.knobs.get(WIDTH)) * root);
        aim(&mut self.g, (PI * freq / self.sr).tan(), jump);
        aim(&mut self.k, k, jump);
        aim(&mut self.lift, k * (root * root - 1.0), jump);

        let walls = self.knobs.get(WALLS);
        let (open, shut) = DAMP_HZ;
        let damp = (open * (shut / open).powf(self.knobs.get(DAMP))).min(self.sr * 0.45);
        aim(&mut self.wall, WALL_LEVEL * walls, jump);
        aim(&mut self.feedback, FEEDBACK * walls, jump);
        aim(&mut self.pole, (-TAU * damp / self.sr).exp(), jump);
        self.scale_to = MIN_SCALE + (1.0 - MIN_SCALE) * self.knobs.get(SIZE);
        if jump {
            self.scale = self.scale_to;
        }
        aim(&mut self.output, db_gain(self.knobs.get(OUTPUT)), jump);
        aim(&mut self.mix, self.knobs.get(MIX), jump);
    }
}

impl Effect for Boxy {
    fn reset(&mut self) {
        let knobs = self.knobs.clone();
        self.knobs.restart(&knobs);
        self.steps = Steps::new(self.sr);
        self.bells = [Bell::default(); 2];
        self.probes.iter_mut().for_each(Probe::clear);
        self.amount = 0.0;
        self.sides.iter_mut().for_each(Side::clear);
    }

    /// Hoechstens die Rate vom Bau, denn dafuer reichen die Leitungen. Allokiert nicht.
    fn set_sample_rate(&mut self, sr: f32) {
        let Some(sr) = valid_rate(sr) else { return };
        let sr = sr.min(self.max_sr);
        self.sr = sr;
        let steps = Steps::new(sr);
        let mut knobs = Knobs::new(&PARAMS, steps.rate(sr));
        knobs.restart(&self.knobs);
        self.knobs = knobs;
        let ramp = steps.ramp(0.0);
        for r in [
            &mut self.g,
            &mut self.k,
            &mut self.lift,
            &mut self.wall,
            &mut self.feedback,
            &mut self.pole,
            &mut self.output,
            &mut self.mix,
        ] {
            *r = ramp;
        }
        self.probes = [0, 1, 2].map(|_| Probe::new(sr));
        self.low_cut = low_cut(sr);
        self.sides.iter_mut().for_each(|s| s.set_rate(sr));
        self.reset();
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let power = coef(POWER_SECS, self.sr);
        let glide = coef(SIZE_SECS, self.sr);
        for (l, r) in left.iter_mut().zip(right) {
            if self.steps.tick() {
                self.step();
            }
            let input = [*l, *r].map(|x| sanitize(x).clamp(-INPUT_LIMIT, INPUT_LIMIT));
            self.probes.iter_mut().for_each(|p| p.feed(input, power));

            let (g, k, lift) = (self.g.tick(), self.k.tick(), self.lift.tick());
            self.scale += (self.scale_to - self.scale) * glide;
            let walls = Walls {
                stretch: self.scale * 0.001 * self.sr,
                feedback: self.feedback.tick(),
                pole: self.pole.tick(),
                low: self.low_cut,
            };
            let (wall, output, mix) = (self.wall.tick(), self.output.tick(), self.mix.tick());

            let mut out = input;
            for ((out, bell), side) in out.iter_mut().zip(&mut self.bells).zip(&mut self.sides) {
                let x = *out;
                let mut wet = bell.tick(x, g, k, lift);
                // Die Kiste laeuft auch bei Waende 0 mit, damit Aufdrehen nichts Altes holt.
                let echo = side.tick(x, walls);
                if wall != 0.0 {
                    wet += wall * echo;
                }
                // Ohne Wirkung bleibt jedes Bit des Eingangs stehen.
                let mixed = if wet == x { x } else { x + mix * (wet - x) };
                *out = sanitize(mixed * output);
            }
            [*l, *r] = out;
        }
    }
}

impl RackEffect for Boxy {
    fn params(&self) -> &'static [Param] {
        &PARAMS
    }

    fn set_param(&mut self, index: usize, value: f32) {
        self.knobs.set(index, value);
    }

    fn silent_gap_ms(&self) -> f32 {
        GAP_MS
    }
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
    fn a_new_sample_rate_sounds_like_a_new_effect() {
        let values = [(BOX, -0.8), (WALLS, 1.0)];
        let input = boxy_noise(450.0, 9_600);
        let run = |fx: &mut Boxy| {
            let (mut l, mut r) = (input.clone(), input.clone());
            fx.process(&mut l, &mut r);
            (l, r)
        };
        let mut changed = build(&values);
        // Ueber der Rate vom Bau bleibt es bei dieser, dafuer reichen die Leitungen.
        for (asked, got) in [(44_100.0, 44_100.0), (96_000.0, SR), (8_000.0, 8_000.0)] {
            run(&mut changed);
            changed.set_sample_rate(asked);
            let mut fresh = Boxy::new(got);
            for (i, v) in values {
                fresh.set_param(i, v);
            }
            assert!(run(&mut changed) == run(&mut fresh), "{asked}");
        }
    }

    /// Aenderung je Seite in dB im letzten Viertel, volle Senkung bei 450 Hz ohne Waende.
    fn side_change(left: &[f32], right: &[f32], freq: f32) -> ([f32; 2], [Vec<f32>; 2]) {
        let (mut l, mut r) = (left.to_vec(), right.to_vec());
        build(&[(BOX, -1.0), (FREQ, freq), (WALLS, 0.0)]).process(&mut l, &mut r);
        let t = left.len() * 3 / 4;
        let change =
            |out: &[f32], x: &[f32]| to_db(band_rms(&out[t..], freq) / band_rms(&x[t..], freq));
        ([change(&l, left), change(&r, right)], [l, r])
    }

    #[test]
    fn an_out_of_phase_boxiness_is_cut() {
        let x: Vec<f32> = sine(450.0, 48_000).iter().map(|v| v * 0.25).collect();
        let inverted: Vec<f32> = x.iter().map(|v| -v).collect();
        let (change, [l, r]) = side_change(&x, &inverted, 450.0);
        assert!(
            change.iter().all(|db| (db + 12.0).abs() < 0.3),
            "{change:?}"
        );
        assert!(l.iter().zip(&r).all(|(a, b)| *a == -b));
    }

    #[test]
    fn a_boxiness_in_the_sides_is_cut() {
        // Ausgewogene Mitte, die Kiste nur in den Seiten.
        let mid: Vec<f32> = noise(96_000, 3).iter().map(|v| v * 0.02).collect();
        let side = boxy_noise(450.0, 96_000);
        let left: Vec<f32> = mid.iter().zip(&side).map(|(m, s)| m + s).collect();
        let right: Vec<f32> = mid.iter().zip(&side).map(|(m, s)| m - s).collect();
        let (change, _) = side_change(&left, &right, 450.0);
        assert!(change.iter().all(|db| *db < -8.0), "{change:?}");
    }

    #[test]
    fn both_sides_share_one_cut() {
        // Fuer sich allein bliebe das Rauschen fast unberuehrt, die Senkung gilt aber fuer
        // beide Seiten, sonst wanderte das Stereobild.
        let boxed: Vec<f32> = sine(450.0, 96_000).iter().map(|v| v * 0.5).collect();
        let even: Vec<f32> = noise(96_000, 3).iter().map(|v| v * 0.02).collect();
        for (left, right) in [(&boxed, &even), (&even, &boxed)] {
            let (change, _) = side_change(left, right, 450.0);
            assert!(change.iter().all(|db| *db < -6.0), "{change:?}");
        }
    }

    #[test]
    fn the_cut_takes_hold_faster_than_it_lets_go() {
        // Ein Ton in der Mitte des Bandes, spaeter kommen gleich laute Nachbarn dazu. Alle
        // Frequenzen passen ganz in das Fenster der Messung.
        const ON: usize = 24_000;
        const WINDOW: usize = 960;
        let x: Vec<f32> = (0..ON + 36_000)
            .map(|n| {
                let tone = |hz: f32| (std::f32::consts::TAU * (n as f32 * hz / SR).fract()).sin();
                let beside = if n < ON {
                    0.0
                } else {
                    tone(200.0) + tone(1_250.0)
                };
                0.2 * (tone(500.0) + beside)
            })
            .collect();
        let [out, _] = run(&[(BOX, -1.0), (FREQ, 500.0), (WALLS, 0.0)], &x);
        let cut = |at: usize| {
            let level = |v: &[f32]| crate::testutil::power_at(&v[at..at + WINDOW], 500.0);
            -10.0 * (level(&out) / level(&x)).log10()
        };
        // Nach 60 ms fast ganz gesenkt, 60 ms nach dem Ende des Ueberstands noch deutlich,
        // nach 600 ms wieder frei.
        let (taken, held, gone) = (cut(2_880), cut(ON + 2_880), cut(ON + 28_800));
        assert!(
            taken > 9.0 && held > 5.0 && gone < 1.0,
            "{taken} {held} {gone}"
        );
    }

    #[test]
    #[ignore = "Messung, siehe probe::block_load"]
    fn block_load() {
        super::super::tuner::probe::block_load(|sr| {
            let mut fx = Box::new(Boxy::new(sr));
            fx.set_param(BOX, -1.0);
            fx.set_param(WALLS, 1.0);
            fx
        });
    }

    #[test]
    fn reports_no_reduction_and_the_gap_of_its_walls() {
        let fx = build(&[(BOX, -1.0)]);
        assert_eq!(fx.reduction_db(), None);
        assert!((12.0..30.0).contains(&fx.silent_gap_ms()));
    }
}
