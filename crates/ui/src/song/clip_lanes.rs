//! Automation im Clip bei Bearbeitungen am Song, ohne gpui (ADR 0089): Clips verbinden und
//! Inserts umlegen.

use rustdaw_model::{
    AutoLane, AutoPoint, AutoTarget, Clip, ClipId, LaneId, PointCurve, Project, Tick, TrackId,
};

use crate::history_size::lane_heap;

#[cfg(test)]
#[path = "clip_lanes_tests.rs"]
mod tests;

/// Werte, die näher beieinander liegen, klingen gleich.
const SAME: f32 = 1e-6;

/// Legt die Insert Ziele der Clip Automation um: `slot_of` gibt den neuen Platz eines Ziels,
/// `None` nimmt die Lane heraus.
pub fn retarget_slots(clips: &mut [Clip], slot_of: impl Fn(u8) -> Option<u8>) {
    for clip in clips {
        clip.lanes.retain_mut(|lane| match &mut lane.target {
            AutoTarget::Insert { slot, .. } => match slot_of(*slot) {
                Some(new) => {
                    *slot = new;
                    true
                }
                None => false,
            },
            _ => true,
        });
    }
}

/// Die Clips mit ihren Lanes, wie sie vor einer Änderung waren, für das Zurücknehmen.
pub type SavedLanes = Vec<(ClipId, Vec<AutoLane>)>;

/// Die Clips der Spur `track`, deren Automation an einem Platz aus `affected` hängt.
pub fn saved_lanes(project: &Project, track: TrackId, affected: impl Fn(u8) -> bool) -> SavedLanes {
    let hangs =
        |l: &AutoLane| matches!(l.target, AutoTarget::Insert { slot, .. } if affected(slot));
    let clips = project.track(track).map_or(&[][..], |t| &t.clips);
    (clips.iter().filter(|c| c.lanes.iter().any(hangs)))
        .map(|c| (c.id, c.lanes.clone()))
        .collect()
}

/// Gibt den Clips ihre Lanes von [`saved_lanes`] zurück.
pub fn restore_lanes(project: &mut Project, saved: &SavedLanes) {
    for track in &mut project.tracks {
        for clip in &mut track.clips {
            if let Some((_, lanes)) = saved.iter().find(|(id, _)| *id == clip.id) {
                clip.lanes.clone_from(lanes);
            }
        }
    }
}

/// Speicher der gemerkten Lanes, für die Größe des Verlaufs.
pub fn saved_bytes(saved: &SavedLanes) -> usize {
    saved.iter().flat_map(|(_, l)| l).map(lane_heap).sum()
}

/// Das Ziel ohne seine Spur, die im Clip nichts bedeutet.
fn key(target: AutoTarget) -> Option<AutoTarget> {
    target.on_track(TrackId(0))
}

/// Die Lanes eines Clips, die klingen können: je Ziel die erste mit Punkten.
fn used(clip: &Clip) -> Vec<(AutoTarget, &AutoLane)> {
    let mut out: Vec<(AutoTarget, &AutoLane)> = Vec::new();
    for lane in clip.lanes.iter().filter(|l| !l.points.is_empty()) {
        if let Some(target) = key(lane.target)
            && !out.iter().any(|(t, _)| *t == target)
        {
            out.push((target, lane));
        }
    }
    out
}

/// Die Automation der Clips `clips` (nach Beginn sortiert) als Lanes eines Clips, der beim
/// ersten beginnt. `None`, wenn das den Klang änderte: die Clips liegen nicht lückenlos
/// aneinander, tragen nicht dieselben Ziele, sind teils stumm, oder eine gebogene Kurve reißt
/// an einer Naht ab.
pub fn merged_lanes(clips: &[&Clip]) -> Option<Vec<AutoLane>> {
    let first = clips.first()?;
    let lanes = used(first);
    if clips.iter().all(|c| used(c).is_empty()) {
        return Some(Vec::new());
    }
    let fits = clips.windows(2).all(|pair| {
        let (a, b) = (pair[0], pair[1]);
        let mine = used(b);
        b.start == a.end()
            && a.muted == b.muted
            && mine.len() == lanes.len()
            && lanes
                .iter()
                .all(|(target, lane)| mine.iter().any(|(t, l)| t == target && l.mode == lane.mode))
    });
    if !fits {
        return None;
    }
    let mut out = Vec::new();
    for (ix, (target, template)) in lanes.iter().enumerate() {
        let mut merged = (*template).clone();
        merged.id = LaneId(u32::try_from(ix).ok()?);
        merged.points.clear();
        for (i, clip) in clips.iter().enumerate() {
            let lane = used(clip).into_iter().find(|(t, _)| t == target)?.1;
            let next = clips.get(i + 1).and_then(|c| {
                let lane = used(c).into_iter().find(|(t, _)| t == target)?.1;
                lane.value_at(Tick::ZERO)
            });
            let offset = clip.start.saturating_sub(first.start);
            append(&mut merged, lane, offset, clip.length, next)?;
        }
        out.push(merged);
    }
    Some(out)
}

/// Hängt die Punkte von `lane` ab `offset` an. `next` ist der Wert, mit dem der folgende Clip
/// beginnt, `None` beim letzten: der behält alles.
fn append(
    merged: &mut AutoLane,
    lane: &AutoLane,
    offset: Tick,
    length: Tick,
    next: Option<f32>,
) -> Option<()> {
    let mut put = |point: AutoPoint| {
        merged.insert_point(AutoPoint {
            tick: offset.saturating_add(point.tick),
            ..point
        });
    };
    let mut points = lane.points.clone();
    // Vor dem ersten Punkt steht sein Wert, vom Beginn des Clips an.
    if let Some(&head) = points.first()
        && head.tick > Tick::ZERO
    {
        points.insert(
            0,
            AutoPoint {
                tick: Tick::ZERO,
                curve: PointCurve::Hold,
                ..head
            },
        );
    }
    let Some(next) = next else {
        points.into_iter().for_each(put);
        return Some(());
    };
    let inside = points.partition_point(|p| p.tick < length);
    let Some(last) = inside.checked_sub(1).and_then(|i| points.get(i)).copied() else {
        return Some(());
    };
    points[..inside - 1].iter().copied().for_each(&mut put);
    let right = points.get(inside);
    let flat = last.curve == PointCurve::Hold
        || right.is_none_or(|r| (r.value - last.value).abs() <= SAME);
    let end = lane.value_at(length)?;
    let exact = right.is_some_and(|r| r.tick == length);
    if flat {
        put(last);
        if (last.value - next).abs() > SAME {
            let tick = length.saturating_sub(Tick(1)).max(last.tick);
            put(AutoPoint {
                tick,
                value: last.value,
                curve: PointCurve::Hold,
            });
        }
    } else if (end - next).abs() <= SAME && (last.curve == PointCurve::Linear || exact) {
        // Der erste Punkt des nächsten Clips ist das Ende dieses Stücks.
        put(last);
    } else if last.curve == PointCurve::Linear {
        put(last);
        let tick = length.saturating_sub(Tick(1)).max(last.tick);
        put(AutoPoint {
            tick,
            value: lane.value_at(tick)?,
            curve: PointCurve::Hold,
        });
    } else {
        return None;
    }
    Some(())
}
