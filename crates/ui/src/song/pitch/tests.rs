use std::path::PathBuf;

use rustdaw_model::{
    AssetId, Clip, ClipContent, ClipId, Fades, Project, Rgb, Tick, Track, TrackId, TrackKind,
    WarpMarker, WarpQuality,
};

use super::*;
use crate::history::Edit;
use crate::song::import::{AssetInfo, AssetTable};

/// 2 Sekunden Datei, 3840 Ticks bei 120 BPM.
const FILE: FileLength = FileLength {
    ticks: Tick(3840),
    seconds: 2.0,
};

fn audio(id: u32, start: u64, length: u64, offset: u64) -> Clip {
    Clip {
        comp_of: None,
        id: ClipId(id),
        start: Tick(start),
        length: Tick(length),
        offset: Tick(offset),
        name: "c".to_owned(),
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
        muted: false,
        loop_len: None,
        loop_phase: Tick::ZERO,
        lanes: Vec::new(),
    }
}

fn reversed(clip: &Clip) -> bool {
    matches!(clip.content, ClipContent::Audio { reversed: true, .. })
}

fn project(clips: Vec<Clip>) -> (Project, AssetTable) {
    let mut p = Project::new("t");
    let mut t = Track::new(TrackId(1), "a", Rgb(1, 2, 3), TrackKind::Audio);
    t.clips = clips;
    p.tracks = vec![t];
    let mut assets = AssetTable::seeded_from(&Project::new("leer"));
    let id = assets.register(AssetInfo {
        path: PathBuf::from("/a/a.wav"),
        duration_seconds: 2.0,
        nominal_ticks: Tick(3840),
        peaks: vec![0.5],
        detail: None,
    });
    for clip in p.tracks[0].clips.iter_mut() {
        if let ClipContent::Audio { asset, .. } = &mut clip.content {
            *asset = id;
        }
    }
    (p, assets)
}

#[test]
fn the_offset_counts_from_the_other_end_and_twice_is_the_start_again() {
    let clip = audio(1, 960, 1000, 500);
    let map = Project::new("t").tempo_map;
    let once = mirrored(&clip, FILE, &map);
    assert!(reversed(&once));
    // 3840 - 500 - 1000: derselbe Ausschnitt, von hinten gezählt.
    assert_eq!(once.offset, Tick(2340));
    assert_eq!((once.start, once.length), (clip.start, clip.length));
    assert_eq!(mirrored(&once, FILE, &map), clip);
}

#[test]
fn a_loop_keeps_its_window_and_the_phase_mirrors() {
    let mut clip = audio(1, 0, 2500, 300);
    clip.loop_len = Some(Tick(1000));
    clip.loop_phase = Tick(200);
    let map = Project::new("t").tempo_map;
    let once = mirrored(&clip, FILE, &map);
    assert_eq!(once.offset, Tick(3840 - 1300));
    // (-(200 + 2500)) mod 1000
    assert_eq!(once.loop_phase, Tick(300));
    // Die Stelle im Material läuft rückwärts: vorwärts an Stelle 0 (300 + 200) ist
    // rückwärts die letzte Stelle des Clips.
    let back = once.offset.0 + (once.loop_phase.0 + 2499) % 1000;
    assert_eq!(back, 3840 - (300 + 200) - 1);
    assert_eq!(mirrored(&once, FILE, &map), clip);
}

#[test]
fn markers_mirror_in_time_and_material() {
    let mut clip = audio(1, 0, 1920, 0);
    let marker = |source_seconds, tick| WarpMarker {
        source_seconds,
        tick: Tick(tick),
    };
    if let ClipContent::Audio { markers, .. } = &mut clip.content {
        *markers = vec![marker(0.25, 0), marker(0.75, 960), marker(1.5, 1920)];
    }
    let map = Project::new("t").tempo_map;
    let once = mirrored(&clip, FILE, &map);
    let ClipContent::Audio { markers, .. } = &once.content else {
        panic!("audio")
    };
    assert_eq!(
        *markers,
        vec![marker(0.5, 0), marker(1.25, 960), marker(1.75, 1920)]
    );
    assert_eq!(mirrored(&once, FILE, &map), clip);
}

#[test]
fn twice_is_the_start_again_across_a_tempo_change() {
    let mut p = Project::new("t");
    p.tempo_map.set_tempo(Tick(960), 90.0);
    let clip = audio(1, 0, 1920, 100);
    let once = mirrored(&clip, FILE, &p.tempo_map);
    assert_eq!(mirrored(&once, FILE, &p.tempo_map), clip);
}

#[test]
fn a_clip_past_the_end_of_its_file_loses_only_the_silent_tail() {
    let clip = audio(1, 0, 2000, 3000);
    let map = Project::new("t").tempo_map;
    let once = mirrored(&clip, FILE, &map);
    assert_eq!((once.offset, once.length), (Tick::ZERO, Tick(840)));
    let twice = mirrored(&once, FILE, &map);
    assert_eq!((twice.offset, twice.length), (Tick(3000), Tick(840)));
}

#[test]
fn reversing_a_selection_is_one_step_and_undo_restores_it() {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let mut second = audio(2, 2000, 500, 0);
    if let ClipContent::Audio { reversed, .. } = &mut second.content {
        *reversed = true;
    }
    let (mut p, assets) = project(vec![audio(1, 0, 1000, 0), second]);
    let before = p.clone();
    let ids = [ClipId(1), ClipId(2)];
    let edit = reverse_edit(&p, &assets, &ids).expect("Edit");
    // Gemischt: alle werden rückwärts, der schon umgedrehte bleibt.
    assert_eq!(edit.edits.len(), 1);
    edit.apply_project(&mut p);
    assert!(p.tracks[0].clips.iter().all(reversed));
    assert_eq!(edit.label(), "Clip c rückwärts");
    edit.revert_project(&mut p);
    assert_eq!(p, before);
    edit.apply_project(&mut p);
    let back = reverse_edit(&p, &assets, &ids).expect("Edit");
    assert_eq!(back.edits.len(), 2);
    back.apply_project(&mut p);
    assert!(!p.tracks[0].clips.iter().any(reversed));
}

#[test]
fn clips_without_a_file_are_not_reversed() {
    let (p, _) = project(vec![audio(1, 0, 1000, 0)]);
    assert!(reverse_edit(&p, &AssetTable::new(), &[ClipId(1)]).is_none());
}

#[test]
fn transposing_clamps_skips_midi_and_is_nothing_without_a_change() {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let mut midi = audio(3, 4000, 500, 0);
    midi.content = ClipContent::Midi { notes: Vec::new() };
    let (mut p, _) = project(vec![audio(1, 0, 1000, 0), audio(2, 2000, 500, 0), midi]);
    let ids = [ClipId(1), ClipId(2), ClipId(3)];
    assert!(transpose_edit(&p, &ids, 0).is_none());
    let edit = transpose_edit(&p, &ids, 9000).expect("Edit");
    assert_eq!(edit.edits.len(), 2);
    edit.apply_project(&mut p);
    let cents: Vec<_> = p.tracks[0]
        .clips
        .iter()
        .map(|c| Variant::of(&c.content).map(|v| v.cents))
        .collect();
    assert_eq!(cents, [Some(2400), Some(2400), None]);
    assert_eq!(edit.label(), "2 Clips Tonhöhe ändern");
}

#[test]
fn a_variant_is_only_needed_when_something_differs() {
    assert_eq!(Variant::of(&audio(1, 0, 1, 0).content), None);
    let mut clip = audio(1, 0, 1, 0);
    if let ClipContent::Audio {
        transpose_cents, ..
    } = &mut clip.content
    {
        *transpose_cents = -100;
    }
    assert_eq!(
        Variant::of(&clip.content),
        Some(Variant {
            warp: None,
            reversed: false,
            cents: -100,
            quality: WarpQuality::Tonal
        })
    );
}

#[test]
fn the_fields_read_semitones_and_cents_and_the_clip_shows_them() {
    assert_eq!(parse_cents("3", ""), Some(300));
    assert_eq!(parse_cents("-2", "-50"), Some(-250));
    assert_eq!(parse_cents("", "20"), Some(20));
    assert_eq!(parse_cents("+1", "+5"), Some(105));
    assert_eq!(parse_cents("24", "1"), None);
    assert_eq!(parse_cents("", "101"), None);
    assert_eq!(parse_cents("-", ""), None);
    assert_eq!(parse_cents("x", "0"), None);
    assert_eq!(split_cents(-250), (-2, -50));
    assert_eq!(pitch_label(300), "+3");
    assert_eq!(pitch_label(-1200), "-12");
    assert_eq!(pitch_label(-250), "-2 -50c");
    assert_eq!(pitch_label(20), "+20c");
}
