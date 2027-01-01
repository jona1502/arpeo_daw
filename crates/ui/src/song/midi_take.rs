//! Aufnahme von MIDI Noten auf scharfe MIDI Spuren (ADR 0081), ohne gpui.
//!
//! Die Shell meldet jede live gespielte Note und in jedem Takt die Songposition, hier entstehen
//! daraus die Noten in Songticks und am Ende der Edit. Die Position ist die, die der Spieler
//! hört: die app zieht die Laufzeit der Ausgabe schon ab, hier wird nichts mehr verschoben.
//!
//! Die wachsende Anzeige während der Aufnahme kommt aus derselben Rechnung wie der Edit
//! ([`MidiTake::plan`]), nichts davon steht vor dem Stopp im Projekt.

use crate::i18n::SongKey;
use crate::i18n::SongMsg;
use std::collections::BTreeSet;

use rustdaw_model::{
    AssetId, Clip, ClipContent, ClipId, Note, PPQ, Project, Tick, TrackId, TrackKind,
};

use crate::history::{Commands, Edit};
use crate::song::clip_notes::sounding_notes;
use crate::song::wiring::is_placeholder;

/// So kurz vor dem Start der Position darf eine im Vorzähler losgelassene Note noch gespielt
/// sein und auf die Eins fallen.
pub const EARLY_US: u64 = 100_000;
/// Kürzeste Note: Ein und Aus im selben Takt der Oberfläche sollen noch klingen.
pub const MIN_NOTE: u64 = PPQ / 32;
/// Name eines neu aufgenommenen Clips.
pub const CLIP_NAME: SongKey = SongKey::Recording2;

/// Ein Zeitpunkt, wie ihn die Shell sieht.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    /// Gehörte Songposition, `None`, solange sie steht (Stop, Vorzähler, Laden).
    pub position: Option<Tick>,
    /// Wanduhr in Mikrosekunden seit einem festen Nullpunkt.
    pub wall_us: u64,
    /// Tempo an der Position.
    pub bpm: f64,
}

/// Eine gedrückte Taste.
#[derive(Clone, Copy, Debug)]
struct Held {
    pitch: u8,
    velocity: u8,
    start: u64,
}

/// Eine Taste, die kam, während die Position stand.
#[derive(Clone, Copy, Debug)]
struct Pending {
    pitch: u8,
    velocity: u8,
    on_us: u64,
    off_us: Option<u64>,
}

/// Eine laufende Aufnahme.
#[derive(Clone, Debug)]
pub struct MidiTake {
    tracks: Vec<TrackId>,
    punch: Option<(Tick, Tick)>,
    looped: Option<(Tick, Tick)>,
    /// Fertige Noten in Songticks.
    notes: Vec<Note>,
    held: Vec<Held>,
    pending: Vec<Pending>,
    /// Letzte laufende Position.
    last: Option<u64>,
    /// Wanduhr des letzten [`MidiTake::frame`].
    seen_us: u64,
}

/// Die scharfen MIDI Spuren in Spurreihenfolge.
pub fn armed_midi_tracks(project: &Project) -> Vec<TrackId> {
    project
        .tracks
        .iter()
        .filter(|t| t.kind == TrackKind::Midi && t.rec_arm && !is_placeholder(t.id))
        .map(|t| t.id)
        .collect()
}

/// Statusmeldung nach der Aufnahme.
pub fn status_text(notes: usize) -> String {
    let word = if notes == 1 {
        SongKey::Note.t()
    } else {
        SongKey::Notes.t()
    };
    SongMsg::NotesRecorded {
        n: &notes.to_string(),
        word,
    }
    .text()
}

fn us_to_ticks(us: u64, bpm: f64) -> u64 {
    (us as f64 * bpm * PPQ as f64 / 60e6).round() as u64
}

impl MidiTake {
    /// Neue Aufnahme auf `tracks`, mit `punch` nur in diesem Bereich.
    pub fn new(tracks: Vec<TrackId>, punch: Option<(Tick, Tick)>) -> Self {
        Self {
            tracks,
            punch,
            looped: None,
            notes: Vec::new(),
            held: Vec::new(),
            pending: Vec::new(),
            last: None,
            seen_us: 0,
        }
    }

    /// Die Schleife, wie sie gerade gilt.
    pub fn set_loop(&mut self, range: Option<(Tick, Tick)>) {
        self.looped = range;
    }

    /// Ein Takt der Oberfläche: erkennt Schleifensprünge und den Start nach dem Vorzähler.
    pub fn frame(&mut self, now: Moment) {
        self.seen_us = now.wall_us;
        let Some(position) = now.position else {
            self.cut();
            return;
        };
        let at = position.0;
        if let Some(last) = self.last
            && at < last
        {
            // Am Schleifenende enden die Noten dort, nach anderen Sprüngen zurück (Songende)
            // an der letzten Position.
            let end = self
                .looped
                .map(|(_, end)| end.0)
                .filter(|end| last < *end)
                .unwrap_or(last);
            self.release_all(end, end);
        }
        self.start_pending(at, now);
        self.last = Some(at);
    }

    /// Die Tasten aus der Zeit, in der die Position stand: noch gehaltene beginnen hier, kurz
    /// vorher angeschlagene fallen hierher, ältere gehören zum Vorzähler und zählen nicht.
    fn start_pending(&mut self, at: u64, now: Moment) {
        for p in std::mem::take(&mut self.pending) {
            match p.off_us {
                None => self.held.push(Held {
                    pitch: p.pitch,
                    velocity: p.velocity,
                    start: at,
                }),
                Some(off) if p.on_us.saturating_add(EARLY_US) >= now.wall_us => {
                    let length = us_to_ticks(off.saturating_sub(p.on_us), now.bpm);
                    self.notes.push(Note {
                        start: Tick(at),
                        length: Tick(length.max(MIN_NOTE)),
                        pitch: p.pitch,
                        velocity: p.velocity,
                    });
                }
                Some(_) => {}
            }
        }
    }

    /// Eine live gespielte Taste, Anschlag 0 ist Loslassen.
    ///
    /// `now` ist der Anschlag. Liegt er vor dem letzten [`Self::frame`], ändert er an dessen
    /// Stand nichts mehr.
    pub fn note(&mut self, pitch: u8, velocity: u8, now: Moment) {
        if now.wall_us >= self.seen_us {
            self.frame(now);
        }
        let Some(at) = now.position else {
            let open = self
                .pending
                .iter_mut()
                .find(|p| p.pitch == pitch && p.off_us.is_none());
            if let Some(open) = open {
                open.off_us = Some(now.wall_us);
            }
            if velocity > 0 {
                self.pending.push(Pending {
                    pitch,
                    velocity,
                    on_us: now.wall_us,
                    off_us: None,
                });
            }
            return;
        };
        if let Some(i) = self.held.iter().position(|h| h.pitch == pitch) {
            let held = self.held.remove(i);
            self.close(held, at.0, u64::MAX);
        }
        if velocity > 0 {
            self.held.push(Held {
                pitch,
                velocity,
                start: at.0,
            });
        }
    }

    /// Ein Sprung oder Stillstand: gehaltene Noten enden an der letzten Position.
    pub fn cut(&mut self) {
        if let Some(last) = self.last.take() {
            self.release_all(last, u64::MAX);
        }
    }

    /// Das Ende der Aufnahme: gehaltene Noten enden hier.
    pub fn finish(&mut self, now: Moment) {
        self.frame(now);
        self.cut();
        self.pending.clear();
    }

    fn release_all(&mut self, at: u64, cap: u64) {
        for held in std::mem::take(&mut self.held) {
            self.close(held, at, cap);
        }
    }

    /// Schließt eine Note bei `end`, mindestens [`MIN_NOTE`] lang und nicht über `cap`.
    fn close(&mut self, held: Held, end: u64, cap: u64) {
        let start = held.start;
        let end = end
            .max(start.saturating_add(MIN_NOTE))
            .min(cap.max(start.saturating_add(1)));
        self.notes.push(Note {
            start: Tick(start),
            length: Tick(end - start),
            pitch: held.pitch,
            velocity: held.velocity,
        });
    }

    /// Die Noten in Songticks, gehaltene bis `until`, auf den Punch Bereich gekürzt und nach
    /// Beginn sortiert.
    pub fn notes(&self, until: Tick) -> Vec<Note> {
        let held = self.held.iter().map(|h| Note {
            start: Tick(h.start),
            length: Tick(until.0.saturating_sub(h.start).max(MIN_NOTE)),
            pitch: h.pitch,
            velocity: h.velocity,
        });
        let mut notes: Vec<Note> = self
            .notes
            .iter()
            .copied()
            .chain(held)
            .filter_map(|n| {
                let Some((from, to)) = self.punch else {
                    return Some(n);
                };
                let start = n.start.0.max(from.0);
                let end = n.start.0.saturating_add(n.length.0).min(to.0);
                (end > start).then(|| Note {
                    start: Tick(start),
                    length: Tick(end - start),
                    ..n
                })
            })
            .collect();
        notes.sort_by_key(|n| (n.start, n.pitch));
        notes
    }

    /// Was die Aufnahme an den Clips ändert, leer ohne Noten. Mit `growing` (die laufende
    /// Anzeige) reicht der Clip bis dorthin statt bis zum Ende des letzten Taktes.
    pub fn plan(&self, project: &Project, growing: Option<Tick>) -> Vec<TrackChange> {
        let notes = self.notes(growing.or(self.last.map(Tick)).unwrap_or(Tick::ZERO));
        let Some(span) = self.span(project, &notes, growing) else {
            return Vec::new();
        };
        self.tracks
            .iter()
            .enumerate()
            .filter_map(|(i, id)| {
                let track = project.track(*id)?;
                Some(merge(track.id, &track.clips, span, &notes, i))
            })
            .collect()
    }

    /// Der Platz des neuen Materials auf der Zeitleiste.
    fn span(&self, project: &Project, notes: &[Note], growing: Option<Tick>) -> Option<(u64, u64)> {
        let first = notes.first()?.start.0;
        let last = notes.iter().map(|n| n.start.0 + n.length.0).max()?;
        let map = &project.tempo_map;
        let bar_of = |t: u64| map.tick_to_barbeat(Tick(t)).bar;
        let mut start = map.bar_start_tick(bar_of(first)).0;
        let mut end = match growing {
            Some(until) => until.0.max(last),
            None => {
                let bar = bar_of(last.saturating_sub(1));
                map.bar_start_tick(bar.saturating_add(1)).0
            }
        };
        if let Some((from, to)) = self.punch {
            start = start.max(from.0);
            end = end.min(to.0);
        }
        if let Some((from, to)) = self.looped {
            if first >= from.0 {
                start = start.max(from.0);
            }
            if last <= to.0 {
                end = end.min(to.0);
            }
        }
        Some((start, end.max(start.saturating_add(1))))
    }
}

/// Die Änderung an den Clips einer Spur.
#[derive(Clone, Debug, PartialEq)]
pub struct TrackChange {
    /// Die Spur.
    pub track: TrackId,
    /// Die Clips, die in [`Self::added`] aufgehen, mit ihrem Platz in der Liste.
    pub removed: Vec<(usize, Clip)>,
    /// Der Clip nach der Aufnahme.
    pub added: Clip,
    /// Ob [`Self::added`] noch eine Kennung braucht.
    pub fresh: bool,
}

/// Legt `notes` (Songticks) im Bereich `span` auf eine Spur. Liegen dort schon MIDI Clips,
/// werden sie zu einem Clip vereint, sonst entsteht ein neuer. So verschwindet keine Note hinter
/// einem anderen Clip.
fn merge(
    track: TrackId,
    clips: &[Clip],
    span: (u64, u64),
    notes: &[Note],
    index: usize,
) -> TrackChange {
    let (mut start, mut end) = span;
    let mut under = BTreeSet::new();
    loop {
        let before = under.len();
        for (i, c) in clips.iter().enumerate() {
            // Ein stummer Clip bleibt, wie er ist, sonst wäre die Aufnahme stumm.
            let midi = matches!(c.content, ClipContent::Midi { .. }) && !c.muted;
            if midi && c.start.0 < end && start < c.end().0 && under.insert(i) {
                start = start.min(c.start.0);
                end = end.max(c.end().0);
            }
        }
        if under.len() == before {
            break;
        }
    }
    let base = under
        .iter()
        .copied()
        .min_by_key(|&i| (clips[i].start, clips[i].id));
    let mut all: Vec<Note> = under
        .iter()
        .flat_map(|&i| carried(&clips[i], start, end))
        .collect();
    all.extend(notes.iter().filter_map(|n| {
        let from = n.start.0.max(start);
        let to = n.start.0.saturating_add(n.length.0).min(end);
        (to > from).then(|| Note {
            start: Tick(from - start),
            length: Tick(to - from),
            ..*n
        })
    }));
    all.sort_by_key(|n| (n.start, n.pitch));
    let mut added = match base {
        Some(i) => clips[i].clone(),
        None => Clip {
            comp_of: None,
            muted: false,
            loop_len: None,
            loop_phase: Tick::ZERO,
            lanes: Vec::new(),
            // Vorläufig, je Spur verschieden, siehe `MidiTakeEdit::new`.
            id: ClipId(u32::MAX - u32::try_from(index).unwrap_or(0)),
            start: Tick(start),
            length: Tick(end - start),
            offset: Tick::ZERO,
            name: CLIP_NAME.t().to_owned(),
            color: None,
            content: ClipContent::Midi { notes: Vec::new() },
        },
    };
    added.start = Tick(start);
    added.length = Tick(end - start);
    added.content = ClipContent::Midi { notes: all };
    // Schleifen sind ausgerollt, siehe `carried`.
    added.loop_len = None;
    added.loop_phase = Tick::ZERO;
    if let Some(i) = base {
        let shift = clips[i].start.0.saturating_sub(start);
        for point in added.lanes.iter_mut().flat_map(|l| &mut l.points) {
            point.tick = Tick(point.tick.0.saturating_add(shift));
        }
    }
    TrackChange {
        track,
        removed: under.iter().map(|&i| (i, clips[i].clone())).collect(),
        added,
        fresh: base.is_none(),
    }
}

/// Die Noten eines Clips, der in den Clip `[start, end)` aufgeht, relativ zu diesem. Was der
/// alte Clip abgeschnitten hat, soll durch das Wachsen nicht wieder erklingen.
fn carried(clip: &Clip, start: u64, end: u64) -> Vec<Note> {
    let ClipContent::Midi { notes } = &clip.content else {
        return Vec::new();
    };
    let shift = clip.start.0.saturating_sub(start);
    if clip.loop_len.is_some() {
        return sounding_notes(clip)
            .into_iter()
            .map(|n| Note {
                start: Tick(n.start.0.saturating_add(shift)),
                ..n
            })
            .collect();
    }
    let grows = clip.end().0 < end;
    notes
        .iter()
        .filter_map(|n| {
            let mut moved = *n;
            moved.start = Tick(n.start.0.saturating_add(shift));
            if n.start >= clip.length {
                // Nur behalten, was auch im neuen Clip verborgen bleibt.
                return (moved.start.0 >= end - start).then_some(moved);
            }
            if grows {
                moved.length = Tick(n.length.0.min(clip.length.0 - n.start.0));
            }
            Some(moved)
        })
        .collect()
}

/// Eine MIDI Aufnahme als ein Schritt für Rückgängig.
#[derive(Clone, Debug, PartialEq)]
pub struct MidiTakeEdit {
    changes: Vec<TrackChange>,
}

impl MidiTakeEdit {
    /// Vergibt die Kennungen neuer Clips aus `project`, `None` ohne Änderung. Angewendet ist
    /// damit noch nichts.
    pub fn new(project: &mut Project, mut changes: Vec<TrackChange>) -> Option<Self> {
        for change in changes.iter_mut().filter(|c| c.fresh) {
            change.added.id = project.next_clip_id();
        }
        (!changes.is_empty()).then_some(Self { changes })
    }
}

impl Edit for MidiTakeEdit {
    fn apply(&self, _out: &mut Commands) {}

    fn revert(&self, _out: &mut Commands) {}

    fn apply_project(&self, project: &mut Project) {
        for change in &self.changes {
            let Some(track) = project.track_mut(change.track) else {
                continue;
            };
            if track
                .clips
                .iter()
                .any(|c| c.id == change.added.id && *c == change.added)
            {
                continue;
            }
            let at = change.removed.first().map_or(track.clips.len(), |r| r.0);
            track
                .clips
                .retain(|c| !change.removed.iter().any(|(_, r)| r.id == c.id));
            track
                .clips
                .insert(at.min(track.clips.len()), change.added.clone());
        }
    }

    fn revert_project(&self, project: &mut Project) {
        for change in self.changes.iter().rev() {
            let Some(track) = project.track_mut(change.track) else {
                continue;
            };
            track.clips.retain(|c| c.id != change.added.id);
            for (i, clip) in &change.removed {
                track
                    .clips
                    .insert((*i).min(track.clips.len()), clip.clone());
            }
        }
    }

    fn assets(&self, _out: &mut BTreeSet<AssetId>) {}

    fn approx_bytes(&self) -> usize {
        let heap = |c: &TrackChange| {
            crate::history_size::clip_heap(&c.added)
                + c.removed
                    .iter()
                    .map(|(_, clip)| crate::history_size::clip_heap(clip))
                    .sum::<usize>()
        };
        std::mem::size_of_val(self) + self.changes.iter().map(heap).sum::<usize>()
    }

    fn label(&self) -> String {
        SongKey::MidiRecording.t().to_owned()
    }
}

#[cfg(test)]
#[path = "midi_take_tests.rs"]
mod tests;
