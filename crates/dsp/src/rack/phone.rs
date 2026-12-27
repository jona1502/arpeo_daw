//! Stimme wie aus dem Telefon, dem Handy, dem Funkgeraet oder dem Megafon.
//!
//! Signalweg je Kanal: Hochpass (erste Haelfte) und eine Glocke fuer den nasalen Klang, die
//! Kennlinie des Geraets, die Koernung eines schlechten Codecs, das Leitungsrauschen, dann
//! Hochpass (zweite Haelfte) und Tiefpass. Hochpass und Tiefpass sind je Butterworth vierter
//! Ordnung. Ohne Zerre, Koernung und Rauschen ist der Effekt linear und hat genau den Gang aus
//! Hochpass, Glocke und Tiefpass, die Oberflaeche zeichnet dieselbe Kurve. Hinter der Kennlinie
//! bleibt das Band so wieder schmal, und der zweite Hochpass nimmt den Gleichanteil weg, den
//! schiefe Kennlinien erzeugen.
//!
//! * Telefon: Kohlemikrofon, weich und schief.
//! * Handy: fast sauber, erst oben ein weiches Knie.
//! * Funk: hart auf beiden Seiten gekappt.
//! * Megafon: stark schief, eine Seite hart, die andere frueh und weich.
//!
//! Schiefe Geraete verschieben zusaetzlich den Arbeitspunkt mit der Lautstaerke. Ein fester
//! Versatz ginge bei voller Zerre neben dem Pegel unter, die geraden Obertoene blieben weg.
//!
//! Die Kennlinie laeuft mit mindestens 176,4 kHz: unter 88,2 kHz mit vierfacher Rate, bis unter
//! 176,4 kHz mit doppelter, darueber mit der einfachen. Gefiltert wird beim Ueberabtasten nur,
//! was sie dem Signal hinzufuegt, und das kommt zum verzoegerten Eingang. Bei Zerre 0 ist das
//! genau nichts.
//!
//! Die Zerre gleicht ihren Pegel nur an der Kennlinie aus: ein Ton, der dort mit Spitze -14 dB
//! ankommt, behaelt bei jeder Zerre seinen Effektivwert. Filter und Glocke davor und dahinter
//! zaehlen nicht mit. Was sie anheben oder daempfen, erreicht die Kennlinie lauter oder leiser,
//! dann aendert die Zerre auch den Pegel.
//!
//! Latenz je nach Abtastrate 9, 8 oder 0 Samples, fest nach dem Bau. Der Mix verzoegert das
//! Trockensignal gleich, und `Ausgang` wirkt auf die fertige Mischung. Beim Wechsel des Geraets
//! gleiten Glocke und Kennlinie in 40 ms zum neuen.

use super::oversample::{First, Second};
use super::util::{Knobs, Steps, aim, db_gain, linked_peak, smoothstep, valid_rate};
use super::{Param, RackEffect, Unit};
use crate::biquad::{Biquad, FilterKind};
use crate::effect::Effect;
use crate::sanitize::{flush_denormal, sanitize};
use crate::smooth::{Ramp, coef, ramp_len};
use std::f32::consts::{FRAC_1_SQRT_2, TAU};

const DEVICE: usize = 0;
const HIGH: usize = 1;
const LOW: usize = 2;
const NASAL: usize = 3;
const DRIVE: usize = 4;
const GRAIN: usize = 5;
const NOISE: usize = 6;
const OUTPUT: usize = 7;
const MIX: usize = 8;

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

/// Guete der beiden Biquads, zusammen Butterworth vierter Ordnung.
const BUTTER: [f32; 2] = [0.5412, 1.3066];
/// Anhebung der Glocke bei vollem Nasal.
const NASAL_DB: f32 = 12.0;
/// Bezugston, dessen Effektivwert die Kennlinie haelt.
const REFERENCE: f32 = 0.2;
/// Dauer des Geraetewechsels in Sekunden.
const FADE_SECS: f32 = 0.04;
/// Ab diesem Anteil von Zerre und Koernung wirkt die volle Kennlinie oder das volle Raster,
/// darunter wird zum unveraenderten Signal uebergeblendet.
const FULL_AT: f32 = 0.25;
/// Koernung: Rate des Haltens in Hz und Stufen der Wurzel, je bei 0 und 1.
const GRAIN_HZ: (f32, f32) = (16_000.0, 4_000.0);
const GRAIN_STEPS: (f32, f32) = (64.0, 6.0);
/// Verschiebung des Arbeitspunkts folgt dem Pegel: Anstieg und Abfall in Sekunden.
const SWING_SECS: (f32, f32) = (0.002, 0.03);
/// Huellkurve des Rauschens: Anstieg und Abfall in Sekunden.
const NOISE_SECS: (f32, f32) = (0.002, 0.08);
/// Darunter schweigt das Rauschen ganz.
const NOISE_FLOOR: f32 = 1e-5;
/// Pegel des Rauschens und der Knackser im Verhaeltnis zur Huellkurve.
const HISS: f32 = 0.3;
const CRACKLE: f32 = 0.6;
/// Knackser je Sekunde und ihre Abklingzeit.
const CRACKLES: f32 = 25.0;
const CRACKLE_SECS: f32 = 0.000_3;
const SEED: u32 = 0x1d87_2b41;
/// Groesster Betrag im nassen Weg.
const INPUT_LIMIT: f32 = 1_000.0;
/// Groesste Verzoegerung in Samples, die beider Stufen der Ueberabtastung.
const LATENCY: usize = 9;
/// Ab diesen Abtastraten genuegt die doppelte und die einfache Rate fuer die Kennlinie.
const TWICE_FROM: f32 = 88_200.0;
const ONCE_FROM: f32 = 176_400.0;

/// Werte eines Geraets.
#[derive(Clone, Copy)]
struct Device {
    bell_hz: f32,
    bell_q: f32,
    /// Verstaerkung in die Kennlinie bei voller Zerre in dB.
    drive_db: f32,
    /// Pegel, bei dem die Kennlinie begrenzt.
    ceiling: f32,
    /// Verschiebung des Arbeitspunkts als Anteil des Pegels.
    swing: f32,
}

const DEVICES: [Device; 4] = [
    Device {
        bell_hz: 1_700.0,
        bell_q: 1.2,
        drive_db: 28.0,
        ceiling: 0.35,
        swing: 0.2,
    },
    Device {
        bell_hz: 2_400.0,
        bell_q: 1.5,
        drive_db: 12.0,
        ceiling: 0.6,
        swing: 0.0,
    },
    Device {
        bell_hz: 1_400.0,
        bell_q: 2.0,
        drive_db: 34.0,
        ceiling: 0.25,
        swing: 0.0,
    },
    Device {
        bell_hz: 1_100.0,
        bell_q: 2.5,
        drive_db: 32.0,
        ceiling: 0.3,
        swing: 0.35,
    },
];

/// Weiche Begrenzung bei 1 mit Steigung 1 in der Mitte.
fn soft(v: f32) -> f32 {
    v / (1.0 + v * v).sqrt()
}

/// Kennlinie des Geraets mit Steigung 1 in der Mitte, `u` zaehlt in Vielfachen der Grenze.
fn curve(device: usize, u: f32) -> f32 {
    match device {
        // Kohlemikrofon: weich, mit verschobenem Arbeitspunkt 0,5. Der Teiler ist die Steigung.
        0 => (soft(u + 0.5) - soft(0.5)) / 0.715_542,
        // Handy: bis 0,7 gerade, darueber ein kurzes Knie.
        1 => {
            let over = (u.abs() - 0.7) / 0.3;
            if over > 0.0 {
                (0.7 + 0.3 * over / (1.0 + over)).copysign(u)
            } else {
                u
            }
        }
        2 => u.clamp(-1.0, 1.0),
        // Megafon: oben hart bei 1, unten weich gegen -0,35.
        _ => {
            if u >= 0.0 {
                u.min(1.0)
            } else {
                u / (1.0 - u / 0.35)
            }
        }
    }
}

/// Kennlinien nach Gewicht gemischt, nur waehrend eines Wechsels sind es mehrere.
fn blend(weights: &[f32; 4], u: f32) -> f32 {
    let parts = weights.iter().enumerate().filter(|(_, w)| **w > 0.0);
    parts.map(|(device, w)| w * curve(device, u)).sum()
}

/// Mittel eines Werts der Geraete nach Gewicht.
fn weighted(weights: &[f32; 4], value: impl Fn(&Device) -> f32) -> f32 {
    DEVICES.iter().zip(weights).map(|(d, w)| w * value(d)).sum()
}

/// Werte der Kennlinie fuer ein Sample.
#[derive(Clone, Copy)]
struct Shape {
    weights: [f32; 4],
    /// Das Geraet, wenn gerade keines gewechselt wird, es spart die Mischung.
    only: Option<usize>,
    /// Verstaerkung vor und nach der Kennlinie.
    gain: f32,
    level: f32,
    /// 0 ist exakt linear.
    amount: f32,
    swing: f32,
}

impl Shape {
    /// Die Kennlinie des Geraets, im Wechsel beider.
    fn curve(&self, u: f32) -> f32 {
        match self.only {
            Some(device) => curve(device, u),
            None => blend(&self.weights, u),
        }
    }

    /// Was die Verzerrung zu `x` hinzufuegt, um den Arbeitspunkt `bias` mit dem Wert `rest`.
    fn added(&self, x: f32, bias: f32, rest: f32) -> f32 {
        if self.amount > 0.0 {
            let y = self.curve((x + bias) * self.gain) - rest;
            self.amount * (self.level * y - x)
        } else {
            0.0
        }
    }
}

/// Pegel hinter der Kennlinie, bei dem der Bezugston seinen Effektivwert behaelt.
fn match_level(gain: f32, swing: f32, weights: &[f32; 4]) -> f32 {
    const POINTS: usize = 32;
    let (mut sum, mut square) = (0.0, 0.0);
    for i in 0..POINTS {
        let s = (TAU * (i as f32 + 0.5) / POINTS as f32).sin();
        let y = blend(weights, (s + swing) * REFERENCE * gain);
        sum += y;
        square += y * y;
    }
    let mean = sum / POINTS as f32;
    let power = (square / POINTS as f32 - mean * mean).max(1e-12);
    REFERENCE * FRAC_1_SQRT_2 / power.sqrt()
}

/// Rundet die Wurzel des Betrags, leise Signale behalten so feinere Stufen.
fn crush(x: f32, steps: f32) -> f32 {
    let root = (x.abs().sqrt() * steps).round() / steps.max(1.0);
    (root * root).copysign(x)
}

/// Uebergang zwischen den Geraeten, auch mitten in einem Wechsel ohne Sprung.
#[derive(Clone, Copy)]
struct Fade {
    from: [f32; 4],
    to: usize,
    way: Ramp,
}

impl Fade {
    fn new(to: usize) -> Self {
        Self {
            from: [0.0; 4],
            to,
            way: Ramp::new(1.0, 1),
        }
    }

    fn weights(&self) -> [f32; 4] {
        let t = smoothstep(self.way.get());
        std::array::from_fn(|i| {
            let from = self.from.get(i).copied().unwrap_or(0.0);
            from * (1.0 - t) + if i == self.to { t } else { 0.0 }
        })
    }

    fn set(&mut self, to: usize, len: u32) {
        if to != self.to {
            self.from = self.weights();
            self.to = to;
            self.way = Ramp::new(0.0, len);
            self.way.set_target(1.0);
        }
    }
}

/// Leitungsrauschen und Knackser, so laut wie der Eingang.
#[derive(Clone, Copy)]
struct Line {
    envelope: f32,
    crackle: f32,
    random: u32,
    attack: f32,
    release: f32,
    decay: f32,
    /// Wahrscheinlichkeit eines Knacksers je Sample.
    chance: f32,
    /// Haelt das Rauschen im Band bei jeder Abtastrate gleich laut.
    hiss: f32,
}

impl Line {
    fn new(sr: f32) -> Self {
        Self {
            envelope: 0.0,
            crackle: 0.0,
            random: SEED,
            attack: coef(NOISE_SECS.0, sr),
            release: coef(NOISE_SECS.1, sr),
            decay: 1.0 - coef(CRACKLE_SECS, sr),
            chance: CRACKLES / sr,
            hiss: HISS * (sr / 48_000.0).sqrt(),
        }
    }

    fn reset(&mut self) {
        (self.envelope, self.crackle, self.random) = (0.0, 0.0, SEED);
    }

    /// Zufall von -1 bis 1 (xorshift).
    fn draw(&mut self) -> f32 {
        let mut x = self.random;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.random = x;
        (x as f32 / u32::MAX as f32) * 2.0 - 1.0
    }

    /// Ein Sample beim Eingangspegel `level`.
    fn tick(&mut self, level: f32) -> f32 {
        let k = if level > self.envelope {
            self.attack
        } else {
            self.release
        };
        self.envelope += k * (level - self.envelope);
        if self.envelope < NOISE_FLOOR && level < NOISE_FLOOR {
            self.envelope = 0.0;
        }
        let hiss = self.draw() * self.hiss;
        let (when, how) = (self.draw(), self.draw());
        self.crackle = flush_denormal(self.crackle * self.decay);
        if 0.5 * (when + 1.0) < self.chance {
            self.crackle = CRACKLE * (0.5 + 0.5 * how.abs()).copysign(how);
        }
        self.envelope * (hiss + self.crackle)
    }
}

/// Werte fuer ein Sample hinter der Kennlinie.
#[derive(Clone, Copy)]
struct After {
    grain: f32,
    steps: f32,
    capture: bool,
    noise: f32,
}

/// Mit wie viel Ueberabtastung die Kennlinie laeuft.
#[derive(Clone, Copy)]
enum Over {
    Four,
    Two,
    One,
}

impl Over {
    fn at(sr: f32) -> Self {
        if sr >= ONCE_FROM {
            Self::One
        } else if sr >= TWICE_FROM {
            Self::Two
        } else {
            Self::Four
        }
    }
}

/// Zustand eines Kanals.
struct Channel {
    high: [Biquad; 2],
    bell: Biquad,
    low: [Biquad; 2],
    over: Over,
    outer: First,
    inner: Second,
    /// Verzoegerung der Stufen, die [`Channel::over`] braucht.
    latency: usize,
    /// Signal vor der Kennlinie und Trockensignal, genutzt so weit wie die Latenz.
    clean: [f32; LATENCY],
    dry: [f32; LATENCY],
    pos: usize,
    held: f32,
    /// Pegel vor der Kennlinie und wie schnell er folgt.
    envelope: f32,
    follow: (f32, f32),
}

impl Channel {
    fn new(sr: f32) -> Self {
        let filter = |kind, hz, q| Biquad::new(sr, kind, hz, q, 0.0);
        let over = Over::at(sr);
        let (outer, inner) = (First::first(), Second::second());
        // Die zweite Stufe zaehlt in Samples der doppelten Rate.
        let latency = match over {
            Over::Four => outer.latency() + inner.latency() / 2,
            Over::Two => outer.latency(),
            Over::One => 0,
        };
        Self {
            high: BUTTER.map(|q| filter(FilterKind::HighPass, PARAMS[HIGH].default, q)),
            bell: filter(FilterKind::Peak, DEVICES[0].bell_hz, DEVICES[0].bell_q),
            low: BUTTER.map(|q| filter(FilterKind::LowPass, PARAMS[LOW].default, q)),
            over,
            outer,
            inner,
            latency,
            clean: [0.0; LATENCY],
            dry: [0.0; LATENCY],
            pos: 0,
            held: 0.0,
            envelope: 0.0,
            follow: (coef(SWING_SECS.0, sr), coef(SWING_SECS.1, sr)),
        }
    }

    fn reset(&mut self) {
        let filters = self.high.iter_mut().chain(&mut self.low);
        filters.chain([&mut self.bell]).for_each(Biquad::reset);
        self.outer.reset();
        self.inner.reset();
        self.clean = [0.0; LATENCY];
        self.dry = [0.0; LATENCY];
        (self.pos, self.held, self.envelope) = (0, 0.0, 0.0);
    }

    fn tune(&mut self, high: f32, low: f32, bell: (f32, f32, f32), jump: bool) {
        for (f, q) in self.high.iter_mut().zip(BUTTER) {
            f.set_params(high, q, 0.0);
        }
        for (f, q) in self.low.iter_mut().zip(BUTTER) {
            f.set_params(low, q, 0.0);
        }
        self.bell.set_params(bell.0, bell.1, bell.2);
        if jump {
            let filters = self.high.iter_mut().chain(&mut self.low);
            filters.chain([&mut self.bell]).for_each(Biquad::snap);
        }
    }

    /// Bearbeitetes und trockenes Signal, gleich verzoegert.
    fn tick(&mut self, input: f32, shape: &Shape, after: &After) -> (f32, f32) {
        let [high_in, high_out] = &mut self.high;
        let x = input.clamp(-INPUT_LIMIT, INPUT_LIMIT);
        let x = self.bell.process_sample(high_in.process_sample(x));
        let k = if x.abs() > self.envelope {
            self.follow.0
        } else {
            self.follow.1
        };
        self.envelope = flush_denormal(self.envelope + k * (x.abs() - self.envelope));
        let bias = shape.swing * self.envelope;
        let rest = shape.curve(bias * shape.gain);
        let added = match self.over {
            Over::Four => {
                let wide = self.outer.up(x).map(|x| {
                    let pair = self.inner.up(x).map(|x| shape.added(x, bias, rest));
                    self.inner.down(pair)
                });
                self.outer.down(wide)
            }
            Over::Two => {
                let wide = self.outer.up(x).map(|x| shape.added(x, bias, rest));
                self.outer.down(wide)
            }
            Over::One => shape.added(x, bias, rest),
        };
        let (mut clean, mut dry) = (x, input);
        // Ohne Latenz bleibt die Leitung ungenutzt.
        if self.latency > 0
            && let (Some(c), Some(d)) = (self.clean.get_mut(self.pos), self.dry.get_mut(self.pos))
        {
            std::mem::swap(c, &mut clean);
            std::mem::swap(d, &mut dry);
            self.pos = if self.pos + 1 < self.latency {
                self.pos + 1
            } else {
                0
            };
        }
        let mut y = clean + added;
        if after.capture {
            self.held = crush(y, after.steps);
        }
        y += after.grain * (self.held - y) + after.noise;
        let y = high_out.process_sample(y);
        let [a, b] = &mut self.low;
        (b.process_sample(a.process_sample(y)), dry)
    }
}

/// Telefon, Handy, Funk und Megafon, siehe Moduldoku.
pub struct Phone {
    sr: f32,
    steps: Steps,
    knobs: Knobs<9>,
    fade: Fade,
    /// Ob der letzte Schritt mitten in einem Wechsel lag, dann folgt noch einer.
    fading: bool,
    gain: Ramp,
    level: Ramp,
    amount: Ramp,
    swing: Ramp,
    grain: Ramp,
    grain_hz: Ramp,
    grain_steps: Ramp,
    noise: Ramp,
    output: Ramp,
    mix: Ramp,
    /// Stand des Haltens, ab 1 wird ein neuer Wert genommen.
    phase: f32,
    line: Line,
    channels: [Channel; 2],
}

impl Phone {
    /// Baut den Effekt.
    #[must_use]
    pub fn new(sample_rate: f32) -> Self {
        let sr = valid_rate(sample_rate).unwrap_or(48_000.0);
        let steps = Steps::new(sr);
        let ramp = steps.ramp(0.0);
        Self {
            sr,
            steps,
            knobs: Knobs::new(&PARAMS, steps.rate(sr)),
            fade: Fade::new(PARAMS[DEVICE].default as usize),
            fading: false,
            gain: ramp,
            level: ramp,
            amount: ramp,
            swing: ramp,
            grain: ramp,
            grain_hz: ramp,
            grain_steps: ramp,
            noise: ramp,
            output: ramp,
            mix: ramp,
            phase: 1.0,
            line: Line::new(sr),
            channels: [Channel::new(sr), Channel::new(sr)],
        }
    }

    /// Ein Rechenschritt: aus den Reglern werden Ziele, solange sie sich bewegen.
    fn step(&mut self) {
        let (moved, jump) = self.knobs.advance();
        if jump {
            self.fade.way.snap();
        }
        let fading = !self.fade.way.is_settled();
        if !(moved || fading || self.fading) {
            return;
        }
        self.fading = fading;
        let weights = self.fade.weights();
        let bell = (
            weighted(&weights, |d| d.bell_hz),
            weighted(&weights, |d| d.bell_q),
            NASAL_DB * self.knobs.get(NASAL),
        );
        let (high, low) = (self.knobs.get(HIGH), self.knobs.get(LOW));
        for ch in &mut self.channels {
            ch.tune(high, low, bell, jump);
        }
        let drive = self.knobs.get(DRIVE);
        let ceiling = weighted(&weights, |d| d.ceiling).max(0.05);
        let gain = db_gain(drive * weighted(&weights, |d| d.drive_db)) / ceiling;
        let swing = weighted(&weights, |d| d.swing);
        let grain = self.knobs.get(GRAIN);
        // Im Verhaeltnis zwischen den beiden Enden.
        let between = |(from, to): (f32, f32)| from * (to / from).powf(grain);
        for (ramp, value) in [
            (&mut self.gain, gain),
            (&mut self.level, match_level(gain, swing, &weights)),
            (&mut self.swing, swing),
            (&mut self.amount, (drive / FULL_AT).min(1.0)),
            (&mut self.grain, (grain / FULL_AT).min(1.0)),
            (&mut self.grain_hz, between(GRAIN_HZ)),
            (&mut self.grain_steps, between(GRAIN_STEPS)),
            (&mut self.noise, self.knobs.get(NOISE)),
            (&mut self.output, db_gain(self.knobs.get(OUTPUT))),
            (&mut self.mix, self.knobs.get(MIX)),
        ] {
            aim(ramp, value, jump);
        }
    }
}

impl Effect for Phone {
    fn reset(&mut self) {
        self.channels.iter_mut().for_each(Channel::reset);
        self.line.reset();
        self.phase = 1.0;
        self.fade.way.snap();
        self.fading = false;
        self.steps = Steps::new(self.sr);
        let mut knobs = Knobs::new(&PARAMS, self.steps.rate(self.sr));
        knobs.restart(&self.knobs);
        self.knobs = knobs;
    }

    fn set_sample_rate(&mut self, sr: f32) {
        if let Some(sr) = valid_rate(sr) {
            let mut next = Self::new(sr);
            next.knobs.restart(&self.knobs);
            next.fade = Fade::new(self.fade.to);
            *self = next;
        }
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right) {
            if self.steps.tick() {
                self.step();
            }
            self.fade.way.tick();
            let input = [sanitize(*l), sanitize(*r)];
            let shape = Shape {
                weights: self.fade.weights(),
                only: self.fade.way.is_settled().then_some(self.fade.to),
                gain: self.gain.tick(),
                level: self.level.tick(),
                amount: self.amount.tick(),
                swing: self.swing.tick(),
            };
            let capture = self.phase >= 1.0;
            if capture {
                self.phase -= 1.0;
            }
            self.phase += (self.grain_hz.tick() / self.sr).min(1.0);
            let level = linked_peak(input[0], input[1]).min(1.0);
            let after = After {
                grain: self.grain.tick(),
                steps: self.grain_steps.tick(),
                capture,
                noise: self.line.tick(level) * self.noise.tick(),
            };
            let (output, mix) = (self.output.tick(), self.mix.tick());
            for ((io, x), ch) in [l, r].into_iter().zip(input).zip(&mut self.channels) {
                let (wet, dry) = ch.tick(x, &shape, &after);
                *io = sanitize((dry * (1.0 - mix) + wet * mix) * output);
            }
        }
    }
}

impl RackEffect for Phone {
    fn params(&self) -> &'static [Param] {
        &PARAMS
    }

    fn set_param(&mut self, index: usize, value: f32) {
        self.knobs.set(index, value);
        if index == DEVICE
            && let Some(device) = PARAMS[DEVICE].accept(value)
        {
            let len = ramp_len(FADE_SECS, self.sr);
            self.fade.set(device as usize, len);
        }
    }

    fn latency_samples(&self) -> usize {
        let [left, _] = &self.channels;
        left.latency
    }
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
            assert!(d as f32 <= 0.004 * sr, "{sr}: {d}");
            assert_eq!(d, fx.max_latency_samples());
        }
        let d = Phone::new(SR).latency_samples();
        assert_eq!(measured_latency(&mut clean(&[(MIX, 0.0)])), d);
    }

    /// Uebliche Abtastraten.
    const RATES: [f32; 6] = [44_100.0, 48_000.0, 88_200.0, 96_000.0, 176_400.0, 192_000.0];

    fn at(sr: f32, values: &[(usize, f32)]) -> Phone {
        let mut fx = Phone::new(sr);
        for (index, value) in values {
            fx.set_param(*index, *value);
        }
        fx
    }

    /// Sinus mit der Spitze `level` bei der Abtastrate `sr`.
    fn sine_at(sr: f32, freq: f32, level: f32, secs: f32) -> Vec<f32> {
        (0..(sr * secs) as usize)
            .map(|i| level * (TAU * f64::from(freq) * i as f64 / f64::from(sr)).sin() as f32)
            .collect()
    }

    /// Pegel bei `freq` gegen den Ton `base` in dB ueber die letzten 0,2 s.
    fn tone_at(sr: f32, out: &[f32], freq: f32, base: f32) -> f32 {
        let tail = &out[out.len() - (sr * 0.2) as usize..];
        // `power_at` rechnet mit 48 kHz.
        let power = |f: f32| power_at(tail, f * SR / sr);
        to_db((power(freq) / power(base)).sqrt())
    }

    #[test]
    fn higher_rates_need_fewer_stages_and_less_delay() {
        for (sr, want) in RATES.into_iter().zip([9, 9, 8, 8, 0, 0]) {
            let mut fx = at(sr, &[(MIX, 0.0), (DRIVE, 1.0), (GRAIN, 1.0), (NOISE, 1.0)]);
            assert_eq!(fx.latency_samples(), want, "{sr}");
            assert_eq!(fx.max_latency_samples(), want, "{sr}");
            let x = scaled(&noise(4_800, 3), 0.9);
            assert_eq!(render(&mut fx, &x)[want..], x[..x.len() - want], "{sr}");
        }
    }

    #[test]
    fn the_curve_stays_aligned_with_the_clean_signal() {
        // Weit unter der Grenze ist die Kennlinie gerade, die Zerre aendert dann nur den Pegel.
        for sr in RATES {
            let x = sine_at(sr, 5_000.0, 1e-4, 0.5);
            let base = [(DEVICE, 2.0), (GRAIN, 0.0), (DRIVE, 0.0)];
            let plain = render(&mut at(sr, &base), &x);
            let driven = render(&mut at(sr, &[base[0], base[1], (DRIVE, 1.0)]), &x);
            let from = x.len() / 2;
            let (a, b) = (&plain[from..], &driven[from..]);
            let dot = |a: &[f32], b: &[f32]| -> f64 {
                a.iter()
                    .zip(b)
                    .map(|(a, b)| f64::from(*a) * f64::from(*b))
                    .sum()
            };
            let gain = (dot(a, b) / dot(a, a)) as f32;
            let rest: Vec<f32> = a.iter().zip(b).map(|(a, b)| b - gain * a).collect();
            let off = to_db(rms(&rest) / rms(b));
            println!("{sr}: {off:.1} dB daneben, Faktor {gain:.2}");
            assert!(off < -35.0, "{sr}: {off}");
        }
    }

    #[test]
    fn high_rates_alias_no_more_than_the_usual_ones() {
        for device in 0..4 {
            for freq in [5_100.0, 7_300.0] {
                let worst = |sr: f32| {
                    let values = [
                        (DEVICE, device as f32),
                        (LOW, 10_000.0),
                        (DRIVE, 1.0),
                        (GRAIN, 0.0),
                    ];
                    let out = render(&mut at(sr, &values), &sine_at(sr, freq, 0.5, 0.5));
                    (1..180)
                        .map(|k| k as f32 * 100.0)
                        .filter(|f| f % freq != 0.0)
                        .map(|f| tone_at(sr, &out, f, freq))
                        .fold(f32::MIN, f32::max)
                };
                // Jede Rate gegen die uebliche ihrer Familie, dort laeuft die Kennlinie gleich
                // schnell oder langsamer.
                for (base, high) in [
                    (44_100.0, [88_200.0, 176_400.0]),
                    (48_000.0, [96_000.0, 192_000.0]),
                ] {
                    let usual = worst(base);
                    for sr in high {
                        let got = worst(sr);
                        println!("Geraet {device}, {freq} Hz, {sr}: {got:.1} statt {usual:.1} dB");
                        assert!(got < usual + 1.0, "{device} {freq} {sr}: {got} {usual}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_sound_is_about_the_same_at_every_rate() {
        for device in 0..4 {
            let sound = |sr: f32| {
                let values = [
                    (DEVICE, device as f32),
                    (HIGH, 80.0),
                    (LOW, 10_000.0),
                    (NASAL, 0.0),
                    (DRIVE, 0.6),
                    (GRAIN, 0.0),
                ];
                let out = render(&mut at(sr, &values), &sine_at(sr, 500.0, 0.4, 0.5));
                let tail = &out[out.len() - (sr * 0.2) as usize..];
                let harmonics: [f32; 5] =
                    std::array::from_fn(|n| tone_at(sr, &out, 500.0 * (n + 2) as f32, 500.0));
                (to_db(rms(tail)), harmonics)
            };
            let (level, harmonics) = sound(48_000.0);
            for sr in RATES {
                let (other, got) = sound(sr);
                assert!(
                    (other - level).abs() < 0.3,
                    "{device} {sr}: {other} {level}"
                );
                for (n, (a, b)) in got.iter().zip(harmonics).enumerate() {
                    assert!(
                        b < -40.0 || (a - b).abs() < 1.5,
                        "{device} {sr} Oberton {}: {a} {b}",
                        n + 2
                    );
                }
            }
        }
    }

    #[test]
    fn no_knob_clicks_at_high_rates() {
        for sr in [96_000.0, 192_000.0] {
            checks::turn_every_knob(|| Box::new(Phone::new(sr)));
        }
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
            // In f64, eine Summe in f32 rauscht schon bei -55 dB.
            let tone = 2.0 * f64::from(power_at(tail, 700.0));
            let all = tail.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / tail.len() as f64;
            to_db(((all - tone).max(1e-20) / all).sqrt() as f32)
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
        for sr in [48_000.0, 96_000.0, 192_000.0] {
            let values = [(DEVICE, 3.0), (DRIVE, 0.7), (GRAIN, 0.5), (NOISE, 0.8)];
            let x = scaled(&noise(12_000, 4), 0.5);
            let whole = render(&mut at(sr, &values), &x);
            let mut fx = at(sr, &values);
            let mut parts = x.clone();
            for part in parts.chunks_mut(37) {
                fx.process(part, &mut part.to_vec());
            }
            assert_eq!(whole, parts, "{sr}");
            render(&mut fx, &noise(5_000, 9));
            fx.reset();
            assert_eq!(render(&mut fx, &x), whole, "{sr}");
        }
    }

    #[test]
    fn output_scales_the_finished_mix() {
        let x = scaled(&noise(9_600, 3), 0.4);
        for mix in [0.0, 0.5, 1.0] {
            let plain = render(&mut phone(&[(MIX, mix)]), &x);
            let down = render(&mut phone(&[(MIX, mix), (OUTPUT, -6.0)]), &x);
            let off = plain.iter().zip(&down).map(|(a, b)| a * db_gain(-6.0) - b);
            assert!(off.map(f32::abs).fold(0.0, f32::max) < 1e-6, "{mix}");
        }
        // Halb gemischt ist es das Mittel aus trocken und nass, beides vor dem Ausgang.
        let wet = render(&mut phone(&[]), &x);
        let half = render(&mut phone(&[(MIX, 0.5), (OUTPUT, 6.0)]), &x);
        for i in LATENCY..x.len() {
            let want = 0.5 * (x[i - LATENCY] + wet[i]) * db_gain(6.0);
            assert!((half[i] - want).abs() < 1e-6, "{i}: {} {want}", half[i]);
        }
    }

    #[test]
    fn the_reference_tone_keeps_its_level_at_the_curve() {
        // Filter weit offen und ohne Glocke, so kommt der Ton unveraendert an der Kennlinie an.
        let x = scaled(&sine(1_000.0, 28_800), REFERENCE);
        for device in 0..4 {
            for drive in [0.1, 0.25, 0.5, 1.0] {
                let mut fx = clean(&[
                    (DEVICE, device as f32),
                    (HIGH, 80.0),
                    (LOW, 10_000.0),
                    (NASAL, 0.0),
                    (DRIVE, drive),
                ]);
                let out = render(&mut fx, &x);
                let change = to_db(rms(&out[19_200..]) / rms(&x[19_200..]));
                assert!(change.abs() < 0.5, "{device} {drive}: {change}");
            }
        }
    }

    #[test]
    fn unequal_sides_sound_like_two_mono_runs() {
        // Ohne Rauschen, dessen Pegel gilt fuer beide Seiten.
        let build = || phone(&[(DEVICE, 3.0), (DRIVE, 0.7), (GRAIN, 0.5), (MIX, 0.8)]);
        let a = scaled(&noise(9_600, 4), 0.5);
        let b = scaled(&sine(700.0, 9_600), 0.1);
        let (mut l, mut r) = (a.clone(), b.clone());
        build().process(&mut l, &mut r);
        assert_eq!(l, render(&mut build(), &a));
        assert_eq!(r, render(&mut build(), &b));
    }

    #[test]
    fn a_new_sample_rate_sounds_like_a_new_effect() {
        let values = [(DEVICE, 3.0), (DRIVE, 0.7), (GRAIN, 0.5), (NOISE, 0.8)];
        let x = scaled(&noise(9_600, 4), 0.5);
        let mut changed = phone(&values[1..]);
        for sr in [44_100.0, 96_000.0, 8_000.0] {
            // Mitten im Geraetewechsel, danach gilt das neue Geraet ganz.
            changed.set_param(DEVICE, 1.0);
            render(&mut changed, &x);
            changed.set_param(DEVICE, 3.0);
            render(&mut changed, &x[..100]);
            changed.set_sample_rate(sr);
            let mut fresh = Phone::new(sr);
            for (i, v) in values {
                fresh.set_param(i, v);
            }
            assert_eq!(render(&mut changed, &x), render(&mut fresh, &x), "{sr}");
        }
    }

    #[test]
    #[ignore = "Messung, siehe probe::block_load"]
    fn block_load() {
        super::super::tuner::probe::block_load(|sr| Box::new(Phone::new(sr)));
    }
}
