//! Wo im Material ein gewarpter Clip gerade steht, ohne gpui (ADR 0090).
//!
//! Warp Marker ordnen Inhaltszeit (Ticks) und Material (Sekunden) einander zu, gespielt wird in
//! Sekunden. [`curve`] macht daraus mit der Tempo Karte eine stückweise gerade Zuordnung
//! "Sekunden der gerechneten Fassung zu Sekunden des Materials" ([`WarpCurve`]). Die app dehnt
//! danach, der Plan spielt die Fassung ab `offset` in Ticks wie eine gewöhnliche Datei.
//!
//! Die Fassung deckt die ganze Datei ab und hängt an keiner Kante des Clips: Trimmen, Teilen und
//! Verschieben bei gleichem Tempo rechnen nicht neu.

use std::hash::{Hash, Hasher};
use std::sync::Arc;

use rustdaw_model::{Clip, ClipContent, PPQ, TempoMap, Tick, WarpMarker};

use crate::song::pitch::FileLength;

/// Kleinstes Verhältnis Zeitleiste zu Material eines Abschnitts.
pub const MIN_RATIO: f64 = 0.25;
/// Größtes Verhältnis Zeitleiste zu Material eines Abschnitts.
pub const MAX_RATIO: f64 = 4.0;
/// Stützpunkte, die so genau auf der Geraden ihrer Nachbarn liegen, fallen weg (Sekunden).
const COLLINEAR_SECONDS: f64 = 0.000_1;

/// Sekunden je Tick an der Stelle `tick`.
fn tick_seconds(map: &TempoMap, tick: Tick) -> f64 {
    60.0 / map.tempo_at(tick) / PPQ as f64
}

/// Sekunden seit Tick 0 an der gebrochenen Stelle `tick`, auch vor Tick 0.
pub(crate) fn seconds_at(map: &TempoMap, tick: f64) -> f64 {
    if tick <= 0.0 {
        return tick * tick_seconds(map, Tick::ZERO);
    }
    // `as` sättigt.
    let base = Tick(tick.floor() as u64);
    map.tick_to_seconds(base) + (tick - base.0 as f64) * tick_seconds(map, base)
}

/// Umkehrung von [`seconds_at`].
pub(crate) fn tick_at(map: &TempoMap, seconds: f64) -> f64 {
    if seconds <= 0.0 {
        return seconds / tick_seconds(map, Tick::ZERO);
    }
    let base = map.seconds_to_tick(seconds);
    base.0 as f64 + (seconds - map.tick_to_seconds(base)) / tick_seconds(map, base)
}

/// Der Wert von `to` an der Stelle `x` von `from` auf dem Streckenzug `points`, außerhalb mit
/// der Steigung des äußeren Abschnitts.
fn along<T>(points: &[T], x: f64, from: impl Fn(&T) -> f64, to: impl Fn(&T) -> f64) -> Option<f64> {
    let last = points.len().checked_sub(2)?;
    let after = points.partition_point(|p| from(p) <= x);
    let i = after.saturating_sub(1).min(last);
    let (a, b) = (points.get(i)?, points.get(i + 1)?);
    let span = from(b) - from(a);
    if span <= 0.0 {
        return Some(to(a));
    }
    Some(to(a) + (x - from(a)) / span * (to(b) - to(a)))
}

/// Wie [`rustdaw_model::source_at`], für gebrochene Ticks auch vor 0.
#[must_use]
pub fn source_at_tick(markers: &[WarpMarker], tick: f64) -> Option<f64> {
    along(markers, tick, |m| m.tick.0 as f64, |m| m.source_seconds)
}

/// Die Inhaltszeit, an der die Stelle `seconds` des Materials klingt.
#[must_use]
pub fn tick_at_source(markers: &[WarpMarker], seconds: f64) -> Option<f64> {
    along(markers, seconds, |m| m.source_seconds, |m| m.tick.0 as f64)
}

/// Die Warp Marker eines Audio Clips, `None` ohne (weniger als zwei).
#[must_use]
pub fn markers_of(clip: &Clip) -> Option<&[WarpMarker]> {
    match &clip.content {
        ClipContent::Audio { markers, .. } if markers.len() >= 2 => Some(markers),
        _ => None,
    }
}

/// Länge des Inhalts, den die Marker beschreiben: ein Durchlauf der Schleife, sonst der Clip.
#[must_use]
pub fn content_len(clip: &Clip) -> Tick {
    clip.loop_len.filter(|l| l.0 > 0).unwrap_or(clip.length)
}

/// Der Tick der Zeitleiste, an dem die Inhaltszeit 0 liegt (kann vor Tick 0 sein).
pub(crate) fn content_origin(clip: &Clip) -> f64 {
    let phase = if clip.loop_len.is_some_and(|l| l.0 > 0) {
        clip.loop_phase.0
    } else {
        0
    };
    clip.start.0 as f64 - phase as f64
}

/// `offset` eines Clips als Sekunden im Material, wie der Plan Bauer.
#[must_use]
pub fn offset_seconds(file: FileLength, map: &TempoMap, offset: Tick) -> f64 {
    if file.ticks.0 > 0 && file.seconds > 0.0 {
        offset.0 as f64 / file.ticks.0 as f64 * file.seconds
    } else {
        map.tick_to_seconds(offset)
    }
}

/// Die Stelle im Material zur Inhaltszeit `tick`, mit Markern aus ihnen, sonst ab `offset` mit
/// der Zeit der Zeitleiste.
#[must_use]
pub fn source_of(clip: &Clip, file: FileLength, map: &TempoMap, tick: f64) -> f64 {
    if let Some(source) = markers_of(clip).and_then(|m| source_at_tick(m, tick)) {
        return source;
    }
    let origin = content_origin(clip);
    offset_seconds(file, map, clip.offset) + seconds_at(map, origin + tick)
        - seconds_at(map, origin)
}

/// Stückweise gerade Zuordnung Fassung zu Material, in Mikrosekunden.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WarpCurve {
    /// `(Fassung, Material)`, beide steigend, das erste Fassungs Feld ist 0. Material außerhalb
    /// der Datei ist Stille.
    points: Arc<[(i64, i64)]>,
    /// Dauer eines Ticks in Nanosekunden, in dem `offset` in der Fassung zählt.
    tick_ns: u64,
}

impl Hash for WarpCurve {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.points.hash(state);
        self.tick_ns.hash(state);
    }
}

impl WarpCurve {
    /// Die Stützpunkte `(Fassung, Material)` in Mikrosekunden.
    #[must_use]
    pub fn points(&self) -> &[(i64, i64)] {
        &self.points
    }

    /// Dauer eines Ticks der Fassung in Sekunden.
    fn tick_seconds(&self) -> f64 {
        self.tick_ns as f64 * 1e-9
    }

    /// Länge der Fassung in Ticks, für die Angaben der Quelle.
    #[must_use]
    pub fn ticks(&self) -> Tick {
        let end = self.points.last().map_or(0, |p| p.0) as f64 * 1e-6;
        Tick((end / self.tick_seconds()).ceil().max(1.0) as u64)
    }

    /// Länge der Fassung in Sekunden, genau [`WarpCurve::ticks`] Ticks.
    #[must_use]
    pub fn duration_seconds(&self) -> f64 {
        self.ticks().0 as f64 * self.tick_seconds()
    }

    /// Der `offset` in der Fassung, an dem die Stelle `source` des Materials klingt.
    #[must_use]
    pub fn offset_for(&self, source: f64) -> Tick {
        let out = along(&self.points, source * 1e6, |p| p.1 as f64, |p| p.0 as f64).unwrap_or(0.0);
        // `as` sättigt, vor dem Anfang gilt 0.
        Tick((out * 1e-6 / self.tick_seconds()).round().max(0.0) as u64)
    }
}

/// Die Zuordnung eines gewarpten Clips, `None` ohne Marker.
#[must_use]
pub fn curve(clip: &Clip, file: FileLength, map: &TempoMap) -> Option<WarpCurve> {
    let markers = markers_of(clip)?;
    let origin = content_origin(clip);
    let origin_s = seconds_at(map, origin);
    let time = |c: f64| seconds_at(map, origin + c) - origin_s;
    let spt = tick_seconds(map, Tick(origin.max(0.0) as u64));
    let limit = (file.seconds.max(0.0) * MAX_RATIO + 600.0) / spt;
    let first = tick_at_source(markers, 0.0)?.clamp(-limit, limit);
    let last = tick_at_source(markers, file.seconds)?.clamp(-limit, limit);
    // Der Anfang liegt ein ganzes Vielfaches eines Ticks vor der Inhaltszeit 0, so ist `offset`
    // in der Fassung samplegenau.
    let lead = -time(first.min(0.0));
    let head = (lead / spt - 1e-6).ceil().max(0.0) * spt;
    let begin = tick_at(map, origin_s - head) - origin;
    let end = last.max(begin + 1.0);

    let inside = |c: &f64| *c > begin && *c < end;
    let mut ticks: Vec<f64> = vec![begin, end];
    ticks.extend(markers.iter().map(|m| m.tick.0 as f64).filter(inside));
    ticks.extend(
        map.tempo_points()
            .iter()
            .map(|p| p.tick.0 as f64 - origin)
            .filter(inside),
    );
    ticks.sort_by(f64::total_cmp);
    ticks.dedup();
    // Ändert sich das Tempo innerhalb eines Stücks (Verlauf), in Achteln unterteilen.
    let tempo_at = |c: f64| map.tempo_at(Tick((origin + c).max(0.0) as u64));
    let step = (PPQ / 2) as f64;
    let mut dense = Vec::with_capacity(ticks.len());
    for pair in ticks.windows(2) {
        dense.push(pair[0]);
        if tempo_at(pair[0]) != tempo_at(pair[1] - 1.0) {
            let mut c = pair[0] + step;
            while c < pair[1] && dense.len() < 100_000 {
                dense.push(c);
                c += step;
            }
        }
    }
    dense.push(end);

    let raw: Vec<(f64, f64)> = dense
        .into_iter()
        .filter_map(|c| Some((time(c) + head, source_at_tick(markers, c)?)))
        .collect();
    let mut points: Vec<(i64, i64)> = Vec::new();
    for (out, source) in reduced(&raw) {
        let point = ((out * 1e6).round() as i64, (source * 1e6).round() as i64);
        if points.last().is_none_or(|p| point.0 > p.0 && point.1 > p.1) {
            points.push(point);
        }
    }
    (points.len() >= 2).then(|| WarpCurve {
        points: points.into(),
        tick_ns: (spt * 1e9).round() as u64,
    })
}

/// Ohne die Punkte, die auf der Geraden zwischen ihren Nachbarn liegen: sie ändern nichts am
/// Klang, etwa neue Marker ohne Zug.
fn reduced(points: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> = Vec::with_capacity(points.len());
    let mut kept = 0;
    for i in 0..points.len() {
        if i == 0 || i + 1 == points.len() {
            out.push(points[i]);
            kept = i;
            continue;
        }
        let (a, b) = (points[kept], points[i + 1]);
        let straight = points[kept + 1..=i].iter().all(|p| {
            let at = a.1 + (p.0 - a.0) / (b.0 - a.0) * (b.1 - a.1);
            (at - p.1).abs() <= COLLINEAR_SECONDS
        });
        if !straight {
            out.push(points[i]);
            kept = i;
        }
    }
    out
}

#[cfg(test)]
mod tests;
