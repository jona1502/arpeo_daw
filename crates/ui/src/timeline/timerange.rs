//! Zeitbereich über eine oder mehrere benachbarte Spuren, ohne gpui (ADR 0084).
//!
//! Ein [`TimeRange`] ist ein halboffener Abschnitt `start..end` auf Audio und MIDI Spuren. Die
//! Aktionen betreffen nur, was darin liegt: Clips über einem Rand werden dort geteilt
//! ([`split_edit`]), dann wirken die vorhandenen Edits auf die Teile. Jede Aktion ist genau ein
//! [`GroupClipEdit`], also ein Undo Schritt. Die Automation der Spuren bleibt unberührt.
//!
//! # Regeln
//!
//! * Platzhalter Zeilen der Zeitleiste (Automation, Takes, "+ Spur") und Bus Spuren gehören zu
//!   keinem Bereich und zählen nicht als Spurabstand.
//! * Verschieben, Kopieren und Einfügen überschreiben nichts, die neuen Clips liegen oben.
//! * Passt ein Teil nicht auf seine Zielspur, passiert gar nichts ([`Refusal::Kind`]).
//! * Clips eines Comps lassen sich nicht teilen, löschen oder verschieben
//!   ([`Refusal::Comp`]), Kopien von ihnen sind normale Clips.
//! * Löschen im Edit Modus Shuffle rückt auf allen Spuren des Bereichs alles dahinter um seine
//!   Länge nach vorn.

use rustdaw_model::{ClipId, Project, Tick, Track, TrackId, TrackKind};

use super::clipboard::Clipboard;
use super::edit::{ClipEditKind, Preview, ReplaceClipEdit, placement_of};
use super::group::{GroupClipEdit, group_delete_edit, group_move_edit};
use super::shuffle::close_gap;
use super::split::split_edit;
use super::viewport::Snap;
use crate::history::Edit;
use crate::song::comp_guard::{BLOCKED, admit_group};
use crate::song::wiring::is_placeholder;

/// Was eine Aktion mit dem Bereich tut, für das Label.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RangeOp {
    /// Inhalt löschen.
    Delete,
    /// Kopieren und löschen.
    Cut,
    /// An eine andere Stelle ziehen.
    Move,
    /// Mit Strg gezogen.
    Copy,
    /// Direkt dahinter kopiert.
    Duplicate,
    /// Aus der Zwischenablage eingefügt.
    Paste,
    /// Nur an beiden Rändern geschnitten.
    Split,
}

impl RangeOp {
    /// Label des Undo Schritts.
    pub fn label(self) -> &'static str {
        match self {
            Self::Delete => "Zeitbereich löschen",
            Self::Cut => "Zeitbereich ausschneiden",
            Self::Move => "Zeitbereich verschieben",
            Self::Copy => "Zeitbereich kopieren",
            Self::Duplicate => "Zeitbereich duplizieren",
            Self::Paste => "Zeitbereich einfügen",
            Self::Split => "Zeitbereich teilen",
        }
    }
}

/// Warum eine Aktion nicht ausgeführt wird.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Ein Clip eines Comps müsste geändert werden.
    Comp,
    /// Eine Zielspur fehlt oder hat die falsche Art.
    Kind,
    /// Der Bereich enthält Unterspuren, die die Zielspur nicht hat (ADR 0096).
    Layers,
}

impl Refusal {
    /// Text für die Statuszeile.
    pub fn message(self) -> &'static str {
        match self {
            Self::Comp => BLOCKED,
            Self::Kind => "Der Zeitbereich passt nicht auf diese Spuren, nichts wurde geändert",
            Self::Layers => {
                "Die Zielspur hat nicht genug Unterspuren für den Bereich, nichts wurde geändert"
            }
        }
    }
}

/// Ein Rand des Bereichs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    /// Der linke Rand.
    Start,
    /// Der rechte Rand.
    End,
}

/// Ein gewählter Zeitbereich, nie leer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimeRange {
    /// Beginn.
    pub start: Tick,
    /// Ende (exklusiv).
    pub end: Tick,
    /// Die Spuren von oben nach unten.
    pub tracks: Vec<TrackId>,
}

/// Ob eine Spur in einem Bereich liegen kann.
fn holds_clips(track: &Track) -> bool {
    !is_placeholder(track.id) && track.kind != TrackKind::Bus
}

/// Die Spuren, auf denen ein Bereich liegen kann, in Zeilenreihenfolge.
pub fn range_tracks(project: &Project) -> Vec<TrackId> {
    project
        .tracks
        .iter()
        .filter(|t| holds_clips(t))
        .map(|t| t.id)
        .collect()
}

impl TimeRange {
    /// Der Bereich zwischen zwei Punkten (Tick und Spur) in beliebiger Reihenfolge. `None`,
    /// wenn er keine Dauer hat oder keine passende Spur enthält.
    pub fn between(project: &Project, a: (Tick, TrackId), b: (Tick, TrackId)) -> Option<Self> {
        let row = |id: TrackId| project.tracks.iter().position(|t| t.id == id);
        let (i, j) = (row(a.1)?, row(b.1)?);
        let tracks: Vec<TrackId> = project
            .tracks
            .iter()
            .skip(i.min(j))
            .take(i.abs_diff(j) + 1)
            .filter(|t| holds_clips(t))
            .map(|t| t.id)
            .collect();
        let (start, end) = (a.0.min(b.0), a.0.max(b.0));
        (start < end && !tracks.is_empty()).then_some(Self { start, end, tracks })
    }

    /// Dauer.
    pub fn length(&self) -> Tick {
        Tick(self.end.0 - self.start.0)
    }

    /// Ob die Stelle im Bereich liegt.
    pub fn contains(&self, tick: Tick, track: TrackId) -> bool {
        self.start <= tick && tick < self.end && self.tracks.contains(&track)
    }

    /// Ob alle Spuren noch da sind und weiter nebeneinander liegen.
    pub fn exists(&self, project: &Project) -> bool {
        let all = range_tracks(project);
        all.windows(self.tracks.len().max(1))
            .any(|w| w == self.tracks.as_slice())
    }

    /// Der Bereich mit dem Rand `edge` bei `tick`. Über den anderen Rand hinaus gezogen,
    /// tauschen die Ränder. `None` ohne Dauer.
    pub fn with_edge(&self, edge: Edge, tick: Tick) -> Option<Self> {
        let fixed = match edge {
            Edge::Start => self.end,
            Edge::End => self.start,
        };
        let (start, end) = (tick.min(fixed), tick.max(fixed));
        (start < end).then(|| Self {
            start,
            end,
            tracks: self.tracks.clone(),
        })
    }

    /// Derselbe Bereich ab `start` auf `tracks`.
    fn moved(&self, start: Tick, tracks: Vec<TrackId>) -> Self {
        Self {
            start,
            end: Tick(start.0.saturating_add(self.length().0)),
            tracks,
        }
    }
}

/// Eine ausgeführte Aktion, die den Bereich an eine andere Stelle bringt.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    /// Der Edit.
    pub edit: GroupClipEdit,
    /// Wo der Bereich danach liegt.
    pub range: TimeRange,
}

/// Die Schnitte an beiden Rändern und das Projekt danach.
struct Pieces {
    scratch: Project,
    splits: Vec<ReplaceClipEdit>,
    /// Die Clips, die nach den Schnitten im Bereich liegen.
    inner: Vec<ClipId>,
}

fn cut_edges(project: &Project, range: &TimeRange, new_id: &mut impl FnMut() -> ClipId) -> Pieces {
    let mut scratch = project.clone();
    let mut splits = Vec::new();
    for at in [range.start, range.end] {
        let crossing: Vec<ClipId> = range
            .tracks
            .iter()
            .filter_map(|id| scratch.track(*id))
            .flat_map(|t| t.clips.iter())
            .filter(|c| c.start < at && at < c.end())
            .map(|c| c.id)
            .collect();
        for clip in crossing {
            if let Some(edit) = split_edit(&scratch, clip, at, new_id()) {
                edit.apply_project(&mut scratch);
                splits.push(edit);
            }
        }
    }
    let inner = range
        .tracks
        .iter()
        .filter_map(|id| scratch.track(*id))
        .flat_map(|t| t.clips.iter())
        .filter(|c| c.start >= range.start && c.end() <= range.end && c.length > Tick::ZERO)
        .map(|c| c.id)
        .collect();
    Pieces {
        scratch,
        splits,
        inner,
    }
}

/// Fasst die Teile zu einem Schritt zusammen, `None` ohne Teile. Die Comp Regel gilt für alle.
fn group(op: RangeOp, edits: Vec<ReplaceClipEdit>) -> Result<Option<GroupClipEdit>, Refusal> {
    if edits.is_empty() {
        return Ok(None);
    }
    let mut edit = GroupClipEdit {
        kind: ClipEditKind::Range(op),
        edits,
    };
    if admit_group(&mut edit) {
        Ok(Some(edit))
    } else {
        Err(Refusal::Comp)
    }
}

/// Teilt alle Clips an beiden Rändern. `Ok(None)`, wenn keiner über einen Rand reicht.
pub fn split_range(
    project: &Project,
    range: &TimeRange,
    new_id: &mut impl FnMut() -> ClipId,
) -> Result<Option<GroupClipEdit>, Refusal> {
    group(RangeOp::Split, cut_edges(project, range, new_id).splits)
}

/// Löscht den Inhalt des Bereichs ([`RangeOp::Delete`] oder [`RangeOp::Cut`]). Mit `ripple`
/// (Edit Modus Shuffle) rückt alles dahinter um die Länge des Bereichs nach vorn.
pub fn delete_range(
    project: &Project,
    range: &TimeRange,
    op: RangeOp,
    ripple: bool,
    new_id: &mut impl FnMut() -> ClipId,
) -> Result<Option<GroupClipEdit>, Refusal> {
    let Pieces {
        mut scratch,
        splits: mut edits,
        inner,
    } = cut_edges(project, range, new_id);
    if let Some(delete) = group_delete_edit(&scratch, &inner) {
        delete.apply_project(&mut scratch);
        edits.extend(delete.edits);
    }
    if ripple {
        edits.extend(close_gap(
            &mut scratch,
            &range.tracks,
            range.end,
            range.length(),
        ));
    }
    group(op, edits)
}

/// Kopiert den Inhalt des Bereichs samt Lücken und Spurabstand. `None`, wenn nichts darin liegt.
pub fn copy_range(project: &Project, range: &TimeRange) -> Option<Clipboard> {
    let mut counter = project.clone();
    let pieces = cut_edges(project, range, &mut || counter.next_clip_id());
    (!pieces.inner.is_empty()).then(|| {
        Clipboard::copy_range(
            &pieces.scratch,
            &pieces.inner,
            range.start,
            range.length(),
            &range.tracks,
        )
    })
}

/// Die Vorschauen der Teile, wenn der Bereich um `shift` Spuren nach `start` geht, mit den
/// Zielspuren des Bereichs.
fn targets(
    scratch: &Project,
    family: &Project,
    inner: &[ClipId],
    range: &TimeRange,
    start: Tick,
    shift: isize,
) -> Result<(Vec<Preview>, Vec<TrackId>), Refusal> {
    // Verdeckte Unterspuren zählen nicht als Zeile, sie folgen ihrer Hauptspur.
    let hidden_main = |id: TrackId| scratch.track(id).and_then(|t| t.parent);
    let mut rows = range_tracks(scratch);
    rows.retain(|&id| hidden_main(id).is_none());
    let shifted = |id: TrackId| {
        let row = rows.iter().position(|t| *t == id)?;
        rows.get(row.checked_add_signed(shift)?).copied()
    };
    // Die Lage einer Unterspur auf der Zielspur: dieselbe Nummer wie auf der alten.
    let target_of = |id: TrackId| match hidden_main(id) {
        None => shifted(id).ok_or(Refusal::Kind),
        Some(_) if shift == 0 => Ok(id),
        Some(main) => {
            let lane = scratch.layers(main).position(|t| t.id == id);
            let target = shifted(main).ok_or(Refusal::Kind)?;
            lane.and_then(|lane| family.layers(target).nth(lane))
                .map(|t| t.id)
                .ok_or(Refusal::Layers)
        }
    };
    let tracks = range
        .tracks
        .iter()
        .filter(|&&id| hidden_main(id).is_none())
        .map(|id| shifted(*id))
        .collect::<Option<Vec<_>>>()
        .ok_or(Refusal::Kind)?;
    let previews = inner
        .iter()
        .filter_map(|id| placement_of(scratch, *id))
        .map(|place| {
            let track = target_of(place.track)?;
            let kind = |id| scratch.track(id).map(|t| t.kind);
            if kind(place.track) != kind(track) {
                return Err(Refusal::Kind);
            }
            Ok(Preview {
                clip: place.clip.id,
                track,
                start: Tick(start.0.saturating_add(place.clip.start.0 - range.start.0)),
                length: place.clip.length,
                offset: place.clip.offset,
                copy: false,
                looping: false,
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok((previews, tracks))
}

/// Verschiebt den Inhalt nach `start` und um `shift` Spuren. Mit `copy` bleiben die Originale
/// ungeschnitten stehen. `Ok(None)`, wenn sich nichts ändert.
pub fn move_range(
    project: &Project,
    range: &TimeRange,
    start: Tick,
    shift: isize,
    copy: bool,
    new_id: &mut impl FnMut() -> ClipId,
) -> Result<Option<Change>, Refusal> {
    move_range_in(project, project, range, start, shift, copy, new_id)
}

/// Wie [`move_range`] mit verdeckten Unterspuren: `project` ist von
/// [`super::family::edit_project`], `family` nennt alle Unterspuren der Zielspuren.
pub fn move_range_in(
    project: &Project,
    family: &Project,
    range: &TimeRange,
    start: Tick,
    shift: isize,
    copy: bool,
    new_id: &mut impl FnMut() -> ClipId,
) -> Result<Option<Change>, Refusal> {
    if start == range.start && shift == 0 {
        return Ok(None);
    }
    let op = if copy { RangeOp::Copy } else { RangeOp::Move };
    place(project, family, range, start, shift, op, new_id)
}

/// Kopiert den Inhalt direkt hinter den Bereich. `Ok(None)`, wenn nichts darin liegt.
pub fn duplicate_range(
    project: &Project,
    range: &TimeRange,
    new_id: &mut impl FnMut() -> ClipId,
) -> Result<Option<Change>, Refusal> {
    place(
        project,
        project,
        range,
        range.end,
        0,
        RangeOp::Duplicate,
        new_id,
    )
}

fn place(
    project: &Project,
    family: &Project,
    range: &TimeRange,
    start: Tick,
    shift: isize,
    op: RangeOp,
    new_id: &mut impl FnMut() -> ClipId,
) -> Result<Option<Change>, Refusal> {
    let pieces = cut_edges(project, range, new_id);
    let (previews, tracks) = targets(&pieces.scratch, family, &pieces.inner, range, start, shift)?;
    let copy = op != RangeOp::Move;
    let Some(moved) = group_move_edit(&pieces.scratch, &previews, copy, new_id) else {
        return Ok(None);
    };
    // Eine Kopie braucht die Schnitte nicht, die Originale bleiben ganz.
    let mut edits = if copy { Vec::new() } else { pieces.splits };
    edits.extend(moved.edits);
    Ok(group(op, edits)?.map(|edit| Change {
        edit,
        range: range.moved(start, tracks),
    }))
}

/// Fügt eine aus einem Bereich kopierte Zwischenablage ein, siehe [`Clipboard::paste`].
/// `Ok(None)`, wenn die Zwischenablage nicht aus einem Bereich stammt.
pub fn paste_range(
    project: &Project,
    board: &Clipboard,
    playhead: Tick,
    snap: Snap,
    track: Option<TrackId>,
    new_id: &mut impl FnMut() -> ClipId,
) -> Result<Option<Change>, Refusal> {
    paste_range_in(project, project, board, playhead, snap, track, new_id)
}

/// Wie [`paste_range`] mit verdeckten Unterspuren, siehe [`move_range_in`].
pub fn paste_range_in(
    project: &Project,
    family: &Project,
    board: &Clipboard,
    playhead: Tick,
    snap: Snap,
    track: Option<TrackId>,
    new_id: &mut impl FnMut() -> ClipId,
) -> Result<Option<Change>, Refusal> {
    let paste = board.paste_in(project, family, playhead, snap, track, new_id);
    if paste.unlayered > 0 {
        return Err(Refusal::Layers);
    }
    if paste.skipped > 0 {
        return Err(Refusal::Kind);
    }
    let (Some(edit), Some(range)) = (
        paste.edit,
        board.paste_target(project, playhead, snap, track),
    ) else {
        return Ok(None);
    };
    Ok(group(RangeOp::Paste, edit.edits)?.map(|edit| Change { edit, range }))
}

#[cfg(test)]
#[path = "timerange_tests.rs"]
mod tests;
