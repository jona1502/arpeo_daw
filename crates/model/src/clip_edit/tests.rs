use crate::{
    AssetId, AutoLane, AutoPoint, AutoTarget, Clip, ClipContent, ClipId, FadeCurve, Fades, LaneId,
    Note, PointCurve, Tick, TrackId, WarpMarker, source_at,
};

fn audio(start: u64, length: u64, offset: u64) -> Clip {
    Clip {
        id: ClipId(1),
        start: Tick(start),
        length: Tick(length),
        offset: Tick(offset),
        name: "Take".into(),
        color: None,
        content: ClipContent::Audio {
            asset: AssetId(1),
            gain_db: 0.0,
            fades: Fades::NONE,
            warp: None,
            reversed: false,
            transpose_cents: 0,
            markers: Vec::new(),
        },
        comp_of: None,
        muted: false,
        loop_len: None,
        loop_phase: Tick::ZERO,
        lanes: Vec::new(),
    }
}

fn midi(start: u64, length: u64) -> Clip {
    Clip {
        content: ClipContent::Midi {
            notes: vec![Note {
                start: Tick(0),
                length: Tick(100),
                pitch: 60,
                velocity: 90,
            }],
        },
        ..audio(start, length, 0)
    }
}

fn marker(source_seconds: f64, tick: u64) -> WarpMarker {
    WarpMarker {
        source_seconds,
        tick: Tick(tick),
    }
}

fn markers(clip: &Clip) -> Vec<(f64, u64)> {
    match &clip.content {
        ClipContent::Audio { markers, .. } => markers
            .iter()
            .map(|m| (m.source_seconds, m.tick.0))
            .collect(),
        ClipContent::Midi { .. } => Vec::new(),
    }
}

fn set_markers(clip: &mut Clip, list: Vec<WarpMarker>) {
    if let ClipContent::Audio { markers, .. } = &mut clip.content {
        *markers = list;
    }
}

/// Lane von 0 bei Tick 0 auf 1 bei Tick 1000.
fn ramp(curve: PointCurve) -> AutoLane {
    let mut lane = AutoLane::new(LaneId(0), AutoTarget::TrackVolume(TrackId(1)));
    for (tick, value) in [(0, 0.0), (1000, 1.0)] {
        lane.insert_point(AutoPoint {
            tick: Tick(tick),
            value,
            curve,
        });
    }
    lane
}

fn points(clip: &Clip) -> Vec<(u64, f32)> {
    clip.lanes[0]
        .points
        .iter()
        .map(|p| (p.tick.0, p.value))
        .collect()
}

#[test]
fn without_a_loop_the_content_position_is_the_clip_position() {
    assert_eq!(audio(0, 1000, 50).content_position(Tick(700)), Tick(700));
}

#[test]
fn a_loop_repeats_every_loop_len_from_the_phase() {
    let mut clip = audio(0, 10_000, 50);
    clip.loop_len = Some(Tick(300));
    for (at, want) in [(0, 0), (299, 299), (300, 0), (750, 150)] {
        assert_eq!(clip.content_position(Tick(at)), Tick(want), "{at}");
    }
    clip.loop_phase = Tick(100);
    assert_eq!(clip.content_position(Tick(0)), Tick(100));
    assert_eq!(clip.content_position(Tick(250)), Tick(50));
    // 0 ist ungültig und wirkt wie keine Schleife.
    clip.loop_len = Some(Tick::ZERO);
    assert_eq!(clip.content_position(Tick(250)), Tick(250));
}

/// Jede Stelle klingt nach dem Schnitt wie vorher: gleiches Material an gleicher Stelle.
fn material(clip: &Clip, timeline: u64) -> u64 {
    clip.offset.0 + clip.content_position(Tick(timeline - clip.start.0)).0
}

#[test]
fn splitting_and_trimming_keep_the_material_in_place() {
    for looped in [None, Some(Tick(300))] {
        let mut clip = audio(1000, 2000, 40);
        clip.loop_len = looped;
        let (left, right) = clip.split_at(Tick(1700), ClipId(2)).unwrap();
        let trimmed = clip.trim_start(Tick(1700)).unwrap();
        assert_eq!(
            trimmed,
            Clip {
                id: ClipId(1),
                ..right.clone()
            }
        );
        for t in [1000, 1350, 1699] {
            assert_eq!(material(&left, t), material(&clip, t), "{looped:?} {t}");
        }
        for t in [1700, 1900, 2999] {
            assert_eq!(material(&right, t), material(&clip, t), "{looped:?} {t}");
        }
        assert_eq!(right.loop_len, looped);
        assert_eq!(right.offset, Tick(if looped.is_some() { 40 } else { 740 }));
        assert_eq!(
            right.loop_phase,
            Tick(if looped.is_some() { 100 } else { 0 })
        );
    }
}

#[test]
fn trimming_left_of_the_start_stops_at_the_material_unless_looped() {
    let clip = audio(1000, 500, 200);
    let longer = clip.trim_start(Tick(0)).unwrap();
    assert_eq!(
        (longer.start, longer.length, longer.offset),
        (Tick(800), Tick(700), Tick::ZERO)
    );
    let mut looped = clip.clone();
    looped.loop_len = Some(Tick(300));
    let longer = looped.trim_start(Tick(0)).unwrap();
    assert_eq!((longer.start, longer.length), (Tick(0), Tick(1500)));
    assert_eq!((longer.offset, longer.loop_phase), (Tick(200), Tick(200)));
    assert_eq!(material(&longer, 1000), material(&looped, 1000));
    assert_eq!(clip.trim_start(Tick(1500)), None);
}

#[test]
fn a_drag_with_unchanged_offset_only_moves() {
    let mut clip = audio(1000, 500, 200);
    clip.loop_len = Some(Tick(300));
    clip.loop_phase = Tick(7);
    clip.lanes = vec![ramp(PointCurve::Linear)];
    let moved = clip.with_span(Tick(4000), Tick(900), Tick(200));
    assert_eq!(
        moved,
        Clip {
            start: Tick(4000),
            length: Tick(900),
            ..clip
        }
    );
}

#[test]
fn a_midi_left_drag_without_a_loop_keeps_notes_and_automation() {
    let mut clip = midi(1000, 500);
    clip.lanes = vec![ramp(PointCurve::Linear)];
    let trimmed = clip.trim_start(Tick(1000)).unwrap();
    assert_eq!(trimmed, clip);
    let dragged = clip.with_span(Tick(1100), Tick(400), Tick(100));
    assert_eq!(dragged.content, clip.content);
    assert_eq!(dragged.lanes, clip.lanes);
}

#[test]
fn splitting_a_looped_midi_clip_keeps_all_notes() {
    let mut clip = midi(0, 1000);
    clip.loop_len = Some(Tick(400));
    let (left, right) = clip.split_at(Tick(500), ClipId(2)).unwrap();
    assert_eq!(left.content, clip.content);
    assert_eq!(right.content, clip.content);
    assert_eq!(right.loop_phase, Tick(100));
}

#[test]
fn clip_automation_follows_the_cut() {
    let mut clip = audio(0, 1000, 0);
    clip.lanes = vec![ramp(PointCurve::Linear)];
    let (left, right) = clip.split_at(Tick(250), ClipId(2)).unwrap();
    assert_eq!(
        left.lanes, clip.lanes,
        "links bleibt alles, auch für später"
    );
    assert_eq!(points(&right), [(0, 0.25), (750, 1.0)]);
    // Wieder nach links gezogen: davor gilt der erste Wert.
    let back = right.trim_start(Tick(150)).unwrap();
    assert_eq!(points(&back), [(100, 0.25), (850, 1.0)]);
    // Hinter dem letzten Punkt bleibt dessen Wert.
    let mut long = clip.clone();
    long.length = Tick(3000);
    let late = long.trim_start(Tick(2000)).unwrap();
    assert_eq!(points(&late), [(0, 1.0)]);
}

#[test]
fn a_held_value_stays_held_across_the_cut() {
    let mut clip = audio(0, 2000, 0);
    clip.lanes = vec![ramp(PointCurve::Hold)];
    let right = clip.trim_start(Tick(400)).unwrap();
    assert_eq!(points(&right), [(0, 0.0), (600, 1.0)]);
    assert_eq!(right.lanes[0].points[0].curve, PointCurve::Hold);
}

#[test]
fn source_positions_interpolate_and_extrapolate() {
    let list = [marker(1.0, 100), marker(2.0, 300), marker(4.0, 500)];
    for (tick, want) in [(0, 0.5), (100, 1.0), (200, 1.5), (400, 3.0), (700, 6.0)] {
        assert_eq!(source_at(&list, Tick(tick)), Some(want), "{tick}");
    }
    assert_eq!(source_at(&list[..1], Tick(0)), None);
}

#[test]
fn warp_markers_keep_their_material_across_cuts() {
    let mut clip = audio(0, 1000, 0);
    set_markers(
        &mut clip,
        vec![marker(0.0, 0), marker(1.0, 400), marker(3.0, 800)],
    );
    let (left, right) = clip.split_at(Tick(200), ClipId(2)).unwrap();
    assert_eq!(markers(&left), markers(&clip));
    assert_eq!(markers(&right), [(0.5, 0), (1.0, 200), (3.0, 600)]);
    // Hinter dem letzten Marker bleibt die Steigung erhalten.
    let late = clip.trim_start(Tick(900)).unwrap();
    assert_eq!(markers(&late), [(3.5, 0), (5.5, 400)]);
    // Nach links: die Marker rücken nur.
    let back = right.trim_start(Tick(100)).unwrap();
    assert_eq!(markers(&back), [(0.5, 100), (1.0, 300), (3.0, 700)]);
    // In der Schleife zählen die Marker je Durchgang, der Schnitt ändert nur die Phase.
    clip.loop_len = Some(Tick(800));
    let right = clip.trim_start(Tick(200)).unwrap();
    assert_eq!(markers(&right), markers(&clip));
}

#[test]
fn a_copy_carries_every_field() {
    let mut clip = audio(100, 500, 20);
    clip.muted = true;
    clip.loop_len = Some(Tick(200));
    clip.loop_phase = Tick(10);
    clip.lanes = vec![ramp(PointCurve::SCurve)];
    if let ClipContent::Audio {
        reversed,
        transpose_cents,
        markers,
        fades,
        ..
    } = &mut clip.content
    {
        *reversed = true;
        *transpose_cents = -700;
        *markers = vec![marker(0.0, 0), marker(1.0, 100)];
        fades.curve_in = FadeCurve::Exponential;
        fades.curve_out = FadeCurve::SCurve;
    }
    let copy = clip.copied(ClipId(9), Tick(4000));
    assert_eq!(
        copy,
        Clip {
            id: ClipId(9),
            start: Tick(4000),
            ..clip.clone()
        }
    );
    let (left, right) = clip.split_at(Tick(300), ClipId(9)).unwrap();
    for piece in [left, right] {
        assert!(piece.muted);
        assert_eq!(piece.loop_len, Some(Tick(200)));
        assert_eq!(piece.fades().unwrap().curve_out, FadeCurve::SCurve);
        assert!(matches!(
            piece.content,
            ClipContent::Audio {
                reversed: true,
                transpose_cents: -700,
                ..
            }
        ));
    }
    assert_eq!(clip.next_lane_id(), LaneId(1));
}

#[test]
fn scaling_stretches_loop_automation_and_markers_alike() {
    let mut clip = audio(0, 1000, 0);
    clip.loop_len = Some(Tick(400));
    clip.loop_phase = Tick(100);
    clip.lanes = vec![ramp(PointCurve::Linear)];
    set_markers(&mut clip, vec![marker(0.0, 0), marker(1.0, 400)]);
    clip.scale_content(1.5);
    assert_eq!(clip.loop_len, Some(Tick(600)));
    assert_eq!(clip.loop_phase, Tick(150));
    assert_eq!(points(&clip), [(0, 0.0), (1500, 1.0)]);
    assert_eq!(markers(&clip), [(0.0, 0), (1.5, 600)]);
}

#[test]
fn every_fade_curve_runs_monotonic_from_zero_to_one() {
    for curve in [
        FadeCurve::Linear,
        FadeCurve::EqualPower,
        FadeCurve::Exponential,
        FadeCurve::SCurve,
    ] {
        assert_eq!(curve.gain(0.0), 0.0, "{curve:?}");
        assert!((curve.gain(1.0) - 1.0).abs() < 1e-6, "{curve:?}");
        assert_eq!(curve.gain(f32::NAN), 0.0);
        let mut last = 0.0;
        for i in 1..=100 {
            let g = curve.gain(i as f32 / 100.0);
            assert!(g >= last, "{curve:?} {i}");
            last = g;
        }
    }
}

#[test]
fn old_fades_apply_their_curve_to_both_sides() {
    let old: Fades =
        serde_json::from_str(r#"{"fade_in":10,"fade_out":20,"curve":"equal_power"}"#).unwrap();
    assert_eq!(
        (old.curve_in, old.curve_out),
        (FadeCurve::EqualPower, FadeCurve::EqualPower)
    );
    let new = Fades {
        curve_in: FadeCurve::SCurve,
        curve_out: FadeCurve::Exponential,
        ..old
    };
    let text = serde_json::to_string(&new).unwrap();
    assert!(!text.contains("\"curve\""), "{text}");
    assert_eq!(serde_json::from_str::<Fades>(&text).unwrap(), new);
}

#[test]
fn a_clip_without_the_new_fields_reads_with_defaults() {
    let text = r#"{"id":1,"start":0,"length":1000,"offset":40,"name":"Take",
        "content":{"audio":{"asset":1}}}"#;
    assert_eq!(
        serde_json::from_str::<Clip>(text).unwrap(),
        audio(0, 1000, 40)
    );
}

#[test]
fn debug_names_new_values_only_when_they_differ() {
    let plain = audio(0, 1, 0);
    assert_eq!(
        format!("{:?}", plain.content),
        "Audio { asset: AssetId(1), gain_db: 0.0, fades: Fades { fade_in: Tick(0), \
         fade_out: Tick(0), curve: Linear }, warp: None }"
    );
    let mut new = plain.clone();
    if let ClipContent::Audio {
        reversed, fades, ..
    } = &mut new.content
    {
        *reversed = true;
        fades.curve_out = FadeCurve::SCurve;
    }
    let text = format!("{:?}", new.content);
    assert!(text.contains("reversed: true") && text.contains("curve_out: SCurve"));
}
