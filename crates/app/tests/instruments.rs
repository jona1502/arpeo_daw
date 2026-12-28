//! Die eingebauten Instrumente: Oberfläche und Klangerzeugung kennen dieselben Regler, und die
//! Werkspresets sind brauchbar laut (ADR 0077).

#![cfg(feature = "gui")]

use rustdaw_dsp::rack::{Map, Param, Unit as DspUnit};
use rustdaw_dsp::synth::Synth;
use rustdaw_dsp::{player_table, synth_table};
use rustdaw_ui::fx_params::{Control, FxKind};
use rustdaw_ui::fx_presets::factory;
use rustdaw_ui::widgets::knob::{Mapping, Unit};

const SR: usize = 48_000;

fn same_table(kind: FxKind, params: &[Param]) {
    assert_eq!(kind.param_count(), params.len());
    for (i, want) in params.iter().enumerate() {
        let got = kind.param(i).unwrap();
        let at = want.name;
        assert_eq!(got.name, want.name);
        assert_eq!(got.default_value(), want.default, "{at}");
        assert!(!kind.automatable(i), "{at}: noch kein Ziel für Lanes");
        match (want.map, got.control) {
            (Map::Choice(want), Control::Choice { labels, values, .. }) => {
                assert_eq!(labels, want, "{at}");
                assert!(values.iter().enumerate().all(|(i, v)| *v == i as f32));
            }
            (map, Control::Knob(knob)) => {
                assert_eq!(knob.mapping == Mapping::Log, map == Map::Log, "{at}");
                assert_eq!((knob.min, knob.max), (want.min, want.max), "{at}");
                let fits = match want.unit {
                    // Cent, Halbtöne und Stufen kennt nur die Oberfläche.
                    DspUnit::None => matches!(
                        knob.unit,
                        Unit::None | Unit::Cent | Unit::Semitones | Unit::Steps | Unit::Note
                    ),
                    DspUnit::Hz => knob.unit == Unit::Hz,
                    DspUnit::Db => knob.unit == Unit::Db,
                    DspUnit::Ms => knob.unit == Unit::Ms,
                    DspUnit::Percent => knob.unit == Unit::Percent,
                };
                assert!(fits, "{at}: {:?}", knob.unit);
            }
            other => panic!("{at}: {other:?}"),
        }
    }
}

#[test]
fn the_synth_has_the_same_knobs_in_window_and_engine() {
    same_table(FxKind::Synth, &synth_table::PARAMS);
}

#[test]
fn the_sampler_has_the_same_knobs_in_window_and_engine() {
    same_table(FxKind::Sampler, &player_table::PARAMS);
}

/// Lautester Abschnitt von 100 ms in dB, bewertet als Effektivwert beider Kanäle, und die Spitze.
fn loudness(preset: &[f32], notes: &[u8]) -> (f32, f32) {
    let mut synth = Synth::<16>::new(SR as f32);
    synth.set_params(&synth_table::synth_params(preset));
    for note in notes {
        synth.note_on(*note, 0.8, 0);
        synth.note_off(*note, SR);
    }
    let (mut l, mut r) = (vec![0.0; 2 * SR], vec![0.0; 2 * SR]);
    synth.render(&mut l, &mut r);
    let part = SR / 10;
    let rms = |(l, r): (&[f32], &[f32])| {
        let sum: f32 = l.iter().chain(r).map(|x| x * x).sum();
        10.0 * (sum / (2 * part) as f32).max(1e-12).log10()
    };
    let loudest = l.chunks(part).zip(r.chunks(part)).map(rms);
    let peak = l.iter().chain(&r).fold(0.0f32, |a, x| a.max(x.abs()));
    (loudest.fold(f32::MIN, f32::max), peak)
}

#[test]
fn factory_presets_are_equally_loud_and_leave_headroom() {
    let presets = factory(FxKind::Synth);
    assert!(presets.len() >= 12);
    let mut report = String::new();
    let mut bad = 0;
    for preset in presets {
        let values = preset.resolve(FxKind::Synth, &[]);
        // Bässe tief und einzeln, alles andere als Dreiklang.
        let bass = ["808", "Bass"].iter().any(|b| preset.name.contains(b));
        let notes: &[u8] = if bass { &[33] } else { &[57, 60, 64] };
        let (rms, peak) = loudness(&values, notes);
        report += &format!("{:18} {rms:6.1} dB, Spitze {peak:.2}\n", preset.name);
        bad += usize::from(!(-22.0..=-10.0).contains(&rms) || peak > 1.0);
    }
    assert_eq!(bad, 0, "\n{report}");
}

/// Größter Sprung von einem Sample zum nächsten.
fn step(x: &[f32]) -> f32 {
    x.windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0.0, f32::max)
}

/// Hält zwei Töne und stellt nacheinander die Klänge ein, je `frames` lang. Liefert den linken
/// Kanal.
fn held(sounds: &[&[f32]], frames: usize) -> Vec<f32> {
    let mut synth = Synth::<16>::new(SR as f32);
    synth.set_params(&synth_table::synth_params(sounds[0]));
    synth.note_on(45, 0.8, 0);
    synth.note_on(52, 0.8, 0);
    let mut out = Vec::new();
    for values in sounds {
        synth.change_params(&synth_table::synth_params(values));
        let (mut l, mut r) = (vec![0.0; frames], vec![0.0; frames]);
        synth.render(&mut l, &mut r);
        out.extend(l);
    }
    out
}

/// Preset Wechsel bei gehaltenen Tönen, von jedem Klang zu jedem anderen.
#[test]
fn switching_between_factory_presets_does_not_click() {
    let sounds: Vec<(&str, Vec<f32>)> = factory(FxKind::Synth)
        .iter()
        .map(|p| (p.name, p.resolve(FxKind::Synth, &[])))
        .collect();
    // Wie steil ein Klang für sich ist, samt Anschlag.
    let own: Vec<f32> = sounds
        .iter()
        .map(|(_, v)| step(&held(&[v], SR / 2)))
        .collect();
    let mut report = String::new();
    for (a, (from, x)) in sounds.iter().enumerate() {
        for (b, (to, y)) in sounds.iter().enumerate() {
            let worst = step(&held(&[x, y], SR / 4));
            let allowed = 1.3 * own[a].max(own[b]) + 0.002;
            if worst > allowed {
                report += &format!("{from} nach {to}: {worst} statt {allowed}\n");
            }
        }
    }
    assert!(report.is_empty(), "\n{report}");
}

/// Wer durch die Liste klickt, bevor der letzte Wechsel zu Ende ist, hört auch kein Knacken. Nur
/// die weichen Klänge, neben den steilen fiele ein Knacken nicht auf.
#[test]
fn running_through_the_soft_presets_does_not_click() {
    let sounds: Vec<Vec<f32>> = factory(FxKind::Synth)
        .iter()
        .map(|p| p.resolve(FxKind::Synth, &[]))
        .filter(|v| step(&held(&[v], SR / 2)) < 0.12)
        .collect();
    assert!(sounds.len() >= 5);
    let steepest = sounds
        .iter()
        .map(|v| step(&held(&[v], SR / 2)))
        .fold(0.0, f32::max);
    for frames in [64, 256, 1_024] {
        let list: Vec<&[f32]> = sounds.iter().chain(&sounds).map(Vec::as_slice).collect();
        let worst = step(&held(&list, frames));
        assert!(
            worst < 1.3 * steepest,
            "alle {frames}: {worst} statt {steepest}"
        );
    }
}
