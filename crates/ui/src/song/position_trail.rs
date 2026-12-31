//! Wo der Song zu einem gerade vergangenen Zeitpunkt stand (ADR 0081).
//!
//! Reine Logik ohne gpui. Live Noten tragen ihre Ankunftszeit, die Oberfläche holt sie aber erst
//! mit ihrem nächsten Takt ab. Sie legt dafür bei jedem Takt eine Probe der gehörten Position ab
//! und rechnet von der Probe nach dem Anschlag mit dem Tempo zurück.

use std::collections::VecDeque;
use std::time::Instant;

use rustdaw_model::{PPQ, Tick};

/// Proben, die aufgehoben werden: rund eine Sekunde bei 60 Takten der Oberfläche.
const SAMPLES: usize = 64;

/// Die gehörte Position zu einem Zeitpunkt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sample {
    /// Zeitpunkt der Probe.
    pub at: Instant,
    /// Abspielkopf, im Stand die Stelle, an der er wartet.
    pub tick: Tick,
    /// Ob die Position lief (nicht gestoppt, kein Vorzähler, kein Laden).
    pub running: bool,
}

/// Die letzten Proben, älteste zuerst.
#[derive(Clone, Debug, Default)]
pub struct Trail {
    samples: VecDeque<Sample>,
}

impl Trail {
    /// Legt eine Probe ab, die nicht älter ist als die letzte.
    pub fn push(&mut self, sample: Sample) {
        if self.samples.len() == SAMPLES {
            self.samples.pop_front();
        }
        self.samples.push_back(sample);
    }

    /// Vergisst alles, nach einem Sprung.
    pub fn clear(&mut self) {
        self.samples.clear();
    }

    /// Die Position zum Zeitpunkt `at` und ob sie dort lief, `None` ohne Probe. `bpm` ist das
    /// Tempo dort, `looped` die Schleife, wenn sie an ist.
    pub fn at(&self, at: Instant, bpm: f64, looped: Option<(Tick, Tick)>) -> Option<(Tick, bool)> {
        let after = self.samples.iter().position(|s| s.at >= at);
        let Some(i) = after else {
            // Jünger als jede Probe: die letzte gilt.
            return self.samples.back().map(|s| (s.tick, s.running));
        };
        let next = self.samples[i];
        let prev = i.checked_sub(1).map(|i| self.samples[i]);
        let per_second = bpm / 60.0 * PPQ as f64;
        let ticks = |from: Instant, to: Instant| {
            (to.saturating_duration_since(from).as_secs_f64() * per_second).round() as i64
        };
        let back = next.tick.0 as i64 - ticks(at, next.at);
        let Some(prev) = prev else {
            return Some((Tick(back.max(0) as u64), next.running));
        };
        let forward = prev.tick.0 as i64 + ticks(prev.at, at);
        Some(match (prev.running, next.running) {
            // Dazwischen angehalten: bis dahin lief die Position weiter.
            (true, false) => (Tick(forward as u64), true),
            (false, false) => (next.tick, false),
            // Dazwischen gestartet: davor stand sie.
            (false, true) if back < prev.tick.0 as i64 => (prev.tick, false),
            (true, true) if next.tick < prev.tick => {
                let tick = match looped {
                    // Vor dem Sprung an den Schleifenanfang: am Ende des alten Durchgangs.
                    Some((start, end)) if back < start.0 as i64 => {
                        (end.0 as i64 - (start.0 as i64 - back)).max(prev.tick.0 as i64)
                    }
                    None if back < 0 => forward,
                    _ => back,
                };
                (Tick(tick.max(0) as u64), true)
            }
            // Zwischen den Proben, auch wenn der Kopf nachgeführt wurde.
            _ => {
                let low = prev.tick.0.min(next.tick.0);
                (Tick((back.max(0) as u64).clamp(low, next.tick.0)), true)
            }
        })
    }
}

#[cfg(test)]
#[path = "position_trail_tests.rs"]
mod tests;
