//! Automation im Clip im Plan und im Klang (ADR 0089).

use crate::clip_loader::Source;
use crate::insert_sync::InsertMirror;
use crate::plan_build::build_plan;
use crate::plan_build::tests::{add_clip, project};
use rustdaw_engine::{ClipAudio, Command, Engine, InsertKind, Plan, PlanTarget, command_queue};
use rustdaw_model::{
    AutoLane, AutoMode, AutoPoint, AutoTarget, ClipContent, LaneId, ParamId, PointCurve, Project,
    Slot, Tick, TrackId,
};
use std::sync::Arc;

const SR: u32 = 48_000;
const DC: f32 = 0.25;
/// Ticks eines Viertels bei 120 BPM sind 24 000 Samples.
const BEAT: u64 = 960;
const BEAT_S: usize = 24_000;

fn lane(target: AutoTarget, points: &[(u64, f32)]) -> AutoLane {
    let mut l = AutoLane::new(LaneId(0), target);
    for &(tick, value) in points {
        l.insert_point(AutoPoint {
            tick: Tick(tick),
            value,
            curve: PointCurve::Linear,
        });
    }
    l
}

/// Pan als Clip Lane: 0 ganz links, 1 ganz rechts.
fn pan(value: f32) -> AutoLane {
    lane(AutoTarget::TrackPan(TrackId(0)), &[(0, value)])
}

/// Spur mit Pan in der Mitte und den Clips `spans` (in Vierteln, Beginn und Länge).
fn song(spans: &[(u64, u64)]) -> Project {
    let mut p = project(120.0);
    for &(start, length) in spans {
        add_clip(&mut p, 0, 1, (start * BEAT, length * BEAT, 0), 0.0);
    }
    p
}

fn plan_of(p: &Project) -> Plan {
    let audio = Arc::new(ClipAudio::mono(vec![DC; 16 * BEAT_S]));
    build_plan(1, SR, p, &[], |_| Some(Source::Memory(Arc::clone(&audio))))
}

/// Linker und rechter Kanal der ersten `frames` Frames, ohne die Latenz des Begrenzers.
fn render(plan: Plan, frames: usize) -> Vec<[f32; 2]> {
    let (mut tx, rx) = command_queue(SR as f32);
    let mut e = Engine::new(SR as f32, rx, Vec::new());
    tx.set_plan(Box::new(plan)).expect("Plan");
    tx.send(Command::SetMaster(1.0)).expect("Master");
    tx.send(Command::Play).expect("Play");
    e.prepare();
    let lat = e.latency_samples();
    let mut out = vec![0.0f32; 2 * (frames + lat)];
    for b in out.chunks_mut(512) {
        e.render(b);
    }
    out.as_chunks::<2>().0[lat..].to_vec()
}

/// Ob an `at` (in halben Vierteln) das Signal links, rechts oder in der Mitte liegt.
fn side(out: &[[f32; 2]], half_beat: usize) -> char {
    let [l, r] = out[half_beat * BEAT_S / 2];
    match (l > 0.02, r > 0.02) {
        (true, false) => 'L',
        (false, true) => 'R',
        (true, true) => 'M',
        (false, false) => '-',
    }
}

/// Ein Zeichen je Viertel, gemessen in seiner Mitte.
fn sides(plan: Plan, beats: usize) -> String {
    let out = render(plan, beats * BEAT_S);
    (0..beats).map(|b| side(&out, 2 * b + 1)).collect()
}

#[test]
fn a_clip_lane_wins_inside_the_clip_and_leaves_the_knob_outside() {
    let mut p = song(&[(0, 8)]);
    p.tracks[0].clips[0].length = Tick(2 * BEAT);
    add_clip(&mut p, 0, 1, (2 * BEAT, 6 * BEAT, 0), 0.0);
    p.tracks[0].clips[0].lanes.push(pan(0.0));
    assert_eq!(sides(plan_of(&p), 4), "LLMM");
    // Verschoben wandert die Automation mit.
    p.tracks[0].clips.pop();
    p.tracks[0].clips[0].start = Tick(2 * BEAT);
    add_clip(&mut p, 0, 1, (0, 2 * BEAT, 0), 0.0);
    add_clip(&mut p, 0, 1, (4 * BEAT, 2 * BEAT, 0), 0.0);
    assert_eq!(sides(plan_of(&p), 6), "MMLLMM");
}

#[test]
fn a_clip_lane_overrides_the_track_lane_and_gives_it_back() {
    let mut p = song(&[(0, 2), (2, 2), (4, 2)]);
    let mut track = pan(1.0);
    track.target = AutoTarget::TrackPan(p.tracks[0].id);
    p.tracks[0].lanes.push(track);
    p.tracks[0].clips[1].lanes.push(pan(0.0));
    let plan = plan_of(&p);
    assert_eq!(plan.lanes.len(), 1);
    assert!(plan.lane_windows.is_empty(), "die Spur Lane gilt überall");
    assert_eq!(sides(plan, 6), "RRLLRR");
}

#[test]
fn the_later_clip_wins_and_muted_or_off_lanes_do_not_count() {
    let mut p = song(&[(0, 4), (2, 4)]);
    p.tracks[0].clips[0].lanes.push(pan(0.0));
    p.tracks[0].clips[1].lanes.push(pan(1.0));
    let one = |p: &Project, beat: usize| {
        let out = render(plan_of(p), (beat + 1) * BEAT_S);
        let [l, r] = out[beat * BEAT_S + BEAT_S / 2];
        (l > r * 2.0, r > l * 2.0)
    };
    assert_eq!(one(&p, 1), (true, false));
    assert_eq!(one(&p, 3), (false, true), "der später beginnende Clip");
    // Stumm: nur der erste zählt, hinter ihm der Regler.
    p.tracks[0].clips[1].muted = true;
    assert_eq!(one(&p, 3), (true, false));
    assert_eq!(one(&p, 5), (false, false));
    p.tracks[0].clips[1].muted = false;
    p.tracks[0].clips[1].lanes[0].mode = AutoMode::Off;
    assert_eq!(one(&p, 3), (true, false));
}

#[test]
fn splitting_a_clip_keeps_the_sound() {
    let mut p = song(&[(0, 4)]);
    let mut ramp = lane(
        AutoTarget::TrackPan(TrackId(0)),
        &[(0, 0.0), (4 * BEAT, 1.0)],
    );
    ramp.id = LaneId(3);
    p.tracks[0].clips[0].lanes.push(ramp);
    let before = render(plan_of(&p), 4 * BEAT_S);
    let id = p.next_clip_id();
    let (a, b) = p.tracks[0].clips[0]
        .split_at(Tick(BEAT + 300), id)
        .expect("Teile");
    p.tracks[0].clips = vec![a, b];
    let after = render(plan_of(&p), 4 * BEAT_S);
    for i in (1000..4 * BEAT_S - 1000).step_by(997) {
        for k in 0..2 {
            assert!(
                (before[i][k] - after[i][k]).abs() < 3e-3,
                "{i}: {:?} {:?}",
                before[i],
                after[i]
            );
        }
    }
}

/// Spur mit Limiter in Platz 1 und einem Clip, dessen Lane die Obergrenze auf `db` setzt.
fn limited(db: f32) -> Project {
    let mut p = song(&[(2, 2)]);
    p.tracks[0].inserts[1] = Slot::Plugin {
        name: "Limiter".into(),
        bypass: false,
        external: None,
        sidechain: None,
    };
    let target = AutoTarget::Insert {
        track: TrackId(0),
        slot: 1,
        param: ParamId(0),
    };
    let clip_lane = lane(target, &[(0, (db + 60.0) / 60.0)]);
    p.tracks[0].clips[0].lanes.push(clip_lane);
    p
}

#[test]
fn an_insert_lane_carries_the_knob_value_for_outside_the_clip() {
    let p = limited(-20.0);
    let mut plan = plan_of(&p);
    assert_eq!(plan.lane_windows.len(), 1);
    assert_eq!(plan.lane_windows[0].spans.to_vec(), [(48_000, 96_000)]);
    let id = plan.lanes[0].id;
    assert_eq!(plan.lane_windows[0].lane, id);
    assert!(matches!(
        plan.lanes[0].target,
        PlanTarget::Insert {
            track: 0,
            slot: 1,
            param: 0,
            kind: InsertKind::Limiter
        }
    ));
    let start = plan.lane_windows[0].rest.expect("Startwert des Effekts");
    // Die Brücke trägt den Stand ihres Reglers ein.
    let mut mirror = InsertMirror::new();
    let track = p.tracks[0].id;
    mirror.set_param(track, 1, InsertKind::Limiter, 0, -7.5);
    mirror.assign(&mut plan, &[track]);
    assert_ne!(start, -7.5);
    assert_eq!(plan.lane_windows[0].rest, Some(-7.5));
}

#[test]
fn a_track_without_clip_automation_has_no_windows() {
    let mut p = song(&[(0, 2)]);
    assert!(plan_of(&p).lane_windows.is_empty());
    p.tracks[0].clips[0].content = ClipContent::Midi { notes: Vec::new() };
    p.tracks[0].clips[0].lanes.push(pan(0.0));
    // Auch ein MIDI Clip trägt Automation.
    assert_eq!(plan_of(&p).lane_windows.len(), 1);
}

/// Pegel und Pan liegen hinter der gerenderten Datei: eingefroren wirken sie live, nicht in ihr.
#[test]
fn freezing_bakes_only_the_insert_automation_of_a_clip() {
    let audio = Arc::new(ClipAudio::mono(vec![DC; 16 * BEAT_S]));
    let rendered = |p: &Project| {
        let source = |_| Some(Source::Memory(Arc::clone(&audio)));
        let id = p.tracks[0].id;
        crate::freeze::render_track(p, id, SR, &[], (&[], None), source, &|_| {}).expect("Render")
    };
    let mut p = song(&[(0, 2)]);
    let plain = rendered(&p);
    p.tracks[0].clips[0].lanes.push(pan(0.0));
    let mut volume = lane(AutoTarget::TrackVolume(TrackId(0)), &[(0, 0.0)]);
    volume.id = LaneId(1);
    p.tracks[0].clips[0].lanes.push(volume);
    assert!(rendered(&p) == plain, "Datei ohne Pegel und Pan des Clips");
}

/// Ein Clip über vier Viertel, der sich jedes Viertel wiederholt (ADR 0087).
fn looped() -> Project {
    let mut p = song(&[(0, 4)]);
    p.tracks[0].clips[0].loop_len = Some(Tick(BEAT));
    p
}

#[test]
fn a_fade_keeps_its_shape_across_the_passes_of_a_loop() {
    use rustdaw_model::{FadeCurve, Fades};
    let mut p = looped();
    p.tracks[0].pan = -1.0;
    let ClipContent::Audio { fades, .. } = &mut p.tracks[0].clips[0].content else {
        panic!("Audio");
    };
    *fades = Fades {
        fade_in: Tick(2 * BEAT),
        fade_out: Tick(2 * BEAT),
        curve_in: FadeCurve::Exponential,
        curve_out: FadeCurve::SCurve,
    };
    let out = render(plan_of(&p), 4 * BEAT_S);
    let span = (2 * BEAT_S) as f32;
    // Abseits der Nahtblenden: je Blende zwei Durchgänge, die Kurve läuft durch.
    for i in (1000..4 * BEAT_S).step_by(1000) {
        if (i % BEAT_S) < 500 || (i % BEAT_S) > BEAT_S - 500 {
            continue;
        }
        let gain = if i < 2 * BEAT_S {
            FadeCurve::Exponential.gain(i as f32 / span)
        } else {
            FadeCurve::SCurve.gain((4 * BEAT_S - i) as f32 / span)
        };
        let [left, _] = out[i];
        assert!((left - DC * gain).abs() < 1e-3, "{i}: {left} {}", DC * gain);
    }
}

#[test]
fn clip_automation_does_not_repeat_with_the_loop() {
    let mut p = looped();
    let mut step = lane(
        AutoTarget::TrackPan(TrackId(0)),
        &[(0, 0.0), (2 * BEAT, 1.0)],
    );
    step.points[0].curve = PointCurve::Hold;
    p.tracks[0].clips[0].lanes.push(step);
    assert_eq!(sides(plan_of(&p), 4), "LLRR");
}

#[test]
fn windows_of_lanes_beyond_the_limit_are_dropped_too() {
    let limit = rustdaw_engine::PLAN_MAX_LANES;
    let mut p = song(&[]);
    let first = p.tracks[0].clone();
    p.tracks = (0..limit as u32 + 5)
        .map(|i| rustdaw_model::Track {
            id: TrackId(i),
            ..first.clone()
        })
        .collect();
    for i in 0..p.tracks.len() {
        add_clip(&mut p, i, 1, (0, BEAT, 0), 0.0);
        p.tracks[i].clips[0].lanes.push(pan(0.0));
    }
    let plan = plan_of(&p);
    assert_eq!(plan.lanes.len(), limit);
    assert_eq!(plan.lane_windows.len(), limit);
}
