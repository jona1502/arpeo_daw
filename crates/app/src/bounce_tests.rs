//! Offline Vergleich: was [`render_span`] schreibt, klingt wie die Spur vorher.

use std::sync::Arc;

use rustdaw_engine::{ClipAudio, Command, Engine, InsertKind, InsertTarget, Plan, command_queue};
use rustdaw_io::AudioBuffer;
use rustdaw_model::{
    AssetId, ClipContent, FadeCurve, Fades, PPQ, Project, Rgb, Tick, Track, TrackId, TrackKind,
};

use super::*;
use crate::clip_loader::Source;
use crate::freeze::InsertSetting;
use crate::offline::render_aligned;
use crate::plan_build::tests::{add_clip, add_midi_clip, project};
use crate::plan_build::{AssetTiming, build_plan};

const SR: u32 = 48_000;
/// Hörbare Schwelle des Vergleichs, etwa -100 dBFS.
const SILENT: f32 = 1e-5;

fn material() -> Arc<ClipAudio> {
    let frames = 2 * SR as usize;
    let tone = |hz: f32, i: usize| (i as f32 * hz * std::f32::consts::TAU / SR as f32).sin();
    Arc::new(ClipAudio::new(
        (0..frames).map(|i| 0.6 * tone(220.0, i)).collect(),
        (0..frames).map(|i| 0.4 * tone(331.0, i)).collect(),
    ))
}

fn timing() -> Vec<AssetTiming> {
    vec![AssetTiming {
        id: AssetId(1),
        duration_seconds: 2.0,
        nominal_ticks: Tick(4 * PPQ),
    }]
}

fn source(asset: AssetId) -> Option<Source> {
    (asset == AssetId(1)).then(|| Source::Memory(material()))
}

fn set_fades(p: &mut Project, clip: usize, fade_in: u64, fade_out: u64) {
    let ClipContent::Audio { fades, .. } = &mut p.tracks[0].clips[clip].content else {
        panic!("Audio Clip erwartet");
    };
    *fades = Fades {
        fade_in: Tick(fade_in),
        fade_out: Tick(fade_out),
        curve_in: FadeCurve::EqualPower,
        curve_out: FadeCurve::EqualPower,
    };
}

/// Zwei überlappende Clips mit Gain und Blenden, eine Lücke, ein dritter Clip. Der erste
/// beginnt mitten im Takt (Tick 1234), damit die Ausrichtung zählt.
fn song() -> Project {
    let mut p = project(120.0);
    add_clip(&mut p, 0, 1, (1_234, 1_920, 0), -3.0);
    add_clip(&mut p, 0, 1, (2_674, 1_200, 480), -6.0);
    add_clip(&mut p, 0, 1, (4_800, 960, 960), 0.0);
    set_fades(&mut p, 0, 120, 480);
    set_fades(&mut p, 1, 480, 100);
    p.tracks[0].volume_db = -6.0;
    p.tracks[0].pan = 0.25;
    p
}

fn delay() -> Vec<InsertSetting> {
    vec![InsertSetting {
        slot: 0,
        kind: InsertKind::Delay,
        bypass: false,
        // Zeit 120 ms, Rückkopplung 0.5, Mischung 0.4, kein Ping Pong, Dämpfung 8 kHz
        values: vec![120.0, 0.5, 0.4, 0.0, 8_000.0],
        plugin: None,
    }]
}

/// Verzögert nur, um 1024 Frames (ADR 0055).
fn latent() -> Vec<InsertSetting> {
    vec![InsertSetting {
        slot: 0,
        kind: InsertKind::Denoise,
        bypass: false,
        values: vec![0.0, 0.0],
        plugin: None,
    }]
}

fn play_live(mut plan: Plan, ins: &[InsertSetting], frames: usize) -> AudioBuffer {
    if !ins.is_empty() {
        plan.tracks[0].inserts = Some(0);
    }
    let (mut tx, rx) = command_queue(SR as f32);
    let mut engine = Engine::new(SR as f32, rx, Vec::new());
    tx.set_plan(Box::new(plan)).unwrap();
    for i in ins {
        let target = InsertTarget::Plan(0);
        let kind = Some(i.kind);
        tx.send(Command::SetInsertKind {
            target,
            slot: i.slot,
            kind,
        })
        .unwrap();
        for (param, &value) in i.values.iter().enumerate() {
            tx.send(Command::SetInsertParam {
                target,
                slot: i.slot,
                param: param as u8,
                value,
            })
            .unwrap();
        }
    }
    tx.send(Command::SetMaster(1.0)).unwrap();
    tx.send(Command::Play).unwrap();
    render_aligned(&mut engine, SR, frames)
}

fn bounce(p: &Project, ins: &[InsertSetting], from: Tick, tail: bool) -> AudioBuffer {
    render_span(
        p,
        TrackId(0),
        SR,
        &timing(),
        (ins, None),
        source,
        (from, tail),
        &|_| true,
    )
    .expect("Render")
}

/// Das Projekt, wie es nach dem Rendern aussieht: nur die Datei ab `from`, Fader und Pan wie
/// vorher.
fn replaced(p: &Project, file: &AudioBuffer, from: Tick, ins: &[InsertSetting]) -> Vec<f32> {
    let mut q = p.clone();
    q.tracks[0].clips.clear();
    let seconds = file.left.len() as f64 / f64::from(SR);
    let ticks = Tick((seconds * 2.0 * PPQ as f64).ceil() as u64);
    add_clip(&mut q, 0, 99, (from.0, ticks.0, 0), 0.0);
    let audio = Arc::new(ClipAudio::new(file.left.clone(), file.right.clone()));
    let timing = [AssetTiming {
        id: AssetId(99),
        duration_seconds: seconds,
        nominal_ticks: ticks,
    }];
    let plan = build_plan(2, SR, &q, &timing, |a| {
        (a == AssetId(99)).then(|| Source::Memory(audio.clone()))
    });
    let out = play_live(plan, ins, FRAMES);
    [out.left, out.right].concat()
}

/// Das Songende liegt bei Tick 5760 (3 s), davor wird verglichen.
const FRAMES: usize = 3 * SR as usize;

fn live(p: &Project, ins: &[InsertSetting]) -> Vec<f32> {
    let out = play_live(build_plan(1, SR, p, &timing(), source), ins, FRAMES);
    [out.left, out.right].concat()
}

fn max_diff(a: &[f32], b: &[f32]) -> f32 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0, f32::max)
}

fn peak(a: &[f32]) -> f32 {
    a.iter().fold(0.0, |p, s| p.max(s.abs()))
}

fn samples(tick: u64) -> usize {
    // 120 BPM: 960 Ticks sind eine halbe Sekunde.
    (tick * u64::from(SR) / (2 * PPQ)) as usize
}

#[test]
fn a_dry_render_sounds_like_the_clips_with_gain_fades_and_crossfade() {
    let p = song();
    let from = Tick(1_234);
    let file = bounce(&p, &[], from, false);
    assert_eq!(
        file.left.len(),
        samples(5_760) - samples(1_234),
        "genau von Beginn des ersten bis Ende des letzten Clips"
    );
    let before = live(&p, &[]);
    assert!(peak(&before) > 0.05, "der Test braucht Signal");
    let diff = max_diff(&before, &replaced(&p, &file, from, &[]));
    assert!(diff < SILENT, "trocken gerendert weicht um {diff} ab");
}

#[test]
fn a_render_with_effects_sounds_the_same_through_fader_and_pan() {
    let p = song();
    let from = Tick(1_234);
    let file = bounce(&p, &delay(), from, true);
    let before = live(&p, &delay());
    let diff = max_diff(&before, &replaced(&p, &file, from, &[]));
    assert!(diff < SILENT, "mit Effekten gerendert weicht um {diff} ab");
}

#[test]
fn the_tail_of_the_delay_is_kept_beyond_the_last_clip() {
    let p = song();
    let from = Tick(1_234);
    let file = bounce(&p, &delay(), from, true);
    let clips = samples(5_760) - samples(1_234);
    assert!(
        file.left.len() > clips + SR as usize / 4,
        "kein Ausklang: {} Frames",
        file.left.len()
    );
    assert!(peak(&file.left[clips..]) > 1e-3);
}

#[test]
fn a_latent_effect_is_compensated() {
    let p = song();
    let from = Tick(1_234);
    let plain = bounce(&p, &[], from, false);
    let late = bounce(&p, &latent(), from, false);
    assert_eq!(plain.left.len(), late.left.len());
    let diff = max_diff(&plain.left, &late.left).max(max_diff(&plain.right, &late.right));
    assert!(
        diff < SILENT,
        "Latenz nicht ausgeglichen, Abweichung {diff}"
    );
}

#[test]
fn midi_notes_render_through_the_instrument_at_their_place() {
    let mut p = project(120.0);
    p.tracks[0].kind = rustdaw_model::TrackKind::Midi;
    add_midi_clip(&mut p, 0, (1_234, 1_920, 0), &[(0, 960, 64, 100)]);
    let from = Tick(1_234);
    let file = bounce(&p, &[], from, true);
    assert!(peak(&file.left) > 0.01, "der Synth klingt");
    let before = live(&p, &[]);
    let after = {
        let mut q = p.clone();
        q.tracks[0].kind = rustdaw_model::TrackKind::Audio;
        replaced(&q, &file, from, &[])
    };
    // Die Datei beginnt am Beginn des Clips, vorher ist Stille.
    let diff = max_diff(&before, &after);
    assert!(diff < SILENT, "Synth gerendert weicht um {diff} ab");
}

#[test]
fn cancelling_returns_no_audio() {
    let p = song();
    let result = render_span(
        &p,
        TrackId(0),
        SR,
        &timing(),
        (&[], None),
        source,
        (Tick(1_234), true),
        &|_| false,
    );
    assert_eq!(result.map(|_| ()), Err(CANCELLED.to_owned()));
}

/// Die Anbindung an die Oberfläche: Dateien, Abbruch und Verwerfen.
#[cfg(feature = "gui")]
mod port {
    use std::path::{Path, PathBuf};

    use rustdaw_io::{WavFormat, write_wav};
    use rustdaw_model::Tick;
    use rustdaw_ui::song::freeze::{BounceRequest, FreezeProgress, FreezeRequest, TrackFreezer};
    use rustdaw_ui::song::publish::AssetSource;

    use super::*;
    use crate::freeze::FileFreezer;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("arpeo-bounce-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn request(dir: &Path) -> BounceRequest {
        let wav = dir.join("quelle.wav");
        let buffer = AudioBuffer {
            sample_rate: SR,
            left: vec![0.25; 2 * SR as usize],
            right: vec![0.25; 2 * SR as usize],
        };
        write_wav(&wav, &buffer, WavFormat::Float32).unwrap();
        BounceRequest {
            render: FreezeRequest {
                project: Arc::new(song()),
                assets: vec![AssetSource {
                    id: AssetId(1),
                    path: wav,
                    duration_seconds: 2.0,
                    nominal_ticks: Tick(4 * PPQ),
                }],
                track: TrackId(0),
                params: Vec::new(),
                file_name: "gerendert.wav".into(),
            },
            from: Tick(1_234),
            tail: false,
        }
    }

    fn files(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .map(|d| {
                d.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }

    #[test]
    fn writes_a_file_never_over_an_existing_one_and_discards_it() {
        let dir = temp("write");
        let out = dir.join("out");
        let freezer = FileFreezer::new(out.clone());
        let request = request(&dir);
        let first = freezer.bounce(&request, &FreezeProgress::new()).unwrap();
        let second = freezer.bounce(&request, &FreezeProgress::new()).unwrap();
        assert_ne!(first.path, second.path);
        assert_eq!(files(&out).len(), 2);
        freezer.discard(&second.path);
        assert_eq!(files(&out), ["gerendert.wav"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_cancelled_render_leaves_no_file() {
        let dir = temp("cancel");
        let out = dir.join("out");
        let freezer = FileFreezer::new(out.clone());
        let progress = FreezeProgress::new();
        progress.cancel();
        let result = freezer.bounce(&request(&dir), &progress);
        assert_eq!(result.map(|_| ()), Err(CANCELLED.to_owned()));
        assert_eq!(files(&out), Vec::<String>::new());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Die Familie (ADR 0096): [`song`] mit dem dritten Clip auf einer Unterspur.
fn family() -> Project {
    let mut p = song();
    let clip = p.tracks[0].clips.pop();
    let id = p.next_track_id();
    let mut layer = Track::new(id, "lage", Rgb(1, 2, 3), TrackKind::Audio);
    layer.parent = Some(TrackId(0));
    layer.clips.extend(clip);
    p.tracks.push(layer);
    p
}

#[test]
fn bouncing_a_main_track_renders_the_whole_family_through_its_inserts() {
    let from = Tick(1_234);
    let file = bounce(&family(), &delay(), from, true);
    // Bei 0 dB und Mitte klingt die Lage wie der Clip auf der Spur.
    assert!(file == bounce(&song(), &delay(), from, true));
    let mut main = family();
    main.tracks.truncate(1);
    let diff = max_diff(
        &live(&family(), &delay()),
        &replaced(&main, &file, from, &[]),
    );
    assert!(diff < SILENT, "die neue Spur weicht um {diff} ab");
}

#[test]
fn a_family_render_takes_volume_and_mute_of_the_layers_but_no_solo() {
    let from = Tick(1_234);
    let mut quiet = song();
    if let ClipContent::Audio { gain_db, .. } = &mut quiet.tracks[0].clips[2].content {
        *gain_db = -6.0;
    }
    let mut p = family();
    p.tracks[1].volume_db = -6.0;
    p.tracks[1].solo = true;
    let diff = |a: &AudioBuffer, b: &AudioBuffer| max_diff(&a.left, &b.left);
    assert!(
        diff(
            &bounce(&p, &[], from, false),
            &bounce(&quiet, &[], from, false)
        ) < SILENT
    );
    p.tracks[1].mute = true;
    let file = bounce(&p, &[], from, false);
    assert!(peak(&file.left[samples(4_800 - 1_234)..]) == 0.0);
    assert!(peak(&file.left) > 0.05);
}

#[test]
fn a_layer_renders_alone_and_before_its_fader() {
    let mut p = family();
    p.tracks[1].volume_db = -6.0;
    let layer = render_span(
        &p,
        p.tracks[1].id,
        SR,
        &timing(),
        (&[], None),
        source,
        (Tick(4_800), false),
        &|_| true,
    )
    .expect("Render");
    let mut only = song();
    only.tracks[0].clips.drain(..2);
    assert!(layer == bounce(&only, &[], Tick(4_800), false));
}
