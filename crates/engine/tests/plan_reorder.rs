//! Planwechsel bei laufender Wiedergabe, die Spuren einfuegen, loeschen oder verschieben: Fader,
//! Sends, Automation, Instrumente, Ketten und der ausblendende alte Plan folgen der Spur.
//!
//! Gemessen wird gegen eine zweite Engine, die zur selben Zeit denselben Plan in der alten
//! Reihenfolge bekommt. Einfuegen und Verschieben aendert nichts am Klang, Loeschen klingt wie
//! "der Inhalt ist weg, die Spur bleibt".

mod switched;

use std::sync::Arc;

use rustdaw_dsp::player_table::player_params;
use rustdaw_dsp::sample_player::Sample;
use rustdaw_engine::{
    AudioRegion, ClipAudio, Command, CommandSender, Engine, InsertKind, InsertTarget, MeterReader,
    NoteEvent, Plan, PlanInstrument, PlanKey, PlanLane, PlanPoint, PlanSend, PlanTarget, PlanTrack,
    TempoTable, demo_engine,
};
use rustdaw_model::PointCurve;

const SR: u32 = 48_000;
/// Die Reihenfolge der Summe aendert hoechstens die letzte Stelle.
const TOL: f32 = 2e-6;
const LONG: usize = 100_000;
const BLOCKS: [usize; 4] = [1, 37, 256, 1000];
/// Kettennummer der eingefuegten leeren Spur.
const EMPTY: usize = 10;

#[derive(Clone, Copy)]
enum Content {
    Nothing,
    /// Sinus mit Pegel und Frequenz.
    Sine(f32, f32),
    /// Eine lange Note auf dem Synth.
    Synth,
    /// Dieselbe Note auf dem Sampler.
    Sampler,
}

/// Eine Spur, `id` ist ihre Kettennummer und bleibt ueber Planwechsel, wie von der app.
#[derive(Clone, Copy)]
struct Spec {
    id: usize,
    gain: f32,
    pan: f32,
    mute: bool,
    solo: bool,
    /// Nummer der Spur, in die sie ausgibt.
    output: Option<usize>,
    /// Sends: Nummer des Ziels, Pegel, vor dem Fader.
    sends: [Option<(usize, f32, bool)>; 2],
    content: Content,
    /// Ohne Regionen und Noten, alles andere bleibt.
    silent: bool,
    /// Nummer der Spur, auf die der Kompressor in ihrem Platz 0 hoert.
    key: Option<usize>,
    volume_db: Option<f32>,
    muted_by_lane: bool,
}

fn spec(id: usize, content: Content) -> Spec {
    Spec {
        id,
        gain: 1.0,
        pan: 0.0,
        mute: false,
        solo: false,
        output: None,
        sends: [None; 2],
        content,
        silent: false,
        key: None,
        volume_db: None,
        muted_by_lane: false,
    }
}

/// Stumme, leise und gewoehnliche Spuren, eine Gruppe, Sends, Lanes, Synth und Sampler.
fn stage(solo: bool) -> Vec<Spec> {
    let sine = |id, level, hz| spec(id, Content::Sine(level, hz));
    let mut s = vec![
        Spec {
            mute: true,
            ..sine(1, 0.3, 220.0)
        },
        Spec {
            gain: 0.05,
            pan: -0.5,
            ..sine(2, 0.4, 331.0)
        },
        Spec {
            volume_db: Some(-6.0),
            solo,
            ..sine(3, 0.1, 90.0)
        },
        Spec {
            gain: 0.8,
            ..sine(4, 0.05, 150.0)
        },
        Spec {
            output: Some(4),
            solo,
            key: Some(12),
            ..sine(5, 0.1, 440.0)
        },
        Spec {
            sends: [Some((7, 0.5, true)), Some((7, 0.25, false))],
            ..sine(6, 0.1, 510.0)
        },
        Spec {
            pan: 0.7,
            ..spec(7, Content::Nothing)
        },
        Spec {
            mute: true,
            ..sine(12, 0.4, 70.0)
        },
        Spec {
            muted_by_lane: true,
            ..sine(8, 0.2, 600.0)
        },
        Spec {
            gain: 0.2,
            pan: -0.3,
            ..spec(9, Content::Synth)
        },
        Spec {
            gain: 0.2,
            pan: 0.4,
            ..spec(11, Content::Sampler)
        },
    ];
    if solo {
        s[3].pan = 0.2;
    }
    s
}

fn region(track: usize, level: f32, hz: f32) -> AudioRegion {
    let samples = (0..LONG)
        .map(|i| level * (std::f32::consts::TAU * hz * i as f32 / SR as f32).sin())
        .collect();
    AudioRegion {
        stream_slot: None,
        fade: Default::default(),
        start_sample: 0,
        len_samples: LONG as u64,
        source_offset_samples: 0,
        gain: 1.0,
        track,
        audio: Arc::new(ClipAudio::mono(samples)),
    }
}

/// Plaene mit denselben Quellen.
struct Sources {
    sample: Arc<Sample>,
}

impl Sources {
    fn new() -> Self {
        let x: Vec<f32> = (0..60_000).map(|i| 0.3 * (i as f32 * 0.03).sin()).collect();
        Self {
            sample: Arc::new(Sample::new(&x, &x, 1.0, x.len())),
        }
    }

    fn plan(&self, id: u32, specs: &[Spec]) -> Box<Plan> {
        let index = |id: usize| specs.iter().position(|s| s.id == id);
        let mut p = Plan::new(id, SR);
        p.tempo = TempoTable::constant(1.0);
        p.samples = vec![None; specs.len()];
        for (i, s) in specs.iter().enumerate() {
            let mut sends = [None; rustdaw_engine::MAX_SENDS];
            for (slot, send) in sends.iter_mut().zip(s.sends) {
                *slot = send.and_then(|(to, level, pre_fader)| {
                    Some(PlanSend {
                        target: index(to)?,
                        level,
                        pre_fader,
                        pan: 0.0,
                    })
                });
            }
            p.tracks.push(PlanTrack {
                gain: s.gain,
                pan: s.pan,
                mute: s.mute,
                solo: s.solo,
                inserts: Some(s.id),
                output: s.output.and_then(index),
                sends,
                instrument: matches!(s.content, Content::Sampler)
                    .then(|| PlanInstrument::Sampler(player_params(&[1.0]))),
                ..PlanTrack::default()
            });
            match s.content {
                _ if s.silent => {}
                Content::Nothing => {}
                Content::Sine(level, hz) => p.regions.push(region(i, level, hz)),
                Content::Synth | Content::Sampler => {
                    for (sample, on) in [(100, true), (90_000, false)] {
                        p.notes.push(NoteEvent {
                            sample,
                            track: i,
                            pitch: 60,
                            velocity: 0.8,
                            on,
                        });
                    }
                }
            }
            if matches!(s.content, Content::Sampler) {
                p.samples[i] = Some(Arc::clone(&self.sample));
            }
            if let Some(source) = s.key.and_then(index) {
                p.keys.push(PlanKey {
                    track: i,
                    slot: 0,
                    source,
                });
            }
            let lane = |target, value| PlanLane {
                // Die Kennung haengt an der Spur, nicht am Index.
                id: 100 * s.id as u32 + u32::from(matches!(target, PlanTarget::TrackMute(_))),
                target,
                points: Box::new([PlanPoint {
                    sample: 0,
                    value,
                    curve: PointCurve::Hold,
                }]),
                scale: None,
            };
            if let Some(db) = s.volume_db {
                p.lanes.push(lane(PlanTarget::TrackVolume(i), db));
            }
            if s.muted_by_lane {
                p.lanes.push(lane(PlanTarget::TrackMute(i), 1.0));
            }
        }
        Box::new(p)
    }
}

struct Rig {
    e: Engine,
    tx: CommandSender,
    meters: MeterReader,
}

/// Engine mit Master 1, spielt `specs` und ist eingeschwungen. `latent` legt eine
/// Rauschunterdrueckung auf den Send Bus.
fn start(sources: &Sources, specs: &[Spec], latent: bool) -> Rig {
    let (mut e, mut tx) = demo_engine(SR as f32);
    tx.send(Command::SetMaster(1.0)).unwrap();
    tx.send(Command::SetInsertKind {
        target: InsertTarget::Plan(5),
        slot: 0,
        kind: Some(InsertKind::Compressor),
    })
    .unwrap();
    // Eine Spur, die geloescht wird, mit einem daempfenden Effekt ohne Gedaechtnis.
    let chain = InsertTarget::Plan(2);
    tx.install(chain, 0, switched::switched()).unwrap();
    for (param, value) in [(switched::LIVE, 1.0), (switched::LEVEL, 4.0)] {
        tx.send(Command::SetInsertParam {
            target: chain,
            slot: 0,
            param,
            value,
        })
        .unwrap();
    }
    if latent {
        let target = InsertTarget::Plan(7);
        tx.send(Command::SetInsertKind {
            target,
            slot: 0,
            kind: Some(InsertKind::Denoise),
        })
        .unwrap();
        tx.send(Command::SetInsertParam {
            target,
            slot: 0,
            param: 0,
            value: 0.0,
        })
        .unwrap();
    }
    tx.set_plan(sources.plan(1, specs)).unwrap();
    tx.send(Command::Play).unwrap();
    e.prepare();
    let meters = e.meters();
    render(&mut e, 4_096, 256);
    Rig { e, tx, meters }
}

fn render(e: &mut Engine, frames: usize, block: usize) -> Vec<[f32; 2]> {
    let mut out = vec![0.0f32; 2 * frames];
    for b in out.chunks_mut(2 * block) {
        e.render(b);
    }
    out.as_chunks::<2>().0.to_vec()
}

/// Wechselt beide Engines, `reference` auf `old`, `moved` auf `new`, und vergleicht Ausgang und
/// Spitze jeder Spur, die in beiden ist.
#[allow(clippy::too_many_arguments)]
fn swap(
    sources: &Sources,
    (reference, old): (&mut Rig, &[Spec]),
    (moved, new): (&mut Rig, &[Spec]),
    id: u32,
    frames: usize,
    block: usize,
    what: &str,
) {
    // Alle Spitzen abholen, auch hinter einem kuerzeren neuen Plan: sie wandern mit.
    for rig in [&reference, &moved] {
        for i in 0..old.len().max(new.len()) {
            rig.meters.take_plan_track(i);
        }
    }
    reference.tx.set_plan(sources.plan(id, old)).unwrap();
    moved.tx.set_plan(sources.plan(id, new)).unwrap();
    let want = render(&mut reference.e, frames, block);
    let got = render(&mut moved.e, frames, block);
    for (i, (g, w)) in got.iter().zip(&want).enumerate() {
        assert!(
            (g[0] - w[0]).abs() <= TOL && (g[1] - w[1]).abs() <= TOL,
            "{what}, Frame {i}: {g:?} statt {w:?}"
        );
    }
    for (k, spec) in new.iter().enumerate() {
        let Some(j) = old.iter().position(|s| s.id == spec.id) else {
            continue;
        };
        let got = moved.meters.take_plan_track(k).unwrap();
        let want = reference.meters.take_plan_track(j).unwrap();
        assert!(
            (got.peak_l - want.peak_l).abs() <= TOL && (got.peak_r - want.peak_r).abs() <= TOL,
            "{what}, Meter der Spur {}: {got:?} statt {want:?}",
            spec.id
        );
    }
}

/// Die Reihenfolgen, die ein Schritt aus `base` macht.
fn reorderings(base: &[Spec]) -> Vec<(String, Vec<Spec>)> {
    let mut out = Vec::new();
    for at in 0..=base.len() {
        let mut s = base.to_vec();
        s.insert(at, spec(EMPTY, Content::Nothing));
        out.push((format!("leere Spur an {at}"), s));
    }
    for k in 0..base.len() {
        for (to, name) in [(0, "nach vorn"), (base.len() - 1, "nach hinten")] {
            let mut s = base.to_vec();
            let t = s.remove(k);
            s.insert(to, t);
            out.push((format!("Spur {} {name}", base[k].id), s));
        }
    }
    let mut reversed = base.to_vec();
    reversed.reverse();
    out.push(("umgekehrt".into(), reversed));
    out
}

#[test]
fn inserting_and_moving_tracks_changes_nothing() {
    let sources = Sources::new();
    for solo in [false, true] {
        for latent in [false, true] {
            let base = stage(solo);
            for (k, (name, new)) in reorderings(&base).into_iter().enumerate() {
                let block = BLOCKS[k % BLOCKS.len()];
                let what = format!("{name}, Solo {solo}, Latenz {latent}, Block {block}");
                let mut a = start(&sources, &base, latent);
                let mut b = start(&sources, &base, latent);
                swap(
                    &sources,
                    (&mut a, &base),
                    (&mut b, &new),
                    2,
                    2_048,
                    block,
                    &what,
                );
                // Und wieder zurueck.
                swap(
                    &sources,
                    (&mut a, &base),
                    (&mut b, &base),
                    3,
                    1_024,
                    block,
                    &what,
                );
            }
        }
    }
}

#[test]
fn deleting_a_track_sounds_like_deleting_its_content() {
    let sources = Sources::new();
    for solo in [false, true] {
        for latent in [false, true] {
            let base = stage(solo);
            // Stumm, leise, mit Lane, Sendequelle, stumm durch Lane, Synth, Sampler. Solo Spuren
            // nicht, ohne sie kommen die anderen zurueck.
            for id in [1, 2, 3, 6, 8, 9, 11] {
                if solo && id == 3 {
                    continue;
                }
                for block in BLOCKS {
                    let what = format!("ohne {id}, Solo {solo}, Latenz {latent}, Block {block}");
                    let mut silenced = base.clone();
                    for s in silenced.iter_mut().filter(|s| s.id == id) {
                        s.silent = true;
                    }
                    let without: Vec<_> = base.iter().filter(|s| s.id != id).copied().collect();
                    let mut a = start(&sources, &base, latent);
                    let mut b = start(&sources, &base, latent);
                    swap(
                        &sources,
                        (&mut a, &silenced),
                        (&mut b, &without),
                        2,
                        2_048,
                        block,
                        &what,
                    );
                    // Danach eine leere Spur vorn: nichts taucht wieder auf.
                    let mut wider = without.clone();
                    wider.insert(0, spec(EMPTY, Content::Nothing));
                    swap(
                        &sources,
                        (&mut a, &silenced),
                        (&mut b, &wider),
                        3,
                        1_024,
                        block,
                        &what,
                    );
                }
            }
        }
    }
}

#[test]
fn two_swaps_within_one_fade_keep_the_old_plan_on_its_tracks() {
    let sources = Sources::new();
    let base = stage(false);
    let mut shifted = base.clone();
    shifted.insert(0, spec(EMPTY, Content::Nothing));
    let mut reversed = base.clone();
    reversed.reverse();
    for gap in [1, 10, 40] {
        let mut a = start(&sources, &base, false);
        let mut b = start(&sources, &base, false);
        let what = format!("Abstand {gap}");
        swap(
            &sources,
            (&mut a, &base),
            (&mut b, &shifted),
            2,
            gap,
            1,
            &what,
        );
        swap(
            &sources,
            (&mut a, &base),
            (&mut b, &reversed),
            3,
            2_048,
            1,
            &what,
        );
    }
}

// Ketten geloeschter Spuren.

/// Spur 1 links mit DC 0.4 hinter einem Effekt, der auf 0.04 daempft, Spur 2 rechts mit 0.1.
fn attenuated(sources: &Sources, id: u32, ids: &[usize]) -> Box<Plan> {
    let specs: Vec<_> = ids
        .iter()
        .map(|&id| Spec {
            pan: if id == 1 { -1.0 } else { 1.0 },
            ..spec(id, Content::Nothing)
        })
        .collect();
    let mut p = sources.plan(id, &specs);
    for (i, &id) in ids.iter().enumerate() {
        let level = if id == 1 { 0.4 } else { 0.1 };
        p.regions.push(AudioRegion {
            audio: Arc::new(ClipAudio::mono(vec![level; LONG])),
            ..region(i, 0.0, 1.0)
        });
    }
    p
}

#[test]
fn a_deleted_track_leaves_through_its_own_chain() {
    let sources = Sources::new();
    for order in [[1, 2], [2, 1]] {
        for live in [true, false] {
            // Die app leert die Kette der geloeschten Spur gleich nach dem Plan.
            for cleared in [false, true] {
                for block in BLOCKS {
                    let what = format!(
                        "Reihenfolge {order:?}, ohne Latenz {live}, geleert {cleared}, \
                         Block {block}"
                    );
                    let (mut e, mut tx) = demo_engine(SR as f32);
                    tx.send(Command::SetMaster(1.0)).unwrap();
                    let chain = InsertTarget::Plan(1);
                    tx.install(chain, 0, switched::switched()).unwrap();
                    for (param, value) in [
                        (switched::LIVE, f32::from(u8::from(live))),
                        (switched::LEVEL, if live { 10.0 } else { 0.1 }),
                    ] {
                        tx.send(Command::SetInsertParam {
                            target: chain,
                            slot: 0,
                            param,
                            value,
                        })
                        .unwrap();
                    }
                    tx.set_plan(attenuated(&sources, 1, &order)).unwrap();
                    tx.send(Command::Play).unwrap();
                    e.prepare();
                    let settled = render(&mut e, 8_192, 256);
                    let before = settled[settled.len() - 1];
                    assert!((before[0] - 0.04).abs() < 1e-4, "{what}: {before:?}");
                    tx.set_plan(attenuated(&sources, 2, &[2])).unwrap();
                    if cleared {
                        tx.send(Command::SetInsertKind {
                            target: chain,
                            slot: 0,
                            kind: None,
                        })
                        .unwrap();
                    }
                    let out = render(&mut e, 4_096, block);
                    let mut last = before[0];
                    for (i, f) in out.iter().enumerate() {
                        assert!(
                            f[0] <= before[0] + 1e-5 && f[1] <= before[1] + 1e-5,
                            "{what}, Frame {i}: {f:?} ueber {before:?}"
                        );
                        assert!(
                            (f[0] - last).abs() <= 0.04 / 24.0,
                            "{what}, Frame {i}: Sprung von {last} auf {}",
                            f[0]
                        );
                        assert!((f[1] - before[1]).abs() <= 1e-5, "{what}, Frame {i}: {f:?}");
                        last = f[0];
                    }
                    assert!(last.abs() <= 1e-6, "{what}: {last}");
                }
            }
        }
    }
}

// Gelöschte Spuren mit verzögertem Eigeninhalt.

#[test]
fn a_deleted_track_plays_out_what_waits_before_its_chain() {
    // Spur 1 (DC 0.1 links) hoert mit ihrem Kompressor auf die stumme Spur 3, deren Effekt 2048
    // Frames verzoegert: so lange wartet der Inhalt von Spur 1 vor ihrer Kette.
    const LATE: usize = 2_048;
    let sources = Sources::new();
    let build = |id: u32, ids: &[usize]| {
        let specs: Vec<_> = ids
            .iter()
            .map(|&id| Spec {
                pan: if id == 1 { -1.0 } else { 1.0 },
                mute: id == 3,
                key: (id == 1).then_some(3),
                ..spec(id, Content::Nothing)
            })
            .collect();
        let mut p = sources.plan(id, &specs);
        // Auch die stumme Quelle hat eine Region (Nullen), ohne Inhalt spielte das Testmuster.
        for (i, &id) in ids.iter().enumerate() {
            let level = match id {
                1 => 0.1,
                2 => 0.2,
                _ => 0.0,
            };
            p.regions.push(AudioRegion {
                audio: Arc::new(ClipAudio::mono(vec![level; LONG])),
                ..region(i, 0.0, 1.0)
            });
        }
        p
    };
    for (before_ids, after_ids) in [
        (&[1, 3][..], &[3][..]),
        (&[3, 1], &[3]),
        (&[1, 2, 3], &[2, 3]),
        (&[2, 3, 1], &[2, 3]),
    ] {
        for block in [1usize, 37, 256, 1000] {
            let what = format!("{before_ids:?}, Block {block}");
            let (mut e, mut tx) = demo_engine(SR as f32);
            tx.send(Command::SetMaster(1.0)).unwrap();
            tx.send(Command::SetInsertKind {
                target: InsertTarget::Plan(1),
                slot: 0,
                kind: Some(InsertKind::Compressor),
            })
            .unwrap();
            tx.install(InsertTarget::Plan(3), 0, switched::delay(LATE))
                .unwrap();
            tx.set_plan(build(1, before_ids)).unwrap();
            tx.send(Command::Play).unwrap();
            e.prepare();
            let settled = render(&mut e, 12_000, 256);
            let mut last = settled[settled.len() - 1];
            assert!((last[0] - 0.1).abs() < 1e-4, "{what}: {last:?}");
            let right = last[1];
            tx.set_plan(build(2, after_ids)).unwrap();
            let out = render(&mut e, 2 * LATE, block);
            for (i, f) in out.iter().enumerate() {
                assert!(
                    (f[0] - last[0]).abs() <= 0.1 / 40.0,
                    "{what}, Frame {i}: Sprung von {} auf {}",
                    last[0],
                    f[0]
                );
                assert!((f[1] - right).abs() <= 1e-5, "{what}, Frame {i}: {f:?}");
                // Was vor der Kette wartete, klingt noch.
                if i < LATE {
                    assert!(f[0] > 0.099, "{what}, Frame {i}: {}", f[0]);
                }
                last = *f;
            }
            assert!(last[0].abs() <= 1e-6, "{what}: {last:?}");
        }
    }
}

#[test]
fn the_rms_of_a_meter_follows_its_track() {
    let sources = Sources::new();
    let sine = |id, level| spec(id, Content::Sine(level, 220.0));
    // Nicht die Spuren 2 und 5, ihre Ketten aendern den Pegel.
    let base = [sine(1, 0.8), sine(3, 0.2), sine(4, 0.05)];
    let new = spec(EMPTY, Content::Nothing);
    let cases: [(&str, &[Spec]); 4] = [
        ("verschoben", &[base[2], base[0], base[1]]),
        ("vorn geloescht", &[base[1], base[2]]),
        ("vorn eingefuegt", &[new, base[0], base[1], base[2]]),
        // Loeschen und Einfuegen zugleich: die neue Spur erbt nichts.
        ("ersetzt", &[new, base[1], base[2]]),
    ];
    for (what, after) in cases {
        let mut rig = start(&sources, &base, false);
        render(&mut rig.e, 60_000, 256);
        let rms: Vec<f32> = (0..base.len())
            .map(|i| rig.meters.plan_track(i).unwrap().rms_l)
            .collect();
        assert!(rms[0] > 2.0 * rms[1] && rms[1] > 2.0 * rms[2], "{rms:?}");
        for i in 0..base.len() {
            rig.meters.take_plan_track(i);
        }
        rig.tx.set_plan(sources.plan(2, after)).unwrap();
        render(&mut rig.e, 64, 64);
        for (k, spec) in after.iter().enumerate() {
            let got = rig.meters.plan_track(k).unwrap();
            let want = base
                .iter()
                .position(|s| s.id == spec.id)
                .map_or(0.0, |j| rms[j]);
            assert!(
                (got.rms_l - want).abs() <= 0.02 * want + 1e-6,
                "{what}, Spur {}: {} statt {want}",
                spec.id,
                got.rms_l
            );
            if want == 0.0 {
                assert_eq!((got.peak_l, got.clipped), (0.0, false), "{what}");
            }
        }
    }
}
