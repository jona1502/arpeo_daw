use rustdaw_model::{Clip, ClipContent, Note, PPQ, Project, Rgb, Tick, Track, TrackId, TrackKind};

use super::*;
use crate::history::Edit;

const BAR: u64 = 4 * PPQ;
/// 120 bpm.
const BPM: f64 = 120.0;

/// Ein Zeitpunkt, an dem die Position läuft. Die Wanduhr folgt ihr (1920 Ticks je Sekunde).
fn at(tick: u64) -> Moment {
    Moment {
        position: Some(Tick(tick)),
        wall_us: tick * 1_000_000 / 1920,
        bpm: BPM,
    }
}

/// Ein Zeitpunkt, an dem die Position steht (Vorzähler, Laden).
fn standing(wall_us: u64) -> Moment {
    Moment {
        position: None,
        wall_us,
        bpm: BPM,
    }
}

fn take() -> MidiTake {
    MidiTake::new(vec![TrackId(1)], None)
}

fn play(take: &mut MidiTake, pitch: u8, from: u64, to: u64) {
    take.note(pitch, 90, at(from));
    take.note(pitch, 0, at(to));
}

fn note(start: u64, length: u64, pitch: u8) -> Note {
    Note {
        start: Tick(start),
        length: Tick(length),
        pitch,
        velocity: 90,
    }
}

fn project() -> Project {
    let mut p = Project::new("T");
    p.tracks = vec![
        Track::new(TrackId(1), "Keys", Rgb(1, 2, 3), TrackKind::Midi),
        Track::new(TrackId(2), "Gtr", Rgb(4, 5, 6), TrackKind::Audio),
        Track::new(TrackId(3), "Pad", Rgb(7, 8, 9), TrackKind::Midi),
    ];
    p
}

fn midi_clip(p: &mut Project, track: u32, start: u64, length: u64, notes: Vec<Note>) -> Clip {
    let clip = Clip {
        comp_of: None,
        muted: false,
        loop_len: None,
        loop_phase: Tick::ZERO,
        lanes: Vec::new(),
        id: p.next_clip_id(),
        start: Tick(start),
        length: Tick(length),
        offset: Tick::ZERO,
        name: "Alt".to_owned(),
        color: None,
        content: ClipContent::Midi { notes },
    };
    let track = p.track_mut(TrackId(track)).expect("Spur");
    track.clips.push(clip.clone());
    clip
}

fn notes_of(clip: &Clip) -> &[Note] {
    match &clip.content {
        ClipContent::Midi { notes } => notes,
        ClipContent::Audio { .. } => panic!("MIDI Clip erwartet"),
    }
}

/// Plant, wendet an und gibt die Clips der Spur zurück.
fn land(p: &mut Project, take: &MidiTake) -> Vec<Clip> {
    if let Some(edit) = MidiTakeEdit::new(p, take.plan(p, None)) {
        edit.apply_project(p);
    }
    p.track(TrackId(1)).expect("Spur").clips.clone()
}

#[test]
fn only_armed_midi_tracks_take_part() {
    let mut p = project();
    assert_eq!(armed_midi_tracks(&p), Vec::<TrackId>::new());
    for t in &mut p.tracks {
        t.rec_arm = t.id != TrackId(3);
    }
    assert_eq!(armed_midi_tracks(&p), vec![TrackId(1)]);
}

#[test]
fn notes_keep_the_song_position_where_they_were_played() {
    let mut t = take();
    play(&mut t, 60, BAR + 480, BAR + 960);
    assert_eq!(t.notes(Tick(2 * BAR)), vec![note(BAR + 480, 480, 60)]);
}

#[test]
fn a_held_note_ends_when_the_recording_stops() {
    let mut t = take();
    t.note(60, 90, at(480));
    t.finish(at(1440));
    assert_eq!(t.notes(Tick(1440)), vec![note(480, 960, 60)]);
}

#[test]
fn a_note_off_without_on_is_ignored_and_a_repeated_on_ends_the_old_note() {
    let mut t = take();
    t.note(60, 0, at(100));
    t.note(60, 90, at(200));
    t.note(60, 90, at(400));
    t.note(60, 0, at(600));
    assert_eq!(
        t.notes(Tick(BAR)),
        vec![note(200, 200, 60), note(400, 200, 60)]
    );
}

#[test]
fn a_tap_shorter_than_a_frame_still_sounds() {
    let mut t = take();
    play(&mut t, 60, 480, 480);
    assert_eq!(t.notes(Tick(BAR)), vec![note(480, MIN_NOTE, 60)]);
}

#[test]
fn keys_released_during_the_count_in_are_not_recorded() {
    let mut t = take();
    t.note(60, 90, standing(1_000_000));
    t.note(60, 0, standing(1_200_000));
    t.frame(standing(2_000_000));
    t.frame(Moment {
        position: Some(Tick::ZERO),
        wall_us: 2_000_000,
        bpm: BPM,
    });
    t.finish(at(BAR));
    assert!(t.notes(Tick(BAR)).is_empty());
}

#[test]
fn a_tap_just_before_the_one_lands_on_it() {
    let mut t = take();
    t.note(60, 90, standing(1_950_000));
    t.note(60, 0, standing(2_000_000));
    t.frame(Moment {
        position: Some(Tick(BAR)),
        wall_us: 2_000_000,
        bpm: BPM,
    });
    // 50 ms sind bei 120 bpm 96 Ticks.
    assert_eq!(t.notes(Tick(BAR)), vec![note(BAR, 96, 60)]);
}

#[test]
fn a_key_held_over_the_count_in_starts_on_the_one() {
    let mut t = take();
    t.note(60, 90, standing(100_000));
    t.frame(Moment {
        position: Some(Tick(BAR)),
        wall_us: 2_000_000,
        bpm: BPM,
    });
    t.note(60, 0, at(BAR + 960));
    assert_eq!(t.notes(Tick(2 * BAR)), vec![note(BAR, 960, 60)]);
}

#[test]
fn a_loop_jump_ends_held_notes_at_the_loop_end() {
    let mut t = take();
    t.set_loop(Some((Tick::ZERO, Tick(BAR))));
    t.note(60, 90, at(BAR - 480));
    t.frame(at(BAR - 20));
    t.frame(at(100));
    // Das Loslassen nach dem Sprung gehört zu keiner Note mehr.
    t.note(60, 0, at(200));
    assert_eq!(t.notes(Tick(200)), vec![note(BAR - 480, 480, 60)]);
}

#[test]
fn loop_passes_are_layered_into_one_clip_inside_the_loop() {
    let mut p = project();
    let mut t = take();
    t.set_loop(Some((Tick(BAR), Tick(3 * BAR))));
    play(&mut t, 60, BAR + 480, BAR + 960);
    play(&mut t, 62, 2 * BAR, 2 * BAR + 480);
    t.frame(at(3 * BAR - 10));
    play(&mut t, 64, BAR, BAR + 480);
    let clips = land(&mut p, &t);
    assert_eq!(clips.len(), 1);
    assert_eq!(
        (clips[0].start, clips[0].length),
        (Tick(BAR), Tick(2 * BAR))
    );
    assert_eq!(
        notes_of(&clips[0]),
        [note(0, 480, 64), note(480, 480, 60), note(BAR, 480, 62)]
    );
}

#[test]
fn a_seek_ends_held_notes_where_they_were() {
    let mut t = take();
    t.note(60, 90, at(480));
    t.frame(at(960));
    t.cut();
    t.frame(at(5 * BAR));
    t.note(60, 0, at(5 * BAR + 10));
    assert_eq!(t.notes(Tick(6 * BAR)), vec![note(480, 480, 60)]);
}

#[test]
fn punch_limits_the_notes_to_its_range() {
    let punch = (Tick(BAR), Tick(2 * BAR));
    let mut p = project();
    let mut t = MidiTake::new(vec![TrackId(1)], Some(punch));
    play(&mut t, 60, 100, 500);
    play(&mut t, 62, BAR - 100, BAR + 100);
    play(&mut t, 64, 2 * BAR - 100, 2 * BAR + 100);
    play(&mut t, 65, 2 * BAR + 10, 2 * BAR + 500);
    let clips = land(&mut p, &t);
    assert_eq!(clips.len(), 1);
    assert_eq!((clips[0].start, clips[0].length), (Tick(BAR), Tick(BAR)));
    assert_eq!(
        notes_of(&clips[0]),
        [note(0, 100, 62), note(BAR - 100, 100, 64)]
    );
}

#[test]
fn without_a_note_no_clip_is_made() {
    let p = project();
    let mut t = take();
    t.finish(at(4 * BAR));
    assert!(t.plan(&p, None).is_empty());
    assert!(t.plan(&p, Some(Tick(4 * BAR))).is_empty());
}

#[test]
fn a_new_clip_spans_whole_bars_around_the_notes() {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let mut p = project();
    let mut t = take();
    play(&mut t, 60, BAR + 960, BAR + 1440);
    play(&mut t, 64, 2 * BAR + 100, 2 * BAR + 200);
    let clips = land(&mut p, &t);
    assert_eq!(clips.len(), 1);
    assert_eq!(clips[0].name, "Aufnahme");
    assert_eq!(
        (clips[0].start, clips[0].length),
        (Tick(BAR), Tick(2 * BAR))
    );
    assert_eq!(
        notes_of(&clips[0]),
        [note(960, 480, 60), note(BAR + 100, 100, 64)]
    );
}

#[test]
fn recording_over_a_clip_merges_into_it_and_keeps_every_note() {
    let mut p = project();
    let old = midi_clip(&mut p, 1, BAR, BAR, vec![note(0, 480, 40)]);
    let other = midi_clip(&mut p, 1, 8 * BAR, BAR, vec![note(0, 480, 41)]);
    let mut t = take();
    play(&mut t, 60, 100, 200);
    play(&mut t, 62, 2 * BAR + 100, 2 * BAR + 200);
    let clips = land(&mut p, &t);
    assert_eq!(clips.len(), 2);
    let merged = clips.iter().find(|c| c.id == old.id).expect("alter Clip");
    assert_eq!(merged.name, "Alt");
    assert_eq!((merged.start, merged.length), (Tick::ZERO, Tick(3 * BAR)));
    assert_eq!(
        notes_of(merged),
        [
            note(100, 100, 60),
            note(BAR, 480, 40),
            note(2 * BAR + 100, 100, 62)
        ]
    );
    assert!(clips.contains(&other), "weiter weg bleibt unberührt");
}

#[test]
fn several_clips_under_the_recording_become_one() {
    let mut p = project();
    let first = midi_clip(&mut p, 1, 0, BAR, vec![note(0, 480, 40)]);
    midi_clip(&mut p, 1, 2 * BAR, BAR, vec![note(10, 480, 41)]);
    let mut t = take();
    play(&mut t, 60, BAR - 100, 2 * BAR + 100);
    let clips = land(&mut p, &t);
    assert_eq!(clips.len(), 1);
    assert_eq!(clips[0].id, first.id);
    assert_eq!(
        (clips[0].start, clips[0].length),
        (Tick::ZERO, Tick(3 * BAR))
    );
    assert_eq!(
        notes_of(&clips[0]),
        [
            note(0, 480, 40),
            note(BAR - 100, BAR + 200, 60),
            note(2 * BAR + 10, 480, 41)
        ]
    );
}

#[test]
fn trimmed_away_notes_do_not_come_back_when_a_clip_grows() {
    let mut p = project();
    // Die zweite Note liegt hinter dem Clipende, die erste ragt darüber hinaus.
    midi_clip(
        &mut p,
        1,
        0,
        BAR,
        vec![note(BAR - 100, 500, 40), note(BAR + 200, 100, 41)],
    );
    let mut t = take();
    play(&mut t, 60, 100, 200);
    play(&mut t, 62, BAR + 1000, BAR + 1100);
    let clips = land(&mut p, &t);
    assert_eq!(clips.len(), 1);
    assert_eq!(
        notes_of(&clips[0]),
        [
            note(100, 100, 60),
            note(BAR - 100, 100, 40),
            note(BAR + 1000, 100, 62)
        ]
    );
}

#[test]
fn overdubbing_inside_a_clip_leaves_its_hidden_notes_alone() {
    let mut p = project();
    let hidden = note(2 * BAR + 200, 100, 41);
    midi_clip(&mut p, 1, 0, 2 * BAR, vec![hidden]);
    let mut t = take();
    play(&mut t, 60, 100, 200);
    let clips = land(&mut p, &t);
    assert_eq!(clips[0].length, Tick(2 * BAR));
    assert_eq!(notes_of(&clips[0]), [note(100, 100, 60), hidden]);
}

#[test]
fn an_adjacent_clip_is_not_touched() {
    let mut p = project();
    let old = midi_clip(&mut p, 1, 0, BAR, vec![note(0, 480, 40)]);
    let mut t = take();
    play(&mut t, 60, BAR + 10, BAR + 100);
    let clips = land(&mut p, &t);
    assert_eq!(clips.len(), 2);
    assert!(clips.contains(&old));
}

#[test]
fn every_armed_track_gets_the_notes() {
    let mut p = project();
    let mut t = MidiTake::new(vec![TrackId(1), TrackId(3)], None);
    play(&mut t, 60, 0, 480);
    land(&mut p, &t);
    let (a, b) = (
        &p.track(TrackId(1)).expect("Spur").clips,
        &p.track(TrackId(3)).expect("Spur").clips,
    );
    assert_eq!((a.len(), b.len()), (1, 1));
    assert_ne!(a[0].id, b[0].id);
}

#[test]
fn undo_restores_the_exact_clips_and_redo_brings_the_take_back() {
    let mut p = project();
    midi_clip(&mut p, 1, 0, BAR, vec![note(0, 480, 40)]);
    midi_clip(&mut p, 1, 4 * BAR, BAR, vec![note(0, 480, 41)]);
    midi_clip(&mut p, 1, 2 * BAR, BAR, vec![note(0, 480, 42)]);
    let before = p.tracks.clone();
    let mut t = take();
    play(&mut t, 60, 100, 2 * BAR + 100);
    let changes = t.plan(&p, None);
    let edit = MidiTakeEdit::new(&mut p, changes).expect("Edit");
    edit.apply_project(&mut p);
    let after = p.tracks.clone();
    assert_ne!(after, before);
    edit.revert_project(&mut p);
    assert_eq!(p.tracks, before);
    edit.apply_project(&mut p);
    assert_eq!(p.tracks, after);
}

#[test]
fn the_preview_grows_with_the_playhead_and_shows_held_notes() {
    let p = project();
    let mut t = take();
    t.note(60, 90, at(480));
    let early = t.plan(&p, Some(Tick(960)));
    let later = t.plan(&p, Some(Tick(BAR + 960)));
    assert_eq!(early[0].added.length, Tick(960));
    assert_eq!(later[0].added.length, Tick(BAR + 960));
    assert_eq!(notes_of(&later[0].added), [note(480, BAR + 480, 60)]);
}

#[test]
fn the_status_names_the_note_count() {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    assert_eq!(status_text(1), "1 Note aufgenommen");
    assert_eq!(status_text(3), "3 Noten aufgenommen");
}

#[test]
fn a_tap_from_the_count_in_keeps_its_length_at_the_tempo_there() {
    let mut t = take();
    let slow = |position, wall_us| Moment {
        position,
        wall_us,
        bpm: 60.0,
    };
    t.note(60, 90, slow(None, 1_950_000));
    t.note(60, 0, slow(None, 2_000_000));
    t.frame(slow(Some(Tick::ZERO), 2_000_000));
    // 50 ms sind bei 60 bpm 48 Ticks.
    assert_eq!(t.notes(Tick::ZERO), vec![note(0, 48, 60)]);
}
