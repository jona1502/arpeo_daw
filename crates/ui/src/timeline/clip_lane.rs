//! Automation im Clip ohne gpui (ADR 0089).
//!
//! Die Punkte eines Clips stehen ab seinem Beginn. Zum Bearbeiten und Zeichnen wird daraus eine
//! Lane mit Ticks der Zeitleiste ([`view_of`]), dieselbe Art wie eine Spur Lane: Treffertest,
//! Ziehen, Raster, Rahmen und Menü kommen unverändert aus [`super::autolane`]. [`commit`]
//! rechnet zurück, jede Geste wird ein [`ReplaceClipEdit`].

use crate::i18n::SongKey;
use rustdaw_model::{AutoLane, AutoTarget, Clip, ClipId, LaneId, Project, TrackId};

use super::edit::{ClipEditKind, ClipPlacement, ReplaceClipEdit, placement_of};
use super::geometry::Rect;
use super::lane_target::{LaneOwner, MenuEntry, add_menu};
use super::plugin_params::PluginParams;
use crate::song::row_view::VIRTUAL_LANE_BASE;

/// Der Streifen am oberen Rand des Clips bleibt dem Clip: daran greift man ihn und seine
/// Blenden, darunter liegt die Kurve.
pub const HEAD: f32 = 14.0;

/// Kennungen der Ansichts Lanes: weit über denen, die ein Projekt vergibt, und unter denen der
/// gedachten Lanes der Spurzeilen ([`VIRTUAL_LANE_BASE`]).
const VIEW_BIT: u32 = 1 << 30;

/// Die Fläche der Kurve in einem Clip im Rechteck `rect`.
pub fn plot(rect: Rect) -> Rect {
    let head = HEAD.min(rect.h / 2.0);
    Rect::new(rect.x, rect.y + head, rect.w, rect.h - head)
}

/// Die Kennung der Ansichts Lane des Clips.
pub fn view_id(clip: ClipId) -> LaneId {
    LaneId(VIEW_BIT | clip.0)
}

/// Der Clip einer Ansichts Lane, `None` bei einer Lane einer Spur.
pub fn clip_of(lane: LaneId) -> Option<ClipId> {
    (VIEW_BIT..VIRTUAL_LANE_BASE)
        .contains(&lane.0)
        .then_some(ClipId(lane.0 & !VIEW_BIT))
}

/// Platz der Lane des Ziels `target` in `clip` auf der Spur `track`.
fn index_of(clip: &Clip, track: TrackId, target: AutoTarget) -> Option<usize> {
    let want = target.on_track(track)?;
    (clip.lanes.iter()).position(|l| l.target.on_track(track) == Some(want))
}

/// Die Lane des Ziels in `clip` mit Ticks der Zeitleiste, `None` ohne sie.
pub fn view_of(clip: &Clip, track: TrackId, target: AutoTarget) -> Option<AutoLane> {
    let lane = clip.lanes.get(index_of(clip, track, target)?)?;
    let mut view = lane.clone();
    view.id = view_id(clip.id);
    view.target = view.target.on_track(track)?;
    for point in &mut view.points {
        point.tick = clip.start.saturating_add(point.tick);
    }
    Some(view)
}

/// Der Edit, der den Clip `after` statt `before` hinlegt.
fn replace(before: ClipPlacement, clip: Clip) -> Option<ReplaceClipEdit> {
    (clip != before.clip).then(|| ReplaceClipEdit {
        kind: ClipEditKind::Automation,
        after: Some(ClipPlacement {
            clip,
            ..before.clone()
        }),
        before: Some(before),
        also: None,
    })
}

/// Übernimmt eine bearbeitete Ansichts Lane in ihren Clip. Verschobene und neue Punkte bleiben
/// im Clip, unberührte hinter seinem Ende bleiben, wo sie sind. `None` ohne Änderung.
pub fn commit(project: &Project, view: &AutoLane) -> Option<ReplaceClipEdit> {
    let before = placement_of(project, clip_of(view.id)?)?;
    let (start, length) = (before.clip.start, before.clip.length);
    let at = index_of(&before.clip, before.track, view.target)?;
    let mut clip = before.clip.clone();
    let lane = clip.lanes.get_mut(at)?;
    let old = std::mem::take(&mut lane.points);
    for &point in &view.points {
        let tick = point.tick.saturating_sub(start);
        let mut point = rustdaw_model::AutoPoint { tick, ..point };
        if !old.contains(&point) {
            point.tick = tick.min(length);
        }
        lane.insert_point(point);
    }
    lane.mode = view.mode;
    replace(before, clip)
}

/// Legt eine leere Lane für `target` in den Clip. `None`, wenn er sie schon hat.
pub fn add_edit(project: &Project, id: ClipId, target: AutoTarget) -> Option<ReplaceClipEdit> {
    let before = placement_of(project, id)?;
    if index_of(&before.clip, before.track, target).is_some() {
        return None;
    }
    let mut clip = before.clip.clone();
    let lane = AutoLane::new(clip.next_lane_id(), target.on_track(before.track)?);
    clip.lanes.push(lane);
    replace(before, clip)
}

/// Entfernt die Lane des Ziels aus dem Clip.
pub fn remove_edit(project: &Project, id: ClipId, target: AutoTarget) -> Option<ReplaceClipEdit> {
    let before = placement_of(project, id)?;
    let at = index_of(&before.clip, before.track, target)?;
    let mut clip = before.clip.clone();
    clip.lanes.remove(at);
    replace(before, clip)
}

/// Die Ziele, die ein Clip der Spur haben kann: Lautstärke, Pan und je belegtem Insert eine
/// Gruppe mit seinen Parametern.
pub fn choices(project: &Project, params: &PluginParams, track: TrackId) -> Vec<MenuEntry> {
    let mut out = Vec::new();
    for entry in add_menu(project, params, LaneOwner::Track(track)) {
        match entry {
            MenuEntry::Target {
                target: AutoTarget::TrackVolume(_) | AutoTarget::TrackPan(_),
                ..
            } => out.push(entry),
            MenuEntry::Group { label, children } if label == SongKey::Inserts.t() => {
                let filled = |e: &MenuEntry| matches!(e, MenuEntry::Group { children, .. } if !children.is_empty());
                out.extend(children.into_iter().filter(filled));
            }
            _ => {}
        }
    }
    out
}

/// Ob die Lane des Ziels im Clip liegt.
pub fn has(project: &Project, id: ClipId, target: AutoTarget) -> bool {
    placement_of(project, id).is_some_and(|p| index_of(&p.clip, p.track, target).is_some())
}
