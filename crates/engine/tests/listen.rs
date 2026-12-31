//! Abhörstufe (Mono, Dim), Korrelation und Spektrum Abgriff am Master Ausgang (ADR 0098).

use rustdaw_engine::{
    Command, CommandSender, Engine, InsertKind, InsertTarget, ListenControl, Track, command_queue,
};

const SR: f32 = 48_000.0;
/// Frames der Rampe von `PARAM_RAMP_MS` bei 48 kHz.
const RAMP: usize = 480;

fn sine(hz: f32) -> Vec<f32> {
    (0..48_000)
        .map(|i| 0.4 * (std::f32::consts::TAU * hz * i as f32 / SR).sin())
        .collect()
}

/// Eine Engine mit je einer Spur pro (Sample, Panorama), die auf Step 0 anschlägt.
fn engine_with(parts: Vec<(Vec<f32>, f32)>) -> (Engine, CommandSender) {
    let (tx, rx) = command_queue(SR);
    let tracks = parts
        .into_iter()
        .map(|(sample, pan)| {
            let mut steps = [false; 16];
            steps[0] = true;
            let mut track = Track::new("t", sample, steps);
            track.pan = pan;
            track
        })
        .collect();
    let mut tx = tx;
    tx.send(Command::Play).unwrap();
    (Engine::new(SR, rx, tracks), tx)
}

/// Links und rechts verschieden.
fn wide() -> (Engine, CommandSender) {
    engine_with(vec![(sine(220.0), -1.0), (sine(330.0), 1.0)])
}

fn listening(mono: bool, dim: bool) -> ListenControl {
    let control = ListenControl::default();
    control.set(mono, dim);
    control
}

fn render(engine: &mut Engine, frames: usize) -> Vec<[f32; 2]> {
    let mut out = vec![0.0f32; 2 * frames];
    engine.render(&mut out);
    out.as_chunks::<2>().0.to_vec()
}

fn bits(x: &[[f32; 2]]) -> Vec<[u32; 2]> {
    x.iter().map(|f| [f[0].to_bits(), f[1].to_bits()]).collect()
}

#[test]
fn switched_off_it_is_bit_identical() {
    let (mut plain, _tx) = wide();
    let (mut off, _tx2) = wide();
    let control = listening(false, false);
    off.set_listen(control.clone());
    assert_eq!(
        bits(&render(&mut plain, 2_000)),
        bits(&render(&mut off, 2_000))
    );
    // Nach dem Ausschalten und der Rampe wieder genau wie ohne.
    control.set(true, true);
    render(&mut plain, 2_000);
    render(&mut off, 2_000);
    control.set(false, false);
    render(&mut plain, 2 * RAMP);
    render(&mut off, 2 * RAMP);
    assert_eq!(
        bits(&render(&mut plain, 2_000)),
        bits(&render(&mut off, 2_000))
    );
}

#[test]
fn mono_and_dim_change_the_live_output_from_the_first_frame() {
    for (mono, dim) in [(true, false), (false, true), (true, true)] {
        let (mut plain, _tx) = wide();
        let (mut heard, _tx2) = wide();
        heard.set_listen(listening(mono, dim));
        let reference = render(&mut plain, 4_000);
        let out = render(&mut heard, 4_000);
        assert!(reference.iter().any(|f| (f[0] - f[1]).abs() > 0.1));
        let gain = if dim { 0.1 } else { 1.0 };
        for (r, o) in reference.iter().zip(&out) {
            let mid = 0.5 * (r[0] + r[1]);
            let want = if mono { [mid, mid] } else { *r };
            assert!((o[0] - gain * want[0]).abs() < 1e-6, "{mono} {dim}");
            assert!((o[1] - gain * want[1]).abs() < 1e-6, "{mono} {dim}");
        }
        if mono {
            assert!(out.iter().all(|f| f[0] == f[1]));
        }
    }
}

#[test]
fn switching_ramps_without_a_jump() {
    // Ein gehaltener Pegel nur links: jede Stufe im Ausgang käme von der Abhörstufe.
    let (mut engine, _tx) = engine_with(vec![(vec![0.5; 96_000], -1.0)]);
    let control = ListenControl::default();
    engine.set_listen(control.clone());
    let level = render(&mut engine, 9_600)[9_599][0];
    assert!(level > 0.1);
    let mut all = render(&mut engine, 64);
    for (mono, dim) in [(true, false), (true, true), (false, true), (false, false)] {
        control.set(mono, dim);
        all.extend(render(&mut engine, 4 * RAMP));
        let end = all[all.len() - 1];
        let gain = if dim { 0.1 } else { 1.0 };
        let want = if mono { [0.5, 0.5] } else { [1.0, 0.0] };
        assert!((end[0] - level * gain * want[0]).abs() < 1e-5, "{end:?}");
        assert!((end[1] - level * gain * want[1]).abs() < 1e-5, "{end:?}");
    }
    let bound = level / RAMP as f32 * 1.2;
    for pair in all.windows(2) {
        for side in 0..2 {
            assert!((pair[1][side] - pair[0][side]).abs() <= bound, "{pair:?}");
        }
    }
}

#[test]
fn meters_taps_and_correlation_do_not_see_the_listen_stage() {
    let run = |listen: Option<ListenControl>| {
        let (mut engine, _tx) = wide();
        if let Some(control) = listen {
            engine.set_listen(control);
        }
        let mut tap = engine.take_master_tap().unwrap();
        let mut capture = engine.take_capture_tap().unwrap();
        let mut spectrum = engine.take_output_analysis_tap().unwrap();
        spectrum.set_request(Some((InsertTarget::Master, 0)));
        let meters = engine.meters();
        let correlation = engine.correlation();
        render(&mut engine, 4_000);
        let mut a = vec![0.0f32; 2 * 8_192];
        let mut b = a.clone();
        let mut c = a.clone();
        let n = tap.read(&mut a);
        assert_eq!(capture.read(&mut b), n);
        assert_eq!(spectrum.read(&mut c), n);
        let master = meters.take_master();
        (a, b, c, format!("{master:?}"), correlation.read())
    };
    assert!(run(None) == run(Some(listening(true, true))));
}

#[test]
fn the_output_spectrum_tap_needs_no_master_plugin_and_takes_nothing_from_the_eq() {
    let (mut engine, mut tx) = wide();
    let mut output = engine.take_output_analysis_tap().expect("einmal abholbar");
    assert!(engine.take_output_analysis_tap().is_none());
    let mut master = engine.take_master_tap().unwrap();
    let mut buf = vec![0.0f32; 2 * 4_096];
    render(&mut engine, 1_000);
    assert_eq!(output.read(&mut buf), 0, "aus, solange niemand schaut");
    master.read(&mut buf);

    output.set_request(Some((InsertTarget::Master, 0)));
    render(&mut engine, 1_000);
    let mut pairs = vec![0.0f32; 2 * 4_096];
    assert_eq!(output.read(&mut pairs), 1_000);
    assert_eq!(master.read(&mut buf), 1_000);
    for (p, f) in pairs
        .as_chunks::<2>()
        .0
        .iter()
        .zip(buf.as_chunks::<2>().0)
        .take(1_000)
    {
        assert_eq!(p[1], 0.5 * (f[0] + f[1]), "Mittel des Master Ausgangs");
    }

    // Ein EQ Fenster am Master hat seine eigene Sonde, beide liefern.
    let mut eq = engine.take_analysis_tap().unwrap();
    tx.send(Command::SetInsertKind {
        target: InsertTarget::Master,
        slot: 0,
        kind: Some(InsertKind::Eq),
    })
    .unwrap();
    eq.set_request(Some((InsertTarget::Master, 0)));
    render(&mut engine, 1_000);
    assert_eq!(eq.read(&mut pairs), 1_000);
    assert_eq!(output.read(&mut pairs), 1_000);

    output.set_request(None);
    render(&mut engine, 1_000);
    assert_eq!(output.read(&mut pairs), 0);
    assert_eq!(eq.read(&mut pairs), 1_000);
}

#[test]
fn correlation_is_one_for_equal_sides_zero_for_unrelated_and_nothing_for_silence() {
    let (mut engine, mut tx) = engine_with(vec![(sine(220.0), 0.0)]);
    let reader = engine.correlation();
    assert_eq!(reader.read(), None, "vor dem ersten Ton");
    render(&mut engine, 24_000);
    assert!((reader.read().unwrap() - 1.0).abs() < 1e-4);
    tx.send(Command::Stop).unwrap();
    render(&mut engine, 6 * 48_000);
    assert_eq!(reader.read(), None, "Stille");

    let (mut engine, _tx) = wide();
    let reader = engine.correlation();
    render(&mut engine, 48_000);
    let value = reader.read().unwrap();
    assert!(value.abs() < 0.05, "{value}");
}
