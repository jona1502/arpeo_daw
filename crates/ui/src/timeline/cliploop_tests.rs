//! Schleife und Stumm in der Zeitleiste: Greifzone, Züge, Menü Edits und das Zusammenspiel mit
//! Teilen, Shuffle, Gruppenzug, Zeitbereich, Zwischenablage, Verbinden und Überblendungen.

use rustdaw_model::{
    AssetId, Clip, ClipContent, ClipId, Fades, Note, PPQ, Project, Rgb, Tick, Track, TrackId,
    TrackKind,
};

use super::*;
use crate::history::Edit;
use crate::song::bounce::{JoinPlan, plan_join};
use crate::song::clip_notes::sounding_notes;
use crate::timeline::autofade::with_autofade_group;
use crate::timeline::edit::{DragState, GrabZone, Pointer, clip_zone_in};
use crate::timeline::group::{group_resize_edit, group_resize_previews};
use crate::timeline::shuffle::{shuffle_edit, shuffle_resize_previews};
use crate::timeline::split::split_edit;
use crate::timeline::viewport::{Snap, Viewport};

fn audio(id: u32, start: u64, length: u64, offset: u64) -> Clip {
    Clip {
        id: ClipId(id),
        start: Tick(start),
        length: Tick(length),
        offset: Tick(offset),
        name: format!("C{id}"),
        color: None,
        content: ClipContent::Audio {
            asset: AssetId(1),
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
    }
}

/// Schleife von einem Viertel, `length` Ticks lang, ab `start`.
fn looped_clip(id: u32, start: u64, length: u64, phase: u64) -> Clip {
    Clip {
        loop_len: Some(Tick(PPQ)),
        loop_phase: Tick(phase),
        ..audio(id, start, length, 0)
    }
}

fn note(start: u64, length: u64) -> Note {
    Note {
        start: Tick(start),
        length: Tick(length),
        pitch: 60,
        velocity: 100,
    }
}

fn song(clips: Vec<Clip>) -> Project {
    let mut p = Project::new("T");
    let mut t = Track::new(TrackId(1), "A", Rgb(1, 2, 3), TrackKind::Audio);
    t.clips = clips;
    p.tracks = vec![t];
    p
}

fn clip(p: &Project, id: u32) -> &Clip {
    let mut all = p.tracks.iter().flat_map(|t| &t.clips);
    all.find(|c| c.id == ClipId(id)).expect("Clip")
}

fn shape(c: &Clip) -> (u64, u64, u64, Option<u64>, u64) {
    (
        c.start.0,
        c.length.0,
        c.offset.0,
        c.loop_len.map(|l| l.0),
        c.loop_phase.0,
    )
}

fn pointer(tick: u64) -> Pointer {
    Pointer {
        tick: tick as f64,
        track: Some(TrackId(1)),
        px: (tick as f32 / 10.0, 0.0),
        copy: false,
    }
}

/// Zieht `zone` von Clip 1 von `from` nach `to` (Ticks) ohne Raster.
fn drag(p: &Project, zone: GrabZone, from: u64, to: u64) -> Option<Project> {
    let mut drag = DragState::default();
    assert!(drag.begin(p, TrackId(1), ClipId(1), zone, pointer(from)));
    drag.update(p, Snap::Off, pointer(to));
    let edit = drag.finish(false, || ClipId(99))?;
    let mut after = p.clone();
    edit.apply_project(&mut after);
    Some(after)
}

#[test]
fn passes_start_at_the_phase_and_cover_the_clip() {
    let c = looped_clip(1, 0, 2 * PPQ, PPQ / 4);
    let got: Vec<_> = passes(&c).map(|p| (p.at.0, p.length.0, p.from.0)).collect();
    assert_eq!(got, [(0, 720, 240), (720, 960, 0), (1680, 240, 0)]);
    assert_eq!(passes(&audio(1, 0, 100, 0)).count(), 1);
    let mut tiny = looped_clip(1, 0, u64::MAX / 2, 0);
    tiny.loop_len = Some(Tick(1));
    assert_eq!(passes(&tiny).count(), MAX_PASSES);
}

#[test]
fn the_loop_handle_is_the_upper_right_edge() {
    let p = song(vec![audio(1, 0, 3840, 0)]);
    let view = Viewport::new(1000.0, 0.1);
    let head = crate::design::HEADER_H;
    let r = crate::timeline::geometry::clip_rect(&p.tracks[0].clips[0], &view, head, 60.0);
    let zone = |x: f32, y: f32| clip_zone_in(&p, &view, head, 60.0, 0.0, x, y).map(|z| z.2);
    let (top, low, right) = (r.y + 12.0, r.bottom() - 3.0, r.right() - 2.0);
    assert_eq!(zone(right, top), Some(GrabZone::LoopEdge));
    assert_eq!(zone(right, low), Some(GrabZone::RightEdge));
    assert_eq!(zone(r.x + r.w / 2.0, top), Some(GrabZone::Body));
    assert_eq!(zone(r.x + 2.0, top), Some(GrabZone::LeftEdge));
}

#[test]
fn dragging_the_loop_handle_turns_the_length_into_the_loop() {
    let p = song(vec![audio(1, 960, 960, 100)]);
    let after = drag(&p, GrabZone::LoopEdge, 1920, 4800).unwrap();
    assert_eq!(shape(clip(&after, 1)), (960, 3840, 100, Some(960), 0));
    // Noch einmal ziehen ändert nur die Länge.
    let longer = drag(&after, GrabZone::LoopEdge, 4800, 6000).unwrap();
    assert_eq!(shape(clip(&longer, 1)), (960, 5040, 100, Some(960), 0));
    // Zurück auf höchstens einen Durchlauf: keine Schleife mehr.
    let back = drag(&after, GrabZone::LoopEdge, 4800, 1800).unwrap();
    assert_eq!(shape(clip(&back, 1)), (960, 840, 100, None, 0));
    // Der untere rechte Rand trimmt nur, die Schleife bleibt.
    let trimmed = drag(&after, GrabZone::RightEdge, 4800, 1800).unwrap();
    assert_eq!(shape(clip(&trimmed, 1)), (960, 840, 100, Some(960), 0));
}

#[test]
fn the_left_edge_of_a_loop_passes_its_offset() {
    let p = song(vec![looped_clip(1, 3840, 960, 0)]);
    let after = drag(&p, GrabZone::LeftEdge, 3840, 1200).unwrap();
    // 2640 Ticks früher, 2640 mod 960 = 720 vor dem Durchlauf, Phase 240.
    assert_eq!(shape(clip(&after, 1)), (1200, 3600, 0, Some(960), 240));
    // Und nach rechts hinein.
    let right = drag(&after, GrabZone::LeftEdge, 1200, 1500).unwrap();
    assert_eq!(shape(clip(&right, 1)), (1500, 3300, 0, Some(960), 540));
    // Ein Clip ohne Schleife hält weiter am Anfang seines Materials.
    let plain = song(vec![audio(1, 3840, 960, 100)]);
    let after = drag(&plain, GrabZone::LeftEdge, 3840, 1200).unwrap();
    assert_eq!(shape(clip(&after, 1)), (3740, 1060, 0, None, 0));
}

#[test]
fn a_group_loops_and_trims_left_together() {
    let p = song(vec![audio(1, 960, 960, 0), looped_clip(2, 4800, 1920, 0)]);
    let ids = [ClipId(1), ClipId(2)];
    let mut pv = Preview {
        clip: ClipId(1),
        track: TrackId(1),
        start: Tick(960),
        length: Tick(1920),
        offset: Tick::ZERO,
        copy: false,
        looping: true,
    };
    let previews = group_resize_previews(&p, &ids, pv, GrabZone::LoopEdge, Snap::Off);
    let mut after = p.clone();
    group_resize_edit(&p, &previews)
        .unwrap()
        .apply_project(&mut after);
    assert_eq!(shape(clip(&after, 1)), (960, 1920, 0, Some(960), 0));
    assert_eq!(shape(clip(&after, 2)), (4800, 2880, 0, Some(960), 0));

    pv.looping = false;
    pv.start = Tick(480);
    pv.length = Tick(1440);
    let previews = group_resize_previews(
        &p,
        &[ClipId(2), ClipId(1)],
        pv,
        GrabZone::LeftEdge,
        Snap::Off,
    );
    let mut after = p.clone();
    group_resize_edit(&p, &previews)
        .unwrap()
        .apply_project(&mut after);
    // Ohne Schleife reicht Clip 1 nicht vor sein Material, die Schleife schon.
    assert_eq!(shape(clip(&after, 1)), (960, 960, 0, None, 0));
    assert_eq!(shape(clip(&after, 2)), (4320, 2400, 0, Some(960), 480));
}

#[test]
fn splitting_a_loop_keeps_what_plays() {
    let mut p = song(vec![looped_clip(1, 0, 3840, 0)]);
    split_edit(&p, ClipId(1), Tick(1200), ClipId(2))
        .unwrap()
        .apply_project(&mut p);
    assert_eq!(shape(clip(&p, 1)), (0, 1200, 0, Some(960), 0));
    assert_eq!(shape(clip(&p, 2)), (1200, 2640, 0, Some(960), 240));
}

#[test]
fn shuffle_ripples_after_a_loop_drag_and_a_left_trim() {
    let p = song(vec![audio(1, 0, 960, 0), audio(2, 960, 960, 0)]);
    let pv = Preview {
        clip: ClipId(1),
        track: TrackId(1),
        start: Tick::ZERO,
        length: Tick(2880),
        offset: Tick::ZERO,
        copy: false,
        looping: true,
    };
    let previews = shuffle_resize_previews(&p, pv, GrabZone::LoopEdge);
    let mut after = p.clone();
    shuffle_edit(&p, &previews, false, || ClipId(9))
        .unwrap()
        .apply_project(&mut after);
    assert_eq!(shape(clip(&after, 1)), (0, 2880, 0, Some(960), 0));
    assert_eq!(clip(&after, 2).start, Tick(2880));

    // Links kürzen: der Beginn bleibt, der Inhalt rückt, auch in der Schleife.
    let p = song(vec![looped_clip(1, 960, 1920, 0)]);
    let pv = Preview {
        start: Tick(1200),
        length: Tick(1680),
        offset: Tick(240),
        looping: false,
        ..pv
    };
    let previews = shuffle_resize_previews(&p, pv, GrabZone::LeftEdge);
    let mut after = p.clone();
    shuffle_edit(&p, &previews, false, || ClipId(9))
        .unwrap()
        .apply_project(&mut after);
    assert_eq!(shape(clip(&after, 1)), (960, 1680, 0, Some(960), 240));
}

#[test]
fn mute_and_unloop_are_one_step_for_the_selection() {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let mut muted = audio(2, 4800, 960, 0);
    muted.muted = true;
    let p = song(vec![looped_clip(1, 0, 3840, 0), muted]);
    let ids = [ClipId(1), ClipId(2)];
    assert!(!all_muted(&p, &ids) && any_looped(&p, &ids));
    let edit = mute_edit(&p, &ids, true).unwrap();
    assert_eq!(edit.label(), "Clip C1 stumm schalten");
    let mut after = p.clone();
    edit.apply_project(&mut after);
    assert!(all_muted(&after, &ids));
    edit.revert_project(&mut after);
    assert_eq!(after, p);
    assert!(mute_edit(&p, &[ClipId(2)], true).is_none());

    let edit = unloop_edit(&p, &ids).unwrap();
    assert_eq!(edit.label(), "Clip C1 Schleife aufheben");
    let mut after = p.clone();
    edit.apply_project(&mut after);
    assert_eq!(shape(clip(&after, 1)), (0, 960, 0, None, 0));
    edit.revert_project(&mut after);
    assert_eq!(after, p);
}

#[test]
fn unlooping_keeps_what_plays_at_the_start() {
    let got = unlooped(&looped_clip(1, 0, 3840, 240));
    assert_eq!(shape(&got), (0, 720, 240, None, 0));
    let midi = Clip {
        content: ClipContent::Midi {
            notes: vec![note(0, 100), note(240, 100), note(900, 500)],
        },
        ..looped_clip(1, 0, 3840, 240)
    };
    let got = unlooped(&midi);
    let ClipContent::Midi { notes } = &got.content else {
        panic!("MIDI");
    };
    assert_eq!(notes, &[note(0, 100), note(660, 60)]);
    // Kürzer als ein Durchlauf bleibt die Länge.
    assert_eq!(shape(&unlooped(&looped_clip(1, 0, 480, 0))).1, 480);
}

#[test]
fn a_duplicated_range_of_a_loop_keeps_what_plays() {
    use crate::timeline::timerange::{TimeRange, duplicate_range};
    let p = song(vec![looped_clip(1, 0, 3840, 0)]);
    let range = TimeRange {
        start: Tick(1200),
        end: Tick(2400),
        tracks: vec![TrackId(1)],
    };
    let mut next = 10;
    let change = duplicate_range(&p, &range, &mut || {
        next += 1;
        ClipId(next)
    })
    .ok()
    .flatten()
    .unwrap();
    let mut after = p.clone();
    change.edit.apply_project(&mut after);
    let copy = after.tracks[0]
        .clips
        .iter()
        .find(|c| c.start == Tick(2400) && c.length == Tick(1200));
    assert_eq!(copy.map(shape), Some((2400, 1200, 0, Some(960), 240)));
}

#[test]
fn a_looped_midi_clip_shows_its_notes_in_every_pass() {
    let midi = Clip {
        content: ClipContent::Midi {
            notes: vec![note(0, 100)],
        },
        ..looped_clip(1, 0, 2880, 0)
    };
    let starts: Vec<u64> = sounding_notes(&midi).iter().map(|n| n.start.0).collect();
    assert_eq!(starts, [0, 960, 1920]);
}

#[test]
fn loops_cannot_join_without_rendering() {
    let p = song(vec![looped_clip(1, 0, 960, 0), looped_clip(2, 960, 960, 0)]);
    let plan = plan_join(&p, &Default::default(), &[ClipId(1), ClipId(2)]);
    assert!(matches!(plan, Ok(JoinPlan::Render(_))), "{plan:?}");
}

#[test]
fn a_muted_clip_does_not_crossfade_and_muting_releases_the_fades() {
    let p = song(vec![audio(1, 0, 1920, 0), audio(2, 960, 1920, 0)]);
    // Die Überlappung ist schon überblendet.
    let mut faded = p.clone();
    crate::timeline::fade::crossfade_edit(&p, ClipId(1))
        .unwrap()
        .apply_project(&mut faded);
    let edit = with_autofade_group(&faded, mute_edit(&faded, &[ClipId(2)], true).unwrap());
    let mut after = faded.clone();
    edit.apply_project(&mut after);
    assert_eq!(clip(&after, 1).fades(), Some(Fades::NONE));
    assert_eq!(clip(&after, 2).fades(), Some(Fades::NONE));
    // Und wieder an.
    let edit = with_autofade_group(&after, mute_edit(&after, &[ClipId(2)], false).unwrap());
    edit.apply_project(&mut after);
    assert_eq!(clip(&after, 1).fades().unwrap().fade_out, Tick(960));
}

#[test]
fn a_loop_dragged_over_its_neighbour_crossfades() {
    let p = song(vec![audio(1, 0, 960, 0), audio(2, 1920, 1920, 0)]);
    let pv = Preview {
        clip: ClipId(1),
        track: TrackId(1),
        start: Tick::ZERO,
        length: Tick(2400),
        offset: Tick::ZERO,
        copy: false,
        looping: true,
    };
    let edit = with_autofade_group(&p, group_resize_edit(&p, &[pv]).unwrap());
    let mut after = p.clone();
    edit.apply_project(&mut after);
    assert_eq!(clip(&after, 1).fades().unwrap().fade_out, Tick(480));
    assert_eq!(clip(&after, 2).fades().unwrap().fade_in, Tick(480));
}

#[test]
fn transients_repeat_with_the_loop() {
    use crate::timeline::transients::clip_transient_ticks;
    // 120 BPM, 48 kHz: ein Viertel sind 24000 Frames. Ein Einsatz nach einem halben Viertel.
    let p = song(vec![looped_clip(1, 0, 2880, 0)]);
    let ticks = clip_transient_ticks(&p, &p.tracks[0].clips[0], None, 48_000, &[12_000, 36_000]);
    assert_eq!(ticks, [Tick(480), Tick(1440), Tick(2400)]);
}
