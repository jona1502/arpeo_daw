//! Bedienung der Warp Marker ohne gpui (ADR 0090): Setzen, Ziehen, Löschen, Transienten auf das
//! Raster legen und Inhalt verschieben. Jede Geste ist ein [`ReplaceClipEdit`].
//!
//! Marker stehen in Inhaltszeit (ADR 0080). Wie sie klingen, rechnet
//! [`crate::song::warp_curve`].

use rustdaw_model::{Clip, ClipContent, ClipId, Project, TempoMap, Tick, WarpMarker};

use super::cliploop::passes;
use super::edit::{ClipEditKind, ClipPlacement, ReplaceClipEdit, placement_of, snap_at};
use super::geometry::Rect;
use super::viewport::Snap;
use crate::song::pitch::FileLength;
use crate::song::warp_curve::{
    MAX_RATIO, MIN_RATIO, content_len, content_origin, markers_of, seconds_at, source_at_tick,
    source_of, tick_at, tick_at_source,
};

/// Breite der Greifzone eines Markers zu jeder Seite in Pixel.
pub const GRAB_PX: f32 = 5.0;
/// Abstand der Greifzone vom Rand des Clips: dort liegen Trimmen und Blendengriff.
pub const EDGE_INSET_PX: f32 = 11.0;
/// Höhe des oberen Streifens eines Clips, in dem Marker gesetzt und gegriffen werden. Darunter
/// beginnt die Automation im Clip.
pub const STRIP: f32 = super::clip_lane::HEAD;

/// Was die Zeitleiste von der Song Seite will.
#[derive(Clone, Debug, PartialEq)]
pub enum WarpRequest {
    /// Marker bei der Inhaltszeit `tick` setzen, auf die Stelle `source` des Materials, ohne
    /// Angabe auf die, die dort gerade klingt.
    Add {
        /// Der Clip.
        clip: ClipId,
        /// Inhaltszeit.
        tick: Tick,
        /// Stelle im Material in Sekunden.
        source: Option<f64>,
    },
    /// Die Marker nach einem Zug.
    Move {
        /// Der Clip.
        clip: ClipId,
        /// Alle Marker.
        markers: Vec<WarpMarker>,
    },
    /// Den Marker mit diesem Index löschen.
    Delete {
        /// Der Clip.
        clip: ClipId,
        /// Index in den Markern.
        index: usize,
    },
    /// Alle Marker entfernen.
    Clear {
        /// Der Clip.
        clip: ClipId,
    },
    /// Die Transienten auf das Raster legen.
    Quantize {
        /// Der Clip.
        clip: ClipId,
        /// Das Raster.
        snap: Snap,
    },
}

impl WarpRequest {
    /// Der betroffene Clip.
    #[must_use]
    pub fn clip(&self) -> ClipId {
        match self {
            Self::Add { clip, .. }
            | Self::Move { clip, .. }
            | Self::Delete { clip, .. }
            | Self::Clear { clip }
            | Self::Quantize { clip, .. } => *clip,
        }
    }
}

/// Die Mitte des Griffs zu einem Marker bei `x` im Clip `rect`: am Rand nach innen gerückt.
#[must_use]
pub fn handle_x(rect: Rect, x: f32) -> f32 {
    let lo = rect.x + EDGE_INSET_PX.min(rect.w / 2.0);
    let hi = (rect.x + rect.w - EDGE_INSET_PX).max(lo);
    x.clamp(lo, hi)
}

/// Die Stelle `source` des Materials als `offset` in den Ticks der Datei.
fn offset_of(file: FileLength, source: f64) -> Tick {
    if file.seconds <= 0.0 {
        return Tick::ZERO;
    }
    // `as` sättigt, vor dem Anfang gilt 0.
    Tick(
        (source / file.seconds * file.ticks.0 as f64)
            .round()
            .max(0.0) as u64,
    )
}

/// Die Marker, die den Clip lassen, wie er ist: einer an jedem Ende des Inhalts und an jedem
/// Tempo Wechsel dazwischen.
#[must_use]
pub fn neutral_markers(clip: &Clip, file: FileLength, map: &TempoMap) -> Vec<WarpMarker> {
    let len = content_len(clip).0;
    let origin = content_origin(clip);
    let mut ticks = vec![0, len];
    ticks.extend(map.tempo_points().iter().filter_map(|p| {
        let at = p.tick.0 as f64 - origin;
        (at > 0.0 && at < len as f64).then(|| at.round() as u64)
    }));
    ticks.sort_unstable();
    ticks.dedup();
    ticks
        .into_iter()
        .map(|t| WarpMarker {
            source_seconds: source_of(clip, file, map, t as f64),
            tick: Tick(t),
        })
        .collect()
}

/// Die Marker des Clips, ohne welche die neutralen.
fn markers_or_neutral(clip: &Clip, file: FileLength, map: &TempoMap) -> Vec<WarpMarker> {
    markers_of(clip).map_or_else(|| neutral_markers(clip, file, map), <[_]>::to_vec)
}

/// Edit, der die Marker von `clip` durch `markers` ersetzt, `offset` folgt dem Anfang. `None`
/// ohne Änderung, bei MIDI oder unbekanntem Clip.
#[must_use]
pub fn set_markers(
    project: &Project,
    file: FileLength,
    clip: ClipId,
    markers: Vec<WarpMarker>,
) -> Option<ReplaceClipEdit> {
    let before = placement_of(project, clip)?;
    let mut after = before.clone();
    let start = source_at_tick(&markers, 0.0).or_else(|| {
        // Ohne Marker bleibt, was am Anfang des Inhalts klang.
        markers_of(&before.clip).and_then(|m| source_at_tick(m, 0.0))
    });
    let ClipContent::Audio { markers: own, .. } = &mut after.clip.content else {
        return None;
    };
    if *own == markers {
        return None;
    }
    *own = markers;
    if let Some(start) = start {
        after.clip.offset = offset_of(file, start);
    }
    Some(edit(before, after))
}

fn edit(before: ClipPlacement, after: ClipPlacement) -> ReplaceClipEdit {
    ReplaceClipEdit {
        kind: ClipEditKind::Warp,
        before: Some(before),
        after: Some(after),
        also: None,
    }
}

/// Setzt einen Marker bei der Inhaltszeit `tick`. Beim ersten entstehen die Randmarker, so
/// bleibt der übrige Clip, wie er war. `None`, wenn dort schon einer steht oder die Stelle
/// nicht zwischen die Nachbarn passt.
#[must_use]
pub fn add_marker(
    project: &Project,
    file: FileLength,
    clip: ClipId,
    tick: Tick,
    source: Option<f64>,
) -> Option<ReplaceClipEdit> {
    let found = placement_of(project, clip)?.clip;
    let mut markers = markers_or_neutral(&found, file, &project.tempo_map);
    let source = match source {
        Some(source) => source,
        None => source_at_tick(&markers, tick.0 as f64)?,
    };
    let at = markers.partition_point(|m| m.tick < tick);
    let taken = markers.get(at).is_some_and(|m| m.tick == tick);
    let fits = at
        .checked_sub(1)
        .and_then(|i| markers.get(i))
        .is_none_or(|m| source > m.source_seconds)
        && markers.get(at).is_none_or(|m| source < m.source_seconds);
    if taken || !fits {
        // Ein Randmarker an derselben Stelle genügt, die Anzeige hat dann ihren ersten.
        return (taken && markers_of(&found).is_none())
            .then(|| set_markers(project, file, clip, markers))
            .flatten();
    }
    markers.insert(
        at,
        WarpMarker {
            source_seconds: source,
            tick,
        },
    );
    set_markers(project, file, clip, markers)
}

/// Löscht den Marker `index`. Bleibt weniger als zwei, fallen alle.
#[must_use]
pub fn delete_marker(
    project: &Project,
    file: FileLength,
    clip: ClipId,
    index: usize,
) -> Option<ReplaceClipEdit> {
    let found = placement_of(project, clip)?.clip;
    let mut markers = markers_of(&found)?.to_vec();
    if index >= markers.len() {
        return None;
    }
    markers.remove(index);
    if markers.len() < 2 {
        markers.clear();
    }
    set_markers(project, file, clip, markers)
}

/// Die Inhaltszeiten, zwischen denen der Marker `index` gezogen werden darf: zwischen den
/// Nachbarn, und jeder Abschnitt bleibt zwischen [`MIN_RATIO`] und [`MAX_RATIO`]. Seine
/// jetzige Stelle gehört immer dazu.
#[must_use]
pub fn move_bounds(
    clip: &Clip,
    markers: &[WarpMarker],
    index: usize,
    map: &TempoMap,
) -> Option<(Tick, Tick)> {
    let own = *markers.get(index)?;
    let origin = content_origin(clip);
    let seconds = |t: Tick| seconds_at(map, origin + t.0 as f64);
    let content = |s: f64| tick_at(map, s) - origin;
    let prev = index.checked_sub(1).and_then(|i| markers.get(i));
    let next = markers.get(index + 1);
    let (mut lo, mut hi) = (0.0f64, f64::MAX);
    if let Some(prev) = prev {
        let span = own.source_seconds - prev.source_seconds;
        let at = seconds(prev.tick);
        lo = lo
            .max(content(at + MIN_RATIO * span))
            .max(prev.tick.0 as f64 + 1.0);
        hi = hi.min(content(at + MAX_RATIO * span));
    }
    if let Some(next) = next {
        let span = next.source_seconds - own.source_seconds;
        let at = seconds(next.tick);
        lo = lo.max(content(at - MAX_RATIO * span));
        hi = hi
            .min(content(at - MIN_RATIO * span))
            .min(next.tick.0 as f64 - 1.0);
    }
    // `as` sättigt.
    let lo = Tick((lo - 1e-6).ceil() as u64).min(own.tick);
    let hi = Tick((hi + 1e-6).floor() as u64).max(own.tick);
    Some((lo, hi))
}

/// Legt die Transienten (`transients`: Sekunden im Material, in Laufrichtung des Clips) mit
/// Markern auf das Raster `snap`. Vorhandene Marker im Clip weichen. Ein Transient, der seinen
/// Abschnitt zu stark dehnen würde oder auf der Rasterlinie des vorigen läge, bleibt frei.
/// `None`, wenn keiner passt oder das Raster aus ist.
#[must_use]
pub fn quantize_markers(
    project: &Project,
    file: FileLength,
    clip: ClipId,
    transients: &[f64],
    snap: Snap,
) -> Option<ReplaceClipEdit> {
    if snap == Snap::Off {
        return None;
    }
    let found = placement_of(project, clip)?.clip;
    let map = &project.tempo_map;
    let base = markers_or_neutral(&found, file, map);
    let len = content_len(&found);
    let origin = content_origin(&found);
    let at = |t: Tick| WarpMarker {
        source_seconds: source_at_tick(&base, t.0 as f64).unwrap_or(0.0),
        tick: t,
    };
    let (start, end) = (at(Tick::ZERO), at(len));
    let fits = |a: WarpMarker, b: WarpMarker| {
        let span = b.source_seconds - a.source_seconds;
        let time =
            seconds_at(map, origin + b.tick.0 as f64) - seconds_at(map, origin + a.tick.0 as f64);
        b.tick > a.tick
            && span > 0.0
            && time >= span * (MIN_RATIO - 1e-3)
            && time <= span * (MAX_RATIO + 1e-3)
    };
    let (mut first, mut last) = (start, end);
    let mut inner: Vec<WarpMarker> = Vec::new();
    let mut moved = false;
    let mut sorted = transients.to_vec();
    sorted.sort_by(f64::total_cmp);
    for source in sorted {
        let Some(c) = tick_at_source(&base, source) else {
            continue;
        };
        if c < -0.5 || c > len.0 as f64 + 0.5 {
            continue;
        }
        let here = (origin + c).round().max(0.0) as u64;
        let line = snap_at(project, snap, Tick(here)).0 as f64 - origin;
        if line < -0.5 || line > len.0 as f64 + 0.5 {
            continue;
        }
        let marker = WarpMarker {
            source_seconds: source,
            tick: Tick(line.round() as u64).min(len),
        };
        if marker.tick == Tick::ZERO {
            if inner.is_empty() && source < end.source_seconds {
                first = marker;
                moved = true;
            }
        } else if marker.tick == len {
            let previous = inner.last().copied().unwrap_or(first);
            if fits(previous, marker) {
                last = marker;
                moved = true;
            }
        } else if fits(inner.last().copied().unwrap_or(first), marker) && fits(marker, end) {
            inner.push(marker);
            moved = true;
        }
    }
    if !moved {
        return None;
    }
    let mut markers = vec![first];
    markers.extend(inner);
    // Ein Transient auf dem Ende kann den vorigen überholen.
    while markers.len() > 1
        && markers
            .last()
            .is_some_and(|m| m.tick >= last.tick || m.source_seconds >= last.source_seconds)
    {
        markers.pop();
    }
    markers.push(last);
    // Was hinter dem Clip liegt, bleibt.
    markers.extend(
        base.iter()
            .copied()
            .filter(|m| m.tick > len && m.source_seconds > last.source_seconds),
    );
    set_markers(project, file, clip, markers)
}

/// Die Griffe der Marker auf der Zeitleiste: Index und Tick, bei einer Schleife in jedem
/// Durchlauf, in dem die Marke liegt.
#[must_use]
pub fn handles(clip: &Clip) -> Vec<(usize, Tick)> {
    let Some(markers) = markers_of(clip) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for pass in passes(clip) {
        for (i, m) in markers.iter().enumerate() {
            let end = pass.from.0.saturating_add(pass.length.0);
            if m.tick >= pass.from && m.tick.0 <= end {
                let at = clip.start.0 + pass.at.0 + (m.tick.0 - pass.from.0);
                out.push((i, Tick(at)));
            }
        }
    }
    out
}

/// Wie weit der Inhalt eines gewarpten Clips nach rechts wandern kann, bis an seinem Anfang
/// der Anfang der Datei liegt.
#[must_use]
pub fn slide_limit(clip: &Clip) -> i64 {
    let start = markers_of(clip).and_then(|m| tick_at_source(m, 0.0));
    // `as` sättigt.
    start.map_or(0, |t| (-t).floor().max(0.0) as i64)
}

/// Der Inhalt eines gewarpten Clips um `by` Ticks nach rechts (negativ: links) verschoben: die
/// Marker wandern mit dem Material. Beginn, Länge, Schleife und Clip Automation bleiben.
#[must_use]
pub fn slid(clip: &Clip, by: i64) -> Clip {
    // Die Regel zum Rücken der Marker steht im Modell, sie hängt am Unterschied des `offset`.
    let mut probe = clip.clone();
    probe.loop_len = None;
    probe.loop_phase = Tick::ZERO;
    probe.lanes.clear();
    probe.offset = Tick(u64::MAX / 2);
    let moved = probe.with_span(
        probe.start,
        probe.length,
        Tick(probe.offset.0.saturating_add_signed(by.saturating_neg())),
    );
    let mut out = clip.clone();
    if let (ClipContent::Audio { markers, .. }, ClipContent::Audio { markers: new, .. }) =
        (&mut out.content, moved.content)
    {
        // `offset` bleibt die Stelle im Material am Anfang des Inhalts, in Ticks der Datei.
        let start = |m: &[WarpMarker]| source_at_tick(m, 0.0);
        let ratio = match (start(markers), start(&new)) {
            (Some(old), Some(new)) if old > 0.0 => Some(new.max(0.0) / old),
            _ => None,
        };
        out.offset = match ratio {
            // `as` sättigt.
            Some(ratio) => Tick((clip.offset.0 as f64 * ratio).round() as u64),
            None => Tick(clip.offset.0.saturating_add_signed(by.saturating_neg())),
        };
        *markers = new;
    }
    out
}

/// Ob zwei Teile derselben Datei an jeder Stelle der Zeitleiste dasselbe gewarpte Material
/// spielen, `left` beginnt früher.
#[must_use]
pub fn same_warp(left: &Clip, right: &Clip) -> bool {
    let (Some(a), Some(b)) = (markers_of(left), markers_of(right)) else {
        return false;
    };
    let shift = right.start.0 as f64 - left.start.0 as f64;
    let overlap = left.end().0.saturating_sub(right.start.0) as f64;
    [0.0, overlap / 2.0, overlap].iter().all(|&t| {
        matches!(
            (source_at_tick(a, shift + t), source_at_tick(b, t)),
            (Some(x), Some(y)) if (x - y).abs() < 1e-3
        )
    })
}

/// Die Einsätze eines gewarpten Clips als Ticks der Zeitleiste. `seconds` sind die Einsätze in
/// Laufrichtung des Clips, aufsteigend.
#[must_use]
pub fn transient_ticks(clip: &Clip, seconds: impl Iterator<Item = f64> + Clone) -> Vec<Tick> {
    let Some(markers) = markers_of(clip) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for pass in passes(clip) {
        let from = pass.from.0 as f64;
        let until = from + pass.length.0 as f64;
        for c in seconds.clone().filter_map(|s| tick_at_source(markers, s)) {
            if c >= from - 0.5 && c < until - 0.5 {
                let at = clip.start.0 + pass.at.0;
                out.push(Tick(at + (c.round().max(from) - from) as u64));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests;
