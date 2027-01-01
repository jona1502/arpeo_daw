//! Uebergaenge bei laufender Wiedergabe: viele Planwechsel kurz hintereinander springen nicht,
//! und vom Songanfang gestartet klingt ein Clip wie im Export.
//!
//! Die Clips sind Gleichspannung (ausser wo der Anfang geprueft wird): jeder Sprung, der nicht
//! von einer Ueberblendung kommt, ist direkt am Nachbarsample abzulesen.

mod switched;

use std::sync::Arc;

use rustdaw_engine::{
    AudioRegion, ClipAudio, Command, CommandSender, Engine, InsertTarget, PLAN_FADE_FRAMES, Plan,
    PlanLane, PlanPoint, PlanTarget, PlanTrack, PlanTrackValue, demo_engine,
};
use rustdaw_model::PointCurve;

const SR: u32 = 48_000;
const LONG: usize = 60_000;
const FADE: f32 = PLAN_FADE_FRAMES as f32;
const BLOCKS: [usize; 5] = [1, 37, 64, 256, 1000];
/// Abstaende zweier Aenderungen in Frames.
const GAPS: [usize; 7] = [1, 7, 32, 63, 64, 65, 200];
/// Frames Vorlauf, wie im Export.
const LEAD: u64 = 512;

/// Eine Spur mit hoechstens einem Clip. `id` ist ihre Kettennummer.
#[derive(Clone, Copy)]
struct Spec {
    id: usize,
    /// Gleichspannung des Clips, `None` ohne Clip.
    level: Option<f32>,
    /// Unterspur der Spur mit dieser Nummer.
    layer_of: Option<usize>,
    /// Feste Volume Lane (dB am Anfang und bei Sample 2000).
    lane: Option<(f32, f32)>,
}

fn spec(id: usize, level: f32) -> Spec {
    Spec {
        id,
        level: Some(level),
        layer_of: None,
        lane: None,
    }
}

#[derive(Clone, Copy, Default)]
struct Setup {
    looped: Option<(u64, u64)>,
    /// Latenz einer Kette auf der Spur 9 in Frames.
    lag: usize,
    /// Alles um so viele Frames spaeter, wie der Export es macht.
    shift: u64,
}

fn plan_with(id: u32, specs: &[Spec], setup: Setup, audio: impl Fn(f32) -> Vec<f32>) -> Box<Plan> {
    let mut p = Plan::new(id, SR);
    p.samples = vec![None; specs.len()];
    p.loop_range = setup.looped;
    for (i, s) in specs.iter().enumerate() {
        let parent = s
            .layer_of
            .and_then(|id| specs.iter().position(|o| o.id == id));
        p.tracks.push(PlanTrack {
            inserts: Some(s.id),
            output: parent,
            layer: parent.is_some(),
            ..PlanTrack::default()
        });
        if let Some(level) = s.level {
            p.regions.push(AudioRegion {
                stream_slot: None,
                fade: Default::default(),
                start_sample: setup.shift,
                len_samples: LONG as u64,
                source_offset_samples: 0,
                gain: 1.0,
                track: i,
                audio: Arc::new(ClipAudio::mono(audio(level))),
            });
        }
        if let Some((a, b)) = s.lane {
            let point = |sample, value| PlanPoint {
                sample: setup.shift + sample,
                value,
                curve: PointCurve::Linear,
            };
            p.lanes.push(PlanLane {
                id: s.id as u32 + 1,
                target: PlanTarget::TrackVolume(i),
                points: Box::new([point(0, a), point(2_000, b)]),
                scale: None,
            });
        }
    }
    Box::new(p)
}

fn dc(level: f32) -> Vec<f32> {
    vec![level; LONG]
}

fn plan(id: u32, specs: &[Spec], setup: Setup) -> Box<Plan> {
    plan_with(id, specs, setup, dc)
}

fn engine(setup: Setup) -> (Engine, CommandSender) {
    let (e, mut tx) = demo_engine(SR as f32);
    tx.send(Command::SetMaster(1.0)).unwrap();
    if setup.lag > 0 {
        tx.install(InsertTarget::Plan(9), 0, switched::delay(setup.lag))
            .unwrap();
    }
    if setup.looped.is_some() {
        tx.send(Command::SetLoop { on: true }).unwrap();
    }
    (e, tx)
}

fn render(e: &mut Engine, out: &mut Vec<f32>, frames: usize, block: usize) {
    let mut buf = vec![0.0f32; 2 * frames];
    for b in buf.chunks_mut(2 * block) {
        e.render(b);
    }
    out.extend(buf.as_chunks::<2>().0.iter().map(|f| f[0]));
}

/// Groesster Sprung zwischen Nachbarsamples und seine Stelle.
fn worst_step(out: &[f32]) -> (f32, usize) {
    out.windows(2)
        .enumerate()
        .map(|(i, w)| ((w[1] - w[0]).abs(), i + 1))
        .fold((0.0, 0), |a, b| if b.0 > a.0 { b } else { a })
}

/// Ausgang je Einheit Pegel einer Spur mit Gleichspannung.
fn scale() -> f32 {
    let (mut e, mut tx) = engine(Setup::default());
    tx.set_plan(plan(1, &[spec(0, 0.1)], Setup::default()))
        .unwrap();
    tx.send(Command::Play).unwrap();
    let mut out = Vec::new();
    render(&mut e, &mut out, 2_000, 256);
    out.last().copied().unwrap() / 0.1
}

/// Kleinster und groesster Wert am Ende. Eine kurze Schleife klingt periodisch, ein einzelnes
/// Sample haenge an der Phase.
fn level(out: &[f32]) -> (f32, f32) {
    out[out.len() - 480..]
        .iter()
        .fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)))
}

/// Spielt `states` nacheinander: der erste ab Play, jeder weitere `gap` Frames nach dem vorigen,
/// der erste Wechsel nach `first` Frames. Liefert den Ausgang ab dem eingeschwungenen Stand und
/// den Pegel, den der letzte Stand allein am Ende hat.
fn run(
    states: &[Vec<Spec>],
    setup: Setup,
    (first, gap, block): (usize, usize, usize),
) -> (Vec<f32>, (f32, f32)) {
    let (mut e, mut tx) = engine(setup);
    tx.set_plan(plan(1, &states[0], setup)).unwrap();
    tx.send(Command::Play).unwrap();
    let mut out = Vec::new();
    render(&mut e, &mut out, first, 256);
    let settled = out.len() - 1_000;
    for (n, state) in states.iter().enumerate().skip(1) {
        tx.set_plan(plan(n as u32 + 1, state, setup)).unwrap();
        let frames = if n + 1 == states.len() { 12_000 } else { gap };
        render(&mut e, &mut out, frames, block);
    }
    let want = {
        let (mut e, mut tx) = engine(setup);
        tx.set_plan(plan(1, states.last().unwrap(), setup)).unwrap();
        tx.send(Command::Play).unwrap();
        let mut out = Vec::new();
        render(&mut e, &mut out, 12_000, 256);
        level(&out)
    };
    (out.split_off(settled), want)
}

/// Kein Sprung groesser als `share` mal die Steigung einer Ueberblendung ueber `total` Pegel,
/// und am Ende der Stand allein.
fn check(
    what: &str,
    states: &[Vec<Spec>],
    setup: Setup,
    at: (usize, usize, usize),
    (total, share): (f32, f32),
) -> Result<(), String> {
    let (out, want) = run(states, setup, at);
    let allowed = share * total * scale() / FADE + 1e-5;
    let (step, i) = worst_step(&out);
    let (first, gap, block) = at;
    let last = level(&out);
    if step > allowed {
        return Err(format!(
            "{what} first={first} gap={gap} block={block}: Sprung {step:.5} bei {i} (hoechstens {allowed:.5})"
        ));
    }
    if (last.0 - want.0).abs() > 1e-4 || (last.1 - want.1).abs() > 1e-4 {
        return Err(format!(
            "{what} gap={gap} block={block}: Ende {last:?} statt {want:?}"
        ));
    }
    Ok(())
}

fn report(failures: Vec<String>, cases: usize) {
    assert!(
        failures.is_empty(),
        "{} von {cases} Faellen:\n{}",
        failures.len(),
        failures
            .iter()
            .take(12)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

fn three() -> Vec<Spec> {
    vec![spec(0, 0.2), spec(1, 0.3), spec(2, 0.1)]
}

fn without_clip(mut specs: Vec<Spec>, id: usize) -> Vec<Spec> {
    for s in specs.iter_mut().filter(|s| s.id == id) {
        s.level = None;
    }
    specs
}

fn without_track(mut specs: Vec<Spec>, id: usize) -> Vec<Spec> {
    specs.retain(|s| s.id != id);
    specs
}

/// Jede Abfolge bei jedem Abstand und jeder Blockgroesse.
fn sweep(
    what: &str,
    states: &[Vec<Spec>],
    setup: Setup,
    firsts: &[usize],
    gaps: &[usize],
    bound: (f32, f32),
) {
    let (mut failures, mut cases) = (Vec::new(), 0);
    for &first in firsts {
        for &gap in gaps {
            for block in BLOCKS {
                cases += 1;
                if let Err(e) = check(what, states, setup, (first, gap, block), bound) {
                    failures.push(e);
                }
            }
        }
    }
    report(failures, cases);
}

#[test]
fn two_clips_deleted_in_quick_succession_do_not_jump() {
    let first = without_clip(three(), 0);
    let states = [three(), first.clone(), without_clip(first, 1)];
    sweep(
        "Clips",
        &states,
        Setup::default(),
        &[4_096],
        &GAPS,
        (0.6, 1.05),
    );
}

#[test]
fn two_tracks_deleted_in_quick_succession_do_not_jump() {
    let first = without_track(three(), 0);
    let states = [three(), first.clone(), without_track(first, 1)];
    sweep(
        "Spuren",
        &states,
        Setup::default(),
        &[4_096],
        &GAPS,
        (0.6, 1.05),
    );
}

#[test]
fn a_burst_of_plan_changes_does_not_jump() {
    let states: Vec<_> = (0..24)
        .map(|n| match n % 4 {
            0 => three(),
            1 => without_clip(three(), 1),
            2 => without_track(three(), 0),
            _ => without_clip(three(), 2),
        })
        .collect();
    sweep(
        "Salve",
        &states,
        Setup::default(),
        &[4_096],
        &[1, 7, 33, 63, 70],
        (0.6, 1.05),
    );
}

#[test]
fn changes_around_the_loop_seam_do_not_jump() {
    let setup = Setup {
        looped: Some((0, 8_192)),
        ..Setup::default()
    };
    let first = without_clip(three(), 0);
    let states = [three(), first.clone(), without_track(first, 1)];
    // Kurz vor der Naht, darauf und kurz danach. Auf der Naht laufen zwei Blenden zugleich.
    sweep(
        "Schleife",
        &states,
        setup,
        &[8_192 - 70, 8_192 - 40, 8_192 - 1, 8_192, 8_192 + 10],
        &[1, 10, 40, 64],
        (0.6, 2.05),
    );
}

#[test]
fn a_loop_shorter_than_the_fade_still_takes_new_plans_without_jumps() {
    let setup = Setup {
        looped: Some((1_000, 1_048)),
        ..Setup::default()
    };
    let first = without_clip(three(), 0);
    let states = [three(), first.clone(), without_clip(first, 1)];
    sweep(
        "kurze Schleife",
        &states,
        setup,
        &[4_096],
        &[1, 33, 200],
        (0.6, 3.0),
    );
}

#[test]
fn deletions_with_latency_compensation_do_not_jump() {
    let setup = Setup {
        lag: 960,
        ..Setup::default()
    };
    let mut all = three();
    all.push(spec(9, 0.05));
    let first = without_track(all.clone(), 0);
    let states = [all, first.clone(), without_track(first, 1)];
    sweep(
        "Latenz",
        &states,
        setup,
        &[4_096],
        &[1, 32, 63, 200, 959, 1_100],
        (0.65, 1.05),
    );
}

#[test]
fn deleted_layers_do_not_jump() {
    let layer = |id, level| Spec {
        layer_of: Some(0),
        ..spec(id, level)
    };
    let all = vec![spec(0, 0.2), layer(1, 0.3), layer(2, 0.1)];
    let first = without_track(all.clone(), 1);
    let states = [all, first.clone(), without_track(first, 2)];
    sweep(
        "Unterspuren",
        &states,
        Setup::default(),
        &[4_096],
        &GAPS,
        (0.6, 1.05),
    );
}

#[test]
fn deletions_next_to_an_automated_track_do_not_jump() {
    let mut all = three();
    all[2].lane = Some((-6.0, -6.0));
    let first = without_track(all.clone(), 0);
    let states = [all, first.clone(), without_track(first, 1)];
    sweep(
        "Automation",
        &states,
        Setup::default(),
        &[4_096],
        &GAPS,
        (0.6, 1.05),
    );
}

#[test]
fn commands_behind_a_waiting_plan_mean_its_tracks() {
    let setup = Setup::default();
    let less = without_clip(three(), 0);
    // Die erste Spur faellt weg, Index 0 meint danach die zweite.
    let last = without_track(less.clone(), 0);
    let want = 0.1 * scale();
    for block in BLOCKS {
        let (mut e, mut tx) = engine(setup);
        tx.set_plan(plan(1, &three(), setup)).unwrap();
        tx.send(Command::Play).unwrap();
        let mut out = Vec::new();
        render(&mut e, &mut out, 4_000, 256);
        tx.set_plan(plan(2, &less, setup)).unwrap();
        render(&mut e, &mut out, 10, block);
        tx.set_plan(plan(3, &last, setup)).unwrap();
        tx.send(Command::SetPlanTrack {
            track: 0,
            value: PlanTrackValue::Mute(true),
        })
        .unwrap();
        render(&mut e, &mut out, 4_000, block);
        let end = *out.last().unwrap();
        assert!(
            (end - want).abs() < 1e-4,
            "block={block}: {end} statt {want}"
        );
    }
}

// Songanfang

/// Ein Clip mit lautem ersten Sample, danach ein Verlauf.
fn attack(level: f32) -> Vec<f32> {
    (0..LONG)
        .map(|i| level * (1.0 - (i % 97) as f32 / 97.0))
        .collect()
}

/// Wie der Export: alles um `LEAD` Frames spaeter, der Vorlauf faellt weg.
fn exported(specs: &[Spec], setup: Setup, frames: usize) -> Vec<f32> {
    let setup = Setup {
        shift: LEAD,
        looped: setup.looped.map(|(a, b)| (a + LEAD, b + LEAD)),
        ..setup
    };
    let (mut e, mut tx) = engine(setup);
    tx.set_plan(plan_with(1, specs, setup, attack)).unwrap();
    tx.send(Command::Play).unwrap();
    e.prepare();
    let skip = LEAD as usize + e.latency_samples();
    let mut out = Vec::new();
    render(&mut e, &mut out, skip + frames, 512);
    out.split_off(skip)
}

/// Wie die laufende App: erst Stille im Stand, dann die Befehle und `Play`.
fn live(
    specs: &[Spec],
    setup: Setup,
    frames: usize,
    block: usize,
    before: impl Fn(&mut Engine, &mut CommandSender),
) -> Vec<f32> {
    let (mut e, mut tx) = engine(setup);
    tx.set_plan(plan_with(1, specs, setup, attack)).unwrap();
    render(&mut e, &mut Vec::new(), 2_048, block);
    before(&mut e, &mut tx);
    tx.send(Command::Play).unwrap();
    e.prepare();
    let skip = e.latency_samples();
    let mut out = Vec::new();
    render(&mut e, &mut out, skip + frames, block);
    out.split_off(skip)
}

fn same(what: &str, live: &[f32], export: &[f32]) -> Result<(), String> {
    let (diff, at) = live
        .iter()
        .zip(export)
        .enumerate()
        .map(|(i, (a, b))| ((a - b).abs(), i))
        .fold((0.0, 0), |a, b| if b.0 > a.0 { b } else { a });
    if diff > 1e-6 {
        return Err(format!(
            "{what}: Abweichung {diff:.5} bei {at}, erstes Sample {} statt {}",
            live[0], export[0]
        ));
    }
    Ok(())
}

fn start_cases() -> Vec<(&'static str, Vec<Spec>, Setup)> {
    let plain = vec![spec(0, 0.4), spec(1, 0.2)];
    let mut automated = plain.clone();
    automated[0].lane = Some((-12.0, 0.0));
    let layered = vec![
        spec(0, 0.4),
        Spec {
            layer_of: Some(0),
            ..spec(1, 0.2)
        },
    ];
    let mut lagged = plain.clone();
    lagged.push(spec(9, 0.05));
    let looped = Setup {
        looped: Some((0, 24_000)),
        ..Setup::default()
    };
    let lag = Setup {
        lag: 960,
        ..Setup::default()
    };
    vec![
        ("schlicht", plain.clone(), Setup::default()),
        ("Schleife", plain, looped),
        ("Latenz", lagged, lag),
        ("Unterspur", layered, Setup::default()),
        ("Automation", automated, Setup::default()),
    ]
}

#[test]
fn playing_from_the_song_start_sounds_like_the_export() {
    let (mut failures, mut cases) = (Vec::new(), 0);
    for (what, specs, setup) in start_cases() {
        let export = exported(&specs, setup, 6_000);
        // Eine Lane laeuft je Stueck linear, ihr Verlauf haengt an der Teilung: vergleichbar ist
        // sie nur mit den Bloecken des Exports.
        let blocks: &[usize] = if what == "Automation" {
            &[256, 512]
        } else {
            &BLOCKS
        };
        for &block in blocks {
            cases += 1;
            let live = live(&specs, setup, 6_000, block, |_, _| {});
            if let Err(e) = same(&format!("{what} block={block}"), &live, &export) {
                failures.push(e);
            }
        }
    }
    report(failures, cases);
}

#[test]
fn the_first_sample_of_a_recording_keeps_its_level() {
    let specs = [spec(0, 0.4)];
    let out = live(&specs, Setup::default(), 200, 64, |_, _| {});
    // Gleiche Leistung in der Mitte, Master 1.
    let want = 0.4 * std::f32::consts::FRAC_1_SQRT_2;
    assert!((out[0] - want).abs() < 1e-5, "{} statt {want}", out[0]);
}

#[test]
fn stop_seek_to_the_start_and_play_sounds_like_the_export() {
    let (what, specs, setup) = start_cases().remove(0);
    let export = exported(&specs, setup, 3_000);
    for block in BLOCKS {
        let out = live(&specs, setup, 3_000, block, |e, tx| {
            tx.send(Command::Play).unwrap();
            render(e, &mut Vec::new(), 5_000, block);
            tx.send(Command::Stop).unwrap();
            tx.send(Command::Seek { tick: 0 }).unwrap();
            render(e, &mut Vec::new(), 5_000, block);
        });
        same(&format!("{what} block={block}"), &out, &export).unwrap();
    }
}

#[test]
fn after_the_count_in_the_song_start_is_not_faded_in() {
    let specs = [spec(0, 0.4)];
    let want = 0.4 * std::f32::consts::FRAC_1_SQRT_2;
    for swap in [false, true] {
        for block in BLOCKS {
            let (mut e, mut tx) = engine(Setup::default());
            let counted = |id| {
                let mut p = plan(id, &specs, Setup::default());
                p.count_in_frames = 3_000;
                p
            };
            tx.set_plan(counted(1)).unwrap();
            tx.send(Command::Play).unwrap();
            e.prepare();
            let skip = e.latency_samples() + 3_000;
            let mut out = Vec::new();
            render(&mut e, &mut out, 1_024, block);
            // Eine Bearbeitung waehrend des Vorzaehlers aendert daran nichts.
            if swap {
                tx.set_plan(counted(2)).unwrap();
            }
            let rest = skip + 200 - out.len();
            render(&mut e, &mut out, rest, block);
            assert!(
                (out[skip] - want).abs() < 1e-5,
                "swap={swap} block={block}: {} statt {want}",
                out[skip]
            );
        }
    }
}

#[test]
fn play_behind_the_song_end_starts_unfaded() {
    let specs = [spec(0, 0.4)];
    let want = 0.4 * std::f32::consts::FRAC_1_SQRT_2;
    for block in BLOCKS {
        let (mut e, mut tx) = engine(Setup::default());
        let mut p = plan(1, &specs, Setup::default());
        p.song_end = Some(10_000);
        tx.set_plan(p).unwrap();
        // Tick 800 sind Sample 20000, hinter dem Ende.
        tx.send(Command::Seek { tick: 800 }).unwrap();
        render(&mut e, &mut Vec::new(), 2_048, block);
        tx.send(Command::Play).unwrap();
        e.prepare();
        let skip = e.latency_samples();
        let mut out = Vec::new();
        render(&mut e, &mut out, skip + 200, block);
        assert!(
            (out[skip] - want).abs() < 1e-5,
            "block={block}: {} statt {want}",
            out[skip]
        );
    }
}

#[test]
fn starting_or_jumping_into_the_material_stays_free_of_clicks() {
    let specs = vec![spec(0, 0.4)];
    let allowed = 2.05 * 0.4 * scale() / FADE;
    for block in BLOCKS {
        // Start mitten im Material, dann an den Anfang, dann wieder hinein.
        let (mut e, mut tx) = engine(Setup::default());
        tx.set_plan(plan(1, &specs, Setup::default())).unwrap();
        tx.send(Command::Seek { tick: 400 }).unwrap();
        render(&mut e, &mut Vec::new(), 2_048, block);
        tx.send(Command::Play).unwrap();
        let mut out = Vec::new();
        render(&mut e, &mut out, 4_000, block);
        for tick in [0, 400, 0] {
            tx.send(Command::Seek { tick }).unwrap();
            render(&mut e, &mut out, 2_000, block);
        }
        let (step, at) = worst_step(&out);
        assert!(step <= allowed, "block={block}: Sprung {step} bei {at}");
    }
}

#[test]
fn a_seek_and_a_new_plan_within_one_fade_do_not_jump() {
    let specs = three();
    let less = without_clip(three(), 1);
    // Bis zu drei Blenden zugleich.
    let allowed = 3.0 * 0.6 * scale() / FADE;
    let (mut failures, mut cases) = (Vec::new(), 0);
    for block in BLOCKS {
        for gap in [1, 10, 32, 63] {
            cases += 1;
            let (mut e, mut tx) = engine(Setup::default());
            tx.set_plan(plan(1, &specs, Setup::default())).unwrap();
            tx.send(Command::Play).unwrap();
            let mut out = Vec::new();
            render(&mut e, &mut out, 4_000, 256);
            let settled = out.len() - 500;
            tx.send(Command::Seek { tick: 600 }).unwrap();
            render(&mut e, &mut out, gap, block);
            tx.set_plan(plan(2, &less, Setup::default())).unwrap();
            render(&mut e, &mut out, gap, block);
            tx.send(Command::Seek { tick: 900 }).unwrap();
            render(&mut e, &mut out, 2_000, block);
            let (step, at) = worst_step(&out[settled..]);
            if step > allowed {
                failures.push(format!("block={block} gap={gap}: Sprung {step} bei {at}"));
            }
        }
    }
    report(failures, cases);
}
