//! Der Lautheitsmesser im Insert Platz (ADR 0076): laesst das Signal durch und reicht eine Kopie
//! an den Messthread der `app`.
//!
//! Ring und Marken sind die des Master Abgriffs ([`crate::tap`]). Er entsteht mit der Instanz auf
//! der Sendeseite (`CommandSender::collect_meters`) und nur dort: Export, Bounce und Einfrieren
//! bauen Instanzen ohne Ring, sie kosten nichts.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use rustdaw_dsp::effect::Effect;
use rustdaw_dsp::rack::RackEffect;
use rustdaw_dsp::rack::loudness::Loudness;

use crate::insert::InsertTarget;
use crate::tap::{Lane, MasterTap, TAP_FRAMES, lane};

/// Leseseite eines Lautheitsmessers, der gerade in einen Platz gesetzt wurde.
#[derive(Debug)]
pub struct SlotMeter {
    pub target: InsertTarget,
    pub slot: usize,
    /// Die Frames des Platzes.
    pub tap: MasterTap,
    keep: Arc<AtomicBool>,
}

impl SlotMeter {
    /// Ob die Werte Start und Sprung ueberleben sollen ("Werte behalten"), aus jedem Thread.
    pub fn keeps(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.keep)
    }
}

/// Die Instanz im Platz.
#[derive(Debug, Default)]
pub struct MeterFx {
    fx: Loudness,
    lane: Option<Lane>,
    keep: Arc<AtomicBool>,
    /// Das angekuendigte Stueck des Songs, das noch nicht angekommen ist.
    at: Option<Spot>,
}

/// Ein Stueck des Songs, wie [`MeterFx::locate`] es ankuendigt.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Spot {
    pub(crate) tick: f64,
    pub(crate) ticks_per_frame: f64,
    /// Latenz des Wegs davor in Frames.
    pub(crate) late: usize,
    /// Laenge, solange der Song laeuft, sonst 0.
    pub(crate) frames: usize,
}

impl MeterFx {
    /// Eine Instanz mit Ring, ausserhalb des Audio Threads.
    pub(crate) fn tapped(sample_rate: f32, target: InsertTarget, slot: usize) -> (Self, SlotMeter) {
        let (lane, tap) = lane(sample_rate, TAP_FRAMES);
        let fx = Self {
            lane: Some(lane),
            ..Self::default()
        };
        let keep = Arc::clone(&fx.keep);
        let meter = SlotMeter {
            target,
            slot,
            tap,
            keep,
        };
        (fx, meter)
    }

    /// Kuendigt ein Stueck des Songs an, die Marke entsteht erst mit seinen Frames. Kam das vorige
    /// nie an, schlief die Kette: der Messer bekommt dafuer Stille, sonst fehlte die Pause in
    /// Momentan, Kurzzeit und Verlauf. Ohne Allokation, Sperre oder Panic.
    pub(crate) fn locate(&mut self, spot: Spot) {
        if let (Some(missed), Some(lane)) = (self.at.replace(spot), &mut self.lane)
            && missed.frames > 0
        {
            lane.mark(missed.tick, missed.ticks_per_frame, missed.late);
            lane.write_silence(missed.frames);
        }
    }

    /// Im Bypass hoert der Messer nichts, auch keine Stille.
    pub(crate) fn skip(&mut self) {
        self.at = None;
    }

    pub(crate) fn set_param(&mut self, index: usize, value: f32) {
        self.fx.set_param(index, value);
        self.keep.store(self.fx.keeps(), Ordering::Relaxed);
    }

    /// Laesst das Stueck durch und kopiert es in den Ring, ohne Allokation, Sperre oder Panic.
    pub(crate) fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.fx.process(left, right);
        if let Some(lane) = &mut self.lane {
            if let Some(spot) = self.at.take() {
                lane.mark(spot.tick, spot.ticks_per_frame, spot.late);
            }
            lane.write_pair(left, right);
        }
    }
}
