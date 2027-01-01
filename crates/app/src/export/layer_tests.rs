//! Unterspuren im Plan und im Export (ADR 0096).

use rustdaw_model::{ParamId, ProjectDocument, Send, Slot, TrackId};

use super::*;
use crate::plan_lanes;
use crate::project_file::{decode, encode};

/// Name eines eingebauten Effekts in einem Platz.
fn effect(name: &str) -> Slot {
    Slot::Plugin {
        name: name.into(),
        bypass: false,
        external: None,
        sidechain: None,
    }
}

/// Vocal (Inserts, Send auf den Hall, Automation), darunter ihre Unterspur, dann der Hall Bus.
/// Noch ohne Clips.
fn family() -> Project {
    let mut p = project(120.0);
    let layer = add_track(&mut p, TrackKind::Audio);
    let hall = add_track(&mut p, TrackKind::Bus);
    let (main, hall) = (p.tracks[0].id, p.tracks[hall].id);
    p.tracks[layer].parent = Some(main);
    let t = &mut p.tracks[0];
    t.volume_db = -4.0;
    t.pan = -0.4;
    t.inserts[0] = effect("Delay");
    t.inserts[1] = effect("EQ");
    t.sends[0].target = Some(hall);
    t.sends[0].level_db = -6.0;
    let mix = AutoTarget::Insert {
        track: main,
        slot: 0,
        param: ParamId(2),
    };
    t.lanes = vec![
        lane(
            1,
            AutoTarget::TrackVolume(main),
            &[(960, 0.7), (4_800, 0.4)],
        ),
        lane(2, AutoTarget::TrackPan(main), &[(960, 0.2), (4_800, 0.8)]),
        lane(3, mix, &[(960, 0.2), (4_800, 0.7)]),
    ];
    p
}

/// Ein Clip auf der Spur `on` der Familie.
fn one_clip(on: usize) -> Project {
    let mut p = family();
    add_clip(&mut p, on, 1, (960, 3_840, 0), -3.0);
    p
}

/// Je ein Clip auf Hauptspur und Unterspur, der der Unterspur endet zuletzt.
fn two_clips() -> Project {
    let mut p = family();
    add_clip(&mut p, 0, 1, (0, 1_920, 0), -3.0);
    add_clip(&mut p, 1, 1, (960, 3_840, 0), -6.0);
    p
}

fn chain(p: &Project) -> Vec<(TrackId, Vec<InsertSetting>)> {
    vec![(p.tracks[0].id, vec![delay(), eq()])]
}

/// Der Mix mit Ausklang.
fn mixed(p: &Project) -> AudioBuffer {
    let t = timing();
    let chains = chain(p);
    let job = job(p, &t, &chains, &[], 0.8);
    run(&job, None, false, Length::Tail)
}

fn stem(p: &Project, track: usize) -> AudioBuffer {
    let t = timing();
    let chains = chain(p);
    let job = job(p, &t, &chains, &[], 0.8);
    run(&job, Some(track), false, Length::Exact(3 * SR as usize))
}

fn dry_stem(p: &Project, track: usize) -> AudioBuffer {
    let t = timing();
    let chains = chain(p);
    let job = job(p, &t, &chains, &[], 0.8);
    dry(&job, track, 3 * SR as usize)
}

fn infos(p: &Project) -> Vec<StemInfo> {
    let t = timing();
    stem_infos(&job(p, &t, &[], &[], 1.0))
}

fn silent(a: &AudioBuffer) -> bool {
    a.left.iter().chain(&a.right).all(|s| s.abs() < 1e-6)
}

#[test]
fn the_plan_routes_a_layer_into_its_main_track() {
    let mut p = one_clip(1);
    // Reste, die eine Unterspur nicht haben darf, wirken nie.
    let hall = p.tracks[2].id;
    p.tracks[1].inserts[0] = effect("Delay");
    p.tracks[1].sends[0] = Send {
        target: Some(hall),
        ..Send::default()
    };
    p.tracks[1].output = Some(hall);
    let id = p.tracks[1].id;
    let send = AutoTarget::Send { track: id, slot: 0 };
    let knob = AutoTarget::Insert {
        track: id,
        slot: 0,
        param: ParamId(2),
    };
    p.tracks[1].lanes = vec![
        lane(8, send, &[(0, 0.5)]),
        lane(9, knob, &[(0, 0.5)]),
        lane(10, AutoTarget::TrackVolume(id), &[(0, 0.5)]),
    ];
    let plan = build_plan(1, SR, &p, &timing(), source);
    let [main, layer] = [&plan.tracks[0], &plan.tracks[1]];
    assert_eq!((main.layer, main.output), (false, None));
    assert_eq!((layer.layer, layer.output), (true, Some(0)));
    assert!(layer.sends.iter().all(Option::is_none));
    assert_eq!(layer.instrument, None);
    let own: Vec<_> = plan_lanes::build(&p, &plan.tempo)
        .lanes
        .iter()
        .filter(|l| l.target.track() == Some(1))
        .map(|l| l.target)
        .collect();
    assert_eq!(own, [PlanTarget::TrackVolume(1)]);
}

#[test]
fn a_broken_link_plays_as_a_normal_track() {
    let mut p = one_clip(1);
    p.tracks[1].parent = Some(TrackId(77));
    p.tracks[1].inserts[0] = effect("Delay");
    let plan = build_plan(1, SR, &p, &timing(), source);
    assert_eq!((plan.tracks[1].layer, plan.tracks[1].output), (false, None));
}

#[test]
fn a_clip_sounds_bit_for_bit_the_same_on_the_layer_as_on_the_main_track() {
    let main = mixed(&one_clip(0));
    assert!(!silent(&main));
    let layer = mixed(&one_clip(1));
    assert!(main == layer, "Abweichung {}", max_diff(&main, &layer));
}

#[test]
fn inserts_left_on_a_layer_are_never_set_up() {
    let t = timing();
    let mut p = one_clip(1);
    p.tracks[1].inserts[0] = effect("Delay");
    let mut chains = chain(&p);
    chains.push((p.tracks[1].id, vec![delay()]));
    let job = job(&p, &t, &chains, &[], 0.8);
    assert!(run(&job, None, false, Length::Tail) == mixed(&one_clip(0)));
}

#[test]
fn mute_and_solo_hold_for_the_family() {
    let mut p = one_clip(1);
    p.tracks[0].mute = true;
    assert!(silent(&mixed(&p)));
    // Solo auf der Hauptspur: die Lage klingt wie ohne Solo.
    let mut p = one_clip(1);
    p.tracks[0].solo = true;
    assert!(mixed(&p) == mixed(&one_clip(1)));
    // Solo auf der Unterspur: der eigene Inhalt der Hauptspur schweigt, ihre Kette läuft.
    let mut solo = two_clips();
    solo.tracks[1].solo = true;
    let mut without = two_clips();
    without.tracks[0].clips.clear();
    assert!(max_diff(&mixed(&solo), &mixed(&without)) < 1e-5);
    let mut muted = two_clips();
    muted.tracks[1].mute = true;
    let mut without = two_clips();
    without.tracks[1].clips[0].muted = true;
    assert!(max_diff(&mixed(&muted), &mixed(&without)) < 1e-5);
}

#[test]
fn a_family_is_one_stem() {
    let p = one_clip(1);
    let main = infos(&p)[0];
    assert!(main.audible && main.content && main.own && main.in_song);
    // Nur die Lage hat Inhalt, der Stem der Familie klingt wie der eines Clips auf der Spur.
    assert!(stem(&p, 0) == stem(&one_clip(0), 0));
    assert!(dry_stem(&p, 0) == dry_stem(&one_clip(0), 0));
    assert!(!silent(&dry_stem(&p, 0)));
    let mut muted = one_clip(1);
    muted.tracks[1].mute = true;
    let main = infos(&muted)[0];
    assert!(!main.content && !main.own);
}

#[test]
fn a_stem_keeps_volume_mute_and_solo_of_the_layers() {
    let mut without = two_clips();
    without.tracks[0].clips.clear();
    let mut solo = two_clips();
    solo.tracks[1].solo = true;
    assert!(max_diff(&stem(&solo, 0), &stem(&without, 0)) < 1e-5);
    assert!(max_diff(&dry_stem(&solo, 0), &dry_stem(&without, 0)) < 1e-5);
    // Auch der Hall hört den eigenen Inhalt der Hauptspur dann nicht.
    assert!(max_diff(&stem(&solo, 2), &stem(&without, 2)) < 1e-5);
    let mut muted = two_clips();
    muted.tracks[1].mute = true;
    let mut without = two_clips();
    without.tracks[1].clips.clear();
    assert!(max_diff(&stem(&muted, 0), &stem(&without, 0)) < 1e-5);
    assert!(max_diff(&dry_stem(&muted, 0), &dry_stem(&without, 0)) < 1e-5);
}

#[test]
fn the_stem_of_a_family_matches_the_mix() {
    let mut p = two_clips();
    p.tracks[0].sends[0] = Send::default();
    let t = timing();
    let chains = chain(&p);
    let job = job(&p, &t, &chains, &[], 0.8);
    let len = Length::Exact(3 * SR as usize);
    let mix = run(&job, None, false, len);
    assert!(max_diff(&mix, &run(&job, Some(0), false, len)) < 1e-5);
}

#[test]
fn a_saved_and_loaded_family_exports_the_same() {
    let p = two_clips();
    let document = ProjectDocument {
        project: p.clone(),
        ..ProjectDocument::default()
    };
    let root = std::path::PathBuf::from("/proj");
    let text = encode(&document, &root).unwrap();
    let loaded = decode(text.as_bytes(), &root).unwrap();
    assert!(loaded.repairs.is_empty(), "{:?}", loaded.repairs);
    assert!(mixed(&loaded.document.project) == mixed(&p));
}

#[test]
fn without_layers_no_plan_track_is_a_layer() {
    let p = song();
    let plan = build_plan(1, SR, &p, &timing(), source);
    assert!(plan.tracks.iter().all(|t| !t.layer));
}
