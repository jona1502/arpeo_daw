//! Latenz je Insert Platz für die Oberfläche (ADR 0086): so, wie der Ausgleich sie rechnet.

use rustdaw_dsp::rack::RackKind;
use rustdaw_engine::{
    Command, CommandSender, Engine, ExternalControl, ExternalFx, ExternalNote, ExternalTransport,
    INSERT_SLOTS, InsertKind, InsertTarget, Plan, PlanTrack, demo_engine,
};

const SR: u32 = 48_000;
const CHAIN: InsertTarget = InsertTarget::Plan(3);

/// Fremde Instanz, die nur ihre Latenz meldet.
struct Late(usize);

impl ExternalFx for Late {
    fn token(&self) -> u64 {
        7
    }
    fn latency_samples(&self) -> usize {
        self.0
    }
    fn takes_notes(&self) -> bool {
        false
    }
    fn process(&mut self, _: &mut [f32], _: &mut [f32]) {}
    fn note(&mut self, _: ExternalNote) {}
    fn control(&mut self, _: ExternalControl) {}
    fn all_notes_off(&mut self) {}
    fn set_param(&mut self, _: u32, _: f32) -> bool {
        false
    }
    fn set_transport(&mut self, _: ExternalTransport) {}
}

/// Eine Spur mit der Kette 3, ohne Wiedergabe.
fn engine() -> (Engine, CommandSender) {
    let (mut e, mut tx) = demo_engine(SR as f32);
    let mut plan = Plan::new(1, SR);
    plan.tracks = vec![PlanTrack {
        inserts: Some(3),
        ..PlanTrack::default()
    }];
    tx.set_plan(Box::new(plan)).unwrap();
    e.prepare();
    (e, tx)
}

fn set(tx: &mut CommandSender, target: InsertTarget, slot: usize, kind: Option<InsertKind>) {
    tx.send(Command::SetInsertKind { target, slot, kind })
        .unwrap();
}

/// Lange genug, dass eine stille Kette schläft.
fn run(e: &mut Engine) {
    let mut block = vec![0.0f32; 1024];
    for _ in 0..400 {
        e.render(&mut block);
    }
}

fn slots(e: &Engine, target: InsertTarget) -> Vec<u32> {
    let reader = e.reductions();
    (0..INSERT_SLOTS)
        .map(|s| reader.read_latency(target, s))
        .collect()
}

#[test]
fn every_slot_of_a_chain_reports_its_latency_and_the_sleeping_chain_keeps_it() {
    let (mut e, mut tx) = engine();
    set(&mut tx, CHAIN, 0, Some(InsertKind::Denoise));
    set(&mut tx, CHAIN, 2, Some(InsertKind::Limiter));
    set(&mut tx, CHAIN, 4, Some(InsertKind::Eq));
    e.prepare();
    let want = [128, 0, 24, 0, 0, 0, 0, 0, 0, 0];
    assert_eq!(slots(&e, CHAIN), want);
    run(&mut e);
    assert_eq!(slots(&e, CHAIN), want, "schlafend und gestoppt");
    assert_eq!(slots(&e, InsertTarget::Plan(4)), [0; 10]);
}

#[test]
fn the_bypass_counts_and_a_removed_effect_does_not() {
    let (mut e, mut tx) = engine();
    set(&mut tx, CHAIN, 0, Some(InsertKind::Denoise));
    tx.send(Command::SetInsertBypass {
        target: CHAIN,
        slot: 0,
        bypass: true,
    })
    .unwrap();
    e.prepare();
    assert_eq!(slots(&e, CHAIN)[0], 128);
    set(&mut tx, CHAIN, 0, None);
    e.prepare();
    assert_eq!(slots(&e, CHAIN), [0; 10]);
}

#[test]
fn an_external_plugin_and_the_master_report_theirs() {
    let (mut e, mut tx) = engine();
    tx.install_external(CHAIN, 1, Box::new(Late(300))).unwrap();
    set(&mut tx, InsertTarget::Master, 9, Some(InsertKind::Limiter));
    e.prepare();
    assert_eq!(slots(&e, CHAIN)[1], 300);
    assert_eq!(slots(&e, InsertTarget::Master)[9], 24);
}

#[test]
fn the_live_switch_of_tune_takes_the_latency_away() {
    let tune = InsertKind::Rack(RackKind::Tuner);
    let live = RackKind::Tuner
        .params()
        .iter()
        .position(|p| p.name == "Live")
        .unwrap() as u8;
    let (mut e, mut tx) = engine();
    set(&mut tx, CHAIN, 0, Some(tune));
    e.prepare();
    assert_eq!(slots(&e, CHAIN)[0], 960);
    tx.send(Command::SetInsertParam {
        target: CHAIN,
        slot: 0,
        param: live,
        value: 1.0,
    })
    .unwrap();
    run(&mut e);
    assert_eq!(slots(&e, CHAIN)[0], 0);
}
