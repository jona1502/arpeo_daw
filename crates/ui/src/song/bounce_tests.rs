//! "Clips verbinden": welcher Weg gilt und was der eine Undo Schritt ändert.

use rustdaw_model::{
    AssetId, AutoLane, AutoPoint, AutoTarget, Clip, ClipContent, ClipId, FadeCurve, Fades, LaneId,
    Note, PointCurve, Project, Rgb, Slot, Tick, Track, TrackId, TrackKind,
};

use super::*;
use crate::history::Edit;
use crate::song::import::{AssetInfo, AssetTable};

fn audio(id: u32, start: u64, length: u64, offset: u64) -> Clip {
    Clip {
        comp_of: None,
        muted: false,
        loop_len: None,
        loop_phase: Tick::ZERO,
        lanes: Vec::new(),
        id: ClipId(id),
        start: Tick(start),
        length: Tick(length),
        offset: Tick(offset),
        name: format!("c{id}"),
        color: None,
        content: ClipContent::Audio {
            warp: None,
            reversed: false,
            transpose_cents: 0,
            markers: Vec::new(),
            asset: AssetId(0),
            gain_db: -3.0,
            fades: Fades::NONE,
        },
    }
}

fn midi(id: u32, start: u64, length: u64, notes: &[(u64, u64, u8)]) -> Clip {
    let notes = notes
        .iter()
        .map(|&(start, length, pitch)| Note {
            start: Tick(start),
            length: Tick(length),
            pitch,
            velocity: 100,
        })
        .collect();
    Clip {
        content: ClipContent::Midi { notes },
        ..audio(id, start, length, 0)
    }
}

fn project(kind: TrackKind, clips: Vec<Clip>) -> Project {
    let mut p = Project::new("t");
    let mut track = Track::new(TrackId(1), "a", Rgb(1, 2, 3), kind);
    track.clips = clips;
    p.tracks.push(track);
    p
}

/// Eine Datei von 4 s bei 120 BPM.
fn assets() -> AssetTable {
    let mut table = AssetTable::new();
    for name in ["a", "b"] {
        table.register(AssetInfo {
            path: format!("/x/{name}.wav").into(),
            duration_seconds: 4.0,
            nominal_ticks: Tick(7_680),
            peaks: Vec::new(),
            detail: None,
        });
    }
    table
}

fn ids(p: &Project) -> Vec<ClipId> {
    p.tracks[0].clips.iter().map(|c| c.id).collect()
}

fn set_fades(clip: &mut Clip, fade_in: u64, fade_out: u64) {
    if let ClipContent::Audio { fades, .. } = &mut clip.content {
        *fades = Fades {
            fade_in: Tick(fade_in),
            fade_out: Tick(fade_out),
            curve_in: FadeCurve::EqualPower,
            curve_out: FadeCurve::EqualPower,
        };
    }
}

fn merged(p: &Project, plan: JoinPlan) -> Project {
    let JoinPlan::Merge(edit) = plan else {
        panic!("ohne Rendern erwartet, war {plan:?}");
    };
    let mut after = p.clone();
    edit.apply_project(&mut after);
    let mut back = after.clone();
    edit.revert_project(&mut back);
    assert_eq!(back.tracks, p.tracks, "ein Undo stellt alles wieder her");
    after
}

#[test]
fn midi_clips_become_one_with_all_audible_notes_and_the_gap() {
    let p = project(
        TrackKind::Midi,
        vec![
            // Reihenfolge in der Liste ist nicht die der Zeit.
            midi(2, 3_000, 1_000, &[(0, 2_000, 62), (1_000, 10, 70)]),
            midi(1, 100, 1_000, &[(0, 500, 60), (900, 400, 61)]),
            midi(3, 9_000, 100, &[(0, 10, 50)]),
        ],
    );
    let plan = plan_join(&p, &assets(), &[ClipId(2), ClipId(1)]).unwrap();
    let after = merged(&p, plan);
    let clips = &after.tracks[0].clips;
    assert_eq!(clips.len(), 2);
    let one = clips.iter().find(|c| c.id == ClipId(1)).unwrap();
    assert_eq!((one.start, one.length), (Tick(100), Tick(3_900)));
    let ClipContent::Midi { notes } = &one.content else {
        panic!("MIDI erwartet");
    };
    let seen: Vec<(u64, u64, u8)> = notes
        .iter()
        .map(|n| (n.start.0, n.length.0, n.pitch))
        .collect();
    // Am Clip Ende gekürzt, die Note ab dem Ende fällt weg, die Lücke bleibt.
    assert_eq!(seen, [(0, 500, 60), (900, 100, 61), (2_900, 1_000, 62)]);
}

#[test]
fn the_edit_has_one_label_for_all_clips() {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let p = project(
        TrackKind::Midi,
        vec![midi(1, 0, 100, &[]), midi(2, 500, 100, &[])],
    );
    let JoinPlan::Merge(edit) = plan_join(&p, &assets(), &ids(&p)).unwrap() else {
        panic!();
    };
    assert_eq!(edit.label(), "2 Clips verbinden");
}

#[test]
fn split_parts_of_one_source_merge_back_without_rendering() {
    let mut whole = audio(1, 960, 2_880, 480);
    set_fades(&mut whole, 100, 200);
    let original = project(TrackKind::Audio, vec![whole.clone()]);
    let (left, right) = whole.split_at(Tick(1_920), ClipId(2)).unwrap();
    let (middle, right) = right.split_at(Tick(2_500), ClipId(3)).unwrap();
    let p = project(TrackKind::Audio, vec![left, middle, right]);
    let plan = plan_join(&p, &assets(), &[ClipId(3), ClipId(1), ClipId(2)]).unwrap();
    assert_eq!(merged(&p, plan).tracks, original.tracks);
}

type Change<'a> = &'a dyn Fn(&mut Vec<Clip>);

/// Alles, was den Klang an der Naht ändert, führt zum Rendern.
#[test]
fn everything_else_is_rendered() {
    let base = || vec![audio(1, 0, 960, 0), audio(2, 960, 960, 960)];
    let gap = |c: &mut Vec<Clip>| c[1].start = Tick(1_000);
    let jump = |c: &mut Vec<Clip>| c[1].offset = Tick(1_000);
    let gain = |c: &mut Vec<Clip>| {
        if let ClipContent::Audio { gain_db, .. } = &mut c[1].content {
            *gain_db = -4.0;
        }
    };
    let source = |c: &mut Vec<Clip>| {
        if let ClipContent::Audio { asset, .. } = &mut c[1].content {
            *asset = AssetId(1);
        }
    };
    let seam = |c: &mut Vec<Clip>| set_fades(&mut c[1], 50, 0);
    let warp = |c: &mut Vec<Clip>| {
        if let ClipContent::Audio { warp, .. } = &mut c[1].content {
            *warp = rustdaw_model::Warp::new(100.0, true, Default::default());
        }
    };
    let cases: [(&str, Change); 6] = [
        ("Lücke", &gap),
        ("Versatz", &jump),
        ("Gain", &gain),
        ("Quelle", &source),
        ("Blende an der Naht", &seam),
        ("Warp", &warp),
    ];
    for (name, change) in cases {
        let mut clips = base();
        change(&mut clips);
        let until = clips[1].end();
        let p = project(TrackKind::Audio, clips);
        let plan = plan_join(&p, &assets(), &ids(&p)).unwrap();
        let JoinPlan::Render(render) = plan else {
            panic!("{name}: Rendern erwartet");
        };
        assert_eq!((render.from, render.until), (Tick(0), until), "{name}");
    }
}

/// Weicht das Tempo der Stelle von dem der Datei ab, spielen die Teile nicht durchgehend.
#[test]
fn parts_at_another_tempo_than_the_source_are_rendered() {
    let mut p = project(
        TrackKind::Audio,
        vec![audio(1, 3_840, 960, 0), audio(2, 4_800, 960, 960)],
    );
    p.tempo_map.set_tempo(Tick::ZERO, 120.0);
    p.tempo_map.set_tempo(Tick(3_840), 60.0);
    let plan = plan_join(&p, &assets(), &ids(&p)).unwrap();
    assert!(matches!(plan, JoinPlan::Render(_)), "{plan:?}");
}

#[test]
fn the_rendered_clip_replaces_the_parts_in_one_step() {
    let mut p = project(
        TrackKind::Audio,
        vec![
            audio(7, 5_000, 100, 0),
            audio(1, 0, 960, 0),
            audio(2, 1_200, 960, 0),
        ],
    );
    p.tracks[0].clips[1].name = "Take".into();
    let JoinPlan::Render(render) = plan_join(&p, &assets(), &[ClipId(2), ClipId(1)]).unwrap()
    else {
        panic!();
    };
    let edit = render.rendered(AssetId(9));
    let mut after = p.clone();
    edit.apply_project(&mut after);
    let clips = &after.tracks[0].clips;
    assert_eq!(clips.len(), 2);
    let new = &clips[1];
    assert_eq!(
        (new.start, new.length, new.offset, new.name.as_str()),
        (Tick(0), Tick(2_160), Tick::ZERO, "Take")
    );
    assert_eq!(
        new.content,
        ClipContent::Audio {
            warp: None,
            reversed: false,
            transpose_cents: 0,
            markers: Vec::new(),
            asset: AssetId(9),
            gain_db: 0.0,
            fades: Fades::NONE,
        }
    );
    edit.revert_project(&mut after);
    assert_eq!(after.tracks, p.tracks);
}

#[test]
fn one_clip_or_two_tracks_are_refused() {
    let mut p = project(TrackKind::Audio, vec![audio(1, 0, 10, 0)]);
    let mut other = Track::new(TrackId(2), "b", Rgb(1, 2, 3), TrackKind::Audio);
    other.clips = vec![audio(2, 20, 10, 0)];
    p.tracks.push(other);
    assert!(plan_join(&p, &assets(), &[ClipId(1)]).is_err());
    assert!(plan_join(&p, &assets(), &[ClipId(1), ClipId(2)]).is_err());
}

#[test]
fn the_dry_project_keeps_only_the_chosen_clips_and_no_effects() {
    let mut p = project(
        TrackKind::Audio,
        vec![audio(1, 0, 10, 0), audio(2, 20, 10, 0), audio(3, 40, 10, 0)],
    );
    p.tracks[0].inserts[0] = Slot::Plugin {
        name: "Delay".into(),
        bypass: false,
        external: None,
        sidechain: None,
    };
    let dry = render_project(&p, TrackId(1), &[ClipId(1), ClipId(3)], true);
    assert_eq!(ids(&dry), [ClipId(1), ClipId(3)]);
    assert!(dry.tracks[0].inserts.iter().all(|s| *s == Slot::Empty));
    let wet = render_project(&p, TrackId(1), &[ClipId(2)], false);
    assert_eq!(wet.tracks[0].inserts[0], p.tracks[0].inserts[0]);
}

#[test]
fn the_new_track_takes_over_the_mixer_and_mutes_the_source() {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    use rustdaw_model::{AutoLane, AutoMode, AutoTarget, LaneId, ParamId};
    let mut p = project(TrackKind::Audio, vec![audio(1, 960, 960, 0)]);
    let source = TrackId(1);
    p.tracks
        .push(Track::new(TrackId(2), "b", Rgb(1, 2, 3), TrackKind::Audio));
    let t = &mut p.tracks[0];
    t.volume_db = -6.0;
    t.pan = 0.25;
    t.solo = true;
    t.output = Some(TrackId(3));
    t.sends[1].target = Some(TrackId(4));
    t.inserts[0] = Slot::Plugin {
        name: "Delay".into(),
        bypass: false,
        external: None,
        sidechain: None,
    };
    let insert = AutoTarget::Insert {
        track: source,
        slot: 0,
        param: ParamId(0),
    };
    t.lanes = vec![
        AutoLane::new(LaneId(1), AutoTarget::TrackVolume(source)),
        AutoLane::new(LaneId(2), AutoTarget::TrackMute(source)),
        AutoLane::new(LaneId(3), insert),
    ];
    let before = p.clone();

    let edit = bounced_track(
        &mut p,
        source,
        Rgb(9, 9, 9),
        AssetId(5),
        (Tick(960), Tick(1_200)),
    )
    .expect("Spur");
    edit.apply_project(&mut p);
    assert_eq!(p.tracks.len(), 3);
    let new = &p.tracks[1];
    assert_eq!(new.name, "a (gerendert)");
    assert_eq!(
        (new.volume_db, new.pan, new.solo, new.mute),
        (-6.0, 0.25, true, false)
    );
    assert_eq!(new.output, before.tracks[0].output);
    assert_eq!(new.sends, before.tracks[0].sends);
    assert!(new.inserts.iter().all(|s| *s == Slot::Empty));
    let targets: Vec<AutoTarget> = new.lanes.iter().map(|l| l.target).collect();
    assert_eq!(
        targets,
        [
            AutoTarget::TrackVolume(new.id),
            AutoTarget::TrackMute(new.id)
        ]
    );
    assert_eq!(new.clips.len(), 1);
    assert_eq!(
        (new.clips[0].start, new.clips[0].length),
        (Tick(960), Tick(1_200))
    );
    // Das Original bleibt, ist aber stumm, auch gegen eine Mute Automation.
    let old = &p.tracks[0];
    assert!(old.mute);
    assert_eq!(old.clips, before.tracks[0].clips);
    assert_eq!(old.lanes[1].mode, AutoMode::Off);

    edit.revert_project(&mut p);
    assert_eq!(p.tracks, before.tracks);
}

#[test]
fn clip_fields_decide_whether_parts_merge() {
    let mut p = project(
        TrackKind::Audio,
        vec![audio(1, 0, 1_000, 0), audio(2, 1_000, 1_000, 1_000)],
    );
    let ids = [ClipId(1), ClipId(2)];
    let plan = |p: &Project| plan_join(p, &assets(), &ids);
    assert!(matches!(plan(&p), Ok(JoinPlan::Merge(_))));
    p.tracks[0].clips[1].muted = true;
    assert!(matches!(plan(&p), Ok(JoinPlan::Render(_))));
    p.tracks[0].clips[0].muted = true;
    assert!(matches!(plan(&p), Ok(JoinPlan::Merge(_))));
    p.tracks[0].clips[0].loop_len = Some(Tick(500));
    assert!(matches!(plan(&p), Ok(JoinPlan::Render(_))));
}

#[test]
fn muted_midi_clips_stay_silent_and_loops_are_rolled_out() {
    let mut looped = midi(1, 0, 1_000, &[(0, 100, 60)]);
    looped.loop_len = Some(Tick(500));
    let mut muted = midi(2, 1_000, 1_000, &[(0, 100, 62)]);
    muted.muted = true;
    let p = project(TrackKind::Midi, vec![looped, muted]);
    let plan = plan_join(&p, &assets(), &[ClipId(1), ClipId(2)]).expect("Plan");
    let after = merged(&p, plan);
    let clip = &after.tracks[0].clips[0];
    assert!(!clip.muted && clip.loop_len.is_none());
    let ClipContent::Midi { notes } = &clip.content else {
        panic!("MIDI");
    };
    let starts: Vec<_> = notes.iter().map(|n| (n.start.0, n.pitch)).collect();
    assert_eq!(starts, [(0, 60), (500, 60)]);
}

#[test]
fn a_rendered_join_is_audible_even_if_the_first_clip_was_muted() {
    let mut first = audio(1, 0, 1_000, 0);
    first.muted = true;
    let p = project(TrackKind::Audio, vec![first, audio(2, 2_000, 1_000, 0)]);
    let Ok(JoinPlan::Render(join)) = plan_join(&p, &assets(), &[ClipId(1), ClipId(2)]) else {
        panic!("Render");
    };
    let mut after = p.clone();
    join.rendered(AssetId(9)).apply_project(&mut after);
    assert!(!after.tracks[0].clips[0].muted);
}

/// Hauptspur 1 (Clips bei 960 und 2000) mit den Unterspuren 2 (Clip ab 0, länger) und 3 (leer),
/// dahinter die Spur 4.
fn family() -> Project {
    let mut p = project(
        TrackKind::Audio,
        vec![audio(1, 960, 960, 0), audio(2, 2_000, 960, 0)],
    );
    for (id, clips) in [(2, vec![audio(3, 0, 4_000, 0)]), (3, Vec::new())] {
        let mut layer = Track::new(TrackId(id), "lage", Rgb(1, 2, 3), TrackKind::Audio);
        layer.parent = Some(TrackId(1));
        layer.clips = clips;
        p.tracks.push(layer);
    }
    p.tracks
        .push(Track::new(TrackId(4), "d", Rgb(1, 2, 3), TrackKind::Audio));
    p
}

fn bounce_of(p: &mut Project, source: u32) -> Project {
    let edit = bounced_track(
        p,
        TrackId(source),
        Rgb(9, 9, 9),
        AssetId(5),
        (Tick::ZERO, Tick(4_000)),
    )
    .expect("Spur");
    let mut after = p.clone();
    edit.apply_project(&mut after);
    after
}

#[test]
fn a_render_of_a_main_track_counts_the_whole_family() {
    let p = family();
    let wet = render_project(&p, TrackId(1), &[ClipId(1)], false);
    assert_eq!(wet.tracks[0].clips.len(), 1);
    assert_eq!(wet.tracks[1], p.tracks[1]);
    assert_eq!(render_start(&wet, TrackId(1)), Some(Tick::ZERO));
    // Trocken zum Verbinden zählen nur die Clips der Spur.
    let dry = render_project(&p, TrackId(1), &[ClipId(1)], true);
    assert_eq!(dry.layers(TrackId(1)).count(), 0);
    assert_eq!(render_start(&dry, TrackId(1)), Some(Tick(960)));
    // Eine Unterspur rendert allein.
    let layer = render_project(&p, TrackId(2), &[ClipId(3)], false);
    assert_eq!(render_start(&layer, TrackId(2)), Some(Tick::ZERO));
}

#[test]
fn the_rendered_family_goes_behind_its_layers_as_a_track_of_its_own() {
    let mut p = family();
    p.tracks[0].mute = false;
    p.tracks[2].solo = true;
    let after = bounce_of(&mut p, 1);
    let ids: Vec<u32> = after.tracks.iter().map(|t| t.id.0).collect();
    assert_eq!(ids[..3], [1, 2, 3], "die Familie bleibt zusammen");
    assert_eq!(ids[4], 4);
    let new = &after.tracks[3];
    assert_eq!((new.parent, new.solo), (None, true));
    assert!(after.tracks[0].mute);
    assert!(!after.tracks[1].mute);
}

#[test]
fn a_rendered_layer_stays_a_layer_of_its_main_track() {
    let mut p = family();
    p.tracks[1].volume_db = -6.0;
    let after = bounce_of(&mut p, 2);
    let new = &after.tracks[2];
    assert_eq!(new.parent, Some(TrackId(1)));
    assert_eq!((new.volume_db, new.output), (-6.0, None));
    assert_eq!(after.check_parent(new.id, new.parent), Ok(()));
    assert!(after.tracks[1].mute && !after.tracks[0].mute);
}

/// Die Automation eines Clips der Hauptspur gilt nur über dessen Zeit, die Datei der Familie ist
/// länger.
#[test]
fn clip_automation_of_a_main_track_must_cover_the_whole_family() {
    let mut p = family();
    let lane = AutoLane::new(LaneId(0), AutoTarget::TrackVolume(TrackId(1)));
    let mut lane_with_point = lane.clone();
    lane_with_point.insert_point(AutoPoint {
        tick: Tick::ZERO,
        value: 0.5,
        curve: PointCurve::Linear,
    });
    p.tracks[0].clips.truncate(1);
    p.tracks[0].clips[0].lanes = vec![lane_with_point];
    assert_eq!(mixer_lanes(&p, &[ClipId(1)]), None);
    p.tracks[1].clips[0] = audio(3, 960, 960, 0);
    assert!(mixer_lanes(&p, &[ClipId(1)]).is_some_and(|l| l.len() == 1));
}

#[test]
fn a_change_of_a_layer_changes_the_state_of_the_family() {
    let p = family();
    let mut q = p.clone();
    q.tracks[1].clips[0].start = Tick(5);
    assert_ne!(layer_state(&p, TrackId(1)), layer_state(&q, TrackId(1)));
    assert_eq!(layer_state(&p, TrackId(4)), Vec::new());
}
