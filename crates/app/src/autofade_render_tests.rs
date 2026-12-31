//! Offline Render der automatischen Überblendung: sie knackst nicht und hält den Pegel.

use std::sync::Arc;

use rustdaw_engine::{ClipAudio, Command, demo_engine};
use rustdaw_model::{ClipContent, PPQ, Project, Tick};
use rustdaw_ui::history::Edit;
use rustdaw_ui::timeline::autofade::with_autofade;
use rustdaw_ui::timeline::edit::{ClipEditKind, ClipPlacement, ReplaceClipEdit};

use crate::clip_loader::Source;
use crate::offline::render_aligned;
use crate::plan_build::build_plan;
use crate::plan_build::tests::{add_clip, project};

const SR: u32 = 48_000;
/// Frames eines Viertels bei 120 BPM.
const BEAT: usize = 24_000;

fn sine(hz: f64, frames: usize) -> Arc<ClipAudio> {
    let samples: Vec<f32> = (0..frames)
        .map(|i| (0.25 * (std::f64::consts::TAU * hz * i as f64 / f64::from(SR)).sin()) as f32)
        .collect();
    Arc::new(ClipAudio::mono(samples))
}

fn render(song: &Project, sources: &[Arc<ClipAudio>]) -> Vec<f32> {
    let plan = build_plan(1, SR, song, &[], |id| {
        sources.get(id.0 as usize).cloned().map(Source::Memory)
    });
    let (mut engine, mut tx) = demo_engine(SR as f32);
    tx.send(Command::SetMaster(1.0)).unwrap();
    tx.set_plan(Box::new(plan)).unwrap();
    tx.send(Command::Play).unwrap();
    render_aligned(&mut engine, SR, 12 * BEAT).left
}

/// Legt den rechten Clip mit neuem Beginn, Länge und Offset ab, mit
/// Automatik, wie die Zeitleiste.
fn place_second(song: &mut Project, start: u64, length: u64, offset: u64) {
    let track = song.tracks[0].id;
    let clip = song.tracks[0].clips[1].clone();
    let before = ClipPlacement {
        track,
        index: 1,
        clip,
    };
    let mut after = before.clone();
    after.clip.start = Tick(start);
    after.clip.length = Tick(length);
    after.clip.offset = Tick(offset);
    let edit = ReplaceClipEdit {
        kind: ClipEditKind::Resize,
        before: Some(before),
        after: Some(after),
        also: None,
    };
    with_autofade(song, edit).apply_project(song);
}

fn fades_set(song: &Project) -> bool {
    song.tracks[0].clips.iter().all(|c| {
        matches!(&c.content, ClipContent::Audio { fades, .. }
            if fades.fade_in.0 + fades.fade_out.0 > 0)
    })
}

/// Größter Sprung zwischen zwei Samples.
fn max_step(x: &[f32]) -> f32 {
    x.windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0.0, f32::max)
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
}

#[test]
fn two_parts_of_one_file_crossfade_back_into_the_unbroken_signal() {
    let beat = PPQ;
    let source = vec![sine(440.0, 10 * BEAT)];
    let mut whole = project(120.0);
    add_clip(&mut whole, 0, 0, (beat, 8 * beat, 0), 0.0);
    let want = render(&whole, &source);

    let mut cut = project(120.0);
    add_clip(&mut cut, 0, 0, (beat, 4 * beat, 0), 0.0);
    add_clip(&mut cut, 0, 0, (5 * beat, 4 * beat, 4 * beat), 0.0);
    // Rechten Teil ein Viertel nach vorn ziehen: Überlapp am selben Schnitt.
    place_second(&mut cut, 4 * beat, 5 * beat, 3 * beat);
    assert!(fades_set(&cut));
    let got = render(&cut, &source);
    for i in 2 * BEAT..9 * BEAT {
        assert!(
            (got[i] - want[i]).abs() < 2e-3,
            "Sample {i}: {} statt {}",
            got[i],
            want[i]
        );
    }
}

#[test]
fn different_material_keeps_the_level_without_clicks() {
    let beat = PPQ;
    let sources = vec![sine(440.0, 8 * BEAT), sine(613.0, 8 * BEAT)];
    let mut song = project(120.0);
    add_clip(&mut song, 0, 0, (beat, 6 * beat, 0), 0.0);
    add_clip(&mut song, 0, 1, (9 * beat, 6 * beat, 0), 0.0);
    place_second(&mut song, 3 * beat, 6 * beat, 0);
    assert!(fades_set(&song));
    let out = render(&song, &sources);

    // Überlapp von Viertel 3 bis 7, Vergleichspegel davor.
    let level = rms(&out[2 * BEAT..3 * BEAT]);
    assert!(level > 0.05, "kein Signal: {level}");
    for (i, window) in out[3 * BEAT..7 * BEAT].chunks(BEAT / 4).enumerate() {
        let ratio = rms(window) / level;
        assert!((0.9..=1.1).contains(&ratio), "Fenster {i}: {ratio}");
    }
    // Kein Knacks: kein Sprung steiler als die Summe beider Sinus.
    let alone = max_step(&out[2 * BEAT..3 * BEAT]);
    let step = max_step(&out[2 * BEAT..8 * BEAT]);
    assert!(step < alone * 2.6, "Sprung {step} gegen {alone}");
}
