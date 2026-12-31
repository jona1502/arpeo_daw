//! Die Abhörstufe am Ende des Live Ausgangs und die Korrelation des Masters (ADR 0098).
//!
//! Beides gehört nur zum Hören und Ansehen. Die Abhörstufe (Mono, Dim) wirkt hinter allen
//! Abgriffen der Engine (Lautheit, Pegel, True Peak, Spektrum, Mitschnitt), die Korrelation misst
//! den Master Ausgang davor. Eine Engine ohne [`ListenControl`] der Brücke (Export, Stems,
//! Einfrieren, Bounce) bleibt immer unberührt.
//!
//! Läuft im Audio Thread: keine Allokation, keine Sperre, keine Ausgabe, kein Panic.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, AtomicU32, Ordering};

use rustdaw_dsp::smooth::Ramp;

/// Absenkung von Dim in dB.
pub const DIM_DB: f32 = -20.0;
/// [`DIM_DB`] als Faktor.
const DIM_GAIN: f32 = 0.1;
const MONO: u8 = 1;
const DIM: u8 = 2;

/// Zeitkonstante der Korrelation in Sekunden.
const CORRELATION_SECONDS: f64 = 0.3;
/// Mittlere Leistung, unter der beide Seiten als still gelten (-70 dBFS).
const SILENCE_POWER: f64 = 1e-7;

/// Schalter für Mono und Dim. Klonen teilt sie, jeder Thread darf setzen.
#[derive(Clone, Debug, Default)]
pub struct ListenControl(Arc<AtomicU8>);

impl ListenControl {
    /// Setzt beide Schalter. Die Engine liest sie einmal je `render`.
    pub fn set(&self, mono: bool, dim: bool) {
        let word = if mono { MONO } else { 0 } | if dim { DIM } else { 0 };
        self.0.store(word, Ordering::Relaxed);
    }

    /// Mono und Dim.
    pub fn get(&self) -> (bool, bool) {
        let word = self.0.load(Ordering::Relaxed);
        (word & MONO != 0, word & DIM != 0)
    }
}

/// Die Stufe in der Engine: Anteil der Summe und Faktor als Rampen.
#[derive(Debug)]
pub(crate) struct ListenStage {
    control: ListenControl,
    mono: Ramp,
    gain: Ramp,
}

impl ListenStage {
    /// Stufe im Zustand aus, eine Änderung dauert `ramp` Frames.
    pub(crate) fn new(ramp: u32) -> Self {
        Self {
            control: ListenControl::default(),
            mono: Ramp::new(0.0, ramp),
            gain: Ramp::new(1.0, ramp),
        }
    }

    /// Hängt die Schalter der Brücke ein.
    pub(crate) fn set_control(&mut self, control: ListenControl) {
        self.control = control;
    }

    /// Liest die Schalter, einmal je Block. Mit `snap` (noch kein Frame gerendert) ohne Rampe.
    pub(crate) fn update(&mut self, snap: bool) {
        let (mono, dim) = self.control.get();
        self.mono.set_target(if mono { 1.0 } else { 0.0 });
        self.gain.set_target(if dim { DIM_GAIN } else { 1.0 });
        if snap {
            self.mono.snap();
            self.gain.snap();
        }
    }

    /// Wendet die Stufe an. Ausgeschaltet und am Ziel fasst sie nichts an (bitgleich).
    pub(crate) fn process(&mut self, frames: &mut [[f32; 2]]) {
        if self.mono.is_settled()
            && self.gain.is_settled()
            && self.mono.get() == 0.0
            && self.gain.get() == 1.0
        {
            return;
        }
        for frame in frames {
            let (mono, gain) = (self.mono.tick(), self.gain.tick());
            let [l, r] = *frame;
            let mid = 0.5 * (l + r);
            // Ganz in Mono sind beide Seiten genau gleich.
            let [l, r] = if mono >= 1.0 {
                [mid, mid]
            } else {
                [l + (mid - l) * mono, r + (mid - r) * mono]
            };
            *frame = [l * gain, r * gain];
        }
    }
}

/// Lesezugriff auf die Korrelation, für jeden Thread.
#[derive(Clone, Debug)]
pub struct CorrelationReader(Arc<AtomicU32>);

impl CorrelationReader {
    /// Korrelation von -1 (gegenphasig) bis +1 (gleich), `None` bei Stille.
    pub fn read(&self) -> Option<f32> {
        let value = f32::from_bits(self.0.load(Ordering::Relaxed));
        value.is_finite().then_some(value)
    }
}

/// Gleitende Leistungen beider Seiten und ihres Produkts.
#[derive(Debug)]
pub(crate) struct Correlation {
    out: Arc<AtomicU32>,
    tau_frames: f64,
    lr: f64,
    ll: f64,
    rr: f64,
}

impl Correlation {
    pub(crate) fn new(sample_rate: f32) -> Self {
        Self {
            out: Arc::new(AtomicU32::new(f32::NAN.to_bits())),
            tau_frames: CORRELATION_SECONDS * f64::from(sample_rate),
            lr: 0.0,
            ll: 0.0,
            rr: 0.0,
        }
    }

    pub(crate) fn reader(&self) -> CorrelationReader {
        CorrelationReader(Arc::clone(&self.out))
    }

    /// Nimmt ein Stück des Master Ausgangs auf und veröffentlicht den neuen Wert.
    pub(crate) fn add(&mut self, frames: &[[f32; 2]]) {
        if frames.is_empty() {
            return;
        }
        let (mut lr, mut ll, mut rr) = (0.0f64, 0.0f64, 0.0f64);
        for &[l, r] in frames {
            let (l, r) = (f64::from(l), f64::from(r));
            lr += l * r;
            ll += l * l;
            rr += r * r;
        }
        let n = frames.len() as f64;
        let keep = (-n / self.tau_frames).exp();
        let take = (1.0 - keep) / n;
        self.lr = self.lr * keep + lr * take;
        self.ll = self.ll * keep + ll * take;
        self.rr = self.rr * keep + rr * take;
        let value = if self.ll.max(self.rr) < SILENCE_POWER {
            f32::NAN
        } else {
            let below = (self.ll * self.rr).sqrt();
            // Nur eine Seite klingt: kein Zusammenhang, nicht 0 durch 0.
            if below > 1e-12 {
                (self.lr / below).clamp(-1.0, 1.0) as f32
            } else {
                0.0
            }
        };
        self.out.store(value.to_bits(), Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn run(f: impl Fn(usize) -> [f32; 2]) -> Option<f32> {
        let mut c = Correlation::new(SR);
        let reader = c.reader();
        let frames: Vec<[f32; 2]> = (0..48_000).map(f).collect();
        for chunk in frames.chunks(256) {
            c.add(chunk);
        }
        reader.read()
    }

    fn wave(i: usize, hz: f32) -> f32 {
        (std::f32::consts::TAU * hz * i as f32 / SR).sin() * 0.5
    }

    #[test]
    fn equal_opposite_unrelated_silent_and_one_sided() {
        let near = |v: Option<f32>, want: f32| (v.expect("Wert") - want).abs() < 0.02;
        assert!(near(run(|i| [wave(i, 220.0); 2]), 1.0));
        assert!(near(run(|i| [wave(i, 220.0), -wave(i, 220.0)]), -1.0));
        assert!(near(run(|i| [wave(i, 220.0), wave(i, 330.0)]), 0.0));
        assert_eq!(run(|i| [wave(i, 220.0), 0.0]), Some(0.0));
        assert_eq!(run(|_| [0.0; 2]), None);
    }

    #[test]
    fn the_stage_sums_opposite_sides_to_nothing() {
        let control = ListenControl::default();
        control.set(true, false);
        assert_eq!(control.get(), (true, false));
        let mut stage = ListenStage::new(4);
        stage.set_control(control);
        stage.update(true);
        let mut frames = [[0.5, -0.5], [1.0, 0.0]];
        stage.process(&mut frames);
        assert_eq!(frames, [[0.0, 0.0], [0.5, 0.5]]);
    }
}
