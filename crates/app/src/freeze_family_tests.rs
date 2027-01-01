//! Eingefrorene Familie (ADR 0043 und 0096): die Hauptspur mit ihren Unterspuren klingt aus einer
//! Datei genau wie live. Verglichen wird der Ausgang hinter dem Master, mit der Oberfläche als
//! Quelle dessen, was eingefroren in den Plan geht.

use std::path::PathBuf;
use std::sync::Arc;

use rustdaw_engine::{ClipAudio, Command, Engine, InsertKind, InsertTarget, command_queue};
use rustdaw_model::{
    AssetId, AutoLane, AutoPoint, AutoTarget, FrozenTrack, LaneId, ParamId, PointCurve, Project,
    Rgb, Slot, Tick, Track, TrackId, TrackKind,
};
use rustdaw_ui::song::freeze::{FrozenTracks, apply};
use rustdaw_ui::song::publish::AssetSource;

use super::{InsertSetting, render_track};
use crate::clip_loader::Source;
use crate::offline::render_aligned;
use crate::plan_build::tests::{add_clip, project};
use crate::plan_build::{AssetTiming, build_plan};

const SR: u32 = 48_000;
/// Die Datei endet hinter dem letzten Sample über 1e-5, was danach ausklingt, fehlt ihr. Durch
/// Fader, Pan und Sends bleibt davon höchstens so viel übrig.
const TOLERANCE: f32 = 2e-5;
const MAIN: TrackId = TrackId(0);
const LOW: TrackId = TrackId(1);
const HIGH: TrackId = TrackId(2);
const BUS: TrackId = TrackId(4);

/// Drei Dateien mit verschiedenen Tönen, je zwei Sekunden.
fn source(asset: AssetId) -> Option<Source> {
    let hz = match asset.0 {
        1 => 220.0,
        2 => 330.0,
        3 => 550.0,
        _ => return None,
    };
    let tone = |hz: f32, i: usize| (i as f32 * hz * std::f32::consts::TAU / SR as f32).sin();
    let frames = 2 * SR as usize;
    Some(Source::Memory(Arc::new(ClipAudio::new(
        (0..frames).map(|i| 0.3 * tone(hz, i)).collect(),
        (0..frames).map(|i| 0.2 * tone(hz * 1.5, i)).collect(),
    ))))
}

fn timings() -> Vec<AssetTiming> {
    (1..=3)
        .map(|id| AssetTiming {
            id: AssetId(id),
            duration_seconds: 2.0,
            nominal_ticks: Tick(2 * 2 * rustdaw_model::PPQ),
        })
        .collect()
}

fn add_track(p: &mut Project, name: &str, kind: TrackKind, parent: Option<TrackId>) {
    let id = p.next_track_id();
    let mut track = Track::new(id, name, Rgb(1, 2, 3), kind);
    track.parent = parent;
    p.tracks.push(track);
}

/// Hauptspur mit zwei Unterspuren, dahinter eine fremde Audio Spur und ein Bus, in den die
/// Hauptspur vor und hinter dem Fader sendet. Kein Clip beginnt bei Tick 0: dort läge die
/// Anti Knack Rampe der Engine eingefroren doppelt an, auch bei einer Spur ohne Unterspuren.
fn song() -> Project {
    let mut p = project(120.0);
    add_track(&mut p, "tief", TrackKind::Audio, Some(MAIN));
    add_track(&mut p, "hoch", TrackKind::Audio, Some(MAIN));
    add_track(&mut p, "fremd", TrackKind::Audio, None);
    add_track(&mut p, "bus", TrackKind::Bus, None);
    add_clip(&mut p, 0, 1, (480, 1_920, 0), -9.0);
    add_clip(&mut p, 1, 2, (960, 1_920, 0), -6.0);
    add_clip(&mut p, 2, 3, (1_440, 3_360, 0), -6.0);
    add_clip(&mut p, 3, 2, (1_920, 1_920, 0), -12.0);
    let main = &mut p.tracks[0];
    main.volume_db = -5.0;
    main.pan = 0.2;
    for (send, (level_db, pre_fader)) in main.sends.iter_mut().zip([(-12.0, true), (-9.0, false)]) {
        send.target = Some(BUS);
        send.level_db = level_db;
        send.pre_fader = pre_fader;
    }
    main.inserts[0] = Slot::built_in("Delay");
    main.inserts[3] = Slot::built_in("Chorus");
    (p.tracks[1].volume_db, p.tracks[1].pan) = (-4.0, -0.6);
    (p.tracks[2].volume_db, p.tracks[2].pan) = (-8.0, 0.5);
    p
}

fn delay_and_chorus() -> Vec<InsertSetting> {
    let insert = |slot, kind, values: &[f32]| InsertSetting {
        slot,
        kind,
        bypass: false,
        values: values.to_vec(),
        plugin: None,
    };
    vec![
        insert(0, InsertKind::Delay, &[120.0, 0.4, 0.4, 0.0, 8_000.0]),
        insert(3, InsertKind::Chorus, &[0.8, 0.5, 12.0, 0.0, 0.5, 1.0, 3.0]),
    ]
}

/// Spielt `project` ab, die Inserts auf der Kette der Hauptspur, und rendert `frames` Frames.
fn play(
    project: &Project,
    assets: &[AssetTiming],
    audio: impl FnMut(AssetId) -> Option<Source>,
    inserts: &[InsertSetting],
    frames: usize,
) -> (Vec<f32>, Vec<f32>) {
    let mut plan = build_plan(1, SR, project, assets, audio);
    plan.tracks[0].inserts = Some(0);
    // Sonst spränge die Wiedergabe am Songende zurück, live früher als eingefroren.
    plan.song_end = Some(8 * u64::from(SR));
    let (mut tx, rx) = command_queue(SR as f32);
    let mut engine = Engine::new(SR as f32, rx, Vec::new());
    tx.set_plan(Box::new(plan)).unwrap();
    let target = InsertTarget::Plan(0);
    for i in inserts {
        tx.send(Command::SetInsertKind {
            target,
            slot: i.slot,
            kind: Some(i.kind),
        })
        .unwrap();
        for (param, value) in i.values.iter().enumerate() {
            tx.send(Command::SetInsertParam {
                target,
                slot: i.slot,
                param: param as u8,
                value: *value,
            })
            .unwrap();
        }
    }
    tx.send(Command::SetMaster(1.0)).unwrap();
    tx.send(Command::Play).unwrap();
    let out = render_aligned(&mut engine, SR, frames);
    (out.left, out.right)
}

fn frozen_entry(p: &Project, frames: usize) -> FrozenTracks {
    let mut frozen = FrozenTracks::new();
    frozen.insert(
        MAIN,
        FrozenTrack {
            path: PathBuf::from("/x/frozen.wav"),
            hash: frozen.hash_of(p, MAIN).unwrap(),
            bpm: 120.0,
            frames: frames as u64,
            sample_rate: SR,
        },
    );
    frozen
}

/// Größte Abweichung und Spitze zwischen live und eingefroren.
fn compare(p: &Project, inserts: &[InsertSetting]) -> (f32, f32) {
    let file =
        render_track(p, MAIN, SR, &timings(), (inserts, None), source, &|_| {}).expect("Render");
    let frames = 4 * SR as usize;
    let live = play(p, &timings(), source, inserts, frames);

    let frozen = frozen_entry(p, file.left.len());
    assert!(frozen.is_frozen(p, MAIN, 120.0), "Datei gilt");
    let mut song = p.clone();
    let mut assets: Vec<AssetSource> = timings()
        .iter()
        .map(|t| AssetSource {
            id: t.id,
            path: PathBuf::from(format!("/x/{}.wav", t.id.0)),
            duration_seconds: t.duration_seconds,
            nominal_ticks: t.nominal_ticks,
        })
        .collect();
    let done = apply(
        &mut song,
        &mut assets,
        &frozen,
        &frozen.frozen_ids(p, 120.0),
    );
    assert_eq!(done, [MAIN]);
    let timing: Vec<AssetTiming> = assets
        .iter()
        .map(|a| AssetTiming {
            id: a.id,
            duration_seconds: a.duration_seconds,
            nominal_ticks: a.nominal_ticks,
        })
        .collect();
    let audio = Arc::new(ClipAudio::new(file.left.clone(), file.right.clone()));
    let file_source = |a: AssetId| source(a).or_else(|| Some(Source::Memory(audio.clone())));
    let cold = play(&song, &timing, file_source, &[], frames);

    let pairs = live.0.iter().zip(&cold.0).chain(live.1.iter().zip(&cold.1));
    let diff = pairs.fold(0.0f32, |d, (a, b)| d.max((a - b).abs()));
    let peak = live
        .0
        .iter()
        .chain(&live.1)
        .fold(0.0f32, |p, s| p.max(s.abs()));
    (diff, peak)
}

fn lane(id: u32, target: AutoTarget, points: &[(u64, f32)]) -> AutoLane {
    let mut lane = AutoLane::new(LaneId(id), target);
    for &(tick, value) in points {
        lane.insert_point(AutoPoint {
            tick: Tick(tick),
            value,
            curve: PointCurve::Linear,
        });
    }
    lane
}

#[test]
fn a_frozen_family_sounds_like_the_live_one() {
    type Change = fn(&mut Project);
    let cases: [(&str, Change); 9] = [
        ("unverändert", |_| {}),
        ("Unterspur stumm", |p| p.tracks[1].mute = true),
        ("Hauptspur stumm", |p| p.tracks[0].mute = true),
        ("Hauptspur Solo", |p| p.tracks[0].solo = true),
        ("fremde Spur Solo", |p| p.tracks[3].solo = true),
        ("Bus Solo", |p| p.tracks[4].solo = true),
        ("Automation", |p| {
            let volume = [(0, 0.3), (3_000, 0.8)];
            p.tracks[0].lanes = vec![
                lane(1, AutoTarget::TrackVolume(MAIN), &volume),
                lane(
                    2,
                    AutoTarget::Insert {
                        track: MAIN,
                        slot: 0,
                        param: ParamId(2),
                    },
                    &[(0, 0.0), (3_000, 1.0)],
                ),
            ];
            p.tracks[1].lanes = vec![lane(3, AutoTarget::TrackVolume(LOW), &volume)];
            p.tracks[2].lanes = vec![
                lane(4, AutoTarget::TrackPan(HIGH), &[(0, 0.1), (3_000, 0.9)]),
                lane(5, AutoTarget::TrackMute(HIGH), &[(0, 0.0), (2_000, 1.0)]),
            ];
        }),
        ("Clip Automation der Unterspur", |p| {
            let volume = lane(6, AutoTarget::TrackVolume(LOW), &[(0, 0.2), (1_900, 0.9)]);
            p.tracks[1].clips[0].lanes = vec![volume];
        }),
        ("nur die Unterspuren haben Clips", |p| {
            p.tracks[0].clips.clear();
        }),
    ];
    for (name, change) in cases {
        let mut p = song();
        change(&mut p);
        let (diff, peak) = compare(&p, &delay_and_chorus());
        assert!(peak > 0.01, "{name}: der Test braucht Signal");
        assert!(diff < TOLERANCE, "{name}: eingefroren weicht um {diff} ab");
    }
}

/// Die Rauschunterdrückung mit Stärke 0 verzögert nur, um 1024 Frames (ADR 0055).
#[test]
fn a_latent_insert_of_a_frozen_family_adds_no_offset() {
    let mut p = song();
    p.tracks[0].inserts = std::array::from_fn(|_| Slot::Empty);
    p.tracks[0].inserts[0] = Slot::built_in("Delay");
    p.tracks[0].inserts[1] = Slot::built_in("Denoise");
    let mut latent = delay_and_chorus();
    latent.truncate(1);
    latent.push(InsertSetting {
        slot: 1,
        kind: InsertKind::Denoise,
        bypass: false,
        values: vec![0.0, 0.0],
        plugin: None,
    });
    let (diff, peak) = compare(&p, &latent);
    assert!(peak > 0.01, "der Test braucht Signal");
    assert!(diff < TOLERANCE, "eingefroren weicht um {diff} ab");
}

/// Solo auf einer Unterspur kann eine Datei der ganzen Familie nicht nachbilden: die Spur läuft
/// solange live.
#[test]
fn a_soloed_layer_is_not_replaced_by_the_file() {
    let mut p = song();
    let frozen = frozen_entry(&p, SR as usize);
    p.tracks[1].solo = true;
    assert!(frozen.frozen_ids(&p, 120.0).is_empty());
    assert!(!frozen.is_frozen(&p, MAIN, 120.0));
    assert_eq!(frozen.hash_of(&p, MAIN), frozen.get(MAIN).map(|f| f.hash));
}

/// Die Automation der Clips für Pegel, Pan, Stumm und Send wirkt hinter der Datei (ADR 0089):
/// die Hauptspur behält sie auf leeren Trägern, allein wie als Familie. Nach dem Auftauen geht
/// wieder das Projekt selbst an die Engine.
///
/// Stumm steht hier ohne Effekte: eine stumme Spur speist die Engine nicht, ihre Effekte hören
/// also nichts, die Datei entstand aber ohne Stumm. Nach dem Aufheben klingen eingefroren Echos
/// der stummen Stelle nach. Das gilt ebenso für Spur Lanes und Spuren ohne Unterspuren.
#[test]
fn the_mixer_automation_of_main_clips_survives_freezing_and_unfreezing() {
    let ramp = [(0, 0.2), (1_900, 0.9)];
    let cases: [(&str, Vec<AutoLane>); 5] = [
        ("Pegel", vec![lane(1, AutoTarget::TrackVolume(MAIN), &ramp)]),
        ("Pan", vec![lane(2, AutoTarget::TrackPan(MAIN), &ramp)]),
        (
            "Stumm",
            vec![lane(
                3,
                AutoTarget::TrackMute(MAIN),
                &[(0, 0.0), (960, 1.0)],
            )],
        ),
        (
            "Send",
            vec![lane(
                4,
                AutoTarget::Send {
                    track: MAIN,
                    slot: 0,
                },
                &ramp,
            )],
        ),
        (
            "mit Effekt Regler",
            vec![
                lane(5, AutoTarget::TrackVolume(MAIN), &ramp),
                lane(
                    6,
                    AutoTarget::Insert {
                        track: MAIN,
                        slot: 0,
                        param: ParamId(2),
                    },
                    &ramp,
                ),
            ],
        ),
    ];
    for family in [false, true] {
        for (name, lanes) in &cases {
            let mut p = song();
            if !family {
                p.tracks.retain(|t| t.parent.is_none());
            }
            let mut inserts = delay_and_chorus();
            if *name == "Stumm" {
                p.tracks[0].inserts = std::array::from_fn(|_| Slot::Empty);
                inserts.clear();
            }
            let heard = |p: &Project| play(p, &timings(), source, &inserts, 4 * SR as usize);
            let without = heard(&p);
            p.tracks[0].clips[0].lanes = lanes.clone();
            assert_ne!(
                heard(&p),
                without,
                "{name}: die Automation muss hörbar sein"
            );

            let (diff, peak) = compare(&p, &inserts);
            assert!(
                peak > 0.01,
                "{name}, Familie {family}: der Test braucht Signal"
            );
            assert!(
                diff < TOLERANCE,
                "{name}, Familie {family}: eingefroren weicht um {diff} ab"
            );

            let mut frozen = frozen_entry(&p, SR as usize);
            frozen.remove(MAIN);
            let mut song = p.clone();
            let mut assets = Vec::new();
            let valid = frozen.frozen_ids(&p, 120.0);
            assert!(apply(&mut song, &mut assets, &frozen, &valid).is_empty());
            assert_eq!(song, p, "{name}: aufgetaut wie vorher");
        }
    }
}
