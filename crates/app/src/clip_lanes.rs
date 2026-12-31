//! Automation im Clip (ADR 0089): legt die Lanes der Clips (`Clip::lanes`) über die Spur Lanes
//! des Plans.
//!
//! Reine Funktion, läuft beim Bau des Plans. Innerhalb eines Clips gilt seine Automation vor der
//! Lane der Spur mit demselben Ziel, außerhalb unverändert die Spur Lane. Ohne Spur Lane wirkt
//! die entstehende Lane nur in den Clips ([`LaneWindow`]), sonst gilt der Regler. Überlappen
//! sich Clips mit demselben Ziel, gewinnt der später beginnende. Stumme Clips und Lanes im
//! Modus Aus zählen nicht.

use std::collections::BTreeSet;

use rustdaw_engine::{LaneWindow, PlanLane, PlanPoint, PlanTarget, TempoTable};
use rustdaw_model::{AutoLane, PointCurve, Project, Tick, Track};

use crate::insert_params::param_start;
use crate::plan_lanes::plan_lane;

#[cfg(test)]
#[path = "clip_lanes_tests.rs"]
mod tests;

/// So viele gerade Stücke ersetzen eine gebogene Kurve, die an einer Clip Grenze abreißt.
const PIECES: u64 = 32;

/// Die Automation eines Ziels aus einem Clip, in Samples der Zeitleiste.
struct Part {
    from: u64,
    to: u64,
    lane: PlanLane,
}

/// Die Teile eines Ziels in der Reihenfolge des Beginns ihrer Clips.
struct Target {
    target: PlanTarget,
    parts: Vec<Part>,
}

/// Legt die Clip Automation aller Spuren in `lanes` (die Lanes der Spuren und des Masters) und
/// gibt die Fenster der Lanes zurück, unter denen keine Spur Lane liegt.
pub fn overlay(
    project: &Project,
    tempo: &TempoTable,
    lanes: &mut Vec<PlanLane>,
) -> Vec<LaneWindow> {
    let mut windows = Vec::new();
    let mut used: BTreeSet<u32> = lanes.iter().map(|l| l.id).collect();
    let mut free = u32::MAX;
    // Vor den Lanes des Masters: an der Grenze der Engine fallen erst diese weg.
    let mut at = lanes
        .iter()
        .position(|l| l.target.track().is_none())
        .unwrap_or(lanes.len());
    for target in targets(project, tempo) {
        let covered = covered(&target.parts);
        let base = lanes.iter().position(|l| l.target == target.target);
        match base.and_then(|i| lanes.get_mut(i)) {
            Some(base) if !base.points.is_empty() => {
                base.points = merged(&base.points, &target.parts, &covered);
            }
            _ => {
                while used.contains(&free) {
                    free -= 1;
                }
                used.insert(free);
                let Some(first) = target.parts.first() else {
                    continue;
                };
                let scale = first.lane.scale.clone();
                let mut points = Vec::new();
                for &(from, to, part) in &covered {
                    cut(&target.parts[part].lane.points, from, to, &mut points);
                }
                windows.push(LaneWindow {
                    lane: free,
                    spans: covered.iter().map(|&(from, to, _)| (from, to)).collect(),
                    rest: rest_value(target.target),
                });
                let lane = PlanLane {
                    id: free,
                    target: target.target,
                    points: points.into_boxed_slice(),
                    scale,
                };
                // Eine leere Lane der Spur auf dasselbe Ziel wiche sonst nicht.
                match base {
                    Some(i) => lanes[i] = lane,
                    None => {
                        lanes.insert(at, lane);
                        at += 1;
                    }
                }
            }
        }
    }
    windows
}

/// Der Reglerwert eines Inserts, solange niemand ihn kennt: der Startwert des Effekts. Die Brücke
/// trägt den Stand ihres Reglers ein, der Export schickt ihn als Befehl.
fn rest_value(target: PlanTarget) -> Option<f32> {
    match target {
        PlanTarget::Insert { param, kind, .. } => param_start(kind, param),
        _ => None,
    }
}

/// Alle Ziele mit ihren Teilen.
fn targets(project: &Project, tempo: &TempoTable) -> Vec<Target> {
    let mut all: Vec<Target> = Vec::new();
    for track in &project.tracks {
        let mut clips: Vec<_> = track
            .clips
            .iter()
            .filter(|c| !c.muted && !c.lanes.is_empty())
            .collect();
        // Stabil: bei gleichem Beginn gilt der in der Liste spätere.
        clips.sort_by_key(|c| c.start);
        for clip in clips {
            let from = tempo.tick_to_sample(clip.start.0);
            let to = tempo.tick_to_sample(clip.end().0);
            if from >= to {
                continue;
            }
            let mut taken = Vec::new();
            for lane in &clip.lanes {
                let Some(lane) = on_timeline(project, tempo, track, clip.start, lane) else {
                    continue;
                };
                // Je Clip und Ziel gilt die erste Lane, wie bei den Spur Lanes.
                if lane.points.is_empty() || taken.contains(&lane.target) {
                    continue;
                }
                taken.push(lane.target);
                let target = lane.target;
                let part = Part { from, to, lane };
                match all.iter_mut().find(|t| t.target == target) {
                    Some(t) => t.parts.push(part),
                    None => all.push(Target {
                        target,
                        parts: vec![part],
                    }),
                }
            }
        }
    }
    all
}

/// Die Lane eines Clips als Lane des Plans: Ziel auf der Spur des Clips, Punkte ab Tick 0 des
/// Songs. `None`, wenn sie wegfällt (Modus Aus, Ziel fehlt).
fn on_timeline(
    project: &Project,
    tempo: &TempoTable,
    track: &Track,
    start: Tick,
    lane: &AutoLane,
) -> Option<PlanLane> {
    let mut lane = lane.clone();
    lane.target = lane.target.on_track(track.id)?;
    for point in &mut lane.points {
        point.tick = start.saturating_add(point.tick);
    }
    plan_lane(project, tempo, false, &lane)
}

/// Welcher Teil wo gilt: getrennte Abschnitte `(von, bis, Teil)` nach Beginn. Ein später
/// genannter Teil überdeckt die früheren.
fn covered(parts: &[Part]) -> Vec<(u64, u64, usize)> {
    let mut out: Vec<(u64, u64, usize)> = Vec::new();
    for (i, part) in parts.iter().enumerate() {
        let mut next = Vec::with_capacity(out.len() + 2);
        for (from, to, p) in out {
            if from < part.from {
                next.push((from, to.min(part.from), p));
            }
            if to > part.to {
                next.push((from.max(part.to), to, p));
            }
        }
        next.push((part.from, part.to, i));
        next.sort_by_key(|&(from, _, _)| from);
        out = next;
    }
    out
}

/// Die Punkte der Spur Lane `base`, in den Abschnitten von `covered` durch die der Clips ersetzt.
fn merged(base: &[PlanPoint], parts: &[Part], covered: &[(u64, u64, usize)]) -> Box<[PlanPoint]> {
    let mut points = Vec::new();
    let mut at = 0;
    for &(from, to, part) in covered {
        cut(base, at, from, &mut points);
        cut(&parts[part].lane.points, from, to, &mut points);
        at = to;
    }
    cut(base, at, u64::MAX, &mut points);
    points.into_boxed_slice()
}

/// Wert und Punkt links davon an `sample`, wie die Engine eine Lane liest.
fn value_at(points: &[PlanPoint], sample: u64) -> Option<(f32, Option<usize>)> {
    let next = points.partition_point(|p| p.sample <= sample);
    let Some(i) = next.checked_sub(1) else {
        return Some((points.first()?.value, None));
    };
    let a = points.get(i)?;
    let value = match points.get(next) {
        Some(b) => {
            let t = (sample - a.sample) as f32 / (b.sample - a.sample) as f32;
            a.value + (b.value - a.value) * a.curve.shape(t)
        }
        None => a.value,
    };
    Some((value, Some(i)))
}

/// Hängt einen Punkt an, am selben Sample gilt der neue.
fn push(out: &mut Vec<PlanPoint>, sample: u64, value: f32, curve: PointCurve) {
    if out.last().is_some_and(|p| p.sample == sample) {
        out.pop();
    }
    out.push(PlanPoint {
        sample,
        value,
        curve,
    });
}

/// Hängt den Verlauf von `source` im Bereich `[from, to)` an. Er endet mit einer Stufe, damit
/// nichts in den nächsten Abschnitt hinüberläuft. Gerade und gestufte Stücke bleiben genau, eine
/// abreißende Kurve wird zu [`PIECES`] Geraden.
fn cut(source: &[PlanPoint], from: u64, to: u64, out: &mut Vec<PlanPoint>) {
    if from >= to || source.is_empty() {
        return;
    }
    let end = to == u64::MAX;
    let last = if end { u64::MAX } else { to - 1 };
    let inside = source.iter().map(|p| p.sample);
    let stops: Vec<u64> = std::iter::once(from)
        .chain(inside.filter(|&s| s > from && s <= last))
        .collect();
    for (k, &at) in stops.iter().enumerate() {
        let Some((value, left)) = value_at(source, at) else {
            return;
        };
        let segment = left.and_then(|i| Some((source.get(i)?, source.get(i + 1)?)));
        let Some((a, b)) = segment else {
            // Vor dem ersten und ab dem letzten Punkt steht der Wert.
            push(out, at, value, PointCurve::Hold);
            continue;
        };
        let until = stops.get(k + 1).copied().unwrap_or(last);
        match a.curve {
            PointCurve::Hold => push(out, at, value, PointCurve::Hold),
            PointCurve::Linear => push(out, at, value, PointCurve::Linear),
            curve if at == a.sample && until == b.sample => push(out, at, value, curve),
            _ => {
                for piece in 0..PIECES {
                    let step = u128::from(until - at) * u128::from(piece) / u128::from(PIECES);
                    let s = at + step as u64;
                    if let Some((value, _)) = value_at(source, s) {
                        push(out, s, value, PointCurve::Linear);
                    }
                }
            }
        }
    }
    if !end && let Some((value, _)) = value_at(source, last) {
        push(out, last, value, PointCurve::Hold);
    }
}
