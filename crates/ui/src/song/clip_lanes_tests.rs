//! Automation im Clip beim Verbinden und beim Umlegen der Inserts (ADR 0089).

use rustdaw_model::{
    AutoLane, AutoPoint, AutoTarget, Clip, ClipContent, ClipId, LaneId, ParamId, PointCurve,
    Project, Rgb, Slot, Tick, Track, TrackId, TrackKind,
};

use super::*;
use crate::fx_chains::{Chain, ChainEffect, LoadChainEdit};
use crate::fx_values::FxValues;
use crate::history::Edit;
use crate::mixer::full::insert_move::reorder_edit;
use crate::mixer::move_effect::move_effect_edit;
use crate::popup::effect_logic::InsertOwner;
use crate::song::bounce::{JoinPlan, plan_join};
use crate::song::import::AssetTable;

fn lane(target: AutoTarget, points: &[(u64, f32, PointCurve)]) -> AutoLane {
    let mut lane = AutoLane::new(LaneId(0), target);
    for &(tick, value, curve) in points {
        lane.insert_point(AutoPoint {
            tick: Tick(tick),
            value,
            curve,
        });
    }
    lane
}

fn pan(points: &[(u64, f32)]) -> AutoLane {
    let points: Vec<_> = (points.iter())
        .map(|&(t, v)| (t, v, PointCurve::Linear))
        .collect();
    lane(AutoTarget::TrackPan(TrackId(1)), &points)
}

fn clip(id: u32, start: u64, length: u64, lanes: Vec<AutoLane>) -> Clip {
    Clip {
        comp_of: None,
        muted: false,
        loop_len: None,
        loop_phase: Tick::ZERO,
        lanes,
        id: ClipId(id),
        start: Tick(start),
        length: Tick(length),
        offset: Tick::ZERO,
        name: format!("c{id}"),
        color: None,
        content: ClipContent::Midi { notes: Vec::new() },
    }
}

fn merged(clips: &[Clip]) -> Option<Vec<AutoLane>> {
    merged_lanes(&clips.iter().collect::<Vec<_>>())
}

/// Der Wert der verbundenen Lane gleicht an jedem Tick dem des Clips, der dort liegt.
fn same_sound(clips: &[Clip], lanes: &[AutoLane]) {
    let from = clips[0].start.0;
    for c in clips {
        for at in 0..c.length.0 {
            let want = c.lanes[0].value_at(Tick(at)).expect("Wert");
            let got = lanes[0]
                .value_at(Tick(c.start.0 - from + at))
                .expect("Wert");
            assert!((want - got).abs() < 1e-5, "{} {at}: {want} {got}", c.name);
        }
    }
}

#[test]
fn contiguous_clips_merge_their_points_without_changing_the_sound() {
    assert_eq!(merged(&[clip(1, 0, 100, vec![])]), Some(Vec::new()));
    // Ein Sprung an der Naht wird zur Stufe.
    let clips = [
        clip(1, 0, 100, vec![pan(&[(10, 0.0), (60, 1.0)])]),
        clip(2, 100, 100, vec![pan(&[(30, 0.25), (90, 0.5)])]),
    ];
    same_sound(&clips, &merged(&clips).expect("verbindbar"));
    // Geteilte Teile laufen gerade weiter.
    let whole = clip(1, 0, 200, vec![pan(&[(0, 0.0), (200, 1.0)])]);
    let (a, b) = whole.split_at(Tick(80), ClipId(2)).expect("Teile");
    let parts = [a, b];
    same_sound(&parts, &merged(&parts).expect("verbindbar"));
}

#[test]
fn clips_whose_automation_cannot_be_merged_are_refused() {
    let one = || vec![pan(&[(0, 0.5)])];
    // Lücke, Überlappung, ein Clip ohne das Ziel, stumm gemischt.
    assert_eq!(
        merged(&[clip(1, 0, 100, one()), clip(2, 150, 100, one())]),
        None
    );
    assert_eq!(
        merged(&[clip(1, 0, 100, one()), clip(2, 50, 100, one())]),
        None
    );
    assert_eq!(
        merged(&[clip(1, 0, 100, one()), clip(2, 100, 100, vec![])]),
        None
    );
    let mut muted = clip(2, 100, 100, one());
    muted.muted = true;
    assert_eq!(merged(&[clip(1, 0, 100, one()), muted]), None);
    // Eine gebogene Kurve, die an der Naht abreißt.
    let bent = lane(
        AutoTarget::TrackPan(TrackId(1)),
        &[(0, 0.0, PointCurve::SCurve), (400, 1.0, PointCurve::Linear)],
    );
    assert_eq!(
        merged(&[clip(1, 0, 100, vec![bent]), clip(2, 100, 100, one())]),
        None
    );
}

fn project(clips: Vec<Clip>) -> Project {
    let mut p = Project::new("t");
    let mut track = Track::new(TrackId(1), "a", Rgb(1, 2, 3), TrackKind::Midi);
    track.clips = clips;
    p.tracks.push(track);
    p
}

#[test]
fn joining_midi_clips_keeps_their_automation_or_refuses() {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let p = project(vec![
        clip(1, 0, 100, vec![pan(&[(0, 0.0)])]),
        clip(2, 100, 100, vec![pan(&[(0, 1.0)])]),
        clip(3, 500, 100, vec![pan(&[(0, 1.0)])]),
    ]);
    let ids = [ClipId(1), ClipId(2)];
    let Ok(JoinPlan::Merge(edit)) = plan_join(&p, &AssetTable::new(), &ids) else {
        panic!("Verbinden erwartet");
    };
    let mut after = p.clone();
    edit.apply_project(&mut after);
    let one = &after.tracks[0].clips[0];
    assert_eq!(one.lanes.len(), 1);
    assert_eq!(one.lanes[0].value_at(Tick(99)), Some(0.0));
    assert_eq!(one.lanes[0].value_at(Tick(100)), Some(1.0));
    edit.revert_project(&mut after);
    assert_eq!(after.tracks, p.tracks);
    // Über eine Lücke hinweg bleibt es bei der Ablehnung.
    let why = plan_join(&p, &AssetTable::new(), &[ClipId(2), ClipId(3)]);
    assert!(why.is_err_and(|e| e.contains("Automation")));
}

/// Eine Spur mit EQ in Platz 0 und Delay in Platz 1, ein Clip mit je einer Lane darauf.
fn with_inserts() -> Project {
    let insert = |slot| {
        let target = AutoTarget::Insert {
            track: TrackId(1),
            slot,
            param: ParamId(0),
        };
        let mut l = lane(target, &[(0, 0.5, PointCurve::Linear)]);
        l.id = LaneId(u32::from(slot));
        l
    };
    let mut p = project(vec![clip(1, 0, 100, vec![insert(0), insert(1)])]);
    for (slot, name) in [(0, "EQ"), (1, "Delay")] {
        p.tracks[0].inserts[slot] = Slot::Plugin {
            name: name.into(),
            bypass: false,
            external: None,
            sidechain: None,
        };
    }
    p.tracks
        .push(Track::new(TrackId(2), "b", Rgb(1, 2, 3), TrackKind::Audio));
    p
}

fn slots(p: &Project) -> Vec<u8> {
    (p.tracks[0].clips[0].lanes.iter())
        .map(|l| match l.target {
            AutoTarget::Insert { slot, .. } => slot,
            other => panic!("Insert erwartet: {other:?}"),
        })
        .collect()
}

/// Wendet den Edit an, prüft die Plätze der Clip Lanes und nimmt ihn zurück.
fn check(edit: &dyn Edit, want: &[u8]) {
    let before = with_inserts();
    let mut p = before.clone();
    edit.apply_project(&mut p);
    assert_eq!(slots(&p), want);
    edit.revert_project(&mut p);
    assert_eq!(p.tracks, before.tracks);
}

#[test]
fn reordering_inserts_takes_the_clip_automation_along() {
    let p = with_inserts();
    let owner = InsertOwner::Track(TrackId(1));
    let edit = reorder_edit(&p, owner, 0, 3).expect("Edit");
    check(&edit, &[3, 1]);
}

#[test]
fn moving_an_effect_to_another_track_removes_its_clip_automation() {
    let p = with_inserts();
    let from = (InsertOwner::Track(TrackId(1)), 0);
    let to = (InsertOwner::Track(TrackId(2)), 0);
    let edit = move_effect_edit(&p, from, to).expect("Edit");
    check(&edit, &[1]);
}

#[test]
fn a_chain_that_replaces_an_effect_removes_its_clip_automation() {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let p = with_inserts();
    let chain = Chain {
        name: "k".into(),
        effects: vec![ChainEffect {
            effect: "Reverb".into(),
            bypass: false,
            values: Vec::new(),
        }],
    };
    let owner = InsertOwner::Track(TrackId(1));
    let edit = LoadChainEdit::plan(&p, &FxValues::default(), owner, &chain).expect("Edit");
    assert!(edit.question().is_some_and(|q| q.contains("Automation")));
    check(&edit, &[1]);
}
