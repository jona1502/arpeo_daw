//! Offline Render Tests fuer Lanes, die nur in Bereichen wirken (ADR 0089, Automation im Clip):
//! ausserhalb gilt der Regler, bei Insert Parametern der Reglerwert des Fensters.
//!
//! Die Quelle ist Gleichspannung auf einer Spur hart links. Ein Tick ist ein Sample.

use rustdaw_engine::{
    AudioRegion, ClipAudio, Command, CommandSender, Engine, InsertKind, InsertTarget, LaneWindow,
    ParamScale, Plan, PlanLane, PlanPoint, PlanTarget, PlanTrack, PlanTrackValue, TempoTable,
    demo_engine,
};
use rustdaw_model::{ParamDescriptor, ParamId, PointCurve};
use std::sync::Arc;

const SR: u32 = 48_000;
const LONG: u64 = 200_000;
const DC: f32 = 0.4;
/// Das Fenster der Lane.
const SPAN: (u64, u64) = (40_000, 80_000);
const BLOCKS: [usize; 4] = [1, 64, 256, 1000];

fn lane(target: PlanTarget, value: f32, scale: Option<ParamScale>) -> PlanLane {
    PlanLane {
        id: 7,
        target,
        points: [PlanPoint {
            sample: SPAN.0,
            value,
            curve: PointCurve::Hold,
        }]
        .into(),
        scale,
    }
}

fn plan(track: PlanTrack, lane: PlanLane, rest: Option<f32>) -> Box<Plan> {
    let mut p = Plan::new(1, SR);
    p.tempo = TempoTable::constant(1.0);
    p.tracks = vec![track];
    p.regions = vec![AudioRegion {
        stream_slot: None,
        fade: Default::default(),
        start_sample: 0,
        len_samples: LONG,
        source_offset_samples: 0,
        gain: 1.0,
        track: 0,
        audio: Arc::new(ClipAudio::mono(vec![DC; LONG as usize])),
    }];
    p.lane_windows = vec![LaneWindow {
        lane: lane.id,
        spans: [SPAN].into(),
        rest,
    }];
    p.lanes = vec![lane];
    Box::new(p)
}

fn playing(p: Box<Plan>) -> (Engine, CommandSender) {
    let (e, mut tx) = demo_engine(SR as f32);
    tx.send(Command::SetMaster(1.0)).unwrap();
    tx.set_plan(p).unwrap();
    tx.send(Command::Play).unwrap();
    (e, tx)
}

/// Linker Kanal der naechsten `frames` Frames.
fn left(e: &mut Engine, frames: usize, block: usize) -> Vec<f32> {
    let mut out = vec![0.0f32; 2 * frames];
    for b in out.chunks_mut(2 * block) {
        e.render(b);
    }
    out.as_chunks::<2>().0.iter().map(|f| f[0]).collect()
}

fn close(got: f32, want: f32) -> bool {
    (got - want).abs() <= 2e-3
}

#[test]
fn outside_its_spans_a_fader_lane_leaves_the_track_to_the_knob() {
    let track = PlanTrack {
        pan: -1.0,
        gain: 0.5,
        ..PlanTrack::default()
    };
    let volume = lane(PlanTarget::TrackVolume(0), -20.0, None);
    for block in BLOCKS {
        let (mut e, mut tx) = playing(plan(track, volume.clone(), None));
        let lat = e.latency_samples();
        let before = left(&mut e, 70_000 + lat, block);
        assert!(close(before[30_000 + lat], DC * 0.5), "Block {block}");
        // Bis zum letzten Sample vor dem Fenster der Regler, danach rasch die Lane.
        assert!(close(before[39_999 + lat], DC * 0.5), "Block {block}");
        assert!(close(before[42_000 + lat], DC * 0.1), "Block {block}");
        let after = left(&mut e, 30_000, block);
        assert!(
            close(after[20_000], DC * 0.5),
            "Block {block}: {}",
            after[20_000]
        );
        // Ausserhalb wirkt der Regler live.
        tx.send(Command::SetPlanTrack {
            track: 0,
            value: PlanTrackValue::Gain(1.0),
        })
        .unwrap();
        let knob = left(&mut e, 10_000, block);
        assert!(close(knob[9_000], DC), "Block {block}: {}", knob[9_000]);
    }
}

/// Obergrenze des Limiters, -60 bis 0 dBFS, als normalisierte Lane.
fn ceiling_lane(db: f32) -> PlanLane {
    let descriptor = ParamDescriptor::new(ParamId(0), "Ceiling", -60.0, 0.0, 0.0).unwrap();
    lane(
        PlanTarget::Insert {
            track: 0,
            slot: 0,
            param: 0,
            kind: InsertKind::Limiter,
        },
        (db + 60.0) / 60.0,
        Some(ParamScale::new(Arc::new(descriptor), 0.0)),
    )
}

fn knob(tx: &mut CommandSender, db: f32) {
    tx.send(Command::SetInsertParam {
        target: InsertTarget::Plan(0),
        slot: 0,
        param: 0,
        value: db,
    })
    .unwrap();
}

/// Wert des Ausgangs, wenn der Limiter bei `db` deckelt.
fn limited(db: f32) -> f32 {
    10.0f32.powf(db / 20.0).min(DC)
}

fn limiting(rest: Option<f32>) -> (Engine, CommandSender) {
    let track = PlanTrack {
        pan: -1.0,
        inserts: Some(0),
        ..PlanTrack::default()
    };
    let (e, mut tx) = playing(plan(track, ceiling_lane(-20.0), rest));
    tx.send(Command::SetInsertKind {
        target: InsertTarget::Plan(0),
        slot: 0,
        kind: Some(InsertKind::Limiter),
    })
    .unwrap();
    (e, tx)
}

#[test]
fn outside_its_spans_an_insert_lane_brings_back_the_knob() {
    for block in BLOCKS {
        let (mut e, mut tx) = limiting(Some(-6.0));
        knob(&mut tx, -12.0);
        let out = left(&mut e, 160_000, block);
        let at = |i: usize| out[i + e.latency_samples()];
        // Vor dem Fenster der zuletzt gesetzte Regler, nicht der Wert aus dem Plan.
        assert!(
            close(at(30_000), limited(-12.0)),
            "Block {block}: {}",
            at(30_000)
        );
        assert!(
            close(at(70_000), limited(-20.0)),
            "Block {block}: {}",
            at(70_000)
        );
        assert!(
            close(at(150_000), limited(-12.0)),
            "Block {block}: {}",
            at(150_000)
        );
    }
}

#[test]
fn a_knob_turned_inside_the_span_is_heard_after_it() {
    let (mut e, mut tx) = limiting(Some(-12.0));
    left(&mut e, 60_000, 256);
    knob(&mut tx, -9.0);
    let out = left(&mut e, 100_000, 256);
    // Im Fenster bleibt die Lane stärker.
    assert!(close(out[10_000], limited(-20.0)), "{}", out[10_000]);
    assert!(close(out[90_000], limited(-9.0)), "{}", out[90_000]);
}
