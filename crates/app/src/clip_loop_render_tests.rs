//! Offline Render zu Stumm und Schleife (ADR 0087): eine Schleife klingt wie von Hand
//! hintereinander gelegte Kopien, eine geteilte wie die ungeteilte, ein stummer Clip schweigt.

use std::sync::Arc;

use rustdaw_engine::{ClipAudio, Command, Plan, demo_engine};
use rustdaw_model::{
    ClipContent, ClipId, Fades, PPQ, Project, Rgb, Tick, Track, TrackId, TrackKind,
};

use crate::clip_loader::Source;
use crate::freeze::render_track;
use crate::offline::render_aligned;
use crate::plan_build::tests::{add_clip, add_midi_clip, project};
use crate::plan_build::{AssetTiming, build_plan};

const SR: u32 = 48_000;
/// Frames eines Viertels bei 120 BPM.
const BEAT: usize = 24_000;
/// Halbe Länge des Fensters um eine Naht, in dem die Entklickung wirken darf: 5 ms und etwas.
const SEAM: usize = 260;

/// Ein Rauschen ohne Periode: jede Verschiebung im Material fällt auf.
fn material() -> Arc<ClipAudio> {
    let mut state = 0x2545_f491u32;
    let samples = (0..8 * BEAT)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            (state as f32 / u32::MAX as f32 - 0.5) * 0.4
        })
        .collect();
    Arc::new(ClipAudio::mono(samples))
}

fn plan(song: &Project) -> Plan {
    let audio = material();
    build_plan(1, SR, song, &[], |_| {
        Some(Source::Memory(Arc::clone(&audio)))
    })
}

fn render_plan(plan: Plan, frames: usize) -> Vec<f32> {
    let (mut engine, mut tx) = demo_engine(SR as f32);
    tx.send(Command::SetMaster(1.0)).unwrap();
    tx.set_plan(Box::new(plan)).unwrap();
    tx.send(Command::Play).unwrap();
    render_aligned(&mut engine, SR, frames).left
}

/// Bis zum Songende, dahinter spielt die Engine wieder von vorn.
fn render(song: &Project) -> Vec<f32> {
    let plan = plan(song);
    let end = plan.song_end.unwrap_or(0) as usize;
    render_plan(plan, end)
}

fn set_loop(song: &mut Project, clip: usize, len: u64, phase: u64) {
    let clip = &mut song.tracks[0].clips[clip];
    clip.loop_len = Some(Tick(len));
    clip.loop_phase = Tick(phase);
}

/// Ein Clip ab Viertel 1, `length` Viertel lang, mit einer Schleife von einem Viertel ab dem
/// zweiten Viertel des Materials.
fn looped(length: u64) -> Project {
    let mut p = project(120.0);
    add_clip(&mut p, 0, 0, (PPQ, length * PPQ, PPQ), 0.0);
    set_loop(&mut p, 0, PPQ, 0);
    p
}

/// Dasselbe von Hand: ein Clip je Durchlauf.
fn copies(count: u64) -> Project {
    let mut p = project(120.0);
    for i in 0..count {
        add_clip(&mut p, 0, 0, ((1 + i) * PPQ, PPQ, PPQ), 0.0);
    }
    p
}

/// Gleich bis auf die Fenster um die Nähte `seams` (Samples).
fn assert_equal_outside(got: &[f32], want: &[f32], seams: &[usize]) {
    assert_eq!(got.len(), want.len());
    for (i, (a, b)) in got.iter().zip(want).enumerate() {
        if seams.iter().any(|&s| i + SEAM > s && i < s + SEAM) {
            continue;
        }
        assert!((a - b).abs() < 1e-6, "Sample {i}: {a} statt {b}");
    }
}

/// Die Nähte zwischen den Durchläufen eines Clips ab Viertel 1.
fn seams(count: usize) -> Vec<usize> {
    (2..=count).map(|i| i * BEAT).collect()
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, v| m.max(v.abs()))
}

#[test]
fn a_loop_sounds_like_copies_laid_by_hand() {
    let got = render(&looped(4));
    let want = render(&copies(4));
    assert!(peak(&want[BEAT..5 * BEAT]) > 0.1, "kein Signal");
    assert_equal_outside(&got, &want, &seams(4));
}

#[test]
fn a_loop_seam_is_faded_and_never_louder_than_the_material() {
    let got = render(&looped(3));
    let want = render(&copies(3));
    for seam in seams(3) {
        // Am Sample der Naht schweigt die Entklickung, daneben ist sie nie lauter.
        assert!(got[seam - 1].abs() < 1e-3, "vor der Naht {}", got[seam - 1]);
        assert!(got[seam].abs() < 1e-3, "an der Naht {}", got[seam]);
        for i in seam - SEAM..seam + SEAM {
            assert!(got[i].abs() <= want[i].abs() + 1e-6, "Sample {i}");
        }
    }
    // Die Ränder des Clips bekommen keine Entklickung.
    assert!((got[BEAT] - want[BEAT]).abs() < 1e-6);
    assert!((got[4 * BEAT - 1] - want[4 * BEAT - 1]).abs() < 1e-6);
}

#[test]
fn a_loop_can_end_inside_a_pass() {
    let mut p = looped(1);
    p.tracks[0].clips[0].length = Tick(2 * PPQ + PPQ / 2);
    let mut want = copies(2);
    add_clip(&mut want, 0, 0, (3 * PPQ, PPQ / 2, PPQ), 0.0);
    assert_equal_outside(&render(&p), &render(&want), &seams(3));
}

#[test]
fn a_split_loop_sounds_like_the_whole_one() {
    let mut whole = looped(4);
    // Blenden über mehr als einen Durchlauf, beide passen in ihr Teilstück.
    set_fades(&mut whole, 0, (3 * PPQ / 2, 3 * PPQ / 2));
    // Geschnitten mitten im dritten Durchlauf.
    let at = Tick(3 * PPQ + PPQ / 3);
    let mut cut = whole.clone();
    let (left, right) = cut.tracks[0].clips[0].split_at(at, ClipId(9)).unwrap();
    cut.tracks[0].clips = vec![left, right];
    let (got, want) = (render(&cut), render(&whole));
    assert!(peak(&want) > 0.1, "kein Signal");
    assert_equal_outside(&got, &want, &[]);
}

#[test]
fn a_trimmed_loop_keeps_its_content_in_place() {
    let whole = looped(4);
    let mut cut = whole.clone();
    cut.tracks[0].clips[0] = whole.tracks[0].clips[0]
        .trim_start(Tick(2 * PPQ + PPQ / 4))
        .unwrap();
    let (got, want) = (render(&cut), render(&whole));
    let from = 2 * BEAT + BEAT / 4;
    assert_equal_outside(&got[from..], &want[from..], &[]);
    assert_eq!(peak(&got[..from]), 0.0);
}

#[test]
fn a_loop_dragged_left_past_its_offset_still_repeats() {
    let mut p = project(120.0);
    add_clip(&mut p, 0, 0, (4 * PPQ, PPQ, 0), 0.0);
    set_loop(&mut p, 0, PPQ, 0);
    p.tracks[0].clips[0] = p.tracks[0].clips[0].trim_start(Tick(PPQ)).unwrap();
    let got = render(&p);
    let mut want = project(120.0);
    for i in 1..=4 {
        add_clip(&mut want, 0, 0, (i * PPQ, PPQ, 0), 0.0);
    }
    assert_equal_outside(&got, &render(&want), &seams(4));
}

fn set_fades(song: &mut Project, clip: usize, (fade_in, fade_out): (u64, u64)) {
    if let ClipContent::Audio { fades, .. } = &mut song.tracks[0].clips[clip].content {
        *fades = Fades {
            fade_in: Tick(fade_in),
            fade_out: Tick(fade_out),
            ..Fades::NONE
        };
    }
}

#[test]
fn clip_fades_span_the_passes_of_a_loop() {
    // Wie ein durchgehender Clip derselben Länge: die Hüllkurve ist dieselbe.
    let mut p = looped(4);
    set_fades(&mut p, 0, (2 * PPQ, 3 * PPQ / 2));
    let plain = render(&looped(4));
    let got = render(&p);
    let (start, end) = (BEAT, 5 * BEAT);
    assert_eq!(got.len(), end);
    for i in start..end {
        if plain[i].abs() < 0.02 {
            continue;
        }
        let ratio = got[i] / plain[i];
        let fade_in = ((i - start) as f32 / (2 * BEAT) as f32).min(1.0);
        let fade_out = ((end - i) as f32 / (3 * BEAT / 2) as f32).min(1.0);
        let want = fade_in * fade_out;
        assert!(
            (ratio - want).abs() < 2e-3,
            "Sample {i}: {ratio} statt {want}"
        );
    }
}

#[test]
fn a_muted_clip_is_silent() {
    let mut p = looped(4);
    p.tracks[0].clips[0].muted = true;
    assert!(plan(&p).regions.is_empty());
    // Nur der stumme Clip schweigt, der daneben klingt.
    add_clip(&mut p, 0, 0, (6 * PPQ, PPQ, 0), 0.0);
    let out = render(&p);
    assert_eq!(peak(&out[..6 * BEAT]), 0.0);
    assert!(peak(&out[6 * BEAT..7 * BEAT]) > 0.1);
}

/// Projekt mit einer MIDI Spur und einem Clip ab Viertel 1 mit zwei Noten in einem Viertel,
/// vier Viertel lang mit Schleife.
fn midi_loop() -> Project {
    let mut p = project(120.0);
    p.tracks[0] = Track::new(TrackId(0), "m", Rgb(1, 1, 1), TrackKind::Midi);
    add_midi_clip(
        &mut p,
        0,
        (PPQ, 4 * PPQ, 0),
        &[(0, PPQ / 4, 60, 100), (PPQ / 2, PPQ, 64, 90)],
    );
    set_loop(&mut p, 0, PPQ, 0);
    p
}

/// Dasselbe von Hand: die lange Note endet mit ihrem Durchlauf.
fn midi_copies() -> Project {
    let mut p = midi_loop();
    p.tracks[0].clips.clear();
    for i in 0..4 {
        add_midi_clip(
            &mut p,
            0,
            ((1 + i) * PPQ, PPQ, 0),
            &[(0, PPQ / 4, 60, 100), (PPQ / 2, PPQ, 64, 90)],
        );
    }
    p
}

fn events(plan: &Plan) -> Vec<(u64, bool, u8)> {
    let mut all: Vec<_> = plan
        .notes
        .iter()
        .map(|n| (n.sample, n.on, n.pitch))
        .collect();
    all.sort_unstable();
    all
}

#[test]
fn a_midi_loop_plays_like_copies_laid_by_hand() {
    let (got, want) = (plan(&midi_loop()), plan(&midi_copies()));
    assert_eq!(events(&got).len(), 16);
    assert_eq!(events(&got), events(&want));
    let (got, want) = (render_plan(got, 6 * BEAT), render_plan(want, 6 * BEAT));
    assert!(peak(&want) > 0.01, "kein Ton");
    assert_eq!(got, want);
}

#[test]
fn a_muted_midi_clip_is_silent_and_leads_no_melody() {
    let mut p = midi_loop();
    p.tracks[0].clips[0].muted = true;
    let built = plan(&p);
    assert!(built.notes.is_empty());
    assert!(built.guides.iter().all(|g| g.steps.is_empty()));
    // Ein hörbarer Clip weit hinten, sonst spielte die Demo Engine ihr eigenes Muster.
    add_midi_clip(&mut p, 0, (20 * PPQ, PPQ, 0), &[(0, PPQ, 60, 100)]);
    assert_eq!(peak(&render_plan(plan(&p), 6 * BEAT)), 0.0);
}

#[test]
fn a_looped_midi_clip_leads_the_melody_in_every_pass() {
    let looped = plan(&midi_loop());
    let copied = plan(&midi_copies());
    assert_eq!(looped.guides, copied.guides);
}

#[test]
fn freeze_renders_loops_and_leaves_muted_clips_out() {
    let timing = [AssetTiming {
        id: rustdaw_model::AssetId(0),
        duration_seconds: 4.0,
        nominal_ticks: Tick(8 * PPQ),
    }];
    let freeze = |song: &Project| {
        let audio = material();
        render_track(
            song,
            song.tracks[0].id,
            SR,
            &timing,
            (&[], None),
            |_| Some(Source::Memory(Arc::clone(&audio))),
            &|_| {},
        )
    };
    let mut p = looped(4);
    let got = freeze(&p).unwrap().left;
    let want = freeze(&copies(4)).unwrap().left;
    assert_equal_outside(&got[..5 * BEAT], &want[..5 * BEAT], &seams(4));
    add_clip(&mut p, 0, 0, (6 * PPQ, PPQ, 0), 0.0);
    p.tracks[0].clips[1].muted = true;
    let got = freeze(&p).unwrap().left;
    assert_eq!(peak(got.get(6 * BEAT..).unwrap_or(&[])), 0.0);
}

#[test]
fn a_very_short_loop_over_a_long_clip_stays_bounded() {
    let mut p = project(120.0);
    add_clip(&mut p, 0, 0, (0, 100_000_000, 0), 0.0);
    set_loop(&mut p, 0, 1, 0);
    let built = plan(&p);
    assert!(
        built.regions.len() <= crate::plan_loop::MAX_PASSES,
        "{}",
        built.regions.len()
    );
    let mut m = midi_loop();
    m.tracks[0].clips[0].length = Tick(100_000_000);
    m.tracks[0].clips[0].loop_len = Some(Tick(1));
    assert!(plan(&m).notes.len() <= 4 * crate::plan_loop::MAX_PASSES);
}
