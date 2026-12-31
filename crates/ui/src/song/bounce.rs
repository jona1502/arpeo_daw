//! "Clips verbinden" (ADR 0085), ohne gpui: welcher Weg gilt und wie der eine Undo Schritt
//! aussieht.
//!
//! MIDI Clips werden ein Clip mit allen hörbaren Noten, Lücken bleiben. Audio Clips, die nur
//! zerschnittene Teile eines Clips sind, werden ohne Rendern wieder einer. Alles andere rendert
//! die app trocken (vor Inserts und Fader) in eine neue Datei, siehe [`RenderJoin`].

use rustdaw_model::{
    AssetId, Clip, ClipContent, ClipId, Fades, Note, Project, Slot, Tick, TrackId,
};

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
            },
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
        return Err("Zum Verbinden mindestens zwei Clips wählen".to_owned());
    }
    if clips.iter().any(|c| c.track != clips[0].track) {
        return Err("Nur Clips derselben Spur lassen sich verbinden".to_owned());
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
    let midi = clips
        .iter()
        .filter(|c| matches!(c.clip.content, ClipContent::Midi { .. }))
        .count();
    let merged = if midi == clips.len() {
        Some(merge_notes(&clips, from, until))
    } else if midi > 0 {
        return Err("Audio und MIDI Clips lassen sich nicht verbinden".to_owned());
    } else {
        merge_parts(project, assets, &clips)
    };
    Ok(match merged {
        Some(clip) => JoinPlan::Merge(join_edit(&clips, Some(clip))),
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
    let mut all = Vec::new();
    for c in clips {
        let ClipContent::Midi { notes } = &c.clip.content else {
            continue;
        };
        let shift = c.clip.start.0.saturating_sub(from.0);
        for n in notes.iter().filter(|n| n.start < c.clip.length) {
            let length = n.length.0.min(c.clip.length.0 - n.start.0);
            if length > 0 {
                all.push(Note {
                    start: Tick(shift.saturating_add(n.start.0)),
                    length: Tick(length),
                    ..*n
                });
            }
        }
    }
    all.sort_by_key(|n| (n.start, n.pitch));
    Clip {
        start: from,
        length: Tick(until.0.saturating_sub(from.0)),
        offset: Tick::ZERO,
        content: ClipContent::Midi { notes: all },
        comp_of: None,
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
    } = &first.content
    else {
        return None;
    };
    let mut fades = *head;
    for pair in clips.windows(2) {
        let (a, b) = (&pair[0].clip, &pair[1].clip);
        let ClipContent::Audio {
            asset: next_asset,
            gain_db: next_gain,
            fades: next,
            warp: next_warp,
        } = &b.content
        else {
            return None;
        };
        let out = a.fades()?.fade_out;
        if next_asset != asset
            || next_gain.to_bits() != gain_db.to_bits()
            || next_warp != warp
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
    if tail.fade_out > Tick::ZERO {
        if fades.fade_in > Tick::ZERO && fades.curve != tail.curve {
            return None;
        }
        fades.curve = tail.curve;
    }
    fades.fade_out = tail.fade_out;
    let length = Tick(clips.last()?.clip.end().0.saturating_sub(first.start.0));
    Some(Clip {
        length,
        content: ClipContent::Audio {
            asset: *asset,
            gain_db: *gain_db,
            fades,
            warp: *warp,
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
/// Inserts und deren Automation.
pub fn render_project(project: &Project, track: TrackId, ids: &[ClipId], dry: bool) -> Project {
    let mut sub = project.clone();
    if let Some(t) = sub.track_mut(track) {
        t.clips.retain(|c| ids.contains(&c.id));
        if dry {
            t.inserts = std::array::from_fn(|_| Slot::Empty);
            t.lanes.clear();
        }
    }
    sub
}

#[cfg(test)]
#[path = "bounce_tests.rs"]
mod tests;
