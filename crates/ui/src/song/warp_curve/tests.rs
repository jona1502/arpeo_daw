use super::*;
use rustdaw_model::{AssetId, ClipId, Fades, TimeSig};

/// Bei 120 BPM sind 1920 Ticks eine Sekunde.
const SEC: u64 = 2 * PPQ;

fn marker(source_seconds: f64, tick: u64) -> WarpMarker {
    WarpMarker {
        source_seconds,
        tick: Tick(tick),
    }
}

fn clip(start: u64, length: u64, markers: Vec<WarpMarker>) -> Clip {
    Clip {
        comp_of: None,
        id: ClipId(1),
        start: Tick(start),
        length: Tick(length),
        offset: Tick::ZERO,
        name: "C".into(),
        color: None,
        content: ClipContent::Audio {
            warp: None,
            asset: AssetId(1),
            gain_db: 0.0,
            fades: Fades::NONE,
            reversed: false,
            transpose_cents: 0,
            markers,
        },
        muted: false,
        loop_len: None,
        loop_phase: Tick::ZERO,
        lanes: Vec::new(),
    }
}

fn map() -> TempoMap {
    TempoMap::new(120.0, TimeSig::COMMON)
}

fn file(seconds: f64) -> FileLength {
    FileLength::new(Tick((seconds * SEC as f64) as u64), seconds, &map())
}

fn us(seconds: f64) -> i64 {
    (seconds * 1e6).round() as i64
}

#[test]
fn source_and_tick_are_inverse_to_each_other() {
    let markers = [marker(0.5, 0), marker(1.5, SEC), marker(2.0, 3 * SEC)];
    for tick in [-500.0, 0.0, 960.0, 1920.0, 4000.0, 9000.0] {
        let source = source_at_tick(&markers, tick).unwrap();
        let back = tick_at_source(&markers, source).unwrap();
        assert!((back - tick).abs() < 1e-6, "{tick}: {back}");
    }
}

#[test]
fn neutral_markers_give_one_straight_line_over_the_whole_file() {
    let markers = vec![marker(0.0, 0), marker(1.0, SEC), marker(3.0, 3 * SEC)];
    let c = curve(&clip(0, 3 * SEC, markers), file(3.0), &map()).unwrap();
    assert_eq!(c.points(), [(0, 0), (us(3.0), us(3.0))]);
    assert_eq!(c.offset_for(0.0), Tick::ZERO);
    assert_eq!(c.offset_for(1.0), Tick(SEC));
}

#[test]
fn a_moved_marker_bends_the_line_and_offset_points_at_the_content_start() {
    // Die Stelle 1 s erklingt erst bei 1,5 s der Zeitleiste.
    let markers = vec![
        marker(0.5, 0),
        marker(1.0, 3 * SEC / 2),
        marker(3.0, 7 * SEC / 2),
    ];
    let clip = clip(SEC, 7 * SEC / 2, markers);
    let c = curve(&clip, file(3.0), &map()).unwrap();
    // Vor dem Clip liegt das Material bis 0 mit der Steigung des ersten Abschnitts (3 zu 1).
    assert_eq!(c.points()[0], (0, 0));
    assert_eq!(c.offset_for(0.5), Tick(3 * SEC / 2));
    assert_eq!(c.points()[1], (us(3.0), us(1.0)));
}

#[test]
fn the_curve_does_not_depend_on_the_position_of_the_clip() {
    let markers = vec![
        marker(0.0, 0),
        marker(1.0, 3 * SEC / 2),
        marker(3.0, 7 * SEC / 2),
    ];
    let at = |start| curve(&clip(start, 2 * SEC, markers.clone()), file(3.0), &map()).unwrap();
    assert_eq!(at(0), at(17 * PPQ));
}

#[test]
fn source_before_the_content_start_is_silence_in_front_of_it() {
    let markers = vec![marker(-0.5, 0), marker(1.5, 2 * SEC)];
    let c = curve(&clip(SEC, 2 * SEC, markers), file(3.0), &map()).unwrap();
    assert_eq!(c.points()[0], (0, us(-0.5)));
    assert_eq!(c.offset_for(-0.5), Tick::ZERO);
}

#[test]
fn a_tempo_change_inside_the_clip_keeps_the_markers_on_their_ticks() {
    let mut slow = map();
    // Ab der zweiten Sekunde halbes Tempo: ein Tick dauert doppelt so lange.
    slow.set_tempo(Tick(SEC), 60.0);
    let markers = vec![marker(0.0, 0), marker(2.0, 2 * SEC)];
    let c = curve(&clip(0, 2 * SEC, markers), file(4.0), &slow).unwrap();
    // Tick 1920 liegt bei 1 s der Zeitleiste und 1 s des Materials, Tick 3840 bei 3 s und 2 s.
    assert_eq!(c.points()[1], (us(1.0), us(1.0)));
    assert_eq!(c.points()[2].0 - c.points()[1].0, us(6.0));
}

#[test]
fn a_loop_counts_from_the_start_of_the_content() {
    let markers = vec![marker(0.0, 0), marker(1.0, SEC)];
    let mut looped = clip(4 * SEC, 4 * SEC, markers);
    looped.loop_len = Some(Tick(SEC));
    looped.loop_phase = Tick(SEC / 2);
    assert_eq!(content_len(&looped), Tick(SEC));
    let c = curve(&looped, file(1.0), &map()).unwrap();
    assert_eq!(
        c.offset_for(source_of(&looped, file(1.0), &map(), 0.0)),
        Tick::ZERO
    );
}

#[test]
fn without_markers_the_source_follows_the_offset() {
    let mut c = clip(SEC, SEC, Vec::new());
    c.offset = Tick(SEC / 2);
    assert_eq!(curve(&c, file(3.0), &map()), None);
    let source = source_of(&c, file(3.0), &map(), SEC as f64);
    assert!((source - 1.5).abs() < 1e-9, "{source}");
}
