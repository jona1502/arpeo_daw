//! Tests des Zeitbereichs ohne gpui.

use super::*;
use crate::history::Edit;
use crate::song::wiring::LANE_ROW_ID_BASE;
use rustdaw_model::{
    AssetId, AutoLane, AutoPoint, AutoTarget, Clip, ClipContent, Fades, LaneId, Note, Rgb,
    TakeGroupId, Track, TrackKind,
};

fn clip(n: u32, start: u64, length: u64, content: ClipContent) -> Clip {
    Clip {
        comp_of: None,
        muted: false,
        loop_len: None,
        loop_phase: Tick::ZERO,
        lanes: Vec::new(),
        id: ClipId(n),
        start: Tick(start),
        length: Tick(length),
        offset: Tick::ZERO,
        name: format!("C{n}"),
        color: None,
        content,
    }
}

fn audio(n: u32, start: u64, length: u64) -> Clip {
    clip(
        n,
        start,
        length,
        ClipContent::Audio {
            warp: None,
            reversed: false,
            transpose_cents: 0,
            markers: Vec::new(),
            asset: AssetId(7),
            gain_db: -3.0,
            fades: Fades::NONE,
        },
    )
}

fn note(start: u64, length: u64) -> Note {
    Note {
        start: Tick(start),
        length: Tick(length),
        pitch: 60,
        velocity: 100,
    }
}

fn midi(n: u32, start: u64, length: u64, notes: Vec<Note>) -> Clip {
    clip(n, start, length, ClipContent::Midi { notes })
}

fn track(n: u32, kind: TrackKind, clips: Vec<Clip>) -> Track {
    let mut t = Track::new(TrackId(n), "S", Rgb(1, 2, 3), kind);
    t.clips = clips;
    t
}

/// Spuren 1 (Audio: 10 bei 0..3840, 11 bei 7680..11520), 2 (Audio: 20 bei 1920..5760),
/// 3 (MIDI: 30 bei 0..7680), 4 (Audio, leer), 5 (Bus).
fn project() -> Project {
    let mut p = Project::new("T");
    p.tracks = vec![
        track(
            1,
            TrackKind::Audio,
            vec![audio(10, 0, 3840), audio(11, 7680, 3840)],
        ),
        track(2, TrackKind::Audio, vec![audio(20, 1920, 3840)]),
        track(
            3,
            TrackKind::Midi,
            vec![midi(30, 0, 7680, vec![note(1800, 480), note(4000, 960)])],
        ),
        track(4, TrackKind::Audio, vec![]),
        track(5, TrackKind::Bus, vec![]),
    ];
    p
}

fn range(p: &Project, start: u64, end: u64, a: u32, b: u32) -> TimeRange {
    TimeRange::between(p, (Tick(start), TrackId(a)), (Tick(end), TrackId(b))).expect("Bereich")
}

fn ids() -> impl FnMut() -> ClipId {
    let mut next = 100;
    move || {
        next += 1;
        ClipId(next)
    }
}

/// `(Spur, Beginn, Länge)` aller Clips, sortiert.
fn layout(p: &Project) -> Vec<(u32, u64, u64)> {
    let mut all: Vec<_> = p
        .tracks
        .iter()
        .flat_map(|t| t.clips.iter().map(|c| (t.id.0, c.start.0, c.length.0)))
        .collect();
    all.sort_unstable();
    all
}

/// Wendet an, prüft, dass Zurücknehmen und Wiederholen exakt sind, und gibt das Ergebnis.
fn applied(p: &Project, edit: &GroupClipEdit) -> Project {
    let mut q = p.clone();
    edit.apply_project(&mut q);
    let after = q.clone();
    edit.revert_project(&mut q);
    assert_eq!(&q, p, "Undo stellt das Projekt her");
    edit.apply_project(&mut q);
    assert_eq!(q, after, "Redo ebenso");
    after
}

fn notes_of(p: &Project, track: u32, start: u64) -> Vec<(u64, u64)> {
    let t = p.track(TrackId(track)).expect("Spur");
    let c = t.clips.iter().find(|c| c.start.0 == start).expect("Clip");
    match &c.content {
        ClipContent::Midi { notes } => notes.iter().map(|n| (n.start.0, n.length.0)).collect(),
        ClipContent::Audio { .. } => Vec::new(),
    }
}

#[test]
fn a_range_orders_ticks_and_tracks_and_skips_the_bus() {
    let p = project();
    let r = TimeRange::between(&p, (Tick(960), TrackId(5)), (Tick(0), TrackId(2))).expect("B");
    assert_eq!(
        (r.start, r.end, r.length()),
        (Tick(0), Tick(960), Tick(960))
    );
    assert_eq!(r.tracks, [TrackId(2), TrackId(3), TrackId(4)]);
    assert!(r.contains(Tick(0), TrackId(3)));
    assert!(!r.contains(Tick(960), TrackId(3)), "Ende zählt nicht");
    assert!(!r.contains(Tick(0), TrackId(1)));
}

#[test]
fn an_empty_range_does_not_exist() {
    let p = project();
    let one = (Tick(960), TrackId(1));
    assert_eq!(TimeRange::between(&p, one, one), None);
    // Nur die Bus Spur: dort liegen keine Clips.
    let bus = TimeRange::between(&p, (Tick(0), TrackId(5)), (Tick(960), TrackId(5)));
    assert_eq!(bus, None);
}

#[test]
fn placeholder_rows_are_not_part_of_a_range() {
    let mut p = project();
    p.tracks
        .insert(1, track(LANE_ROW_ID_BASE, TrackKind::Audio, vec![]));
    let r = range(&p, 0, 960, 1, 2);
    assert_eq!(r.tracks, [TrackId(1), TrackId(2)]);
    assert!(r.exists(&p));
    p.tracks.retain(|t| t.id != TrackId(2));
    assert!(!r.exists(&p));
}

#[test]
fn dragging_an_edge_changes_it_and_may_cross_the_other() {
    let p = project();
    let r = range(&p, 960, 1920, 1, 2);
    assert_eq!(
        r.with_edge(Edge::Start, Tick(0)),
        Some(range(&p, 0, 1920, 1, 2))
    );
    assert_eq!(
        r.with_edge(Edge::End, Tick(3840)),
        Some(range(&p, 960, 3840, 1, 2))
    );
    assert_eq!(
        r.with_edge(Edge::Start, Tick(2880)),
        Some(range(&p, 1920, 2880, 1, 2))
    );
    assert_eq!(r.with_edge(Edge::End, Tick(960)), None);
}

#[test]
fn splitting_cuts_only_the_clips_crossing_an_edge() {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let p = project();
    let r = range(&p, 2880, 4800, 1, 2);
    let edit = split_range(&p, &r, &mut ids()).expect("ok").expect("Edit");
    assert_eq!(edit.label(), "Zeitbereich teilen");
    let q = applied(&p, &edit);
    assert_eq!(
        layout(&q),
        [
            (1, 0, 2880),
            (1, 2880, 960),
            (1, 7680, 3840),
            (2, 1920, 960),
            (2, 2880, 1920),
            (2, 4800, 960),
            (3, 0, 7680),
        ]
    );
}

#[test]
fn edges_on_clip_boundaries_split_nothing() {
    let p = project();
    let r = range(&p, 0, 3840, 1, 1);
    assert_eq!(split_range(&p, &r, &mut ids()), Ok(None));
    let edit = delete_range(&p, &r, RangeOp::Delete, false, &mut ids())
        .expect("ok")
        .expect("Edit");
    assert_eq!(edit.edits.len(), 1, "ein ganzer Clip, kein Schnitt");
}

#[test]
fn delete_removes_only_the_range_and_shortens_the_notes() {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let p = project();
    let r = range(&p, 1920, 4800, 1, 3);
    let edit = delete_range(&p, &r, RangeOp::Delete, false, &mut ids())
        .expect("ok")
        .expect("Edit");
    assert_eq!(edit.label(), "Zeitbereich löschen");
    let q = applied(&p, &edit);
    assert_eq!(
        layout(&q),
        [
            (1, 0, 1920),
            (1, 7680, 3840),
            (2, 4800, 960),
            (3, 0, 1920),
            (3, 4800, 2880),
        ]
    );
    // Die Note über dem linken Rand endet dort, die über dem rechten beginnt neu.
    assert_eq!(notes_of(&q, 3, 0), [(1800, 120)]);
    assert_eq!(notes_of(&q, 3, 4800), [(0, 160)]);
}

#[test]
fn delete_in_an_empty_range_does_nothing() {
    let p = project();
    let r = range(&p, 0, 3840, 4, 4);
    assert_eq!(
        delete_range(&p, &r, RangeOp::Delete, false, &mut ids()),
        Ok(None)
    );
}

#[test]
fn ripple_delete_moves_the_later_clips_of_the_range_tracks_by_its_length() {
    let p = project();
    let r = range(&p, 960, 2880, 1, 2);
    let edit = delete_range(&p, &r, RangeOp::Delete, true, &mut ids())
        .expect("ok")
        .expect("Edit");
    let q = applied(&p, &edit);
    assert_eq!(
        layout(&q),
        [
            (1, 0, 960),
            (1, 960, 960),
            (1, 5760, 3840),
            (2, 960, 2880),
            (3, 0, 7680),
        ]
    );
}

#[test]
fn delete_and_split_leave_the_automation_alone() {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let mut p = project();
    let mut lane = AutoLane::new(LaneId(1), AutoTarget::TrackVolume(TrackId(1)));
    lane.points = vec![AutoPoint {
        tick: Tick(2000),
        value: 0.5,
        curve: Default::default(),
    }];
    p.tracks[0].lanes = vec![lane.clone()];
    let r = range(&p, 960, 2880, 1, 1);
    let edit = delete_range(&p, &r, RangeOp::Cut, true, &mut ids())
        .expect("ok")
        .expect("Edit");
    assert_eq!(edit.label(), "Zeitbereich ausschneiden");
    assert_eq!(applied(&p, &edit).tracks[0].lanes, [lane]);
}

#[test]
fn paste_keeps_the_gaps_and_the_track_distance() {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let p = project();
    // Spur 2 beginnt erst 960 nach dem Bereich, Spur 3 liegt von Anfang an darin.
    let r = range(&p, 960, 4800, 2, 3);
    let board = copy_range(&p, &r).expect("Inhalt");
    let change = paste_range(&p, &board, Tick(15_360), Snap::Off, None, &mut ids())
        .expect("ok")
        .expect("Edit");
    assert_eq!(change.edit.label(), "Zeitbereich einfügen");
    assert_eq!(change.range, range(&p, 15_360, 19_200, 2, 3));
    let q = applied(&p, &change.edit);
    let new: Vec<_> = layout(&q).into_iter().filter(|c| c.1 >= 15_360).collect();
    assert_eq!(new, [(2, 16_320, 2880), (3, 15_360, 3840)]);
}

#[test]
fn paste_on_a_chosen_track_shifts_the_whole_range() {
    let p = project();
    let r = range(&p, 0, 3840, 1, 2);
    let board = copy_range(&p, &r).expect("Inhalt");
    // Ab Spur 4 ist nur eine Audio Spur da: die zweite passt nicht.
    assert_eq!(
        paste_range(&p, &board, Tick(0), Snap::Off, Some(TrackId(4)), &mut ids()),
        Err(Refusal::Kind)
    );
    // Audio auf MIDI ebenso, auch wenn ein Teil passen würde.
    assert_eq!(
        paste_range(&p, &board, Tick(0), Snap::Off, Some(TrackId(2)), &mut ids()),
        Err(Refusal::Kind)
    );
    let one = copy_range(&p, &range(&p, 0, 3840, 1, 1)).expect("Inhalt");
    let change = paste_range(&p, &one, Tick(0), Snap::Off, Some(TrackId(4)), &mut ids())
        .expect("ok")
        .expect("Edit");
    assert_eq!(change.range, range(&p, 0, 3840, 4, 4));
}

#[test]
fn an_empty_track_of_the_range_may_fall_off_the_list_when_pasting() {
    let p = project();
    let board = copy_range(&p, &range(&p, 0, 3840, 3, 4)).expect("Inhalt");
    let change = paste_range(
        &p,
        &board,
        Tick(15_360),
        Snap::Off,
        Some(TrackId(3)),
        &mut ids(),
    );
    assert!(change.expect("ok").is_some());
    let mut short = p.clone();
    short
        .tracks
        .retain(|t| t.id != TrackId(4) && t.id != TrackId(5));
    let change = paste_range(&short, &board, Tick(15_360), Snap::Off, None, &mut ids())
        .expect("ok")
        .expect("Edit");
    assert_eq!(change.range, range(&short, 15_360, 19_200, 3, 3));
}

#[test]
fn placeholder_rows_do_not_count_as_track_distance() {
    let p = project();
    let mut view = p.clone();
    view.tracks
        .insert(1, track(LANE_ROW_ID_BASE, TrackKind::Audio, vec![]));
    let board = copy_range(&view, &range(&view, 0, 3840, 1, 2)).expect("Inhalt");
    let change = paste_range(
        &p,
        &board,
        Tick(15_360),
        Snap::Off,
        Some(TrackId(1)),
        &mut ids(),
    )
    .expect("ok")
    .expect("Edit");
    let q = applied(&p, &change.edit);
    assert!(layout(&q).contains(&(2, 17_280, 1920)));
}

#[test]
fn copying_an_empty_range_gives_nothing() {
    let p = project();
    assert_eq!(copy_range(&p, &range(&p, 0, 3840, 4, 4)), None);
}

#[test]
fn duplicate_puts_a_copy_directly_behind_and_keeps_the_originals() {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let p = project();
    let r = range(&p, 960, 2880, 1, 2);
    let change = duplicate_range(&p, &r, &mut ids())
        .expect("ok")
        .expect("Edit");
    assert_eq!(change.edit.label(), "Zeitbereich duplizieren");
    assert_eq!(change.range, range(&p, 2880, 4800, 1, 2));
    let q = applied(&p, &change.edit);
    let mut expected = layout(&p);
    expected.extend([(1, 2880, 1920), (2, 3840, 960)]);
    expected.sort_unstable();
    assert_eq!(layout(&q), expected);
}

#[test]
fn moving_cuts_the_pieces_out_and_puts_them_at_the_target() {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let p = project();
    let r = range(&p, 960, 2880, 1, 2);
    let change = move_range(&p, &r, Tick(12_480), 0, false, &mut ids())
        .expect("ok")
        .expect("Edit");
    assert_eq!(change.edit.label(), "Zeitbereich verschieben");
    assert_eq!(change.range, range(&p, 12_480, 14_400, 1, 2));
    let q = applied(&p, &change.edit);
    assert_eq!(
        layout(&q),
        [
            (1, 0, 960),
            (1, 2880, 960),
            (1, 7680, 3840),
            (1, 12_480, 1920),
            (2, 2880, 2880),
            (2, 13_440, 960),
            (3, 0, 7680),
        ]
    );
}

#[test]
fn moving_with_copy_keeps_the_originals_uncut() {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let p = project();
    let r = range(&p, 960, 2880, 1, 1);
    let change = move_range(&p, &r, Tick(960), 3, true, &mut ids())
        .expect("ok")
        .expect("Edit");
    assert_eq!(change.edit.label(), "Zeitbereich kopieren");
    let q = applied(&p, &change.edit);
    assert!(layout(&q).contains(&(1, 0, 3840)));
    assert!(layout(&q).contains(&(4, 960, 1920)));
}

#[test]
fn moving_nowhere_or_to_an_unfit_track_changes_nothing() {
    let p = project();
    let r = range(&p, 960, 2880, 1, 2);
    assert_eq!(
        move_range(&p, &r, Tick(960), 0, false, &mut ids()),
        Ok(None)
    );
    // Audio auf MIDI.
    assert_eq!(
        move_range(&p, &r, Tick(960), 1, false, &mut ids()),
        Err(Refusal::Kind)
    );
    // Über das Ende der Spuren und vor die erste Spur.
    for shift in [3, -1] {
        assert_eq!(
            move_range(&p, &r, Tick(960), shift, false, &mut ids()),
            Err(Refusal::Kind)
        );
    }
}

#[test]
fn comp_clips_are_refused_for_changes_but_can_be_copied() {
    let mut p = project();
    p.tracks[0].clips[0].comp_of = Some(TakeGroupId(1));
    let r = range(&p, 960, 2880, 1, 1);
    assert_eq!(split_range(&p, &r, &mut ids()), Err(Refusal::Comp));
    assert_eq!(
        delete_range(&p, &r, RangeOp::Delete, false, &mut ids()),
        Err(Refusal::Comp)
    );
    assert_eq!(
        move_range(&p, &r, Tick(0), 0, false, &mut ids()),
        Err(Refusal::Comp)
    );
    let change = duplicate_range(&p, &r, &mut ids())
        .expect("ok")
        .expect("Edit");
    let copy = change.edit.edits[0].after.as_ref().expect("Kopie");
    assert_eq!(copy.clip.comp_of, None);
}

#[test]
fn every_change_reserves_fresh_ids() {
    let p = project();
    let r = range(&p, 960, 2880, 1, 2);
    let mut q = p.clone();
    let mut counter = p.clone();
    let change = move_range(&p, &r, Tick(12_480), 0, false, &mut || {
        counter.next_clip_id()
    })
    .expect("ok")
    .expect("Edit");
    change.edit.reserve_ids(&mut q);
    change.edit.apply_project(&mut q);
    let mut all: Vec<_> = q
        .tracks
        .iter()
        .flat_map(|t| t.clips.iter().map(|c| c.id))
        .collect();
    let count = all.len();
    let next = q.next_clip_id();
    let old: Vec<_> = p
        .tracks
        .iter()
        .flat_map(|t| t.clips.iter().map(|c| c.id))
        .collect();
    assert!(
        all.iter()
            .filter(|id| !old.contains(id))
            .all(|id| *id < next)
    );
    all.sort_unstable_by_key(|id| id.0);
    all.dedup();
    assert_eq!(all.len(), count);
}
