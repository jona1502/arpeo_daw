//! Offline Render Tests fuer Unterspuren (`PlanTrack::layer`): eine Unterspur gibt vor den
//! Inserts in die Hauptspur, sie hat eigenen Pegel, Pan, Stumm und Solo.
//!
//! Der wichtigste Massstab: zwei Clips auf Haupt- und Unterspur klingen wie zwei ueberlappende
//! Clips auf einer Spur, bitgleich.

mod note_probe;
mod switched;

use std::sync::Arc;

use rustdaw_engine::{
    AudioRegion, ClipAudio, Command, CommandSender, Engine, Guide, InsertKind, InsertTarget,
    LANE_SILENT_DB, MonitorControl, MonitorInput, PARAM_RAMP_MS, PLAN_FADE_FRAMES, PLAN_MIX_TRACKS,
    Plan, PlanKey, PlanLane, PlanPoint, PlanSend, PlanTarget, PlanTrack, PlanTrackValue,
    TempoTable, demo_engine,
};
use rustdaw_model::PointCurve;

const SR: u32 = 48_000;
const TOL: f32 = 1e-5;
const LONG: usize = 100_000;
const BLOCKS: [usize; 4] = [1, 37, 256, 1000];
/// Faktor je Seite in der Mitte, gleiche Leistung.
const CENTER: f32 = std::f32::consts::FRAC_1_SQRT_2;

fn region(track: usize, start: u64, samples: Vec<f32>) -> AudioRegion {
    AudioRegion {
        stream_slot: None,
        fade: Default::default(),
        start_sample: start,
        len_samples: samples.len() as u64,
        source_offset_samples: 0,
        gain: 1.0,
        track,
        audio: Arc::new(ClipAudio::mono(samples)),
    }
}

fn dc(track: usize, level: f32) -> AudioRegion {
    region(track, 0, vec![level; LONG])
}

fn sine(level: f32, hz: f32, len: usize) -> Vec<f32> {
    (0..len)
        .map(|i| level * (std::f32::consts::TAU * hz * i as f32 / SR as f32).sin())
        .collect()
}

/// Hauptspur oder gewoehnliche Spur mit der Kette `chain`.
fn main_track(chain: usize) -> PlanTrack {
    PlanTrack {
        inserts: Some(chain),
        ..PlanTrack::default()
    }
}

/// Unterspur der Spur `parent`.
fn layer(parent: usize, chain: usize) -> PlanTrack {
    PlanTrack {
        layer: true,
        output: Some(parent),
        inserts: Some(chain),
        ..PlanTrack::default()
    }
}

fn panned(pan: f32, t: PlanTrack) -> PlanTrack {
    PlanTrack { pan, ..t }
}

fn gained(gain: f32, t: PlanTrack) -> PlanTrack {
    PlanTrack { gain, ..t }
}

fn plan(id: u32, tracks: Vec<PlanTrack>, regions: Vec<AudioRegion>) -> Box<Plan> {
    let mut p = Plan::new(id, SR);
    p.tempo = TempoTable::constant(1.0);
    p.tracks = tracks;
    p.regions = regions;
    Box::new(p)
}

fn send(target: usize, level: f32, pre_fader: bool) -> Option<PlanSend> {
    Some(PlanSend {
        target,
        level,
        pre_fader,
        pan: 0.0,
    })
}

fn insert(tx: &mut CommandSender, target: InsertTarget, slot: usize, kind: InsertKind) {
    tx.send(Command::SetInsertKind {
        target,
        slot,
        kind: Some(kind),
    })
    .unwrap();
    if kind == InsertKind::Denoise {
        tx.send(Command::SetInsertParam {
            target,
            slot,
            param: 0,
            value: 0.0,
        })
        .unwrap();
    }
}

fn set(tx: &mut CommandSender, track: usize, value: PlanTrackValue) {
    tx.send(Command::SetPlanTrack { track, value }).unwrap();
}

/// Engine mit Master 1 und Plan, spielt ab dem ersten Frame.
fn start(p: Box<Plan>, more: impl Fn(&mut CommandSender)) -> (Engine, CommandSender) {
    let (mut e, mut tx) = demo_engine(SR as f32);
    tx.send(Command::SetMaster(1.0)).unwrap();
    more(&mut tx);
    tx.set_plan(p).unwrap();
    tx.send(Command::Play).unwrap();
    e.prepare();
    (e, tx)
}

/// Wie [`start`], schon ueber Latenz und Einblendung hinweg.
fn playing(p: Box<Plan>) -> (Engine, CommandSender) {
    let (mut e, tx) = start(p, |_| ());
    let settle = e.latency_samples() + PLAN_FADE_FRAMES as usize + 10;
    render(&mut e, settle, 256);
    (e, tx)
}

fn render(e: &mut Engine, frames: usize, block: usize) -> Vec<[f32; 2]> {
    let mut out = vec![0.0f32; 2 * frames];
    for b in out.chunks_mut(2 * block) {
        e.render(b);
    }
    out.as_chunks::<2>().0.to_vec()
}

/// Rendert bis die Rampen stehen und gibt das letzte Frame.
fn settled(e: &mut Engine) -> [f32; 2] {
    let out = render(e, 2_048, 256);
    out[out.len() - 1]
}

fn assert_frame(got: [f32; 2], left: f32, right: f32, what: &str) {
    assert!(
        (got[0] - left).abs() <= TOL && (got[1] - right).abs() <= TOL,
        "{what}: {got:?} statt [{left}, {right}]"
    );
}

/// Groesster Schritt von Frame zu Frame.
fn steepest(out: &[[f32; 2]]) -> f32 {
    out.windows(2)
        .flat_map(|w| [(w[1][0] - w[0][0]).abs(), (w[1][1] - w[0][1]).abs()])
        .fold(0.0, f32::max)
}

/// Groesster Schritt zweier Rampen in Reihe (Unterspur und Hauptspur, wie Quelle und Bus) ueber
/// `PARAM_RAMP_MS` fuer einen Pegel `level`, mit etwas Luft.
fn ramp_step(level: f32) -> f32 {
    2.2 * level / (PARAM_RAMP_MS / 1000.0 * SR as f32)
}

fn assert_same(a: &[[f32; 2]], b: &[[f32; 2]], what: &str) {
    assert_eq!(a.len(), b.len(), "{what}");
    for (i, (x, y)) in a.iter().zip(b).enumerate() {
        assert!(
            x[0].to_bits() == y[0].to_bits() && x[1].to_bits() == y[1].to_bits(),
            "{what}, Frame {i}: {x:?} statt {y:?}"
        );
    }
    assert!(a.iter().any(|f| f[0] != 0.0), "{what}: es klingt nichts");
}

// Gleicher Klang wie auf einer Spur.

/// Wie die Hauptspur verdrahtet ist.
#[derive(Clone, Copy, Debug)]
enum Rig {
    /// Nur Pegel und Pan.
    Plain,
    /// Nichtlinearer Effekt auf der Hauptspur: summiert wird davor.
    Saturated,
    /// Kompressor mit Sidechain von einer Spur mit Latenz.
    Keyed,
    /// Effekt mit Latenz auf der Hauptspur, Pre und Post Sends in einen Bus mit Latenz.
    Latent,
    /// Die Hauptspur gibt in einen Bus aus.
    Grouped,
}

const RIGS: [Rig; 5] = [
    Rig::Plain,
    Rig::Saturated,
    Rig::Keyed,
    Rig::Latent,
    Rig::Grouped,
];

/// Zwei Clips, auf einer Spur oder auf Hauptspur und Unterspur. Hinter der Familie liegen ein Bus
/// (Kette 3) und eine Quelle (Kette 4).
fn two_clips(rig: Rig, split: bool, block: usize) -> Vec<[f32; 2]> {
    let first = if split { 2 } else { 1 };
    let (bus, source) = (first, first + 1);
    let mut main = gained(0.7, panned(0.3, main_track(0)));
    if matches!(rig, Rig::Latent) {
        main.sends[0] = send(bus, 0.5, true);
        main.sends[1] = send(bus, 0.25, false);
    }
    if matches!(rig, Rig::Grouped) {
        main.output = Some(bus);
    }
    let mut tracks = vec![main];
    if split {
        tracks.push(layer(0, 1));
    }
    tracks.push(gained(0.8, main_track(3)));
    tracks.push(panned(1.0, main_track(4)));
    let regions = vec![
        region(0, 0, sine(0.3, 220.0, 20_000)),
        region(usize::from(split), 3_000, sine(0.25, 331.0, 12_000)),
        region(source, 0, sine(0.2, 90.0, 25_000)),
    ];
    let mut p = plan(1, tracks, regions);
    if matches!(rig, Rig::Keyed) {
        p.keys = vec![PlanKey {
            track: 0,
            slot: 0,
            source,
        }];
    }
    let (mut e, _tx) = start(p, |tx| {
        let main = InsertTarget::Plan(0);
        match rig {
            Rig::Plain | Rig::Grouped => {}
            Rig::Saturated => insert(tx, main, 0, InsertKind::Saturation),
            Rig::Keyed => {
                insert(tx, main, 0, InsertKind::Compressor);
                insert(tx, InsertTarget::Plan(4), 0, InsertKind::Denoise);
            }
            Rig::Latent => {
                insert(tx, main, 0, InsertKind::Saturation);
                insert(tx, main, 1, InsertKind::Denoise);
                insert(tx, InsertTarget::Plan(3), 0, InsertKind::Denoise);
            }
        }
    });
    render(&mut e, 30_000, block)
}

#[test]
fn a_layer_sounds_exactly_like_an_overlapping_clip_on_the_main_track() {
    for rig in RIGS {
        for block in BLOCKS {
            let one = two_clips(rig, false, block);
            let two = two_clips(rig, true, block);
            assert_same(&two, &one, &format!("{rig:?}, Block {block}"));
        }
    }
}

#[test]
fn a_saturation_on_the_main_track_sees_the_sum() {
    // Gegenprobe zum Test davor: der Effekt ist hoerbar nichtlinear.
    let level = |a: f32, b: f32| {
        let p = plan(
            1,
            vec![main_track(0), layer(0, 1)],
            vec![dc(0, a), dc(1, b)],
        );
        let (mut e, _tx) = start(p, |tx| {
            insert(tx, InsertTarget::Plan(0), 0, InsertKind::Saturation);
        });
        render(&mut e, 4_000, 256)[3_999][0]
    };
    let sum = level(0.3, 0.3);
    assert!((sum - level(0.6, 0.0)).abs() <= TOL);
    assert!((sum - 2.0 * level(0.3, 0.0)).abs() > 0.01, "{sum}");
}

// Pegel und Pan.

/// Ausgang einer Familie mit `a` auf der Unterspur, Hauptspur in der Mitte.
fn layer_alone(t: PlanTrack) -> (Engine, CommandSender) {
    playing(plan(
        1,
        vec![main_track(0), t],
        vec![dc(0, 0.0), dc(1, 0.4)],
    ))
}

#[test]
fn a_layer_at_unity_and_center_loses_no_level() {
    let (mut e, _tx) = layer_alone(layer(0, 1));
    let want = 0.4 * CENTER;
    assert_frame(settled(&mut e), want, want, "Mitte");
}

#[test]
fn the_pan_of_a_layer_is_a_balance() {
    for (pan, l, r) in [
        (-1.0, 1.0, 0.0),
        (-0.5, 1.0, 0.5),
        (0.0, 1.0, 1.0),
        (0.25, 0.75, 1.0),
        (1.0, 0.0, 1.0),
    ] {
        let want = [0.4 * CENTER * l, 0.4 * CENTER * r];
        // Aus dem Plan.
        let (mut e, _tx) = layer_alone(panned(pan, layer(0, 1)));
        assert_frame(settled(&mut e), want[0], want[1], &format!("Plan {pan}"));
        // Live geaendert.
        let (mut e, mut tx) = layer_alone(layer(0, 1));
        set(&mut tx, 1, PlanTrackValue::Pan(pan));
        set(&mut tx, 1, PlanTrackValue::Gain(0.5));
        assert_frame(
            settled(&mut e),
            0.5 * want[0],
            0.5 * want[1],
            &format!("live {pan}"),
        );
    }
}

fn hold(id: u32, target: PlanTarget, value: f32) -> PlanLane {
    PlanLane {
        id,
        target,
        points: Box::new([PlanPoint {
            sample: 0,
            value,
            curve: PointCurve::Hold,
        }]),
        scale: None,
    }
}

#[test]
fn automation_on_a_layer_follows_the_same_law() {
    let lanes = vec![
        hold(1, PlanTarget::TrackVolume(1), -6.020_6),
        hold(2, PlanTarget::TrackPan(1), 0.5),
    ];
    let mut p = plan(
        1,
        vec![main_track(0), layer(0, 1)],
        vec![dc(0, 0.0), dc(1, 0.4)],
    );
    p.lanes = lanes;
    let (mut e, mut tx) = playing(p);
    let want = 0.4 * 0.5 * CENTER;
    assert_frame(settled(&mut e), 0.5 * want, want, "Lanes");
    // Override: der Live Wert gilt, und auch er ist eine Balance.
    tx.send(Command::SetLaneOverride { lane: 2, on: true })
        .unwrap();
    set(&mut tx, 1, PlanTrackValue::Pan(0.0));
    assert_frame(settled(&mut e), want, want, "Override");
}

#[test]
fn a_pan_lane_sweeping_a_layer_never_dips() {
    // Von hart links nach Mitte: links bleibt voll, rechts steigt linear.
    let mut p = plan(
        1,
        vec![main_track(0), layer(0, 1)],
        vec![dc(0, 0.0), dc(1, 0.4)],
    );
    p.lanes = vec![PlanLane {
        id: 1,
        target: PlanTarget::TrackPan(1),
        points: Box::new([
            PlanPoint {
                sample: 0,
                value: -1.0,
                curve: PointCurve::Linear,
            },
            PlanPoint {
                sample: 20_000,
                value: 0.0,
                curve: PointCurve::Linear,
            },
        ]),
        scale: None,
    }];
    let (mut e, _tx) = start(p, |_| ());
    let out = render(&mut e, 20_000, 256);
    let want = 0.4 * CENTER;
    for f in &out[1_000..] {
        assert!((f[0] - want).abs() <= TOL, "links {f:?}");
    }
    assert!(out[10_000][1] > 0.4 * want && out[10_000][1] < 0.6 * want);
}

// Stumm und Solo.

const A: f32 = 0.1;
const B: f32 = 0.2;
const C: f32 = 0.04;
const D: f32 = 0.3;

/// Familie (Hauptspur `A`, Unterspuren `B` und `C`) links, eine fremde Spur `D` rechts.
fn family() -> Box<Plan> {
    let mut p = plan(
        1,
        vec![
            panned(-1.0, main_track(0)),
            layer(0, 1),
            layer(0, 2),
            panned(1.0, main_track(3)),
        ],
        vec![dc(0, A), dc(1, B), dc(2, C), dc(3, D)],
    );
    // Alle Kombinationen dauern laenger als die Clips.
    p.song_end = Some(LONG as u64);
    p
}

#[test]
fn every_combination_of_mute_and_solo() {
    let (mut e, mut tx) = playing(family());
    for bits in 0..256u32 {
        let mute: [bool; 4] = std::array::from_fn(|i| bits & (1 << i) != 0);
        let solo: [bool; 4] = std::array::from_fn(|i| bits & (16 << i) != 0);
        for i in 0..4 {
            set(&mut tx, i, PlanTrackValue::Mute(mute[i]));
            set(&mut tx, i, PlanTrackValue::Solo(solo[i]));
        }
        let any = solo.contains(&true);
        let family_heard = !mute[0] && (!any || solo[0] || solo[1] || solo[2]);
        // Solo auf einer Unterspur: die Hauptspur selbst schweigt, ausser sie hat auch Solo.
        let own = family_heard && (!any || solo[0]);
        let heard = |i: usize| family_heard && !mute[i] && (!any || solo[0] || solo[i]);
        let pick = |on: bool, v: f32| if on { v } else { 0.0 };
        let left = pick(own, A) + pick(heard(1), B) + pick(heard(2), C);
        let right = pick(!mute[3] && (!any || solo[3]), D);
        assert_frame(
            settled(&mut e),
            left,
            right,
            &format!("Mute {mute:?}, Solo {solo:?}"),
        );
    }
}

#[test]
fn a_solo_layer_is_heard_through_a_soloed_group_and_its_sends() {
    // Familie in den Bus 2, mit Pre und Post Send in den Bus 3 (rechts).
    let mut main = panned(-1.0, main_track(0));
    main.output = Some(2);
    main.sends[0] = send(3, 1.0, true);
    main.sends[1] = send(3, 1.0, false);
    let p = plan(
        1,
        vec![
            main,
            layer(0, 1),
            panned(-1.0, main_track(2)),
            panned(1.0, main_track(3)),
        ],
        vec![dc(0, A), dc(1, B)],
    );
    let (mut e, mut tx) = playing(p);
    // Der Pre Send traegt die Mitte mit gleicher Leistung nicht, er greift vor dem Pan ab. Auf
    // dem rechten Bus bleibt davon die rechte Seite, der Post Send liegt ganz links.
    assert_frame(settled(&mut e), A + B, A + B, "alles");
    set(&mut tx, 1, PlanTrackValue::Solo(true));
    assert_frame(settled(&mut e), B, B, "Solo Unterspur");
    // Solo auf dem Gruppenbus: die Familie ist ganz da, trotz Solo der Unterspur.
    set(&mut tx, 2, PlanTrackValue::Solo(true));
    assert_frame(settled(&mut e), A + B, A + B, "Solo Gruppe dazu");
    set(&mut tx, 1, PlanTrackValue::Solo(false));
    // Ohne sie bleibt das Send Ziel stumm, wie bei jeder Spur in einem Solo Bus.
    assert_frame(settled(&mut e), A + B, 0.0, "Solo Gruppe");
}

#[test]
fn a_mute_lane_on_the_main_track_silences_the_family_and_one_on_a_layer_only_it() {
    for (target, left) in [(0, 0.0), (1, A + C), (2, A + B)] {
        let mut p = family();
        p.lanes = vec![hold(1, PlanTarget::TrackMute(target), 1.0)];
        let (mut e, _tx) = playing(p);
        assert_frame(settled(&mut e), left, D, &format!("Mute Lane {target}"));
    }
}

#[test]
fn switching_solo_and_mute_neither_clicks_nor_flashes() {
    let level = A + B + C;
    let steps: &[&[(usize, PlanTrackValue)]] = &[
        &[(1, PlanTrackValue::Solo(true))],
        &[(1, PlanTrackValue::Solo(false))],
        &[(3, PlanTrackValue::Solo(true))],
        // Von "fremde Spur solo" auf "Unterspur solo": die Hauptspur darf nicht aufblitzen.
        &[
            (3, PlanTrackValue::Solo(false)),
            (1, PlanTrackValue::Solo(true)),
        ],
        // Und zurueck.
        &[
            (1, PlanTrackValue::Solo(false)),
            (3, PlanTrackValue::Solo(true)),
        ],
        &[(3, PlanTrackValue::Solo(false))],
        &[(0, PlanTrackValue::Mute(true))],
        &[(1, PlanTrackValue::Solo(true))],
        &[(0, PlanTrackValue::Mute(false))],
        &[(0, PlanTrackValue::Solo(true))],
        &[(0, PlanTrackValue::Solo(false))],
        &[(2, PlanTrackValue::Solo(true))],
        &[
            (1, PlanTrackValue::Solo(false)),
            (2, PlanTrackValue::Solo(false)),
        ],
    ];
    for block in BLOCKS {
        let (mut e, mut tx) = playing(family());
        let mut before = settled(&mut e)[0];
        for (k, step) in steps.iter().enumerate() {
            for &(track, value) in *step {
                set(&mut tx, track, value);
            }
            let out = render(&mut e, 2_048, block);
            let after = out[out.len() - 1][0];
            let mut all = vec![[before, 0.0]];
            all.extend(out.iter().map(|f| [f[0], 0.0]));
            let s = steepest(&all);
            assert!(s <= ramp_step(level), "Schritt {k}, Block {block}: {s}");
            let top = before.max(after) + TOL;
            for f in &out {
                assert!(f[0] <= top, "Schritt {k}, Block {block}: {f:?} ueber {top}");
            }
            before = after;
        }
    }
}

/// Familie mit schiefen Werten, so dass Balance, gleiche Leistung und Pegel sich unterscheiden.
fn skewed(id: u32, solo: bool) -> Box<Plan> {
    let mut p = plan(
        id,
        vec![
            gained(0.7, panned(0.3, main_track(0))),
            gained(0.8, panned(-0.4, layer(0, 1))),
            gained(0.6, panned(0.5, layer(0, 2))),
        ],
        vec![dc(0, A), dc(1, B), dc(2, C)],
    );
    p.tracks[1].solo = solo;
    p
}

/// Ausgang der Hauptspur von [`skewed`] fuer das, was links und rechts in ihrem Bus liegt.
fn through_main(left: f32, right: f32) -> [f32; 2] {
    let angle = 1.3 * std::f32::consts::FRAC_PI_4;
    [0.7 * angle.cos() * left, 0.7 * angle.sin() * right]
}

#[test]
fn a_plan_swap_keeps_the_family_without_clicks() {
    // Unterspur 1: Balance -0.4 bei 0.8, Unterspur 2: Balance 0.5 bei 0.6.
    let first = [0.8 * B, 0.8 * 0.6 * B];
    let second = [0.6 * 0.5 * C, 0.6 * C];
    let all = through_main(A + first[0] + second[0], A + first[1] + second[1]);
    let solo = through_main(first[0], first[1]);
    let main = through_main(A, A);
    // Ohne Unterspuren, nur die Hauptspur.
    let without = |id: u32| {
        plan(
            id,
            vec![gained(0.7, panned(0.3, main_track(0)))],
            vec![dc(0, A)],
        )
    };
    let (mut e, mut tx) = playing(without(1));
    let mut out = render(&mut e, 2_048, 256);
    for (next, want) in [
        (skewed(2, false), all),
        (skewed(3, true), solo),
        // Die Unterspur mit Solo verschwindet samt den anderen.
        (without(4), main),
        (skewed(5, true), solo),
        (skewed(6, false), all),
    ] {
        tx.set_plan(next).unwrap();
        out.extend(render(&mut e, 2_048, 256));
        assert_frame(out[out.len() - 1], want[0], want[1], "nach dem Wechsel");
    }
    // Ein Planwechsel blendet ueber `PLAN_FADE_FRAMES` ueber, das ist die steilste Stufe.
    let limit = 1.5 * (A + B + C) / PLAN_FADE_FRAMES as f32;
    let s = steepest(&out);
    assert!(s <= limit, "{s} ueber {limit}");
}

/// Alle Frames liegen bei `want`.
fn assert_steady(out: &[[f32; 2]], want: [f32; 2], what: &str) {
    for (i, f) in out.iter().enumerate() {
        assert_frame(*f, want[0], want[1], &format!("{what}, Frame {i}"));
    }
}

/// Die Spuren aus `tracks` mit den Kettennummern wie von der app: jede Spur behaelt ihre. `ids`
/// sind die Kettennummern, 0 bis 2 die Familie, 3 eine stumme Spur davor, 4 eine dahinter.
fn arranged(id: u32, ids: &[usize], solo: bool) -> Box<Plan> {
    let main = ids.iter().position(|&c| c == 0).unwrap_or(0);
    let tracks = ids
        .iter()
        .map(|&c| match c {
            0 => panned(-1.0, main_track(0)),
            1 => PlanTrack {
                solo,
                ..layer(main, 1)
            },
            2 => layer(main, 2),
            c => panned(1.0, main_track(c)),
        })
        .collect();
    let level = [0.35, 0.1, 0.04, 0.0, 0.3];
    let regions = ids
        .iter()
        .enumerate()
        .map(|(i, &c)| dc(i, level[c]))
        .collect();
    plan(id, tracks, regions)
}

#[test]
fn inserting_and_removing_tracks_around_a_family_moves_nothing() {
    // Mit Latenz (auf der Spur dahinter) und ohne.
    for latent in [false, true] {
        for solo in [false, true] {
            for block in [1usize, 37, 256, 1000] {
                let left = if solo { 0.1 } else { 0.35 + 0.1 + 0.04 };
                let right = if solo { 0.0 } else { 0.3 };
                let (mut e, mut tx) = start(arranged(1, &[0, 1, 2, 4], solo), |tx| {
                    if latent {
                        insert(tx, InsertTarget::Plan(4), 0, InsertKind::Denoise);
                    }
                });
                render(&mut e, 4_000, 256);
                let what = format!("Latenz {latent}, Solo {solo}, Block {block}");
                // Spur davor einfuegen, wieder entfernen, eine zweite Unterspur dazwischen.
                for (k, ids) in [
                    &[3, 0, 1, 2, 4][..],
                    &[0, 1, 2, 4],
                    &[3, 0, 1, 2, 4],
                    &[0, 1, 2, 4],
                ]
                .into_iter()
                .enumerate()
                {
                    tx.set_plan(arranged(k as u32 + 2, ids, solo)).unwrap();
                    let out = render(&mut e, 2_048, block);
                    assert_steady(&out, [left, right], &format!("{what}, Wechsel {k}"));
                }
            }
        }
    }
}

#[test]
fn the_first_layer_of_a_playing_project_moves_nothing() {
    // Beim Aufnehmen erscheint die Unterspur hinter der Hauptspur, die Spur dahinter rueckt.
    let (mut e, mut tx) = playing(arranged(1, &[0, 4], false));
    render(&mut e, 2_048, 256);
    let mut next = arranged(2, &[0, 1, 4], false);
    next.regions.retain(|r| r.track != 1);
    tx.set_plan(next).unwrap();
    assert_steady(&render(&mut e, 2_048, 256), [0.35, 0.3], "erste Unterspur");
}

// Geloeschte Unterspuren.

/// Hauptspur links (Kette 0, `gain`) mit Unterspur (Kette 1), bei `behind` mit einer Spur rechts
/// (Kette 2) dahinter. `keep` sind die Ketten, die bleiben.
fn doomed(id: u32, gain: f32, behind: bool, keep: &[usize]) -> Box<Plan> {
    let all = [
        (0, gained(gain, panned(-1.0, main_track(0))), 0.1),
        (1, layer(0, 1), 0.4),
        (2, panned(1.0, main_track(2)), 0.3),
    ];
    let kept: Vec<_> = all
        .into_iter()
        .filter(|(c, ..)| keep.contains(c) && (*c != 2 || behind))
        .collect();
    let regions = kept
        .iter()
        .enumerate()
        .map(|(i, &(.., level))| dc(i, level))
        .collect();
    plan(id, kept.into_iter().map(|(_, t, _)| t).collect(), regions)
}

#[test]
fn a_deleted_layer_never_gets_louder_than_before() {
    // Haupt stumm, -40 dB, -20 dB und offen.
    for gain in [0.0, 0.01, 0.1, 1.0] {
        // Ohne Latenz, mit Latenz auf der Hauptspur, mit Latenz auf der Spur dahinter.
        for latent in [None, Some(0), Some(2)] {
            for (behind, keep) in [
                (false, &[0][..]),
                (true, &[0, 2]),
                // Die ganze Familie.
                (true, &[2]),
            ] {
                for block in [1usize, 37, 256, 1000] {
                    let what = format!(
                        "Pegel {gain}, Latenz {latent:?}, dahinter {behind}, bleibt {keep:?}, \
                         Block {block}"
                    );
                    let (mut e, mut tx) = start(doomed(1, gain, behind, &[0, 1, 2]), |tx| {
                        if let Some(chain) = latent {
                            insert(tx, InsertTarget::Plan(chain), 0, InsertKind::Denoise);
                        }
                    });
                    render(&mut e, 4_000, 256);
                    let before = settled(&mut e);
                    tx.set_plan(doomed(2, gain, behind, keep)).unwrap();
                    let out = render(&mut e, 2_048, block);
                    for (i, f) in out.iter().enumerate() {
                        assert!(
                            f[0] <= before[0] + TOL && f[1] <= before[1] + TOL,
                            "{what}, Frame {i}: {f:?} ueber {before:?}"
                        );
                    }
                    let left = if keep.contains(&0) { 0.1 * gain } else { 0.0 };
                    let right = if behind { 0.3 } else { 0.0 };
                    assert_frame(out[out.len() - 1], left, right, &what);
                }
            }
        }
    }
}

// Latenzausgleich.

/// Position des Impulses im Song, hinter der Einblendung.
const AT: u64 = 1_000;

fn hits(out: &[[f32; 2]], side: usize) -> Vec<usize> {
    (0..out.len())
        .filter(|&i| out[i][side].abs() > 0.01)
        .collect()
}

#[test]
fn layer_and_main_clip_meet_on_the_sample_with_latency_on_the_main_track_and_its_key() {
    for block in BLOCKS {
        // Hauptspur links mit Latenz und Sidechain Quelle mit noch mehr Latenz, fremde Spur
        // rechts.
        let mut main = panned(-1.0, main_track(0));
        main.sends[0] = send(3, 1.0, false);
        let mut p = plan(
            1,
            vec![
                main,
                layer(0, 1),
                panned(1.0, main_track(2)),
                panned(1.0, main_track(3)),
                gained(0.0, main_track(4)),
            ],
            vec![
                region(0, AT, vec![0.1]),
                region(1, AT, vec![0.2]),
                region(2, AT, vec![0.25]),
                region(4, AT, vec![0.25]),
            ],
        );
        p.keys = vec![PlanKey {
            track: 0,
            slot: 1,
            source: 4,
        }];
        let (mut e, _tx) = start(p, |tx| {
            insert(tx, InsertTarget::Plan(0), 0, InsertKind::Denoise);
            insert(tx, InsertTarget::Plan(0), 1, InsertKind::Compressor);
            for slot in 0..3 {
                insert(tx, InsertTarget::Plan(4), slot, InsertKind::Denoise);
            }
        });
        let want = AT as usize + e.latency_samples();
        let out = render(&mut e, want + 3_000, block);
        assert_eq!(hits(&out, 0), [want], "links, Block {block}");
        assert_eq!(hits(&out, 1), [want], "rechts, Block {block}");
    }
}

// Mithoeren.

const INPUT_BLOCK: usize = 256;

/// Engine mit Plan und Eingang, `monitored` wird mitgehoert. Rendert Bloecke eines wechselnden
/// Signals.
fn sing(
    p: Box<Plan>,
    monitored: usize,
    play: bool,
    more: impl Fn(&mut CommandSender),
) -> Vec<[f32; 2]> {
    let (mut e, mut tx) = demo_engine(SR as f32);
    let (mut input, ctl): (MonitorInput, MonitorControl) = e.take_monitor().unwrap();
    tx.send(Command::SetMaster(1.0)).unwrap();
    more(&mut tx);
    tx.set_plan(p).unwrap();
    ctl.set_track(monitored, true);
    e.prepare();
    if play {
        tx.send(Command::Play).unwrap();
    }
    let voice = sine(0.3, 517.0, 80 * INPUT_BLOCK);
    let mut out = Vec::new();
    for block in voice.chunks(INPUT_BLOCK) {
        let data: Vec<f32> = block.iter().flat_map(|&s| [s, s]).collect();
        input.push(&data, 2);
        out.extend(render(&mut e, INPUT_BLOCK, INPUT_BLOCK));
    }
    out
}

/// Hauptspur (Kette 0), bei `split` mit Unterspur, dazu eine Spur mit viel Latenz (Kette 5), die
/// Spur `quiet` mit Inhalt, sonst spielte das Testmuster.
fn booth(split: bool, clip: bool, key: bool) -> Box<Plan> {
    let mut tracks = vec![panned(0.3, main_track(0))];
    if split {
        tracks.push(layer(0, 1));
    }
    let other = tracks.len();
    tracks.push(panned(1.0, main_track(5)));
    let mut regions = vec![region(other, 0, sine(0.1, 90.0, 30_000))];
    if clip {
        regions.push(region(0, 0, sine(0.2, 220.0, 30_000)));
    }
    let mut p = plan(1, tracks, regions);
    if key {
        p.keys = vec![PlanKey {
            track: 0,
            slot: 1,
            source: other,
        }];
    }
    Box::new(*p)
}

#[test]
fn a_monitored_layer_sounds_like_the_monitored_main_track() {
    for live in [false, true] {
        for (clip, key, play) in [
            (false, false, false),
            (false, false, true),
            (true, false, true),
            (false, true, false),
            (true, true, true),
        ] {
            let fx = |tx: &mut CommandSender| {
                tx.install(InsertTarget::Plan(0), 0, switched::switched())
                    .unwrap();
                if key {
                    insert(tx, InsertTarget::Plan(0), 1, InsertKind::Compressor);
                }
                tx.install(InsertTarget::Plan(5), 0, switched::delay(1_024))
                    .unwrap();
                tx.send(Command::SetInsertParam {
                    target: InsertTarget::Plan(0),
                    slot: 0,
                    param: switched::LIVE,
                    value: f32::from(u8::from(live)),
                })
                .unwrap();
            };
            let one = sing(booth(false, clip, key), 0, play, fx);
            let two = sing(booth(true, clip, key), 1, play, fx);
            let what = format!("Live {live}, Clip {clip}, Key {key}, Play {play}");
            assert_same(&two, &one, &what);
        }
    }
}

/// Noten fuer den Pruef Effekt, kurz und verschieden lang.
fn melody() -> Vec<(u64, u64, u8)> {
    (0..30u64)
        .map(|i| (700 + i * 800, 1_100 + i * 800 + i * 7, 40 + (i % 20) as u8))
        .collect()
}

fn with_melody(mut p: Box<Plan>) -> Box<Plan> {
    p.guides = vec![Guide::new(note_probe::SOURCE, SR, melody())];
    p
}

#[test]
fn tune_on_the_main_track_gets_the_melody_for_a_layer_like_for_the_main_track() {
    let fx = |tx: &mut CommandSender| {
        tx.install(InsertTarget::Plan(0), 0, note_probe::probe(0))
            .unwrap();
        insert(tx, InsertTarget::Plan(5), 0, InsertKind::Denoise);
    };
    for clip in [false, true] {
        let one = sing(with_melody(booth(false, clip, false)), 0, true, fx);
        let two = sing(with_melody(booth(true, clip, false)), 1, true, fx);
        assert_same(&two, &one, &format!("Clip {clip}"));
    }
}

#[test]
fn a_soloed_layer_is_sung_late_even_over_a_clip_of_the_main_track() {
    let fx = |tx: &mut CommandSender| {
        tx.install(InsertTarget::Plan(0), 0, note_probe::probe(0))
            .unwrap();
        insert(tx, InsertTarget::Plan(5), 0, InsertKind::Denoise);
    };
    // Die Hauptspur schweigt, man hoert nur die Stimme: Melodie wie ohne Clip.
    let mut solo = with_melody(booth(true, true, false));
    solo.tracks[1].solo = true;
    let mut alone = with_melody(booth(false, false, false));
    alone.tracks[0].solo = true;
    let two = sing(solo, 1, true, fx);
    let one = sing(alone, 0, true, fx);
    // Die ersten Bloecke blendet die Wiedergabe den Clip ein, danach ist alles gleich.
    assert_same(&two[1_024..], &one[1_024..], "Solo");
}

// Meter.

#[test]
fn a_layer_meters_after_its_own_fader_and_the_main_track_meters_the_sum() {
    let p = plan(
        1,
        vec![
            gained(0.5, panned(-1.0, main_track(0))),
            gained(0.5, layer(0, 1)),
        ],
        vec![dc(0, A), dc(1, B)],
    );
    let (mut e, _tx) = playing(p);
    let meters = e.meters();
    meters.take_plan_track(0);
    meters.take_plan_track(1);
    render(&mut e, 1_024, 256);
    let layer = meters.take_plan_track(1).unwrap();
    let main = meters.take_plan_track(0).unwrap();
    assert!((layer.peak_l - 0.5 * B).abs() <= TOL, "{layer:?}");
    assert!((layer.peak_r - 0.5 * B).abs() <= TOL, "{layer:?}");
    assert!((main.peak_l - 0.5 * (A + 0.5 * B)).abs() <= TOL, "{main:?}");
    assert!(main.peak_r.abs() <= TOL, "{main:?}");
}

// Grenzen.

#[test]
fn a_layer_without_a_usable_main_track_is_an_ordinary_track() {
    let mut p = plan(
        1,
        vec![
            main_track(0),
            // Ohne Ziel.
            PlanTrack {
                output: None,
                ..layer(0, 1)
            },
            // Ziel, das es nicht gibt, sich selbst, eine Unterspur.
            layer(17, 2),
            layer(3, 3),
            layer(0, 4),
            layer(4, 5),
        ],
        vec![],
    );
    p.normalize();
    let layers: Vec<bool> = p.tracks.iter().map(|t| t.layer).collect();
    assert_eq!(layers, [false, false, false, false, true, false]);
}

#[test]
fn every_track_of_the_mixer_can_be_a_layer() {
    // Eine Hauptspur mit 127 Unterspuren, die letzte mit Solo: nur sie bleibt.
    let level = 0.004;
    let mut tracks = vec![panned(-1.0, main_track(0))];
    tracks.extend((1..PLAN_MIX_TRACKS).map(|i| layer(0, i)));
    let regions = (0..PLAN_MIX_TRACKS).map(|i| dc(i, level)).collect();
    let (mut e, mut tx) = playing(plan(1, tracks, regions));
    assert_frame(settled(&mut e), level * PLAN_MIX_TRACKS as f32, 0.0, "alle");
    set(&mut tx, PLAN_MIX_TRACKS - 1, PlanTrackValue::Solo(true));
    assert_frame(settled(&mut e), level, 0.0, "Solo");
    set(&mut tx, 0, PlanTrackValue::Mute(true));
    assert_frame(settled(&mut e), 0.0, 0.0, "stumm");

    // 64 Familien zu zweit.
    let half = PLAN_MIX_TRACKS / 2;
    let mut tracks = Vec::new();
    for k in 0..half {
        tracks.push(panned(-1.0, main_track(2 * k)));
        tracks.push(layer(2 * k, 2 * k + 1));
    }
    let regions = (0..PLAN_MIX_TRACKS).map(|i| dc(i, level)).collect();
    let (mut e, mut tx) = playing(plan(1, tracks, regions));
    assert_frame(settled(&mut e), level * PLAN_MIX_TRACKS as f32, 0.0, "alle");
    set(&mut tx, 2 * half - 1, PlanTrackValue::Solo(true));
    assert_frame(settled(&mut e), level, 0.0, "Solo");
}

#[test]
fn a_silent_lane_value_on_a_layer_is_silent() {
    let mut p = family();
    p.lanes = vec![hold(1, PlanTarget::TrackVolume(1), LANE_SILENT_DB)];
    let (mut e, _tx) = playing(p);
    assert_frame(settled(&mut e), A + C, D, "leise");
}

#[test]
fn a_deleted_family_with_a_solo_layer_never_flashes() {
    // Der Inhalt der Hauptspur schweigt wegen des Solos, auch waehrend die Familie ausspielt.
    for latent in [false, true] {
        for ids in [&[0usize, 1, 4][..], &[4, 0, 1], &[3, 0, 1, 4]] {
            for block in [1usize, 16, 32, 64, 256] {
                let what = format!("Latenz {latent}, {ids:?}, Block {block}");
                let (mut e, mut tx) = start(arranged(1, ids, true), |tx| {
                    if latent {
                        insert(tx, InsertTarget::Plan(4), 0, InsertKind::Denoise);
                    }
                });
                render(&mut e, 4_000, 256);
                let before = settled(&mut e);
                assert_frame(before, 0.1, 0.0, &what);
                let rest: Vec<_> = ids.iter().copied().filter(|&c| c > 1).collect();
                tx.set_plan(arranged(2, &rest, false)).unwrap();
                let out = render(&mut e, 2_048, block);
                for (i, f) in out.iter().enumerate() {
                    assert!(
                        f[0] <= before[0] + TOL,
                        "{what}, Frame {i}: {f:?} ueber {before:?}"
                    );
                }
                assert!(out[out.len() - 1][0].abs() <= TOL, "{what}");
            }
        }
    }
}
