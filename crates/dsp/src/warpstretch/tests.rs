use super::*;

const SR: f32 = 48_000.0;

fn at(out: usize, input: usize) -> Anchor {
    Anchor {
        out,
        input: input as f64,
    }
}

/// Mono Klicks an den Stellen `positions`.
fn clicks(frames: usize, positions: &[usize]) -> Vec<f32> {
    let mut v = vec![0.0f32; frames];
    for &p in positions {
        v[p] = 0.9;
    }
    v
}

fn sine(frames: usize) -> Vec<f32> {
    (0..frames)
        .map(|i| (std::f32::consts::TAU * 220.0 * i as f32 / SR).sin() * 0.5)
        .collect()
}

/// Stelle der größten Spitze in `around` ± `radius`.
fn peak(v: &[f32], around: usize, radius: usize) -> (usize, f32) {
    (around - radius..around + radius)
        .map(|i| (i, v[i].abs()))
        .fold((0, 0.0), |a, b| if b.1 > a.1 { b } else { a })
}

#[test]
fn neutral_anchors_copy_the_material_exactly() {
    let input = sine(48_000);
    let anchors = [
        at(0, 0),
        at(10_000, 10_000),
        at(30_001, 30_001),
        at(48_000, 48_000),
    ];
    for quality in [Quality::Tonal, Quality::Beats] {
        assert_eq!(warp(&input, 1, SR, &anchors, 0, quality), input);
    }
}

#[test]
fn a_negative_start_is_silence_and_shifts_the_material() {
    let input = sine(4_000);
    let anchors = [
        Anchor {
            out: 0,
            input: -1_000.0,
        },
        at(5_000, 4_000),
    ];
    let out = warp(&input, 1, SR, &anchors, 0, Quality::Tonal);
    assert!(out[..1_000].iter().all(|v| *v == 0.0));
    assert_eq!(&out[1_000..], &input[..]);
}

#[test]
fn clicks_on_anchors_land_within_a_few_samples() {
    let input = clicks(96_000, &[24_000, 48_000, 72_000]);
    // Erster Abschnitt länger, zweiter kürzer, dritter kaum.
    let anchors = [
        at(0, 0),
        at(30_000, 24_000),
        at(44_000, 48_000),
        at(70_000, 72_000),
        at(94_000, 96_000),
    ];
    for quality in [Quality::Tonal, Quality::Beats] {
        let out = warp(&input, 1, SR, &anchors, 0, quality);
        assert_eq!(out.len(), 94_000);
        for want in [30_000, 44_000, 70_000] {
            let (found, value) = peak(&out, want, 2_000);
            assert!(
                found.abs_diff(want) <= 2,
                "{quality:?}: {found} statt {want}"
            );
            assert!(value > 0.7, "{quality:?}: {value}");
        }
    }
}

#[test]
fn stereo_keeps_both_channels_together() {
    let mono = clicks(48_000, &[24_000]);
    let input: Vec<f32> = mono.iter().flat_map(|&v| [v, -v]).collect();
    let anchors = [at(0, 0), at(36_000, 24_000), at(60_000, 48_000)];
    let out = warp(&input, 2, SR, &anchors, 0, Quality::Tonal);
    let left: Vec<f32> = out.iter().step_by(2).copied().collect();
    let right: Vec<f32> = out.iter().skip(1).step_by(2).copied().collect();
    assert_eq!(peak(&left, 36_000, 500).0, peak(&right, 36_000, 500).0);
    assert!(peak(&left, 36_000, 500).0.abs_diff(36_000) <= 2);
}

#[test]
fn seams_between_stretched_pieces_do_not_click() {
    let input = sine(96_000);
    let anchors = [
        at(0, 0),
        at(31_111, 24_000),
        at(50_000, 48_000),
        at(90_017, 72_000),
        at(110_000, 96_000),
    ];
    // Ein 220 Hz Sinus mit Amplitude 0.5 ändert sich je Sample um höchstens 0.0145.
    for quality in [Quality::Tonal, Quality::Beats] {
        let out = warp(&input, 1, SR, &anchors, 0, quality);
        let jump = out[100..out.len() - 2_000]
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0f32, f32::max);
        assert!(jump < 0.05, "{quality:?}: {jump}");
    }
}

#[test]
fn pitch_and_warp_happen_together() {
    let input = sine(96_000);
    let anchors = [at(0, 0), at(48_000, 36_000), at(120_000, 96_000)];
    let out = warp(&input, 1, SR, &anchors, 1_200, Quality::Tonal);
    assert_eq!(out.len(), 120_000);
    let mid = &out[60_000..100_000];
    let rising = mid.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
    let hz = rising as f32 * SR / mid.len() as f32;
    assert!((hz - 440.0).abs() < 5.0, "{hz}");
}

#[test]
fn extreme_ratios_keep_their_length_and_positions() {
    let input = clicks(48_000, &[24_000]);
    let anchors = [at(0, 0), at(192_000, 24_000), at(198_000, 48_000)];
    let out = warp(&input, 1, SR, &anchors, 2_400, Quality::Beats);
    assert_eq!(out.len(), 198_000);
    assert!(out.iter().all(|v| v.is_finite()));
    assert!(peak(&out, 192_000, 1_000).0.abs_diff(192_000) <= 4);
}
