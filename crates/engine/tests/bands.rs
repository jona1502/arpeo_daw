//! Pegel und Änderung je Band eines Effekts je Insert Platz (ADR 0067).

use rustdaw_dsp::rack::{BandReadings, RackKind};
use rustdaw_engine::{
    AudioRegion, ClipAudio, Command, CommandSender, Engine, INSERT_SLOTS, InsertKind, InsertTarget,
    Plan, PlanTrack, TempoTable, demo_engine,
};
use std::sync::Arc;

const SR: u32 = 48_000;
const CHAIN: InsertTarget = InsertTarget::Plan(3);
const DYN_EQ: InsertKind = InsertKind::Rack(RackKind::DynamicEq);

/// Laufende Engine mit einer Plan Spur, die `len` Samples lang 3 kHz mit -6 dBFS liefert.
fn playing(len: usize) -> (Engine, CommandSender) {
    let (engine, mut tx) = demo_engine(SR as f32);
    let tone: Vec<f32> = (0..len)
        .map(|i| 0.5 * (std::f32::consts::TAU * 3_000.0 * i as f32 / SR as f32).sin())
        .collect();
    let mut plan = Plan::new(1, SR);
    plan.tempo = TempoTable::constant(1.0);
    plan.tracks = vec![PlanTrack {
        inserts: Some(3),
        ..PlanTrack::default()
    }];
    plan.regions = vec![AudioRegion {
        stream_slot: None,
        fade: Default::default(),
        start_sample: 0,
        len_samples: len as u64,
        source_offset_samples: 0,
        gain: 1.0,
        track: 0,
        audio: Arc::new(ClipAudio::mono(tone)),
    }];
    tx.set_plan(Box::new(plan)).unwrap();
    tx.send(Command::Play).unwrap();
    (engine, tx)
}

fn put(tx: &mut CommandSender, target: InsertTarget, slot: usize, kind: Option<InsertKind>) {
    tx.send(Command::SetInsertKind { target, slot, kind })
        .unwrap();
}

fn run(engine: &mut Engine, frames: usize) {
    for _ in 0..frames.div_ceil(128) {
        engine.render(&mut [0.0; 256]);
    }
}

/// Das Band bei 3 kHz senkt den Ton um seinen Bereich, die anderen hören ihn leiser.
fn assert_third_band(got: BandReadings, range: f32) {
    assert_eq!(got.len, 4, "{got:?}");
    let third = got.bands[2];
    assert!((third.change_db - range).abs() < 0.4, "{got:?}");
    assert!((third.level_db + 6.0).abs() < 1.0, "{got:?}");
    for i in [0, 1, 3] {
        assert!(got.bands[i].level_db < third.level_db - 6.0, "{got:?}");
    }
}

#[test]
fn two_places_and_the_master_report_their_own_bands() {
    let (mut engine, mut tx) = playing(200_000);
    let reader = engine.reductions();
    put(&mut tx, CHAIN, 1, Some(DYN_EQ));
    put(&mut tx, CHAIN, 4, Some(DYN_EQ));
    // Bereich von Band 3 im zweiten Platz: -10 dB.
    tx.send(Command::SetInsertParam {
        target: CHAIN,
        slot: 4,
        param: 14,
        value: -10.0,
    })
    .unwrap();
    put(&mut tx, InsertTarget::Master, 0, Some(DYN_EQ));
    assert_eq!(reader.read_bands(CHAIN, 1), None, "vor dem ersten Block");
    run(&mut engine, 48_000);
    assert_third_band(reader.read_bands(CHAIN, 1).unwrap(), -5.0);
    let second = reader.read_bands(CHAIN, 4).unwrap();
    assert!((second.bands[2].change_db + 10.0).abs() < 0.4, "{second:?}");
    let master = reader.read_bands(InsertTarget::Master, 0).unwrap();
    // Er hört den Ton erst nach den beiden Plätzen der Spur, 15 dB leiser.
    assert_eq!(master.len, 4);
    assert!(master.bands[2].level_db < -20.0, "{master:?}");
    assert!(master.bands[2].change_db < -0.5, "{master:?}");
    for (target, slot) in [
        (CHAIN, 0),
        (CHAIN, INSERT_SLOTS),
        (InsertTarget::Plan(2), 1),
        (InsertTarget::Track(0), 1),
        (InsertTarget::Track(usize::MAX), 0),
        (InsertTarget::Master, 1),
    ] {
        assert_eq!(reader.read_bands(target, slot), None, "{target:?} {slot}");
    }
}

#[test]
fn bypass_stop_and_another_effect_end_the_bands() {
    let (mut engine, mut tx) = playing(400_000);
    let reader = engine.reductions();
    let bypass = |on| Command::SetInsertBypass {
        target: CHAIN,
        slot: 1,
        bypass: on,
    };
    put(&mut tx, CHAIN, 1, Some(DYN_EQ));
    run(&mut engine, 24_000);
    assert!(reader.read_bands(CHAIN, 1).is_some());
    tx.send(bypass(true)).unwrap();
    run(&mut engine, 128);
    assert_eq!(reader.read_bands(CHAIN, 1), None, "Bypass");
    tx.send(bypass(false)).unwrap();
    run(&mut engine, 24_000);
    assert!(reader.read_bands(CHAIN, 1).is_some(), "wieder an");
    tx.send(Command::Stop).unwrap();
    run(&mut engine, 128);
    assert_eq!(reader.read_bands(CHAIN, 1), None, "Stop");
    tx.send(Command::Play).unwrap();
    run(&mut engine, 24_000);
    assert!(reader.read_bands(CHAIN, 1).is_some(), "wieder Play");
    put(&mut tx, CHAIN, 1, Some(InsertKind::Compressor));
    run(&mut engine, 128);
    assert_eq!(reader.read_bands(CHAIN, 1), None, "ersetzt");
    put(&mut tx, CHAIN, 1, None);
    run(&mut engine, 128);
    assert_eq!(reader.read_bands(CHAIN, 1), None, "entfernt");
}

#[test]
fn a_sleeping_chain_reports_no_bands() {
    let (mut engine, mut tx) = playing(4_800);
    let reader = engine.reductions();
    put(&mut tx, CHAIN, 0, Some(DYN_EQ));
    run(&mut engine, 4_800);
    assert!(reader.read_bands(CHAIN, 0).is_some());
    run(&mut engine, 480_000);
    assert!(!engine.insert_running(CHAIN));
    assert_eq!(reader.read_bands(CHAIN, 0), None);
}

#[test]
fn multi_6_reports_all_six_bands() {
    let (mut engine, mut tx) = playing(100_000);
    let reader = engine.reductions();
    put(&mut tx, CHAIN, 2, Some(InsertKind::Rack(RackKind::Multi6)));
    // Band 6 auf 3 kHz mit Bereich -12 dB.
    for (param, value) in [(54, 3_000.0), (57, -12.0)] {
        tx.send(Command::SetInsertParam {
            target: CHAIN,
            slot: 2,
            param,
            value,
        })
        .unwrap();
    }
    run(&mut engine, 48_000);
    let got = reader.read_bands(CHAIN, 2).unwrap();
    assert_eq!(got.len, 6, "{got:?}");
    assert!(got.bands[5].change_db < -5.0, "{got:?}");
    assert!((got.bands[5].level_db + 6.0).abs() < 1.5, "{got:?}");
}
