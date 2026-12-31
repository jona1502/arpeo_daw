use super::*;

const SR: f32 = 48_000.0;

/// Sinus `freq` Hz, mono, `secs` Sekunden.
fn sine(freq: f64, secs: f32) -> Vec<f32> {
    (0..(SR * secs) as usize)
        .map(|i| (std::f64::consts::TAU * freq * i as f64 / f64::from(SR)).sin() as f32 * 0.5)
        .collect()
}

/// Frequenz aus steigenden Nulldurchgängen der Mitte, mit Interpolation.
fn frequency(x: &[f32]) -> f64 {
    let x = &x[x.len() / 4..x.len() * 3 / 4];
    let mut crossings = x
        .windows(2)
        .enumerate()
        .filter(|(_, w)| w[0] < 0.0 && w[1] >= 0.0)
        .map(|(i, w)| i as f64 + f64::from(-w[0] / (w[1] - w[0])));
    let first = crossings.next().unwrap();
    let (count, last) = crossings.fold((0u32, first), |(n, _), at| (n + 1, at));
    f64::from(count) * f64::from(SR) / (last - first)
}

#[test]
fn zero_cents_changes_no_sample() {
    let input = sine(440.0, 0.3);
    for quality in [Quality::Tonal, Quality::Beats] {
        assert_eq!(shift(&input, 1, SR, 0, 1.0, quality), input);
    }
}

#[test]
fn twelve_hundred_cents_are_an_octave_at_the_same_length() {
    let input = sine(440.0, 2.0);
    for quality in [Quality::Tonal, Quality::Beats] {
        for (cents, want) in [(1200, 880.0), (-1200, 220.0), (700, 659.255)] {
            let out = shift(&input, 1, SR, cents, 1.0, quality);
            assert_eq!(out.len(), input.len(), "{quality:?} {cents}");
            let got = frequency(&out);
            assert!(
                (got / want - 1.0).abs() < 0.01,
                "{quality:?} {cents}: {got}"
            );
        }
    }
}

#[test]
fn the_level_stays_and_both_channels_keep_their_signal() {
    let left = sine(330.0, 1.0);
    let input: Vec<f32> = left.iter().flat_map(|&l| [l, -l * 0.5]).collect();
    let out = shift(&input, 2, SR, 300, 1.0, Quality::Tonal);
    assert_eq!(out.len(), input.len());
    let rms = |c: usize| {
        let part = &out[out.len() / 4..out.len() * 3 / 4];
        let sum: f32 = part.iter().skip(c).step_by(2).map(|s| s * s).sum();
        (sum / (part.len() / 2) as f32).sqrt()
    };
    // Sinus mit Spitze 0,5: Effektivwert 0,354.
    assert!((rms(0) - 0.354).abs() < 0.04, "{}", rms(0));
    assert!((rms(1) - 0.177).abs() < 0.02, "{}", rms(1));
}

#[test]
fn a_time_ratio_changes_the_length_and_not_the_pitch() {
    let input = sine(440.0, 1.0);
    let out = shift(&input, 1, SR, 1200, 1.5, Quality::Tonal);
    assert_eq!(out.len(), 72_000);
    assert!((frequency(&out) / 880.0 - 1.0).abs() < 0.01);
}

#[test]
fn a_downward_resample_does_not_fold_high_tones_back() {
    // 15 kHz eine Oktave höher läge bei 30 kHz, über der halben Rate: es muss fast weg sein.
    let out = shift(&sine(15_000.0, 0.5), 1, SR, 1200, 1.0, Quality::Tonal);
    let part = &out[out.len() / 4..out.len() * 3 / 4];
    let peak = part.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    assert!(peak < 0.02, "{peak}");
}

#[test]
fn empty_input_and_wild_values_do_not_panic() {
    assert!(shift(&[], 1, SR, 500, 1.0, Quality::Tonal).is_empty());
    let out = shift(&[0.1; 10], 2, f32::NAN, 100_000, f64::NAN, Quality::Beats);
    assert_eq!(out.len(), 10);
    assert!(out.iter().all(|s| s.is_finite()));
}
