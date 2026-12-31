//! Die Bearbeitungen der Zeitleiste verlieren die Clip Felder aus ADR 0080 nicht.

use rustdaw_model::{
    AssetId, AutoLane, AutoPoint, AutoTarget, Clip, ClipContent, ClipId, FadeCurve, Fades, LaneId,
    ParamId, PointCurve, Project, Rgb, TempoMap, Tick, TimeSig, Track, TrackId, TrackKind,
    WarpMarker,
};

use crate::history::Edit;
use crate::song::freeze::track_hash;
use crate::song::import::AssetTable;
use crate::song::retime::Retimer;
use crate::timeline::clipboard::Clipboard;
use crate::timeline::edit::{Preview, placement_of};
use crate::timeline::fade::fades_edit;
use crate::timeline::gain::gain_edit;
use crate::timeline::group::group_resize_edit;
use crate::timeline::stretch::stretch_edit;
use crate::timeline::viewport::Snap;

const ID: ClipId = ClipId(5);

/// Ein Clip, der jedes neue Feld benutzt.
fn full() -> Clip {
    let mut lane = AutoLane::new(
        LaneId(0),
        AutoTarget::Insert {
            track: TrackId(1),
            slot: 0,
            param: ParamId(2),
        },
    );
    for (tick, value) in [(0, 0.0), (1920, 1.0)] {
        lane.insert_point(AutoPoint {
            tick: Tick(tick),
            value,
            curve: PointCurve::Linear,
        });
    }
    Clip {
        id: ID,
        start: Tick(1920),
        length: Tick(3840),
        offset: Tick(960),
        name: "L".to_owned(),
        color: None,
        content: ClipContent::Audio {
            asset: AssetId(7),
            gain_db: 0.0,
            fades: Fades {
                curve_in: FadeCurve::SCurve,
                curve_out: FadeCurve::Exponential,
                ..Fades::NONE
            },
            warp: None,
            reversed: true,
            transpose_cents: 300,
            markers: vec![
                WarpMarker {
                    source_seconds: 0.0,
                    tick: Tick(0),
                },
                WarpMarker {
                    source_seconds: 1.0,
                    tick: Tick(960),
                },
            ],
        },
        comp_of: None,
        muted: true,
        loop_len: Some(Tick(960)),
        loop_phase: Tick(480),
        lanes: vec![lane],
    }
}

fn project() -> Project {
    let mut p = Project::new("T");
    let mut track = Track::new(TrackId(1), "A", Rgb(1, 2, 3), TrackKind::Audio);
    track.clips = vec![full()];
    p.tracks = vec![track];
    p
}

fn after(p: &Project, edit: &impl Edit, id: ClipId) -> Clip {
    let mut q = p.clone();
    edit.apply_project(&mut q);
    placement_of(&q, id).expect("Clip").clip
}

#[test]
fn gain_and_fade_edits_keep_the_new_fields() {
    let p = project();
    let mut want = full();
    if let ClipContent::Audio { gain_db, .. } = &mut want.content {
        *gain_db = -6.0;
    }
    assert_eq!(after(&p, &gain_edit(&p, ID, -6.0).unwrap(), ID), want);

    let fades = Fades {
        fade_in: Tick(100),
        ..full().fades().unwrap()
    };
    let got = after(&p, &fades_edit(&p, ID, fades).unwrap(), ID);
    let mut want = full();
    if let ClipContent::Audio { fades: f, .. } = &mut want.content {
        *f = fades;
    }
    assert_eq!(got, want);
}

#[test]
fn stretching_scales_loop_automation_and_markers() {
    let p = project();
    let got = after(&p, &stretch_edit(&p, ID, AssetId(8), 2.0).unwrap(), ID);
    assert_eq!(
        (got.loop_len, got.loop_phase),
        (Some(Tick(1920)), Tick(960))
    );
    assert_eq!(got.lanes[0].points[1].tick, Tick(3840));
    let ClipContent::Audio {
        reversed,
        transpose_cents,
        markers,
        ..
    } = got.content
    else {
        panic!("Audio")
    };
    assert!(reversed && got.muted);
    assert_eq!(transpose_cents, 300);
    assert_eq!(
        (markers[1].source_seconds, markers[1].tick),
        (2.0, Tick(1920))
    );
}

#[test]
fn a_left_drag_of_a_looped_clip_moves_the_phase_not_the_offset() {
    let p = project();
    let preview = Preview {
        clip: ID,
        track: TrackId(1),
        start: Tick(2400),
        length: Tick(3360),
        offset: Tick(1440),
        copy: false,
        looping: false,
    };
    let edit = group_resize_edit(&p, &[preview]).unwrap();
    let got = after(&p, &edit, ID);
    assert_eq!((got.start, got.length), (Tick(2400), Tick(3360)));
    assert_eq!((got.offset, got.loop_phase), (Tick(960), Tick(0)));
    assert_eq!(got.lanes[0].points[0].value, 0.25);
}

#[test]
fn a_pasted_clip_keeps_every_field() {
    let p = project();
    let pasted = Clipboard::copy(&p, &[ID]).paste(&p, Tick(9600), Snap::Off, None, || ClipId(9));
    let got = after(&p, &pasted.edit.unwrap(), ClipId(9));
    assert_eq!(got, full().copied(ClipId(9), Tick(9600)));
}

#[test]
fn a_tempo_change_retimes_loop_and_clip_automation() {
    let mut p = project();
    // Mit Warp Markern bliebe alles in Ticks (ADR 0090), siehe den nächsten Test.
    if let ClipContent::Audio { markers, .. } = &mut p.tracks[0].clips[0].content {
        markers.clear();
    }
    p.tempo_map = TempoMap::new(120.0, TimeSig::COMMON);
    let after_map = TempoMap::new(60.0, TimeSig::COMMON);
    let retime = Retimer::default()
        .plan(&mut p, &AssetTable::new(), after_map)
        .unwrap();
    let before = p.clone();
    retime.apply(&mut p);
    let got = &p.tracks[0].clips[0];
    assert_eq!((got.loop_len, got.loop_phase), (Some(Tick(480)), Tick(240)));
    assert_eq!(got.lanes[0].points[1].tick, Tick(960));
    retime.revert(&mut p);
    assert_eq!(p.tracks, before.tracks);
}

#[test]
fn a_tempo_change_leaves_a_warped_clip_on_its_ticks() {
    let mut p = project();
    p.tempo_map = TempoMap::new(120.0, TimeSig::COMMON);
    let before = p.tracks[0].clips[0].clone();
    let after_map = TempoMap::new(60.0, TimeSig::COMMON);
    let retime = Retimer::default()
        .plan(&mut p, &AssetTable::new(), after_map)
        .unwrap();
    retime.apply(&mut p);
    let got = &p.tracks[0].clips[0];
    assert_eq!(
        (got.length, got.loop_len, got.loop_phase),
        (before.length, before.loop_len, before.loop_phase)
    );
    assert_eq!((&got.lanes, &got.content), (&before.lanes, &before.content));
}

#[test]
fn the_frozen_hash_counts_the_new_fields() {
    let hash = |edit: &dyn Fn(&mut Clip)| {
        let mut p = project();
        edit(&mut p.tracks[0].clips[0]);
        track_hash(&p, TrackId(1), &Default::default()).unwrap()
    };
    let base = hash(&|_| {});
    assert_ne!(hash(&|c| c.muted = false), base);
    assert_ne!(hash(&|c| c.loop_phase = Tick(0)), base);
    assert_ne!(hash(&|c| c.lanes.clear()), base);
    // Die Spur im Ziel zählt nicht.
    let other = hash(&|c| c.lanes[0].target = c.lanes[0].target.on_track(TrackId(9)).unwrap());
    assert_eq!(other, base);
}
