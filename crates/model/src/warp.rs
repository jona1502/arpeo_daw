//! Original Tempo eines Audio Clips (ADR 0041): was das Material ist und ob es folgt.

use serde::{Deserialize, Serialize};

use crate::time::{MAX_BPM, MIN_BPM, Tick};

/// Verfahren, mit dem ein folgender Clip gedehnt wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WarpQuality {
    /// Für Schlagzeug und Rhythmisches (WSOLA, ADR 0025).
    #[default]
    Beats,
    /// Für Töne und Flächen (Phase Vocoder, ADR 0033).
    Tonal,
}

/// Tempo Bezug eines Audio Clips. Ein Clip ohne (`None`) verhält sich wie bisher.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Warp {
    /// Tempo des Materials, zwischen [`MIN_BPM`] und [`MAX_BPM`].
    pub source_bpm: f64,
    /// Ob der Clip dem Projekt Tempo folgt (gedehnt wird), sonst nur Angabe.
    #[serde(default)]
    pub follow: bool,
    /// Verfahren beim Dehnen.
    #[serde(default)]
    pub quality: WarpQuality,
}

impl Warp {
    /// Tempo Bezug mit auf den erlaubten Bereich begrenztem `source_bpm`; `None`, wenn das
    /// Tempo keine endliche Zahl ist.
    #[must_use]
    pub fn new(source_bpm: f64, follow: bool, quality: WarpQuality) -> Option<Self> {
        source_bpm.is_finite().then(|| Self {
            source_bpm: source_bpm.clamp(MIN_BPM, MAX_BPM),
            follow,
            quality,
        })
    }
}

/// Warp Marker (ADR 0080): diese Stelle im Material klingt an dieser Stelle des Clips.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WarpMarker {
    /// Stelle im Material in Sekunden ab dem Anfang der Datei.
    pub source_seconds: f64,
    /// Inhaltszeit in Ticks, ohne Schleife ab dem Clip Beginn
    /// ([`crate::Clip::content_position`]).
    pub tick: Tick,
}

/// Die Stelle im Material in Sekunden zur Inhaltszeit `tick`: zwischen zwei Markern gerade,
/// davor und dahinter mit der Steigung des äußeren Abschnitts. `markers` müssen wie nach
/// `tidy_markers` steigen. `None` mit weniger als zwei Markern.
#[must_use]
pub fn source_at(markers: &[WarpMarker], tick: Tick) -> Option<f64> {
    let last_segment = markers.len().checked_sub(2)?;
    let after = markers.partition_point(|m| m.tick <= tick);
    let i = after.saturating_sub(1).min(last_segment);
    let (a, b) = (markers.get(i)?, markers.get(i + 1)?);
    let span = b.tick.0 as f64 - a.tick.0 as f64;
    if span <= 0.0 {
        return Some(a.source_seconds);
    }
    let along = (tick.0 as f64 - a.tick.0 as f64) / span;
    Some(a.source_seconds + along * (b.source_seconds - a.source_seconds))
}

/// Bringt Marker in ihre Ordnung: nach Tick sortiert, was nicht in beiden Werten steigt oder
/// keine endliche Zahl ist, fällt weg, ein einzelner auch. Gibt an, ob sich etwas geändert hat.
pub(crate) fn tidy_markers(markers: &mut Vec<WarpMarker>) -> bool {
    let before = markers.len();
    let sorted = markers.is_sorted_by_key(|m| m.tick);
    markers.sort_by_key(|m| m.tick);
    let mut last: Option<WarpMarker> = None;
    markers.retain(|m| {
        let ok = m.source_seconds.is_finite()
            && last.is_none_or(|l| m.tick > l.tick && m.source_seconds > l.source_seconds);
        if ok {
            last = Some(*m);
        }
        ok
    });
    if markers.len() < 2 {
        markers.clear();
    }
    !sorted || markers.len() != before
}
