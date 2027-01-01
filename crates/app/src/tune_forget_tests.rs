//! Ein anderes Projekt bekommt ein Tune, das nichts gehoert hat. Gemessen am Klang der Engine:
//! nach `forget_learned` und dem Abgleich klingt die Wiedergabe wie auf einer frischen.

use std::sync::Arc;

use rustdaw_dsp::rack::{RackEffect, RackKind};
use rustdaw_engine::{
    AudioRegion, ClipAudio, Command, CommandSender, Engine, INSERT_SLOTS, InsertKind, ParamScale,
    Plan, PlanLane, PlanPoint, PlanTarget, PlanTrack, demo_engine,
};
use rustdaw_model::{ParamDescriptor, ParamId, PointCurve, TrackId};

use crate::insert_sync::{InsertMirror, SlotState, TrackInserts};
use crate::master_sync::MasterMirror;

const SR: usize = 48_000;
const LEN: usize = 4 * SR;
const TUNE: InsertKind = InsertKind::Rack(RackKind::Tuner);
const TRACK: TrackId = TrackId(1);

#[derive(Clone, Copy, Debug, Default)]
struct Setup {
    master: bool,
    live: bool,
    bypass: bool,
    /// Eine Lane fuehrt "Transponieren".
    automated: bool,
}

/// Vier Toene in a-Moll, 40 Cent zu tief: so weit daneben, dass Tune den Versatz lernt.
fn voice() -> Vec<f32> {
    let mut phase = 0.0f64;
    (0..LEN)
        .map(|i| {
            let t = i as f64 / SR as f64;
            let note = [57.0, 60.0, 64.0, 62.0][(t / 0.7) as usize % 4];
            let semis = note - 0.4 + 0.2 * (t * 5.5 * std::f64::consts::TAU).sin();
            phase += 440.0 * 2f64.powf((semis - 69.0) / 12.0) / SR as f64;
            let p = phase * std::f64::consts::TAU;
            (0.25 * p.sin() + 0.12 * (2.0 * p).sin() + 0.08 * (3.0 * p).sin()) as f32
        })
        .collect()
}

fn param(name: &str) -> u8 {
    let params = rustdaw_dsp::rack::tuner::Tuner::new(SR as f32).params();
    let at = params.iter().position(|p| p.name == name).expect(name);
    u8::try_from(at).unwrap()
}

/// Hart, fest in a-Moll: dort behaelt Tune den Versatz ueber Stop und Start.
fn knobs(setup: Setup) -> [(u8, f32); 4] {
    [
        (param("Modus"), 1.0),
        (param("Grundton"), 9.0),
        (param("Tonleiter"), 1.0),
        (param("Live"), f32::from(u8::from(setup.live))),
    ]
}

fn slots(setup: Setup) -> [SlotState; INSERT_SLOTS] {
    let mut slots = [None; INSERT_SLOTS];
    slots[0] = Some((TUNE, setup.bypass));
    slots
}

struct Rig {
    engine: Engine,
    tx: CommandSender,
    tracks: InsertMirror,
    master: MasterMirror,
}

impl Rig {
    fn new(setup: Setup) -> Self {
        let (engine, mut tx) = demo_engine(SR as f32);
        let (mut tracks, mut master) = (InsertMirror::new(), MasterMirror::new());
        let mut plan = Plan::new(1, SR as u32);
        plan.tracks.push(PlanTrack::default());
        plan.regions.push(AudioRegion {
            stream_slot: None,
            fade: Default::default(),
            start_sample: 0,
            len_samples: LEN as u64,
            source_offset_samples: 0,
            gain: 1.0,
            track: 0,
            audio: Arc::new(ClipAudio::mono(voice())),
        });
        if setup.automated {
            let target = if setup.master {
                PlanTarget::MasterInsert {
                    slot: 0,
                    param: param("Transponieren"),
                    kind: TUNE,
                }
            } else {
                PlanTarget::Insert {
                    track: 0,
                    slot: 0,
                    param: param("Transponieren"),
                    kind: TUNE,
                }
            };
            let range = ParamDescriptor::new(ParamId(0), "Transponieren", -12.0, 12.0, 0.0);
            plan.lanes.push(PlanLane {
                id: 7,
                target,
                points: Box::new([PlanPoint {
                    sample: 0,
                    value: 0.75,
                    curve: PointCurve::Hold,
                }]),
                scale: Some(ParamScale::new(Arc::new(range.unwrap()), 0.0)),
            });
        }
        if setup.master {
            master.set_model(slots(setup));
            for (p, v) in knobs(setup) {
                master.set_param(0, TUNE, p, v);
            }
        } else {
            tracks.set_model(vec![TrackInserts {
                track: TRACK,
                slots: slots(setup),
            }]);
            for (p, v) in knobs(setup) {
                tracks.set_param(TRACK, 0, TUNE, p, v);
            }
        }
        tracks.assign(&mut plan, &[TRACK]);
        tx.set_plan(Box::new(plan)).expect("Plan");
        tracks.delivered(&[TRACK]);
        let mut rig = Self {
            engine,
            tx,
            tracks,
            master,
        };
        rig.reconcile();
        rig.render(SR);
        rig
    }

    fn reconcile(&mut self) {
        self.tracks.reconcile(&mut self.tx, None);
        self.master.reconcile(&mut self.tx, None);
    }

    /// Wie die Bruecke beim Projektwechsel.
    fn forget(&mut self) {
        self.tracks.forget_learned();
        self.master.forget_learned();
        self.reconcile();
        self.render(SR);
    }

    fn render(&mut self, frames: usize) -> Vec<f32> {
        let mut out = vec![0.0f32; 2 * frames];
        for block in out.chunks_mut(512) {
            self.engine.render(block);
        }
        out.into_iter().step_by(2).collect()
    }

    /// Einmal von vorn abspielen, dann anhalten, bis alles verklungen ist.
    fn play(&mut self) -> Vec<f32> {
        self.tx.send(Command::Seek { tick: 0 }).unwrap();
        self.tx.send(Command::Play).unwrap();
        let out = self.render(LEN);
        self.tx.send(Command::Stop).unwrap();
        self.render(2 * SR);
        out
    }
}

fn apart(a: &[f32], b: &[f32]) -> f32 {
    let diff = a.iter().zip(b).map(|(a, b)| (a - b).abs());
    diff.fold(0.0, f32::max)
}

fn check(setup: Setup) {
    let mut fresh = Rig::new(setup);
    let want = fresh.play();
    let latency = fresh.engine.latency_samples();
    // Ohne Vergessen klingt der zweite Durchlauf anders, sonst pruefte der Test nichts.
    let again = fresh.play();
    if !setup.bypass {
        assert!(apart(&again, &want) > 0.01, "{setup:?}: nichts gelernt");
    }
    let mut rig = Rig::new(setup);
    rig.play();
    rig.forget();
    let got = rig.play();
    assert!(
        apart(&got, &want) <= 1e-6,
        "{setup:?}: {} neben der frischen Engine",
        apart(&got, &want)
    );
    assert_eq!(rig.engine.latency_samples(), latency, "{setup:?}");
}

#[test]
fn the_tune_of_a_track_sounds_fresh_in_another_project() {
    let plain = Setup::default();
    check(plain);
    check(Setup {
        live: true,
        ..plain
    });
    check(Setup {
        automated: true,
        ..plain
    });
    check(Setup {
        bypass: true,
        ..plain
    });
}

#[test]
fn the_tune_of_the_master_sounds_fresh_in_another_project() {
    let master = Setup {
        master: true,
        ..Setup::default()
    };
    check(master);
    check(Setup {
        live: true,
        ..master
    });
    check(Setup {
        automated: true,
        ..master
    });
}
