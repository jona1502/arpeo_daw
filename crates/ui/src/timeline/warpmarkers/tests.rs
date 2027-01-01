use super::*;
use crate::history::Edit;
use crate::timeline::edit::Pointer;
use crate::timeline::slip::ContentSlip;
use rustdaw_model::{AssetId, Fades, PPQ, Rgb, Track, TrackId, TrackKind};

/// Bei 120 BPM sind 1920 Ticks eine Sekunde.
const SEC: u64 = 2 * PPQ;
/// Eine Datei von 4 Sekunden.
const FILE: FileLength = FileLength {
    ticks: Tick(4 * SEC),
    seconds: 4.0,
};

fn clip(start: u64, length: u64, offset: u64) -> Clip {
    Clip {
        comp_of: None,
        id: ClipId(1),
        start: Tick(start),
        length: Tick(length),
        offset: Tick(offset),
        name: "C".into(),
        color: None,
        content: ClipContent::Audio {
            warp: None,
            asset: AssetId(1),
            gain_db: 0.0,
            fades: Fades::NONE,
            reversed: false,
            transpose_cents: 0,
            markers: Vec::new(),
        },
        muted: false,
        loop_len: None,
        loop_phase: Tick::ZERO,
        lanes: Vec::new(),
    }
}

fn project(clip: Clip) -> Project {
    let mut p = Project::new("T");
    let mut track = Track::new(TrackId(1), "A", Rgb(1, 2, 3), TrackKind::Audio);
    track.clips = vec![clip];
    p.tracks = vec![track];
    p
}

fn markers(p: &Project) -> Vec<(f64, u64)> {
    markers_of(&p.tracks[0].clips[0])
        .unwrap_or_default()
        .iter()
        .map(|m| ((m.source_seconds * 1e6).round() / 1e6, m.tick.0))
        .collect()
}

fn apply(p: &mut Project, edit: Option<ReplaceClipEdit>) {
    let edit = edit.expect("Edit");
    assert_eq!(edit.kind, ClipEditKind::Warp);
    edit.apply_project(p);
}

/// Ein Clip ab Tick 3840, 2 s lang, ab Sekunde 0,5 der Datei.
fn base() -> Project {
    project(clip(2 * SEC, 2 * SEC, SEC / 2))
}

#[test]
fn the_first_marker_brings_the_edge_markers_and_changes_nothing() {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let mut p = base();
    let edit = add_marker(&p, FILE, ClipId(1), Tick(SEC), None).expect("Edit");
    assert_eq!(edit.label(), "Clip C Warp Marker ändern");
    edit.apply_project(&mut p);
    assert_eq!(markers(&p), [(0.5, 0), (1.5, SEC), (2.5, 2 * SEC)]);
    assert_eq!(p.tracks[0].clips[0].offset, Tick(SEC / 2));
    edit.revert_project(&mut p);
    assert_eq!(p, base());
}

#[test]
fn a_marker_can_take_the_exact_transient() {
    let mut p = base();
    let edit = add_marker(&p, FILE, ClipId(1), Tick(SEC), Some(1.5004));
    apply(&mut p, edit);
    assert_eq!(markers(&p)[1], (1.5004, SEC));
    // Zweimal an derselben Stelle tut nichts, ebenso eine Stelle außer der Reihe.
    assert_eq!(add_marker(&p, FILE, ClipId(1), Tick(SEC), None), None);
    assert_eq!(
        add_marker(&p, FILE, ClipId(1), Tick(SEC / 2), Some(3.0)),
        None
    );
}

#[test]
fn a_drag_is_limited_by_the_neighbours_and_the_stretch() {
    let mut p = base();
    let edit = add_marker(&p, FILE, ClipId(1), Tick(SEC), None);
    apply(&mut p, edit);
    let clip = &p.tracks[0].clips[0];
    let own = markers_of(clip).unwrap();
    // Beide Abschnitte haben 1 s Material: je zwischen 0,25 s und 4 s, zusammen 2 s.
    assert_eq!(
        move_bounds(clip, own, 1, &p.tempo_map),
        Some((Tick(SEC / 4), Tick(2 * SEC - SEC / 4)))
    );
    // Der letzte nur vom Vorgänger.
    assert_eq!(
        move_bounds(clip, own, 2, &p.tempo_map),
        Some((Tick(SEC + SEC / 4), Tick(5 * SEC)))
    );
    assert_eq!(move_bounds(clip, own, 9, &p.tempo_map), None);
}

#[test]
fn moving_keeps_the_offset_on_the_start_of_the_content() {
    let mut p = base();
    let edit = add_marker(&p, FILE, ClipId(1), Tick(SEC), None);
    apply(&mut p, edit);
    let mut moved = markers_of(&p.tracks[0].clips[0]).unwrap().to_vec();
    moved[0].source_seconds = 1.0;
    let edit = set_markers(&p, FILE, ClipId(1), moved.clone());
    apply(&mut p, edit);
    assert_eq!(p.tracks[0].clips[0].offset, Tick(SEC));
    assert_eq!(set_markers(&p, FILE, ClipId(1), moved), None);
}

#[test]
fn deleting_and_clearing_keep_the_start() {
    let mut p = base();
    let edit = add_marker(&p, FILE, ClipId(1), Tick(SEC), Some(2.0));
    apply(&mut p, edit);
    let edit = delete_marker(&p, FILE, ClipId(1), 1);
    apply(&mut p, edit);
    assert_eq!(markers(&p), [(0.5, 0), (2.5, 2 * SEC)]);
    // Mit nur zweien fällt mit einem alles.
    let edit = delete_marker(&p, FILE, ClipId(1), 0);
    apply(&mut p, edit);
    assert_eq!(markers(&p), []);
    assert_eq!(p.tracks[0].clips[0].offset, Tick(SEC / 2));
}

#[test]
fn transients_move_onto_the_grid() {
    let mut p = base();
    // Zwei Anschläge knapp neben den Schlägen 2 und 3 des Clips, einer außerhalb.
    let edit = quantize_markers(&p, FILE, ClipId(1), &[1.03, 1.46, 3.9], Snap::Beat);
    apply(&mut p, edit);
    assert_eq!(
        markers(&p),
        [(0.5, 0), (1.03, SEC / 2), (1.46, SEC), (2.5, 2 * SEC)]
    );
    assert_eq!(
        quantize_markers(&p, FILE, ClipId(1), &[1.03], Snap::Off),
        None
    );
    assert_eq!(
        quantize_markers(&base(), FILE, ClipId(1), &[], Snap::Beat),
        None
    );
}

#[test]
fn handles_appear_in_every_pass_of_a_loop() {
    let mut looped = clip(SEC, 3 * SEC, 0);
    looped.loop_len = Some(Tick(SEC));
    let p = project(looped);
    let mut p2 = p.clone();
    let edit = add_marker(&p, FILE, ClipId(1), Tick(SEC / 2), None);
    apply(&mut p2, edit);
    let at: Vec<u64> = handles(&p2.tracks[0].clips[0])
        .iter()
        .filter(|(i, _)| *i == 1)
        .map(|(_, t)| t.0)
        .collect();
    assert_eq!(at, [SEC + SEC / 2, 2 * SEC + SEC / 2, 3 * SEC + SEC / 2]);
}

#[test]
fn sliding_the_content_takes_the_markers_along() {
    let mut p = base();
    let edit = add_marker(&p, FILE, ClipId(1), Tick(SEC), Some(1.75));
    apply(&mut p, edit);
    let clip = p.tracks[0].clips[0].clone();
    // Vor dem Clip liegen 0,5 s Material: so weit geht es nach rechts.
    let limit = slide_limit(&clip);
    assert_eq!(limit, 768);
    let right = slid(&clip, limit);
    assert_eq!((right.start, right.length), (clip.start, clip.length));
    let at = source_at_tick(markers_of(&right).unwrap(), 0.0).unwrap();
    assert!(at.abs() < 1e-3, "{at}");
    assert_eq!(markers_of(&right).unwrap()[1].tick, Tick(SEC + 768));
    // Nach links beginnt der Clip später im Material, die Marker behalten ihre Stellen.
    let left = slid(&clip, -(SEC as i64) / 2);
    let at = source_at_tick(markers_of(&left).unwrap(), (SEC / 2) as f64).unwrap();
    assert!((at - 1.75).abs() < 1e-6, "{at}");
}

#[test]
fn split_parts_play_the_same_material_and_others_do_not() {
    let mut p = base();
    let edit = add_marker(&p, FILE, ClipId(1), Tick(SEC), Some(1.75));
    apply(&mut p, edit);
    let clip = p.tracks[0].clips[0].clone();
    let (a, b) = clip.split_at(Tick(2 * SEC + 700), ClipId(2)).unwrap();
    assert!(same_warp(&a, &b));
    let mut longer = a.clone();
    longer.length = Tick(SEC);
    assert!(same_warp(&longer, &b));
    assert!(!same_warp(&longer, &slid(&b, 100)));
}

#[test]
fn transients_follow_the_markers() {
    let mut p = base();
    let edit = add_marker(&p, FILE, ClipId(1), Tick(SEC), Some(2.0));
    apply(&mut p, edit);
    let got = transient_ticks(&p.tracks[0].clips[0], [0.2, 0.5, 2.0, 3.0].into_iter());
    assert_eq!(got, [Tick(2 * SEC), Tick(3 * SEC)]);
}

#[test]
fn the_content_drag_moves_the_markers_in_one_step() {
    let mut p = base();
    let edit = add_marker(&p, FILE, ClipId(1), Tick(SEC), Some(1.75));
    apply(&mut p, edit);
    let pointer = |tick: f64| Pointer {
        tick,
        track: Some(TrackId(1)),
        px: (tick as f32, 0.0),
        copy: false,
    };
    let mut slip = ContentSlip::begin(&p, TrackId(1), ClipId(1), pointer(5000.0)).expect("Zug");
    // Weiter als bis zum Anfang der Datei geht es nicht.
    slip.update(pointer(9000.0));
    let shown = slip.warped().expect("Vorschau");
    let edit = slip.finish().expect("Edit");
    assert_eq!(edit.kind, ClipEditKind::Slip);
    let before = p.clone();
    edit.apply_project(&mut p);
    assert_eq!(p.tracks[0].clips[0], shown);
    assert_eq!(markers(&p)[1].1, SEC + 768);
    assert_eq!(p.tracks[0].clips[0].offset, Tick(0));
    edit.revert_project(&mut p);
    assert_eq!(p, before);
}
