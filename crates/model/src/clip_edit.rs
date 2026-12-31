//! Die gemeinsamen Regeln für Schleife, Teilen, Trimmen und Kopieren eines Clips (ADR 0080).
//!
//! Alles, was nur eine dieser Regeln braucht, ruft diese Methoden auf, statt selbst zu rechnen.
//!
//! **Inhaltszeit** ist die Stelle im Inhalt, die an einer Stelle des Clips klingt, siehe
//! [`Clip::content_position`]. Warp Marker stehen in Inhaltszeit, Clip Automation relativ zum
//! Clip Beginn.

use crate::automation::{AutoLane, AutoPoint, LaneId, PointCurve};
use crate::clip::{Clip, ClipContent};
use crate::id::ClipId;
use crate::time::Tick;
use crate::warp::{source_at, tidy_markers};

#[cfg(test)]
mod tests;

/// `to - from` mit Vorzeichen, gesättigt.
fn signed(to: Tick, from: Tick) -> i64 {
    let difference = i128::from(to.0) - i128::from(from.0);
    difference.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
}

fn scaled(tick: Tick, ratio: f64) -> Tick {
    // `as` sättigt.
    Tick((tick.0 as f64 * ratio).round() as u64)
}

/// Rückt die Punkte einer Lane um `by` nach vorn (positiv: der Anfang wird abgeschnitten, an der
/// Schnittstelle entsteht ein Punkt mit dem dortigen Wert) oder nach hinten.
fn shift_lane(lane: &mut AutoLane, by: i64) {
    if by <= 0 {
        for point in &mut lane.points {
            point.tick = Tick(point.tick.0.saturating_add(by.unsigned_abs()));
        }
        return;
    }
    let cut = Tick(by.unsigned_abs());
    let Some(value) = lane.value_at(cut) else {
        return;
    };
    let curve = lane
        .points
        .iter()
        .rev()
        .find(|p| p.tick <= cut)
        .map_or(PointCurve::Linear, |p| p.curve);
    lane.points.retain(|p| p.tick > cut);
    for point in &mut lane.points {
        point.tick = point.tick.saturating_sub(cut);
    }
    lane.points.insert(
        0,
        AutoPoint {
            tick: Tick::ZERO,
            value,
            curve,
        },
    );
}

impl Clip {
    /// Die Länge einer Wiederholung, `None` ohne Schleife. 0 ist ungültig und gilt als keine.
    pub(crate) fn looped(&self) -> Option<u64> {
        self.loop_len.map(|l| l.0).filter(|&l| l > 0)
    }

    /// Die Inhaltszeit an der Stelle `at` (Ticks ab Clip Beginn): ohne Schleife `at`, sonst
    /// `(loop_phase + at) mod loop_len`.
    ///
    /// Bei Audio ohne Marker liegt sie im Material bei `offset + content_position(at)`, mit
    /// Markern bei [`source_at`]. Bei MIDI ist sie die Zeit der Noten.
    #[must_use]
    pub fn content_position(&self, at: Tick) -> Tick {
        match self.looped() {
            Some(len) => {
                let sum = u128::from(self.loop_phase.0) + u128::from(at.0);
                Tick((sum % u128::from(len)) as u64)
            }
            None => at,
        }
    }

    /// Kopie mit neuer Kennung und neuem Beginn, sonst gleich in allen Feldern. Die Kennungen
    /// der Clip Automation gelten nur im Clip und bleiben.
    #[must_use]
    pub fn copied(&self, id: ClipId, start: Tick) -> Clip {
        Clip {
            id,
            start,
            ..self.clone()
        }
    }

    /// Die erste freie Kennung für eine Lane in [`Clip::lanes`].
    #[must_use]
    pub fn next_lane_id(&self) -> LaneId {
        let highest = self.lanes.iter().map(|l| l.id.0).max();
        LaneId(highest.map_or(0, |id| id.saturating_add(1)))
    }

    /// Der Inhalt beginnt `by` Ticks später (negativ: früher): bei einer Schleife wandert die
    /// Phase, sonst die Marker. Die Clip Automation rückt mit.
    pub(crate) fn advance_content(&mut self, by: i64) {
        if by == 0 {
            return;
        }
        if let Some(len) = self.looped() {
            let phase = i128::from(self.loop_phase.0) + i128::from(by);
            self.loop_phase = Tick(phase.rem_euclid(i128::from(len)) as u64);
        } else if let ClipContent::Audio { markers, .. } = &mut self.content
            && markers.len() >= 2
        {
            if by < 0 {
                for marker in markers.iter_mut() {
                    marker.tick = Tick(marker.tick.0.saturating_add(by.unsigned_abs()));
                }
            } else {
                let cut = Tick(by.unsigned_abs());
                let old = markers.clone();
                markers.retain(|m| m.tick > cut);
                for marker in markers.iter_mut() {
                    marker.tick = marker.tick.saturating_sub(cut);
                }
                if let Some(source_seconds) = source_at(&old, cut) {
                    markers.insert(
                        0,
                        crate::warp::WarpMarker {
                            source_seconds,
                            tick: Tick::ZERO,
                        },
                    );
                }
                // Hinter dem letzten Marker: ein zweiter hält die Steigung fest.
                if markers.len() < 2
                    && let [.., a, b] = old.as_slice()
                {
                    let span = b.tick.saturating_sub(a.tick);
                    if let Some(source_seconds) = source_at(&old, cut.saturating_add(span)) {
                        markers.push(crate::warp::WarpMarker {
                            source_seconds,
                            tick: span,
                        });
                    }
                }
            }
        }
        for lane in &mut self.lanes {
            shift_lane(lane, by);
        }
    }

    /// Übernimmt das Ergebnis eines Zugs der Oberfläche: neuer Beginn und neue Länge, `offset`
    /// so, wie er ohne Schleife wäre. Der Unterschied zum bisherigen `offset` ist, was vorne
    /// wegfällt (negativ: dazukommt). Ein reines Verschieben oder Ziehen rechts ändert ihn nicht.
    ///
    /// Mit Schleife bleibt `offset`, nur `loop_phase` wandert. Ein MIDI Clip ohne Schleife behält
    /// Noten und Automation relativ zum Beginn. Die Blenden werden auf die Länge begrenzt.
    #[must_use]
    pub fn with_span(&self, start: Tick, length: Tick, offset: Tick) -> Clip {
        let cut = signed(offset, self.offset);
        let mut clip = self.clone();
        clip.start = start;
        clip.length = length;
        if self.looped().is_some() {
            clip.advance_content(cut);
        } else {
            clip.offset = offset;
            if matches!(self.content, ClipContent::Audio { .. }) {
                clip.advance_content(cut);
            }
        }
        clip.clamp_fades()
    }

    /// Setzt den Beginn auf `start`, das Ende bleibt, der Inhalt bleibt auf der Zeitleiste
    /// stehen. `None`, wenn `start` nicht vor dem Ende liegt. Ohne Schleife reicht der Clip nie
    /// vor den Anfang seines Materials (`offset` 0), mit Schleife nur nie vor Tick 0.
    #[must_use]
    pub fn trim_start(&self, start: Tick) -> Option<Clip> {
        let end = self.end();
        if start >= end {
            return None;
        }
        let looped = self.looped().is_some();
        let start = if looped {
            start
        } else {
            start.max(self.start.saturating_sub(self.offset))
        };
        let cut = signed(start, self.start);
        // Mit Schleife direkt: nur die Phase wandert, auch weiter nach links, als `offset` reicht.
        if looped {
            let mut clip = self.clone();
            clip.start = start;
            clip.length = end.saturating_sub(start);
            clip.advance_content(cut);
            return Some(clip.clamp_fades());
        }
        let offset = Tick(self.offset.0.saturating_add_signed(cut));
        Some(self.with_span(start, end.saturating_sub(start), offset))
    }

    /// Wendet `map` auf die Schleife und die Zeiten der Clip Automation an, etwa nach einem Tempo
    /// Wechsel. Start, Länge, `offset`, Blenden und Warp Marker bleiben.
    pub fn map_inner_ticks(&mut self, map: impl Fn(Tick) -> Tick) {
        self.loop_len = self.loop_len.map(|l| map(l).max(Tick(1)));
        self.loop_phase = match self.looped() {
            Some(len) => Tick(map(self.loop_phase).0 % len),
            None => Tick::ZERO,
        };
        for lane in &mut self.lanes {
            for point in &mut lane.points {
                point.tick = map(point.tick);
            }
            // Zusammengefallene Punkte: der letzte gilt.
            lane.points.reverse();
            lane.points.dedup_by_key(|p| p.tick);
            lane.points.reverse();
        }
    }

    /// Dehnt den Inhalt um `ratio` (neue Dauer durch alte Dauer), Material und Zeit zugleich:
    /// Schleife, Clip Automation und Warp Marker. Start, Länge, `offset` und Blenden bleiben.
    /// Ein nicht endliches oder nicht positives Verhältnis ändert nichts.
    pub fn scale_content(&mut self, ratio: f64) {
        if !ratio.is_finite() || ratio <= 0.0 {
            return;
        }
        self.map_inner_ticks(|t| scaled(t, ratio));
        if let ClipContent::Audio { markers, .. } = &mut self.content
            && !markers.is_empty()
        {
            for marker in markers.iter_mut() {
                marker.tick = scaled(marker.tick, ratio);
                marker.source_seconds *= ratio;
            }
            tidy_markers(markers);
        }
    }
}
