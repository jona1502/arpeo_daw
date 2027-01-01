//! Piano Roll v1, Spur B: Notenlogik und Geometrie ohne gpui, dazu die Ansicht.

pub mod audition;
pub mod clipboard;
pub mod cliplen;
pub mod geometry;
pub mod ghosts;
pub mod lock;
pub mod look;
pub mod looped;
pub mod notes;
pub mod ruler;
pub mod scale;
pub mod selection;
pub mod stamp;
pub mod step_input;
pub mod tools;
pub mod typing;
pub mod view;
pub mod wiring;

use crate::i18n::SongKey;
use rustdaw_model::{ClipContent, ClipId, Note, Project, Tick, TrackId};

use crate::history::{Commands, Edit};

/// Ersetzt die Notenliste eines MIDI Clips (Undo über die alte Liste), auf Wunsch samt seiner
/// Länge.
///
/// Fehlt Spur oder Clip, oder ist der Clip kein MIDI Clip, tut der Edit nichts. Die Engine
/// bekommt keine Befehle, sondern den neuen Plan des Songs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotesEdit {
    /// Die Spur.
    pub track: TrackId,
    /// Der Clip.
    pub clip: ClipId,
    /// Noten vor der Änderung.
    pub before: Vec<Note>,
    /// Noten nach der Änderung.
    pub after: Vec<Note>,
    /// Länge des Clips vor und nach der Änderung, `None` wenn sie bleibt.
    pub lengths: Option<(Tick, Tick)>,
    /// Deutsches Label.
    pub label: SongKey,
}

impl NotesEdit {
    /// Label für [`notes::place_note`].
    pub const PLACE: SongKey = SongKey::PrPlaceNote;
    /// Label für [`notes::place_chord`].
    pub const PLACE_CHORD: SongKey = SongKey::PrPlaceChord;
    /// Label für eine Note der Schritteingabe ([`step_input::StepInput`]).
    pub const STEP_INPUT: SongKey = SongKey::PrStepInput;
    /// Label für einen Aufnahmedurchlauf mit dem Tastaturklavier ([`typing::RecordSession`]).
    pub const RECORD: SongKey = SongKey::PrRecordNotes;
    /// Label für [`notes::move_notes`].
    pub const MOVE: SongKey = SongKey::PrMoveNotes;
    /// Label für [`notes::resize_note`].
    pub const RESIZE: SongKey = SongKey::PrResizeNotes;
    /// Label für [`notes::delete_notes`].
    pub const DELETE: SongKey = SongKey::PrDeleteNotes;
    /// Label für [`notes::set_velocity`].
    pub const VELOCITY: SongKey = SongKey::PrVelocity;
    /// Label für [`notes::quantize`].
    pub const QUANTIZE: SongKey = SongKey::Quantize;
    /// Label für [`tools::humanize::humanize`].
    pub const HUMANIZE: SongKey = SongKey::Humanize;
    /// Label für [`tools::velocity::scale_velocity`].
    pub const VELOCITY_SCALE: SongKey = SongKey::ScaleVelocity;
    /// Label für [`tools::velocity::fix_velocity`].
    pub const VELOCITY_SET: SongKey = SongKey::SetVelocity;
    /// Label für die Linie in der Velocity Spur ([`tools::velocity::ramp_velocity`]).
    pub const VELOCITY_LINE: SongKey = SongKey::VelocityLine;
    /// Label für Crescendo ([`tools::velocity::ramp_over`]).
    pub const CRESCENDO: SongKey = SongKey::Crescendo;
    /// Label für Decrescendo ([`tools::velocity::ramp_over`]).
    pub const DECRESCENDO: SongKey = SongKey::Decrescendo;
    /// Label für [`tools::legato::legato`].
    pub const LEGATO: SongKey = SongKey::Legato;
    /// Label für [`tools::legato::set_lengths`].
    pub const LENGTHS: SongKey = SongKey::SetLengths;
    /// Label für [`tools::arp::arpeggiate`].
    pub const ARP: SongKey = SongKey::Arpeggio;
    /// Label für [`tools::strum::strum`].
    pub const STRUM: SongKey = SongKey::Strum;
    /// Label für [`tools::split::split`].
    pub const SPLIT: SongKey = SongKey::SplitNotes;
    /// Label für "An Skala anpassen" (`PianoRollView::snap_to_scale`).
    pub const SCALE_SNAP: SongKey = SongKey::SnapToScale;

    /// Label für Strg+X ([`clipboard::copy_selection`] mit [`notes::delete_notes`]).
    pub const CUT: SongKey = SongKey::CutNotes;
    /// Label für Strg+V ([`clipboard::paste`]).
    pub const PASTE: SongKey = SongKey::PasteNotes;
    /// Label für Strg+D ([`clipboard::duplicate`]).
    pub const DUPLICATE: SongKey = SongKey::DuplicateNotes;

    /// Setzt die Notenliste des Clips auf `notes` und seine Länge auf `length`.
    fn set(&self, project: &mut Project, notes: &[Note], length: Option<Tick>) {
        let clip = project
            .track_mut(self.track)
            .and_then(|t| t.clips.iter_mut().find(|c| c.id == self.clip));
        let Some(clip) = clip else {
            return;
        };
        if let ClipContent::Midi { notes: stored } = &mut clip.content {
            stored.clear();
            stored.extend_from_slice(notes);
            clip.length = length.unwrap_or(clip.length);
        }
    }
}

impl Edit for NotesEdit {
    fn approx_bytes(&self) -> usize {
        std::mem::size_of_val(self)
            + crate::history_size::notes_heap(&self.before)
            + crate::history_size::notes_heap(&self.after)
    }

    fn apply(&self, _out: &mut Commands) {}

    fn revert(&self, _out: &mut Commands) {}

    fn apply_project(&self, project: &mut Project) {
        self.set(project, &self.after, self.lengths.map(|(_, new)| new));
    }

    fn revert_project(&self, project: &mut Project) {
        self.set(project, &self.before, self.lengths.map(|(old, _)| old));
    }

    fn label(&self) -> String {
        self.label.t().to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustdaw_model::{AssetId, Clip, Rgb, Track, TrackKind};

    fn note(start: u64) -> Note {
        Note {
            start: Tick(start),
            length: Tick(10),
            pitch: 60,
            velocity: 100,
        }
    }

    fn project(content: ClipContent) -> Project {
        let mut project = Project::new("Test");
        let mut track = Track::new(TrackId(1), "Keys", Rgb(1, 2, 3), TrackKind::Midi);
        track.clips.push(Clip {
            comp_of: None,
            id: ClipId(7),
            start: Tick::ZERO,
            length: Tick(1000),
            offset: Tick::ZERO,
            name: "Clip".to_string(),
            color: None,
            content,
            muted: false,
            loop_len: None,
            loop_phase: Tick::ZERO,
            lanes: Vec::new(),
        });
        project.tracks.push(track);
        project
    }

    fn edit(track: u32, clip: u32) -> NotesEdit {
        NotesEdit {
            track: TrackId(track),
            clip: ClipId(clip),
            before: vec![note(0)],
            after: vec![note(0), note(5)],
            lengths: None,
            label: NotesEdit::PLACE,
        }
    }

    fn notes_of(project: &Project) -> Option<Vec<Note>> {
        match &project.track(TrackId(1))?.clips.first()?.content {
            ClipContent::Midi { notes } => Some(notes.clone()),
            ClipContent::Audio { .. } => None,
        }
    }

    #[test]
    fn apply_and_revert_swap_the_note_list() {
        let mut p = project(ClipContent::Midi {
            notes: vec![note(0)],
        });
        let e = edit(1, 7);
        e.apply_project(&mut p);
        assert_eq!(notes_of(&p), Some(vec![note(0), note(5)]));
        e.revert_project(&mut p);
        assert_eq!(notes_of(&p), Some(vec![note(0)]));
    }

    #[test]
    fn missing_track_or_clip_and_audio_clips_stay_untouched() {
        let midi = ClipContent::Midi { notes: vec![] };
        for (t, c) in [(2, 7), (1, 8)] {
            let mut p = project(midi.clone());
            let before = p.clone();
            edit(t, c).apply_project(&mut p);
            assert_eq!(p, before);
        }
        let mut p = project(ClipContent::Audio {
            warp: None,
            asset: AssetId(1),
            gain_db: 0.0,
            fades: rustdaw_model::Fades::NONE,
            reversed: false,
            transpose_cents: 0,
            markers: Vec::new(),
        });
        let before = p.clone();
        edit(1, 7).apply_project(&mut p);
        assert_eq!(p, before);
    }

    #[test]
    fn chord_label_is_german_and_differs_from_the_single_note() {
        assert_eq!(
            NotesEdit::PLACE_CHORD.text(crate::i18n::Lang::De),
            "Akkord setzen"
        );
        assert_ne!(NotesEdit::PLACE_CHORD, NotesEdit::PLACE);
    }

    #[test]
    fn clipboard_labels_are_german_and_distinct() {
        let all = [
            NotesEdit::CUT,
            NotesEdit::PASTE,
            NotesEdit::DUPLICATE,
            NotesEdit::DELETE,
            NotesEdit::MOVE,
        ];
        assert_eq!(
            NotesEdit::CUT.text(crate::i18n::Lang::De),
            "Noten ausschneiden"
        );
        assert_eq!(
            NotesEdit::PASTE.text(crate::i18n::Lang::De),
            "Noten einfügen"
        );
        assert_eq!(
            NotesEdit::DUPLICATE.text(crate::i18n::Lang::De),
            "Noten duplizieren"
        );
        for (i, a) in all.iter().enumerate() {
            assert!(all.iter().skip(i + 1).all(|b| a != b));
        }
    }

    #[test]
    fn label_is_the_german_text_and_no_engine_commands() {
        let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
        let e = edit(1, 7);
        assert_eq!(e.label(), "Note setzen");
        let mut out = Commands::new();
        e.apply(&mut out);
        e.revert(&mut out);
        assert!(out.is_empty());
    }
}
