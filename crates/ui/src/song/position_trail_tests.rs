use super::*;
use std::time::Duration;

const MS: Duration = Duration::from_millis(1);

fn sample(at: Instant, tick: u64, running: bool) -> Sample {
    Sample {
        at,
        tick: Tick(tick),
        running,
    }
}

fn trail(samples: &[Sample]) -> Trail {
    let mut trail = Trail::default();
    for s in samples {
        trail.push(*s);
    }
    trail
}

/// Position und ob sie lief, bei 120 BPM (1920 Ticks je Sekunde).
fn at(trail: &Trail, at: Instant, looped: Option<(u64, u64)>) -> (u64, bool) {
    let looped = looped.map(|(s, e)| (Tick(s), Tick(e)));
    let (tick, running) = trail.at(at, 120.0, looped).expect("Proben");
    (tick.0, running)
}

#[test]
fn a_past_instant_is_counted_back_with_the_tempo() {
    let t = Instant::now();
    let trail = trail(&[sample(t, 1000, true), sample(t + 100 * MS, 1192, true)]);
    assert_eq!(at(&trail, t + 50 * MS, None), (1096, true));
    assert_eq!(at(&trail, t + 100 * MS, None), (1192, true));
    // Ohne Probe gibt es keine Position.
    assert_eq!(Trail::default().at(t, 120.0, None), None);
}

#[test]
fn across_the_loop_end_the_time_before_belongs_to_the_old_pass() {
    let t = Instant::now();
    let trail = trail(&[sample(t, 3800, true), sample(t + 50 * MS, 56, true)]);
    let looped = Some((0, 3840));
    assert_eq!(at(&trail, t + 40 * MS, looped), (37, true));
    assert_eq!(at(&trail, t + 10 * MS, looped), (3819, true));
}

#[test]
fn before_the_start_the_position_stood() {
    let t = Instant::now();
    let trail = trail(&[sample(t, 960, false), sample(t + 20 * MS, 979, true)]);
    assert_eq!(at(&trail, t + 15 * MS, None), (969, true));
    assert_eq!(at(&trail, t + 2 * MS, None), (960, false));
}

#[test]
fn a_note_before_the_pause_still_counts_as_played() {
    let t = Instant::now();
    let trail = trail(&[
        sample(t, 1000, true),
        sample(t + 20 * MS, 1010, false),
        sample(t + 40 * MS, 1010, false),
    ]);
    assert_eq!(at(&trail, t + 4 * MS, None), (1008, true));
    assert_eq!(at(&trail, t + 30 * MS, None), (1010, false));
}

#[test]
fn a_corrected_playhead_never_moves_a_note_before_the_last_sample() {
    let t = Instant::now();
    let trail = trail(&[sample(t, 1000, true), sample(t + 20 * MS, 1001, true)]);
    assert_eq!(at(&trail, t + MS, None), (1000, true));
}
