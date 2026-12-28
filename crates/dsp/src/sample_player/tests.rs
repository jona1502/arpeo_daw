use super::*;
use crate::testutil::{max_step, power_at};

const SR: f32 = 48_000.0;

fn sine(hz: f32, len: usize) -> Vec<f32> {
    let step = std::f64::consts::TAU * f64::from(hz) / f64::from(SR);
    (0..len)
        .map(|i| (step * i as f64).sin() as f32 * 0.5)
        .collect()
}

fn sample(x: &[f32]) -> Option<Arc<Sample>> {
    Some(Arc::new(Sample::new(x, x, 1.0, x.len())))
}

fn flat() -> PlayerParams {
    PlayerParams {
        velocity_amount: 0.0,
        amp_env: AdsrParams {
            attack: 0.0,
            decay: 0.0,
            sustain: 1.0,
            release: 0.02,
        },
        ..PlayerParams::default()
    }
}

fn player(x: &[f32], p: PlayerParams) -> SamplePlayer<8> {
    let mut s = SamplePlayer::new(SR);
    s.set_params(&p);
    s.swap_sample(&mut sample(x));
    s
}

fn block(s: &mut SamplePlayer<8>, len: usize) -> Vec<f32> {
    let (mut l, mut r) = (vec![9.0; len], vec![9.0; len]);
    s.render(&mut l, &mut r);
    assert_eq!(l, r);
    l
}

fn hz(x: &[f32]) -> f32 {
    let up: Vec<f32> = (1..x.len())
        .filter(|&i| x[i - 1] < 0.0 && x[i] >= 0.0)
        .map(|i| i as f32 - x[i] / (x[i] - x[i - 1]))
        .collect();
    (up.len() - 1) as f32 * SR / (up[up.len() - 1] - up[0])
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |a, v| a.max(v.abs()))
}

fn db(ratio: f32) -> f32 {
    10.0 * ratio.max(1e-20).log10()
}

#[test]
fn the_root_note_plays_the_file_as_it_is() {
    let x = sine(440.0, 9_600);
    let mut s = player(&x, flat());
    s.note_on(60, 1.0, 10);
    let out = block(&mut s, 9_000);
    assert_eq!(out[..10], [0.0; 10]);
    for i in 100..8_000 {
        assert!(
            (out[i + 10] - x[i]).abs() < 2e-3,
            "{i}: {} {}",
            out[i + 10],
            x[i]
        );
    }
}

#[test]
fn notes_change_the_pitch_and_a_foreign_rate_does_not() {
    let x = sine(220.0, 96_000);
    for (note, want) in [
        (60, 220.0),
        (72, 440.0),
        (55, 164.81),
        (84, 880.0),
        (36, 55.0),
    ] {
        let mut s = player(&x, flat());
        s.note_on(note, 1.0, 0);
        let got = hz(&block(&mut s, 9_600)[200..]);
        assert!(
            (got / want - 1.0).abs() < 1e-3,
            "{note}: {got} statt {want}"
        );
    }
    let mut s = SamplePlayer::<8>::new(SR);
    s.set_params(&flat());
    s.swap_sample(&mut Some(Arc::new(Sample::new(&x, &x, 0.5, x.len()))));
    s.note_on(60, 1.0, 0);
    let got = hz(&block(&mut s, 9_600)[200..]);
    assert!((got - 110.0).abs() < 0.2, "{got}");
}

/// Ein Ton nahe der oberen Grenze darf hochgespielt nicht als falscher Ton zurueckkommen, und
/// tiefer gespielt keine Spiegelbilder zeigen.
#[test]
fn transposing_makes_no_audible_mirror_images() {
    for (source, semis) in [
        (9_000.0f32, 19),
        (15_000.0, 12),
        (5_000.0, 31),
        (12_000.0, 40),
    ] {
        let x = sine(source, 48_000 * 3);
        let mut s = player(&x, flat());
        s.note_on(60 + semis, 1.0, 0);
        let out = block(&mut s, 9_600);
        // Der Ton selbst liegt ueber der halben Rate, uebrig bleiben nur Spiegelungen.
        assert!(source * (semis as f32 / 12.0).exp2() > SR / 2.0);
        let level = db(out[500..].iter().map(|v| v * v).sum::<f32>() / 9_100.0 / 0.125);
        assert!(level < -60.0, "{source} Hz um {semis}: {level} dB");
    }
    let x = sine(8_000.0, 48_000);
    let mut s = player(&x, flat());
    s.note_on(48, 1.0, 0);
    let out = &block(&mut s, 9_600 + 500)[500..];
    let tone = power_at(out, 4_000.0);
    // Das Spiegelbild laege bei (48 - 8) / 2 = 20 kHz.
    assert!(db(power_at(out, 20_000.0) / tone) < -70.0);
}

#[test]
fn highs_survive_a_small_step_up() {
    let x = sine(14_000.0, 48_000);
    let mut s = player(&x, flat());
    s.note_on(62, 1.0, 0);
    let out = &block(&mut s, 5_000)[500..];
    assert!(peak(out) > 0.42, "{}", peak(out));
}

#[test]
fn one_shot_ignores_the_key_and_held_follows_it() {
    let x = sine(200.0, 24_000);
    for (mode, sounds) in [(PlayMode::OneShot, true), (PlayMode::Held, false)] {
        let mut s = player(&x, PlayerParams { mode, ..flat() });
        s.note_on(60, 1.0, 0);
        s.note_off(60, 1_000);
        block(&mut s, 4_000);
        assert_eq!(peak(&block(&mut s, 1_000)) > 0.1, sounds, "{mode:?}");
        block(&mut s, 24_000);
        assert_eq!(s.active_voices(), 0, "{mode:?} endet mit der Datei");
    }
}

#[test]
fn start_and_end_cut_the_file_without_clicks() {
    let x = sine(100.0, 48_000);
    let mut s = player(
        &x,
        PlayerParams {
            start: 0.25,
            end: 0.3025,
            ..flat()
        },
    );
    s.note_on(60, 1.0, 0);
    let out = block(&mut s, 6_000);
    let last = out.iter().rposition(|v| *v != 0.0).unwrap();
    assert!((2_510..2_522).contains(&last), "Ende bei {last}");
    assert!(max_step(&out) < 2.0 * max_step(&x), "{}", max_step(&out));
}

#[test]
fn a_loop_runs_on_and_its_seam_is_smooth() {
    // Die Schleife trifft keine ganze Zahl von Schwingungen, erst die Ueberblendung glaettet sie.
    let x = sine(101.3, 24_000);
    let p = PlayerParams {
        mode: PlayMode::Loop,
        loop_start: 0.3,
        end: 0.7,
        loop_fade_seconds: 0.05,
        ..flat()
    };
    let mut s = player(&x, p);
    s.note_on(60, 1.0, 0);
    let out = block(&mut s, 96_000);
    assert!(peak(&out[90_000..]) > 0.1);
    assert!(max_step(&out) < 2.0 * max_step(&x));
    s.note_off(60, 0);
    block(&mut s, 4_800);
    assert_eq!(s.active_voices(), 0);
}

/// Eine ganze Datei als Schleife: vor ihrem Anfang liegt nichts zum Ueberblenden.
#[test]
fn a_loop_from_the_very_beginning_does_not_click_either() {
    let x = sine(101.3, 12_000);
    let p = PlayerParams {
        mode: PlayMode::Loop,
        ..flat()
    };
    let mut s = player(&x, p);
    s.note_on(60, 1.0, 0);
    let out = block(&mut s, 48_000);
    assert!(max_step(&out) < 2.5 * max_step(&x), "{}", max_step(&out));
    // Wer die Blende abstellt, bekommt die Naht, wie sie ist: fuer einzelne Schwingungen.
    let cycle = sine(480.0, 100);
    let bare = PlayerParams {
        loop_fade_seconds: 0.0,
        ..p
    };
    let mut s = player(&cycle, bare);
    s.note_on(60, 1.0, 0);
    let out = block(&mut s, 24_000);
    assert!(peak(&out[23_000..]) > 0.45);
    assert!((hz(&out[1_000..]) - 480.0).abs() < 0.5);
}

#[test]
fn a_mono_line_glides_and_leaves_one_voice() {
    let x = sine(110.0, 96_000);
    let p = PlayerParams {
        voice_mode: VoiceMode::Legato,
        glide_seconds: 0.1,
        ..flat()
    };
    let mut s = player(&x, p);
    s.note_on(60, 1.0, 0);
    block(&mut s, 4_800);
    s.note_on(72, 1.0, 0);
    let way = hz(&block(&mut s, 4_800)[1_900..2_900]);
    assert!((140.0..172.0).contains(&way), "unterwegs {way}");
    let there = hz(&block(&mut s, 4_800));
    assert!((there - 220.0).abs() < 1.0, "{there}");
    assert_eq!(s.active_voices(), 1);

    let mut s = player(
        &x,
        PlayerParams {
            voice_mode: VoiceMode::Mono,
            ..p
        },
    );
    s.note_on(60, 1.0, 0);
    let mut out = block(&mut s, 4_800);
    s.note_on(67, 1.0, 0);
    out.extend(block(&mut s, 4_800));
    assert!(
        max_step(&out) < 3.0 * max_step(&x),
        "kein Knacken beim Neustart"
    );
    assert_eq!(s.active_voices(), 1);
}

#[test]
fn changing_anything_while_playing_does_not_click() {
    let x = sine(90.0, 48_000);
    let calm = max_step(&x);
    type Turn = fn(&mut PlayerParams);
    let turns: [(&str, Turn); 11] = [
        ("gain", |p| p.gain = 0.0),
        ("cutoff", |p| p.cutoff_hz = 60.0),
        ("resonance", |p| p.resonance = 0.9),
        ("filter", |p| p.filter_mode = FilterMode::HighPass),
        ("tune", |p| p.tune_cents = 100.0),
        ("end", |p| p.end = 0.31),
        ("before", |p| p.end = 0.1),
        ("loop start", |p| p.loop_start = 0.15),
        ("loop fade", |p| p.loop_fade_seconds = 0.001),
        ("one shot", |p| p.mode = PlayMode::OneShot),
        ("voices", |p| p.voice_mode = VoiceMode::Mono),
    ];
    let looped = PlayerParams {
        mode: PlayMode::Loop,
        loop_start: 0.2,
        end: 0.6,
        loop_fade_seconds: 0.03,
        ..flat()
    };
    for (name, turn) in turns {
        for from in [looped, flat()] {
            let mut s = player(&x, from);
            s.note_on(60, 1.0, 0);
            let mut out = block(&mut s, 17_003);
            let mut p = from;
            turn(&mut p);
            s.change_params(&p);
            out.extend(block(&mut s, 12_000));
            s.change_params(&from);
            out.extend(block(&mut s, 12_000));
            let worst = max_step(&out);
            assert!(
                worst < 3.5 * calm,
                "{name}, {:?}: {worst} statt {calm}",
                from.mode
            );
        }
    }
}

#[test]
fn a_new_sample_fades_and_hands_the_old_one_back() {
    let (a, b) = (sine(90.0, 48_000), sine(120.0, 48_000));
    let mut s = player(&a, flat());
    s.note_on(60, 1.0, 0);
    let mut out = block(&mut s, 5_003);
    let mut slot = sample(&b);
    s.swap_sample(&mut slot);
    assert!(
        slot.is_none(),
        "das erste liegt noch fuer seine Stimmen bereit"
    );
    out.extend(block(&mut s, 5_000));
    assert!(max_step(&out) < 3.0 * max_step(&b));
    assert_eq!(s.active_voices(), 0);
    let mut same = s.sample.clone();
    s.swap_sample(&mut same);
    let old = same.expect("das alte kommt zurueck");
    assert_eq!(Arc::strong_count(&old), 1);
    s.note_on(60, 1.0, 0);
    assert!((hz(&block(&mut s, 9_600)[200..]) - 120.0).abs() < 0.2);
    let mut none = None;
    s.swap_sample(&mut none);
    block(&mut s, 1_000);
    s.note_on(60, 1.0, 0);
    assert_eq!(peak(&block(&mut s, 1_000)), 0.0, "ohne Sample still");
}

#[test]
fn a_flood_of_notes_neither_hangs_nor_breaks() {
    let x = sine(90.0, 9_600);
    let p = PlayerParams {
        mode: PlayMode::Loop,
        ..flat()
    };
    let mut s = player(&x, p);
    for i in 0..600usize {
        s.note_on((i % 90) as u8 + 20, 1.0, i % 300);
        s.note_off((i % 90) as u8 + 20, i % 300 + 1);
    }
    assert!(block(&mut s, 512).iter().all(|v| v.is_finite()));
    for note in 0..128 {
        s.note_off(note, 0);
    }
    for _ in 0..20 {
        block(&mut s, 512);
    }
    assert_eq!(s.active_voices(), 0);
    for tiny in [0usize, 1, 2, 5] {
        let mut s = player(&x[..tiny], p);
        s.note_on(100, 1.0, 0);
        assert!(block(&mut s, 512).iter().all(|v| v.is_finite()));
    }
}

#[test]
fn a_released_one_shot_ends_when_the_mode_turns_to_held_or_loop() {
    let x = sine(90.0, 48_000);
    use PlayMode::{Held, Loop, OneShot};
    for modes in [&[Loop][..], &[Held], &[Held, Loop], &[Loop, OneShot, Loop]] {
        let mut s = player(&x, flat());
        s.note_on(60, 1.0, 0);
        s.note_off(60, 100);
        block(&mut s, 4_800);
        assert_eq!(s.active_voices(), 1, "One Shot klingt weiter");
        for &mode in modes {
            s.change_params(&PlayerParams { mode, ..flat() });
            block(&mut s, 64);
        }
        block(&mut s, 9_600);
        assert_eq!(s.active_voices(), 0, "{modes:?}");
    }
}

#[test]
fn a_change_of_mode_keeps_held_keys_and_running_releases() {
    let x = sine(90.0, 9_600);
    let mut slow = flat();
    slow.amp_env.release = 5.0;
    let looped = PlayerParams {
        mode: PlayMode::Loop,
        ..slow
    };
    let mut s = player(&x, slow);
    s.note_on(60, 1.0, 0);
    block(&mut s, 960);
    s.change_params(&looped);
    block(&mut s, 48_000);
    assert_eq!(s.active_voices(), 1, "die Taste ist noch gehalten");

    // Ein schon laufendes kurzes Ausklingen bleibt kurz.
    let mut s = player(&x, slow);
    s.note_on(60, 1.0, 0);
    block(&mut s, 960);
    s.release_all_in(0.01);
    block(&mut s, 64);
    s.change_params(&looped);
    block(&mut s, 2_000);
    assert_eq!(s.active_voices(), 0);
}

#[test]
fn switching_the_mode_at_random_leaves_no_hanging_note() {
    let x = sine(90.0, 9_600);
    let modes = [PlayMode::OneShot, PlayMode::Held, PlayMode::Loop];
    let voice_modes = [VoiceMode::Poly, VoiceMode::Mono, VoiceMode::Legato];
    let mut seed = 1u32;
    let mut next = move |n: u32| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) % n
    };
    for round in 0..300 {
        let mut p = PlayerParams {
            voice_mode: voice_modes[next(3) as usize],
            ..flat()
        };
        let mut s = player(&x, p);
        let mut down = [false; 6];
        for _ in 0..40 {
            let key = next(6) as usize;
            let note = 57 + key as u8;
            let at = next(64) as usize;
            match next(5) {
                0 | 1 if !down[key] => {
                    down[key] = s.note_on(note, 1.0, at);
                }
                2 if down[key] => {
                    down[key] = false;
                    s.note_off(note, at);
                }
                3 => {
                    p.mode = modes[next(3) as usize];
                    s.change_params(&p);
                }
                _ => {}
            }
            block(&mut s, next(200) as usize + 64);
        }
        for key in 0..6 {
            if down[key] {
                s.note_off(57 + key as u8, 0);
            }
        }
        // Nach dem Loslassen aller Tasten endet alles, ein One Shot mit seiner Datei.
        for _ in 0..24 {
            block(&mut s, 1_024);
        }
        assert_eq!(s.active_voices(), 0, "Runde {round}");
    }
}

/// Alle 16 Stimmen auf verschiedenen Tasten.
fn chord(x: &[f32], p: PlayerParams) -> SamplePlayer<16> {
    let mut s = SamplePlayer::new(SR);
    s.set_params(&p);
    s.swap_sample(&mut sample(x));
    for note in 52..68 {
        s.note_on(note, 1.0, 0);
    }
    s
}

fn take(s: &mut SamplePlayer<16>, len: usize) -> Vec<f32> {
    let (mut l, mut r) = (vec![0.0; len], vec![0.0; len]);
    s.render(&mut l, &mut r);
    l
}

#[test]
fn a_full_chord_changes_without_clicks() {
    let x = sine(90.0, 96_000);
    let looped = PlayerParams {
        mode: PlayMode::Loop,
        loop_start: 0.2,
        end: 0.6,
        loop_fade_seconds: 0.03,
        ..flat()
    };
    type Turn = fn(&mut PlayerParams);
    let turns: [(&str, Turn); 6] = [
        ("end", |p| p.end = 0.31),
        ("loop start", |p| p.loop_start = 0.15),
        ("loop fade", |p| p.loop_fade_seconds = 0.001),
        ("filter", |p| p.filter_mode = FilterMode::HighPass),
        ("voices", |p| p.voice_mode = VoiceMode::Mono),
        ("twice at once", |p| p.filter_mode = FilterMode::BandPass),
    ];
    let calm = max_step(&take(&mut chord(&x, looped), 24_000));
    // Kurz nach dem Anschlag liegen die Wellen noch fast übereinander, da fällt ein harter
    // Schnitt am meisten auf.
    for at in [250, 1_900, 9_000] {
        for (name, turn) in turns {
            let mut s = chord(&x, looped);
            let mut out = take(&mut s, at);
            let mut p = looped;
            turn(&mut p);
            s.change_params(&p);
            if name == "twice at once" {
                // Ein zweiter Wert, bevor etwas gerechnet ist.
                p.end = 0.31;
                s.change_params(&p);
            }
            out.extend(take(&mut s, 3_000));
            let worst = max_step(&out);
            assert!(worst < 1.5 * calm, "{name} bei {at}: {worst} statt {calm}");
        }
        let mut s = chord(&x, looped);
        let mut out = take(&mut s, at);
        s.swap_sample(&mut sample(&sine(120.0, 96_000)));
        out.extend(take(&mut s, 3_000));
        let worst = max_step(&out);
        assert!(worst < 1.5 * calm, "Sample bei {at}: {worst} statt {calm}");
    }
}

#[test]
fn two_new_samples_in_a_row_do_not_click() {
    let [a, b, c] = [90.0, 120.0, 150.0].map(|hz| sine(hz, 48_000));
    let [a_file, b_file, c_file] = [&a, &b, &c].map(|x| sample(x));
    let mut s: SamplePlayer<8> = SamplePlayer::new(SR);
    s.set_params(&flat());
    s.swap_sample(&mut a_file.clone());
    s.note_on(60, 1.0, 0);
    let mut out = block(&mut s, 5_135);
    // Der zweite Tausch kommt, waehrend die Stimme vom ersten noch ausblendet.
    s.swap_sample(&mut b_file.clone());
    out.extend(block(&mut s, 64));
    s.swap_sample(&mut c_file.clone());
    out.extend(block(&mut s, 5_000));
    let calm = max_step(&c);
    assert!(max_step(&out) < 3.0 * calm, "{}", max_step(&out));

    // Spaetere Plaene mit demselben Sample holen beide abgeloesten zurueck.
    let olds = [a_file, b_file].map(|x| x.expect("Sample"));
    for _ in 0..3 {
        let mut same = c_file.clone();
        s.swap_sample(&mut same);
    }
    for old in olds {
        assert_eq!(Arc::strong_count(&old), 1, "noch im Sampler");
    }
}
