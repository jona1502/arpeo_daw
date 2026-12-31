//! Offline Render Tests fuer Clip Blenden (ROADMAP M3, ADR 0010 Nachtrag Blenden).
//!
//! Die Quelle ist Gleichspannung, der Pegel jedes Frames ist direkt ablesbar. Die Tempo Tabelle
//! ist `constant(1.0)`, ein Tick ist ein Sample. Der Ausgang liegt um die Latenz des Begrenzers
//! hinter dem Signal.

use rustdaw_engine::{
    AudioRegion, ClipAudio, Command, Engine, FadeShape, PLAN_FADE_FRAMES, Plan, PlanTrack,
    RegionFade, TempoTable, demo_engine,
};
use rustdaw_model::FadeCurve;
use std::sync::Arc;

const SR: u32 = 48_000;
const LEVEL: f32 = 0.4;
/// Beginn des Bereichs, hinter dem Einschwingen des Plan Tauschs.
const START: u64 = 20_000;
const LEN: u64 = 10_000;
const TOL: f32 = 1e-3;

fn plan(fade: RegionFade) -> Box<Plan> {
    let mut p = Plan::new(1, SR);
    p.tempo = TempoTable::constant(1.0);
    // Pan ganz links: der linke Kanal traegt den Pegel unveraendert.
    p.tracks = vec![PlanTrack {
        pan: -1.0,
        ..PlanTrack::default()
    }];
    p.regions = vec![AudioRegion {
        stream_slot: None,
        fade,
        start_sample: START,
        len_samples: LEN,
        source_offset_samples: 0,
        gain: 1.0,
        track: 0,
        audio: Arc::new(ClipAudio::mono(vec![LEVEL; LEN as usize])),
    }];
    Box::new(p)
}

/// Linker Kanal des Signals ab Songsample 0, `frames` lang, in Bloecken von `block`.
fn render_left(fade: RegionFade, frames: usize, block: usize) -> Vec<f32> {
    let (mut e, mut tx) = demo_engine(SR as f32);
    tx.send(Command::SetMaster(1.0)).unwrap();
    tx.set_plan(plan(fade)).unwrap();
    tx.send(Command::Play).unwrap();
    let lat = e.latency_samples();
    let mut out = vec![0.0f32; 2 * (frames + lat)];
    for b in out.chunks_mut(2 * block) {
        Engine::render(&mut e, b);
    }
    out.as_chunks::<2>()
        .0
        .iter()
        .skip(lat)
        .map(|f| f[0])
        .collect()
}

const SHAPES: [(FadeShape, FadeCurve); 4] = [
    (FadeShape::Linear, FadeCurve::Linear),
    (FadeShape::EqualPower, FadeCurve::EqualPower),
    (FadeShape::Exponential, FadeCurve::Exponential),
    (FadeShape::SCurve, FadeCurve::SCurve),
];

/// Ein- und Ausblendung mit eigener Form, gegen die Referenz `FadeCurve::gain` des Modells.
fn check(left: (FadeShape, FadeCurve), right: (FadeShape, FadeCurve), block: usize) {
    let fade = RegionFade {
        in_len: 1000,
        out_len: 2000,
        out_from: 8000,
        in_shape: left.0,
        out_shape: right.0,
        ..RegionFade::NONE
    };
    assert!(u64::from(PLAN_FADE_FRAMES) < START);
    let out = render_left(fade, (START + LEN) as usize + 100, block);
    let s = START as usize;
    for i in 0..LEN as usize {
        let gain = if i < 1000 {
            left.1.gain(i as f32 / 1000.0)
        } else if i >= 8000 {
            right.1.gain(1.0 - (i - 8000) as f32 / 2000.0)
        } else {
            1.0
        };
        let got = out[s + i];
        assert!(
            (got - LEVEL * gain).abs() <= TOL,
            "{left:?} {right:?} block {block} sample {i}: {got} vs {}",
            LEVEL * gain
        );
    }
    // Davor und danach Stille.
    assert!(out[s - 1].abs() <= TOL && out[s + LEN as usize + 1].abs() <= TOL);
    // Die Mitte liegt auf vollem Pegel, die Raender gehen auf 0.
    assert!((out[s + 5000] - LEVEL).abs() <= TOL);
    assert!(out[s].abs() <= TOL);
    assert!(out[s + LEN as usize - 1].abs() < 0.01);
}

#[test]
fn every_shape_matches_the_model_in_any_block_size() {
    for shape in SHAPES {
        for block in [1usize, 37, 256, 1000, 4096] {
            check(shape, shape, block);
        }
    }
}

#[test]
fn both_sides_have_their_own_shape() {
    for left in SHAPES {
        for right in SHAPES {
            check(left, right, 256);
        }
    }
}

#[test]
fn a_fade_out_follows_the_clip_end_even_if_the_material_ends_early() {
    // Material nur 6000 Samples lang, der Clip 10000: die Ausblendung beginnt bei 8000, hinter
    // dem Materialende, und aendert nichts mehr (der Bereich ist dann schon verstummt).
    let fade = RegionFade {
        in_len: 0,
        out_len: 2000,
        out_from: 8000,
        in_shape: FadeShape::Linear,
        out_shape: FadeShape::Linear,
        ..RegionFade::NONE
    };
    let mut p = plan(fade);
    p.regions[0].len_samples = 6000;
    let (mut e, mut tx) = demo_engine(SR as f32);
    tx.send(Command::SetMaster(1.0)).unwrap();
    tx.set_plan(p).unwrap();
    tx.send(Command::Play).unwrap();
    let lat = e.latency_samples();
    let mut out = vec![0.0f32; 2 * (START as usize + 7000 + lat)];
    for b in out.chunks_mut(512) {
        e.render(b);
    }
    let left: Vec<f32> = out
        .as_chunks::<2>()
        .0
        .iter()
        .skip(lat)
        .map(|f| f[0])
        .collect();
    assert!((left[START as usize + 5900] - LEVEL).abs() <= TOL);
}
