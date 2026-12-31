//! Frei gezogene Zeilenhöhen ohne gpui (ADR 0094): Grenzen, Einrasten, die gemerkten Höhen
//! je Spur und was eine Zeile bei welcher Höhe noch zeigt.

use std::collections::BTreeMap;

use rustdaw_model::{Project, TrackId};

use super::track_list::SlotWindow;

/// Kleinste gezogene Höhe: Name, Farbstreifen, M und S bleiben erkennbar.
pub const MIN_ROW_H: f32 = 24.0;
/// Größte gezogene Höhe.
pub const MAX_ROW_H: f32 = 600.0;
/// So nah an einer üblichen Höhe rastet der Zug ein.
const SNAP_PX: f32 = 5.0;
/// Höhe eines Platzes samt Abstand in den Spalten INSERTS und SENDS.
const SLOT_PITCH: f32 = 23.0;
/// Höhe eines Platzes ohne Abstand.
const SLOT_H: f32 = 20.0;
/// Alle Plätze einer Spur.
const SLOTS: usize = 10;
/// Ab dieser Höhe bleibt der Inhalt oben, darunter steht er mittig.
const TOP_ALIGNED_H: f32 = 128.0;
/// Rand oben und unten zusammen, wenn die Plätze oben stehen.
const TOP_PADDING: f32 = 16.0;

/// Eine Höhe in den Grenzen, auf ganze Pixel gerundet.
pub fn clamp_height(height: f32) -> f32 {
    if height.is_nan() {
        return MIN_ROW_H;
    }
    height.round().clamp(MIN_ROW_H, MAX_ROW_H)
}

/// Rastet `height` auf die nächste der üblichen Höhen `marks`, wenn sie nah genug ist.
pub fn snap_height(height: f32, marks: &[f32]) -> f32 {
    let height = clamp_height(height);
    marks
        .iter()
        .copied()
        .filter(|mark| (height - mark).abs() <= SNAP_PX)
        .min_by(|a, b| (height - a).abs().total_cmp(&(height - b).abs()))
        .unwrap_or(height)
}

/// Die frei gezogenen Höhen. Spuren ohne Eintrag haben die übliche Höhe.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RowSizes {
    tracks: BTreeMap<TrackId, f32>,
    master: Option<f32>,
}

impl RowSizes {
    /// Die eigene Höhe der Spur.
    pub fn track(&self, track: TrackId) -> Option<f32> {
        self.tracks.get(&track).copied()
    }

    /// Die eigene Höhe der Master Zeile.
    pub fn master(&self) -> Option<f32> {
        self.master
    }

    /// Setzt die Höhe der Spur, `None` ist wieder die übliche.
    pub fn set_track(&mut self, track: TrackId, height: Option<f32>) {
        match height {
            Some(h) => {
                self.tracks.insert(track, clamp_height(h));
            }
            None => {
                self.tracks.remove(&track);
            }
        }
    }

    /// Setzt die Höhe der Master Zeile.
    pub fn set_master(&mut self, height: Option<f32>) {
        self.master = height.map(clamp_height);
    }

    /// Die Höhen als eine Zeile ohne Leerzeichen, etwa `m:180,3:60`, nur für Spuren von
    /// `project`. Leer ohne eigene Höhen.
    pub fn encode(&self, project: &Project) -> String {
        let master = self.master.map(|h| format!("m:{h}"));
        let tracks = self
            .tracks
            .iter()
            .filter(|(id, _)| project.track(**id).is_some())
            .map(|(id, h)| format!("{}:{h}", id.0));
        master
            .into_iter()
            .chain(tracks)
            .collect::<Vec<_>>()
            .join(",")
    }

    /// Liest [`RowSizes::encode`]. Unbrauchbare Teile werden übergangen.
    pub fn decode(text: &str) -> Self {
        let mut sizes = Self::default();
        for part in text.split(',') {
            let Some((key, value)) = part.split_once(':') else {
                continue;
            };
            let Some(height) = value.parse::<f32>().ok().filter(|h| h.is_finite()) else {
                continue;
            };
            if key == "m" {
                sizes.set_master(Some(height));
            } else if let Ok(id) = key.parse() {
                sizes.set_track(TrackId(id), Some(height));
            }
        }
        sizes
    }
}

/// Wie viel der Spurkopf zeigt. Die Stufen bauen aufeinander auf: zuerst fällt der Regler weg,
/// dann der Automationsmodus, dann "Ansicht", zuletzt steht alles in einer Reihe.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum HeadTier {
    /// Name, Aufnahme, S und M in einer Reihe.
    Row,
    /// Name, darunter die Knöpfe.
    Buttons,
    /// Dazu "Ansicht".
    View,
    /// Dazu der Automationsmodus.
    Mode,
    /// Dazu der Lautstärke Regler.
    Full,
}

/// Stufe des Spurkopfs bei einer Zeile der Höhe `height`.
pub fn head_tier(height: f32) -> HeadTier {
    match height {
        h if h >= 114.0 => HeadTier::Full,
        h if h >= 96.0 => HeadTier::Mode,
        h if h >= 72.0 => HeadTier::View,
        h if h >= 48.0 => HeadTier::Buttons,
        _ => HeadTier::Row,
    }
}

/// Wie viele Teile die Zelle I/O zeigt: Eingang, Ausgang, Vol, Pan in dieser Reihenfolge.
pub fn io_parts(height: f32) -> usize {
    match height {
        h if h >= 98.0 => 4,
        h if h >= 80.0 => 3,
        h if h >= 48.0 => 2,
        _ => 0,
    }
}

/// Wie viele Plätze untereinander in eine Zeile der Höhe `height` passen, mindestens einer.
pub fn slot_capacity(height: f32) -> usize {
    ((height / SLOT_PITCH) as usize).clamp(1, SLOTS)
}

/// Die gezeigten Plätze einer Spalte.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlotView {
    /// Die Plätze von oben nach unten.
    pub slots: Vec<usize>,
    /// Belegte Plätze, die wegen der Höhe fehlen.
    pub hidden: usize,
}

/// Die Plätze der Spalte mit dem Fenster `window` in einer Zeile der Höhe `height`. Ohne eigene
/// Höhe (`custom` falsch) gilt das Fenster. Mit mehr Höhe kommen weitere Plätze dazu, mit
/// weniger zuerst die belegten.
pub fn slot_view(window: SlotWindow, height: f32, custom: bool, used: &[bool]) -> SlotView {
    let range = window.range();
    if !custom {
        return SlotView {
            slots: range.collect(),
            hidden: 0,
        };
    }
    let capacity = slot_capacity(height);
    if capacity >= range.len() {
        let end = range.end.max(capacity);
        let start = match window {
            SlotWindow::FJ => end.min(SLOTS).saturating_sub(capacity).min(range.start),
            SlotWindow::AE | SlotWindow::All => range.start,
        };
        return SlotView {
            slots: (start..end.min(SLOTS)).collect(),
            hidden: 0,
        };
    }
    let is_used = |slot: &usize| used.get(*slot).copied().unwrap_or(false);
    let mut slots: Vec<usize> = range.clone().filter(is_used).take(capacity).collect();
    let free: Vec<usize> = range
        .clone()
        .filter(|s| !is_used(s))
        .take(capacity - slots.len())
        .collect();
    slots.extend(free);
    slots.sort_unstable();
    let hidden = range.filter(is_used).count() - slots.iter().filter(|s| is_used(s)).count();
    SlotView { slots, hidden }
}

/// Freier Platz unter `count` Plätzen, damit sie bei hohen Zeilen oben stehen. Niedrige Zeilen
/// stellen sie mittig.
pub fn slot_below(height: f32, count: usize) -> f32 {
    if height <= TOP_ALIGNED_H || count == 0 {
        return 0.0;
    }
    let content = count as f32 * SLOT_PITCH - (SLOT_PITCH - SLOT_H);
    (height - TOP_PADDING - content).max(0.0)
}
