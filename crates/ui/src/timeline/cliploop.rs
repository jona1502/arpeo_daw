//! Schleife und Stumm eines Clips in der Zeitleiste, ohne gpui (ADR 0087): die Durchläufe zum
//! Zeichnen, die Züge am Schleifengriff und an den Rändern geloopter Clips und die Edits der
//! Menüeinträge. Die Regeln der Felder stehen in `model` (ADR 0080).

use rustdaw_model::{Clip, ClipContent, ClipId, Note, Project, Tick};

use super::edit::{ClipEditKind, Preview, ReplaceClipEdit, placement_of};
use super::geometry::Rect;
use super::group::GroupClipEdit;

/// Höchstzahl der Durchläufe eines Clips, wie im Plan: dahinter klingt und zeigt sich nichts.
pub const MAX_PASSES: usize = 4096;

/// Ein Durchlauf der Schleife auf der Zeitleiste. Ohne Schleife ist es genau einer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pass {
    /// Beginn ab dem Clip Anfang.
    pub at: Tick,
    /// Länge auf der Zeitleiste.
    pub length: Tick,
    /// Inhaltszeit am Beginn.
    pub from: Tick,
}

/// Die Durchläufe von `clip` von links nach rechts, lückenlos, höchstens [`MAX_PASSES`].
pub fn passes(clip: &Clip) -> impl Iterator<Item = Pass> + use<> {
    let total = clip.length.0;
    let pass = clip.loop_len.map(|l| l.0).filter(|&l| l > 0);
    let (pass, phase) = match pass {
        Some(len) => (len, clip.content_position(Tick::ZERO).0),
        None => (total, 0),
    };
    let mut at = 0u64;
    std::iter::from_fn(move || {
        if at >= total {
            return None;
        }
        let from = if at == 0 { phase } else { 0 };
        let length = (pass - from).min(total - at);
        let out = Pass {
            at: Tick(at),
            length: Tick(length),
            from: Tick(from),
        };
        at += length;
        Some(out)
    })
    .take(MAX_PASSES)
}

/// Höhe der Greifzone des Schleifengriffs ab dem oberen Rand eines Clips in `rect`: die obere
/// Hälfte, bei niedrigen Zeilen etwas mehr, damit sie unter dem Blendengriff noch Platz hat.
pub fn loop_zone_height(rect: Rect) -> f32 {
    const LEAST: f32 = 16.0;
    (rect.h / 2.0).max(LEAST.min(rect.h * 0.75))
}

/// Der `offset` einer Vorschau, die vorn `cut` Ticks vom Inhalt nimmt (negativ: gibt dazu).
/// Eine Schleife hat vorn keinen Anschlag, der Wert darf deshalb umlaufen: nur der Unterschied
/// zum bisherigen zählt ([`spanned`]).
pub fn shifted_offset(origin: &Clip, cut: i64) -> Tick {
    Tick(origin.offset.0.wrapping_add_signed(cut))
}

/// Wie [`Clip::with_span`] für das Ergebnis eines Zugs, auch links an einer Schleife über
/// `offset` hinaus (siehe [`shifted_offset`]).
pub fn spanned(origin: &Clip, start: Tick, length: Tick, offset: Tick) -> Clip {
    if origin.loop_len.is_none() {
        return origin.with_span(start, length, offset);
    }
    let cut = offset.0.wrapping_sub(origin.offset.0) as i64;
    // Weit weg von beiden Enden, damit `trim_start` in jede Richtung gehen kann.
    let mut base = origin.clone();
    base.start = Tick(u64::MAX / 4);
    base.length = Tick(u64::MAX / 4);
    let to = Tick(base.start.0.saturating_add_signed(cut));
    let mut clip = base.trim_start(to).unwrap_or(base);
    clip.start = start;
    clip.length = length;
    clip.clamp_fades()
}

/// Der Clip, nachdem sein Schleifengriff auf die Länge `length` gezogen wurde. Beim ersten Zug
/// nach außen wird die bisherige Länge zur Schleifenlänge. Passt danach wieder alles in einen
/// ganzen Durchlauf, gibt es keine Schleife mehr.
pub fn looped(origin: &Clip, length: Tick) -> Clip {
    let mut clip = origin.clone();
    clip.length = length;
    match clip.loop_len {
        None if length > origin.length && origin.length > Tick::ZERO => {
            clip.loop_len = Some(origin.length);
            clip.loop_phase = Tick::ZERO;
        }
        Some(pass) if length <= pass && clip.loop_phase == Tick::ZERO => clip.loop_len = None,
        _ => {}
    }
    clip.clamp_fades()
}

/// Der Clip, wie die Vorschau eines Zugs ihn zeigt und das Loslassen ihn schreibt.
pub fn dragged(origin: &Clip, preview: &Preview) -> Clip {
    if preview.looping {
        let mut clip = looped(origin, preview.length);
        clip.start = preview.start;
        clip
    } else {
        spanned(origin, preview.start, preview.length, preview.offset)
    }
}

/// `clip` ohne Schleife: die Länge fällt auf einen Durchlauf zurück, wenn sie größer ist. Was
/// am Clip Anfang klingt, bleibt dort.
pub fn unlooped(clip: &Clip) -> Clip {
    let Some(pass) = clip.loop_len.filter(|&l| l > Tick::ZERO) else {
        return clip.clone();
    };
    let phase = clip.content_position(Tick::ZERO);
    let mut out = clip.clone();
    out.loop_len = None;
    out.loop_phase = Tick::ZERO;
    out.length = clip.length.min(Tick(pass.0 - phase.0));
    if phase > Tick::ZERO {
        match &mut out.content {
            ClipContent::Midi { notes } => {
                *notes = notes
                    .iter()
                    .filter(|n| n.start >= phase && n.start < pass)
                    .map(|n| Note {
                        start: Tick(n.start.0 - phase.0),
                        length: Tick(n.length.0.min(pass.0 - n.start.0)),
                        ..*n
                    })
                    .collect();
            }
            ClipContent::Audio { .. } => {
                // Wie vorn trimmen: `offset` und Warp Marker rücken, die Lage bleibt.
                let mut base = out.clone();
                base.start = Tick(u64::MAX / 4);
                base.length = Tick(u64::MAX / 4);
                if let Some(trimmed) = base.trim_start(base.start.saturating_add(phase)) {
                    out.offset = trimmed.offset;
                    out.content = trimmed.content;
                }
            }
        }
    }
    out.clamp_fades()
}

fn found<'a>(project: &'a Project, ids: &'a [ClipId]) -> impl Iterator<Item = &'a Clip> {
    let clips = project.tracks.iter().flat_map(|t| &t.clips);
    clips.filter(|c| ids.contains(&c.id))
}

/// Ob alle `ids` stumm sind (dann heißt der Eintrag "Stumm aufheben").
pub fn all_muted(project: &Project, ids: &[ClipId]) -> bool {
    found(project, ids).next().is_some() && found(project, ids).all(|c| c.muted)
}

/// Ob einer der `ids` eine Schleife hat.
pub fn any_looped(project: &Project, ids: &[ClipId]) -> bool {
    found(project, ids).any(|c| c.loop_len.is_some())
}

/// Ein Schritt, der jeden Clip aus `ids` mit `change` ersetzt. `None`, wenn sich nichts ändert.
fn change_edit(
    project: &Project,
    ids: &[ClipId],
    kind: ClipEditKind,
    change: impl Fn(&Clip) -> Clip,
) -> Option<GroupClipEdit> {
    let edits: Vec<ReplaceClipEdit> = ids
        .iter()
        .filter_map(|id| {
            let before = placement_of(project, *id)?;
            let mut after = before.clone();
            after.clip = change(&before.clip);
            (after.clip != before.clip).then_some(ReplaceClipEdit {
                kind,
                before: Some(before),
                after: Some(after),
                also: None,
            })
        })
        .collect();
    (!edits.is_empty()).then_some(GroupClipEdit { kind, edits })
}

/// Schaltet `ids` stumm (`muted`) oder hebt das auf, als ein Schritt.
pub fn mute_edit(project: &Project, ids: &[ClipId], muted: bool) -> Option<GroupClipEdit> {
    change_edit(project, ids, ClipEditKind::Mute(muted), |c| {
        let mut clip = c.clone();
        clip.muted = muted;
        clip
    })
}

/// Hebt die Schleife aller `ids` auf, als ein Schritt.
pub fn unloop_edit(project: &Project, ids: &[ClipId]) -> Option<GroupClipEdit> {
    change_edit(project, ids, ClipEditKind::Unloop, unlooped)
}

#[cfg(test)]
#[path = "cliploop_tests.rs"]
mod tests;
