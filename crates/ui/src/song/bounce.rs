//! "Clips verbinden" (ADR 0085), ohne gpui: welcher Weg gilt und wie der eine Undo Schritt
//! aussieht.
//!
//! MIDI Clips werden ein Clip mit allen hörbaren Noten, Lücken bleiben. Audio Clips, die nur
//! zerschnittene Teile eines Clips sind, werden ohne Rendern wieder einer. Alles andere rendert
//! die app trocken (vor Inserts und Fader) in eine neue Datei, siehe [`RenderJoin`].
//!
//! "In neue Spur rendern" legt die Datei mit den Effekten auf eine neue Spur darunter und
//! schaltet das Original stumm, siehe [`BounceTrackEdit`].

use crate::i18n::{SongKey, SongMsg};
use std::collections::BTreeSet;

use rustdaw_model::{
    AssetId, AutoLane, AutoMode, AutoTarget, Clip, ClipContent, ClipId, Fades, LaneId, Note,
    Project, Rgb, Slot, Tick, Track, TrackId, TrackKind,
};

use crate::history::{Commands, Edit};
use crate::song::clip_lanes::merged_lanes;
use crate::song::clip_notes::sounding_notes;
use crate::song::import::AssetTable;
use crate::timeline::edit::{ClipEditKind, ClipPlacement, ReplaceClipEdit, placement_of};
use crate::timeline::group::GroupClipEdit;

/// So weit dürfen Dateiposition und Zeitleiste an einer Naht auseinanderliegen (Rundung der
/// Ticks), in Sekunden. Mehr heißt: die Teile spielen nicht durchgehend.
const SEAM_SECONDS: f64 = 0.001;

/// Wie die gewählten Clips zu einem werden.
#[derive(Clone, Debug, PartialEq)]
pub enum JoinPlan {
    /// Ohne Rendern, der Edit ist fertig.
    Merge(GroupClipEdit),
    /// Erst trocken rendern.
    Render(RenderJoin),
}

/// Ein Bereich, der trocken in eine neue Datei muss.
#[derive(Clone, Debug, PartialEq)]
pub struct RenderJoin {
    /// Die Spur der Clips.
    pub track: TrackId,
    /// Beginn des ersten Clips.
    pub from: Tick,
    /// Ende des letzten Clips.
    pub until: Tick,
    /// Die Clips, nach Beginn sortiert.
    pub clips: Vec<ClipPlacement>,
}

impl RenderJoin {
    /// Die Kennungen der Clips.
    pub fn ids(&self) -> Vec<ClipId> {
        self.clips.iter().map(|c| c.clip.id).collect()
    }

    /// Der Edit mit der gerenderten Datei `asset`: ein Clip ab [`RenderJoin::from`], Gain,
    /// Blenden und Warp stecken in der Datei.
    pub fn rendered(&self, asset: AssetId) -> GroupClipEdit {
        let clip = self.clips.first().map(|first| Clip {
            start: self.from,
            length: Tick(self.until.0.saturating_sub(self.from.0)),
            offset: Tick::ZERO,
            content: ClipContent::Audio {
                asset,
                gain_db: 0.0,
                fades: Fades::NONE,
                warp: None,
                reversed: false,
                transpose_cents: 0,
                markers: Vec::new(),
            },
            // Was stumm war, fehlt schon in der Datei.
            muted: false,
            loop_len: None,
            loop_phase: Tick::ZERO,
            ..first.clip.clone()
        });
        join_edit(&self.clips, clip)
    }
}

/// Der Edit: der erste Clip wird zu `merged`, die übrigen fallen weg. Er behält Kennung und
/// Platz, ein Undo stellt die Liste in ihrer Reihenfolge wieder her.
fn join_edit(clips: &[ClipPlacement], merged: Option<Clip>) -> GroupClipEdit {
    let mut edits = Vec::new();
    if let (Some(first), Some(merged)) = (clips.first(), merged) {
        edits.push(ReplaceClipEdit {
            kind: ClipEditKind::Join,
            before: Some(first.clone()),
            after: Some(ClipPlacement {
                clip: merged,
                ..first.clone()
            }),
            also: None,
        });
        // Von hinten nach vorn, das Zurücknehmen setzt dann von vorn nach hinten ein.
        let mut rest: Vec<&ClipPlacement> = clips.iter().skip(1).collect();
        rest.sort_by_key(|c| std::cmp::Reverse(c.index));
        edits.extend(rest.into_iter().map(|c| ReplaceClipEdit {
            kind: ClipEditKind::Delete,
            before: Some(c.clone()),
            after: None,
            also: None,
        }));
    }
    GroupClipEdit {
        kind: ClipEditKind::Join,
        edits,
    }
}

/// Die gewählten Clips mit Spur und Platz, nach Beginn sortiert. Fehlt, wenn es nicht
/// mindestens zwei Clips derselben Spur sind.
fn chosen(project: &Project, ids: &[ClipId]) -> Result<Vec<ClipPlacement>, String> {
    let mut clips: Vec<ClipPlacement> = ids
        .iter()
        .filter_map(|id| placement_of(project, *id))
        .collect();
    if clips.len() < 2 {
        return Err(SongKey::JoinNeedsTwo.t().to_owned());
    }
    if clips.iter().any(|c| c.track != clips[0].track) {
        return Err(SongKey::JoinSameTrack.t().to_owned());
    }
    clips.sort_by_key(|c| (c.clip.start, c.index));
    Ok(clips)
}

/// Plant das Verbinden der Clips `ids`.
pub fn plan_join(
    project: &Project,
    assets: &AssetTable,
    ids: &[ClipId],
) -> Result<JoinPlan, String> {
    let clips = chosen(project, ids)?;
    let from = clips[0].clip.start;
    let until = clips.iter().map(|c| c.clip.end()).max().unwrap_or(from);
    // Ihre Automation zieht nur mit, wenn sich dabei am Klang nichts ändert (ADR 0089).
    let refuse = || SongKey::JoinAutomation.t().to_owned();
    let lanes =
        merged_lanes(&clips.iter().map(|c| &c.clip).collect::<Vec<_>>()).ok_or_else(refuse)?;
    let midi = clips
        .iter()
        .filter(|c| matches!(c.clip.content, ClipContent::Midi { .. }))
        .count();
    let merged = if midi == clips.len() {
        Some(merge_notes(&clips, from, until))
    } else if midi > 0 {
        return Err(SongKey::JoinAudioMidi.t().to_owned());
    } else {
        merge_parts(project, assets, &clips)
    };
    // Gerendert wird vor dem Fader, die Automation hätte in der Datei keinen Platz.
    if merged.is_none() && !lanes.is_empty() {
        return Err(refuse());
    }
    Ok(match merged {
        Some(clip) => JoinPlan::Merge(join_edit(&clips, Some(Clip { lanes, ..clip }))),
        None => JoinPlan::Render(RenderJoin {
            track: clips[0].track,
            from,
            until,
            clips,
        }),
    })
}

/// Ein MIDI Clip mit allen Noten, die klingen: ab dem Ende ihres Clips fallen sie weg, darüber
/// hinaus werden sie gekürzt, wie beim Abspielen.
fn merge_notes(clips: &[ClipPlacement], from: Tick, until: Tick) -> Clip {
    let all_muted = clips.iter().all(|c| c.clip.muted);
    let mut all = Vec::new();
    for c in clips {
        // Ein stummer Clip klingt nicht, seine Noten auch danach nicht. Sind alle stumm, bleibt
        // der verbundene Clip stumm und behält sie.
        if c.clip.muted && !all_muted {
            continue;
        }
        let shift = c.clip.start.0.saturating_sub(from.0);
        all.extend(sounding_notes(&c.clip).into_iter().map(|n| Note {
            start: Tick(shift.saturating_add(n.start.0)),
            ..n
        }));
    }
    all.sort_by_key(|n| (n.start, n.pitch));
    Clip {
        start: from,
        length: Tick(until.0.saturating_sub(from.0)),
        offset: Tick::ZERO,
        content: ClipContent::Midi { notes: all },
        comp_of: None,
        muted: all_muted,
        loop_len: None,
        loop_phase: Tick::ZERO,
        ..clips[0].clip.clone()
    }
}

/// Der eine Clip, aus dem die Teile geschnitten sein könnten: dieselbe Quelle, derselbe Gain und
/// Warp, lückenlos, mit passendem Versatz und ohne Blende an den Nähten. `None`, wenn nicht.
fn merge_parts(project: &Project, assets: &AssetTable, clips: &[ClipPlacement]) -> Option<Clip> {
    let first = &clips.first()?.clip;
    let ClipContent::Audio {
        asset,
        gain_db,
        fades: head,
        warp,
        reversed,
        transpose_cents,
        markers,
    } = &first.content
    else {
        return None;
    };
    // Schleifen und Warp Marker rendern, dort sagt der Versatz nichts über die Naht.
    if !markers.is_empty() || clips.iter().any(|c| c.clip.loop_len.is_some()) {
        return None;
    }
    let mut fades = *head;
    for pair in clips.windows(2) {
        let (a, b) = (&pair[0].clip, &pair[1].clip);
        let ClipContent::Audio {
            asset: next_asset,
            gain_db: next_gain,
            fades: next,
            warp: next_warp,
            reversed: next_reversed,
            transpose_cents: next_cents,
            markers: next_markers,
        } = &b.content
        else {
            return None;
        };
        let out = a.fades()?.fade_out;
        if next_asset != asset
            || next_gain.to_bits() != gain_db.to_bits()
            || next_warp != warp
            || next_reversed != reversed
            || next_cents != transpose_cents
            || !next_markers.is_empty()
            || a.muted != b.muted
            || b.start != a.end()
            || b.offset.0 != a.offset.0.saturating_add(a.length.0)
            || out != Tick::ZERO
            || next.fade_in != Tick::ZERO
            || !continuous(project, assets, *asset, a, b)
        {
            return None;
        }
    }
    // Die Einblendung kommt vom ersten, die Ausblendung vom letzten Teil.
    let tail = clips.last()?.clip.fades()?;
    fades.curve_out = tail.curve_out;
    fades.fade_out = tail.fade_out;
    let length = Tick(clips.last()?.clip.end().0.saturating_sub(first.start.0));
    Some(Clip {
        length,
        content: ClipContent::Audio {
            asset: *asset,
            gain_db: *gain_db,
            fades,
            warp: *warp,
            reversed: *reversed,
            transpose_cents: *transpose_cents,
            markers: Vec::new(),
        },
        ..first.clone()
    })
}

/// Ob die Datei an der Naht von `a` nach `b` so weit läuft wie die Zeitleiste.
fn continuous(project: &Project, assets: &AssetTable, asset: AssetId, a: &Clip, b: &Clip) -> bool {
    let Some(info) = assets.get(asset).filter(|i| i.nominal_ticks.0 > 0) else {
        return true;
    };
    let per_tick = info.duration_seconds / info.nominal_ticks.0 as f64;
    let in_file = (b.offset.0 as f64 - a.offset.0 as f64) * per_tick;
    let map = &project.tempo_map;
    let on_line = map.tick_to_seconds(b.start) - map.tick_to_seconds(a.start);
    (in_file - on_line).abs() <= SEAM_SECONDS
}

/// Das Projekt, wie es gerendert wird: auf der Spur `track` nur die Clips `ids`. `dry`: ohne
/// Inserts, deren Automation und Unterspuren. Sonst zählt bei einer Hauptspur die ganze Familie,
/// ihre Unterspuren mit allen Clips (ADR 0096).
pub fn render_project(project: &Project, track: TrackId, ids: &[ClipId], dry: bool) -> Project {
    let mut sub = project.clone();
    if let Some(t) = sub.track_mut(track) {
        t.clips.retain(|c| ids.contains(&c.id));
        if dry {
            t.inserts = std::array::from_fn(|_| Slot::Empty);
            t.lanes.clear();
        }
    }
    if dry {
        sub.tracks
            .retain(|t| t.id == track || t.parent != Some(track));
    }
    sub
}

/// Die Spur `track` und ihre Unterspuren.
fn family(project: &Project, track: TrackId) -> impl Iterator<Item = &Track> {
    let main = project.track(track).into_iter();
    main.chain(project.layers(track))
}

/// Beginn und Ende aller Clips der Spur und ihrer Unterspuren.
fn family_span(project: &Project, track: TrackId) -> Option<(Tick, Tick)> {
    let clips = || family(project, track).flat_map(|t| &t.clips);
    Some((
        clips().map(|c| c.start).min()?,
        clips().map(Clip::end).max()?,
    ))
}

/// Ab hier beginnt die gerenderte Datei der Spur im Projekt von [`render_project`].
pub fn render_start(project: &Project, track: TrackId) -> Option<Tick> {
    family_span(project, track).map(|(from, _)| from)
}

/// Die Unterspuren von `track`, um zu merken, ob sich während eines Renderns eine geändert hat.
pub fn layer_state(project: &Project, track: TrackId) -> Vec<Track> {
    project.layers(track).cloned().collect()
}

/// Die Automation für Pegel und Pan, die der neue Clip einer gerenderten Spur bekommt: die der
/// Clips `ids`. Die Regler der Effekte stecken in der Datei. `None`, wenn sie sich nicht ohne
/// Klangänderung zu einem Clip verbinden lässt, bei einer Hauptspur auch, wenn die Datei der
/// Familie länger ist als ihre Clips.
pub fn mixer_lanes(project: &Project, ids: &[ClipId]) -> Option<Vec<AutoLane>> {
    let mut clips: Vec<Clip> = ids
        .iter()
        .filter_map(|id| placement_of(project, *id))
        .map(|p| p.clip)
        .collect();
    clips.sort_by_key(|c| c.start);
    for clip in &mut clips {
        clip.lanes
            .retain(|l| !matches!(l.target, AutoTarget::Insert { .. }));
    }
    if clips.is_empty() {
        return Some(Vec::new());
    }
    let lanes = merged_lanes(&clips.iter().collect::<Vec<_>>())?;
    let source = ids.iter().find_map(|id| placement_of(project, *id));
    let layered = source.filter(|p| project.layers(p.track).any(|l| !l.clips.is_empty()));
    if let Some(source) = layered.filter(|_| !lanes.is_empty()) {
        let own = (clips.first()?.start, clips.iter().map(Clip::end).max()?);
        if family_span(project, source.track) != Some(own) {
            return None;
        }
    }
    Some(lanes)
}

/// Zusatz am Namen der neuen Spur.
pub fn bounce_suffix() -> &'static str {
    SongKey::BounceSuffix.t()
}

/// Neue Spur mit der gerenderten Datei direkt unter dem Original und seinen Unterspuren, das
/// stumm wird. Ein Schritt.
#[derive(Clone, Debug, PartialEq)]
pub struct BounceTrackEdit {
    /// Platz der neuen Spur in `Project::tracks`.
    pub index: usize,
    /// Die neue Spur.
    pub track: Track,
    /// Das Original.
    pub source: TrackId,
    /// Ob das Original schon stumm war.
    pub was_muted: bool,
    /// Die Mute Automation des Originals mit ihrem Modus. Sie ginge vor dem Stummschalten und
    /// ist deshalb aus, die neue Spur hat ihre Kopie.
    pub mute_lanes: Vec<(LaneId, AutoMode)>,
}

impl BounceTrackEdit {
    fn set_source(&self, project: &mut Project, muted: bool, off: bool) {
        let Some(source) = project.track_mut(self.source) else {
            return;
        };
        source.mute = muted;
        for (id, mode) in &self.mute_lanes {
            if let Some(lane) = source.lanes.iter_mut().find(|l| l.id == *id) {
                lane.mode = if off { AutoMode::Off } else { *mode };
            }
        }
    }
}

impl Edit for BounceTrackEdit {
    fn approx_bytes(&self) -> usize {
        std::mem::size_of_val(self) + crate::history_size::track_heap(&self.track)
    }

    fn assets(&self, out: &mut BTreeSet<AssetId>) {
        crate::song::import::track_assets(&self.track, out);
    }

    fn apply(&self, _out: &mut Commands) {}

    fn revert(&self, _out: &mut Commands) {}

    fn apply_project(&self, project: &mut Project) {
        if project.track(self.track.id).is_none() {
            let at = self.index.min(project.tracks.len());
            project.tracks.insert(at, self.track.clone());
        }
        self.set_source(project, true, true);
    }

    fn revert_project(&self, project: &mut Project) {
        project.tracks.retain(|t| t.id != self.track.id);
        self.set_source(project, self.was_muted, false);
    }

    fn label(&self) -> String {
        let name = &self.track.name;
        let original = crate::song::track_ops::strip_any(name, SongKey::BounceSuffix);
        SongMsg::BounceToNewTrack {
            original: &original.to_string(),
        }
        .text()
    }
}

/// Der Edit für die gerenderte Datei `asset` der Spur `source`, ab `from` über `length` Ticks.
/// Die neue Spur übernimmt Fader, Pan, Solo, Ausgang, Sends und die Automation davon. Die
/// Inserts stecken in der Datei. `None` ohne die Spur.
///
/// Eine gerenderte Unterspur bleibt Unterspur ihrer Hauptspur, deren Kette sie weiter hört. Bei
/// einer Hauptspur ist die Datei die ganze Familie, die neue Spur ist eine eigene (ADR 0096).
pub fn bounced_track(
    project: &mut Project,
    source: TrackId,
    color: Rgb,
    asset: AssetId,
    (from, length): (Tick, Tick),
) -> Option<BounceTrackEdit> {
    let old = project.track(source)?.clone();
    let last = |t: &Track| t.id == source || t.parent == Some(source);
    let index = project.tracks.iter().rposition(last)?;
    let main = Some(project.family_root(source)).filter(|&m| m != source);
    let solo = old.solo || project.layers(source).any(|t| t.solo);
    let id = project.next_track_id();
    let name = format!("{}{}", old.name, bounce_suffix());
    let mut track = Track::new(id, name.as_str(), color, TrackKind::Audio);
    track.volume_db = old.volume_db;
    track.pan = old.pan;
    track.solo = solo;
    track.parent = main;
    if main.is_none() {
        track.output = old.output;
        track.sends = old.sends;
    }
    for lane in &old.lanes {
        let target = match lane.target {
            AutoTarget::TrackVolume(_) => AutoTarget::TrackVolume(id),
            AutoTarget::TrackPan(_) => AutoTarget::TrackPan(id),
            AutoTarget::TrackMute(_) => AutoTarget::TrackMute(id),
            AutoTarget::Send { slot, .. } => AutoTarget::Send { track: id, slot },
            _ => continue,
        };
        let mut copy = lane.clone();
        copy.id = project.next_lane_id();
        copy.target = target;
        track.lanes.push(copy);
    }
    track.clips.push(Clip {
        id: project.next_clip_id(),
        start: from,
        length,
        offset: Tick::ZERO,
        name,
        color: None,
        content: ClipContent::Audio {
            asset,
            gain_db: 0.0,
            fades: Fades::NONE,
            warp: None,
            reversed: false,
            transpose_cents: 0,
            markers: Vec::new(),
        },
        comp_of: None,
        muted: false,
        loop_len: None,
        loop_phase: Tick::ZERO,
        lanes: Vec::new(),
    });
    let mute_lanes = old
        .lanes
        .iter()
        .filter(|l| matches!(l.target, AutoTarget::TrackMute(_)))
        .map(|l| (l.id, l.mode))
        .collect();
    Some(BounceTrackEdit {
        index: index.saturating_add(1),
        track,
        source,
        was_muted: old.mute,
        mute_lanes,
    })
}

#[cfg(test)]
#[path = "bounce_tests.rs"]
mod tests;
