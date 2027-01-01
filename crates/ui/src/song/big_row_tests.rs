//! Tests der großen Spurzeile (ADR 0086): Höhen, Klickziele, Vol und Pan, Ansicht und Anordnung.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, px, size};
use rustdaw_model::{
    AssetId, AutoMode, AutoTarget, Project, Rgb, Send, Slot, Take, TakeGroup, TakeGroupId, TakeId,
    Tick, Track, TrackId, TrackKind,
};
use rustdaw_protocol::{Event, Level, MeterTarget};

use crate::design::{TRACK_BIG_ROW_H, TRACK_ROW_H};
use crate::layout_tests::{assert_apart, assert_inside, bounds};
use crate::pages::song::{SongEvent, SongPage};
use crate::song::big_cells::ValueField;
use crate::song::track_layout::COLLAPSED_ROW_H;
use crate::theme::Theme;
use crate::timeline::rows::RowHeights;

type Events = Rc<RefCell<Vec<SongEvent>>>;

/// Audio Spur mit zwei Inserts und einem Send, eine MIDI Spur und eine Send Spur.
fn project() -> Project {
    let mut p = Project::new("t");
    for (name, kind) in [
        ("Vocal", TrackKind::Audio),
        ("Keys", TrackKind::Midi),
        ("Hall", TrackKind::Bus),
    ] {
        let id = p.next_track_id();
        p.tracks.push(Track::new(id, name, Rgb(200, 80, 80), kind));
    }
    let hall = p.tracks[2].id;
    p.tracks[0].inserts[0] = Slot::built_in("EQ");
    p.tracks[0].inserts[1] = Slot::built_in("Comp");
    p.tracks[0].sends[0] = Send {
        target: Some(hall),
        level_db: -12.0,
        ..Send::default()
    };
    p
}

fn open(
    project: Project,
    width: f32,
    cx: &mut TestAppContext,
) -> (Entity<SongPage>, Events, &mut VisualTestContext) {
    let (page, cx) = cx.add_window_view(|_, cx| SongPage::with_project(project, Theme::dark(), cx));
    cx.simulate_resize(size(px(width), px(900.0)));
    let events: Events = Rc::default();
    let sink = events.clone();
    cx.update(|_, cx| {
        cx.subscribe(&page, move |_, event: &SongEvent, _| {
            sink.borrow_mut().push(event.clone())
        })
        .detach();
    });
    cx.run_until_parked();
    (page, events, cx)
}

fn ids(page: &Entity<SongPage>, cx: &mut VisualTestContext) -> Vec<TrackId> {
    page.read_with(cx, |p, _| p.project().tracks.iter().map(|t| t.id).collect())
}

fn click(cx: &mut VisualTestContext, id: &str) {
    let at = bounds(cx, id).center();
    cx.simulate_click(at, Modifiers::default());
    cx.run_until_parked();
}

/// Jede Spurzeile der Liste liegt genau neben ihrer Zeile der Zeitleiste.
fn assert_rows_match(page: &Entity<SongPage>, cx: &mut VisualTestContext) {
    cx.run_until_parked();
    let timeline = page.read_with(cx, |p, _| p.timeline().clone());
    let area = bounds(cx, "song-timeline");
    let expected: Vec<(TrackId, f32, f32)> = timeline.read_with(cx, |tl, _| {
        let rows = tl.row_layout();
        tl.project()
            .tracks
            .iter()
            .enumerate()
            .map(|(i, t)| (t.id, tl.header_height() + rows.top(i), rows.height(i)))
            .collect()
    });
    let tracks = ids(page, cx);
    for track in tracks {
        let row = bounds(cx, &format!("track-row-{}", track.0));
        let (_, top, height) = *expected
            .iter()
            .find(|(id, ..)| *id == track)
            .expect("Zeile der Zeitleiste");
        assert_eq!(row.size.height, px(height), "Höhe der Spur {}", track.0);
        assert_eq!(row.top(), area.top() + px(top), "Lage der Spur {}", track.0);
    }
}

fn row_height(cx: &mut VisualTestContext, track: TrackId) -> f32 {
    f32::from(bounds(cx, &format!("track-row-{}", track.0)).size.height)
}

#[gpui::test]
fn tracks_start_big_and_new_ones_too(cx: &mut TestAppContext) {
    let (page, _, cx) = open(project(), 1920.0, cx);
    for track in ids(&page, cx) {
        assert_eq!(row_height(cx, track), TRACK_BIG_ROW_H);
    }
    page.update(cx, |p, cx| p.add_track(TrackKind::Audio, cx));
    cx.run_until_parked();
    for track in ids(&page, cx) {
        assert_eq!(row_height(cx, track), TRACK_BIG_ROW_H);
    }
    assert_rows_match(&page, cx);
}

#[gpui::test]
fn a_collapsed_track_stays_collapsed_and_rows_stay_flush(cx: &mut TestAppContext) {
    let (page, _, cx) = open(project(), 1920.0, cx);
    let tracks = ids(&page, cx);
    page.update(cx, |p, cx| p.toggle_collapsed(tracks[1], cx));
    page.update(cx, |p, cx| p.add_track(TrackKind::Audio, cx));
    cx.run_until_parked();
    assert_eq!(row_height(cx, tracks[0]), TRACK_BIG_ROW_H);
    assert_eq!(row_height(cx, tracks[1]), COLLAPSED_ROW_H);
    assert_rows_match(&page, cx);
    page.update(cx, |p, cx| p.set_all_collapsed(true, cx));
    cx.run_until_parked();
    for track in ids(&page, cx) {
        assert_eq!(row_height(cx, track), COLLAPSED_ROW_H);
    }
    assert_rows_match(&page, cx);
    page.update(cx, |p, cx| p.set_all_collapsed(false, cx));
    cx.run_until_parked();
    assert_eq!(row_height(cx, tracks[1]), TRACK_BIG_ROW_H);
    assert_rows_match(&page, cx);
}

#[gpui::test]
fn rows_stay_flush_with_takes_and_automation_lanes(cx: &mut TestAppContext) {
    let mut p = project();
    p.tracks[0].take_groups.push(TakeGroup {
        id: TakeGroupId(0),
        start: Tick(0),
        length: Tick(3840),
        takes: vec![Take {
            id: TakeId(0),
            name: "Take 1".into(),
            asset: AssetId(0),
            offset: Tick::ZERO,
            lead: Tick::ZERO,
            length: Tick(3840),
            gain_db: 0.0,
        }],
        comp: Vec::new(),
    });
    let (page, _, cx) = open(p, 1920.0, cx);
    let tracks = ids(&page, cx);
    page.update(cx, |p, cx| {
        p.toggle_takes(tracks[0], cx);
        p.add_lane(AutoTarget::TrackPan(tracks[0]), cx);
        p.add_lane(AutoTarget::MasterVolume, cx);
        p.toggle_collapsed(tracks[1], cx);
    });
    assert_rows_match(&page, cx);
}

#[gpui::test]
fn the_beat_page_keeps_the_low_rows(cx: &mut TestAppContext) {
    let (page, _, cx) = open(project(), 1920.0, cx);
    page.update(cx, |p, cx| p.set_compact(true, cx));
    cx.run_until_parked();
    for track in ids(&page, cx) {
        assert_eq!(row_height(cx, track), TRACK_ROW_H);
    }
    assert_rows_match(&page, cx);
}

#[gpui::test]
fn all_five_slots_are_click_targets_inside_their_row(cx: &mut TestAppContext) {
    let (page, events, cx) = open(project(), 1920.0, cx);
    let vocal = ids(&page, cx)[0].0;
    let row = bounds(cx, &format!("track-row-{vocal}"));
    let cell = bounds(cx, &format!("insert-cell-{vocal}"));
    let slots: Vec<String> = (0..5)
        .map(|s| {
            let kind = if s < 2 { "chip" } else { "plus" };
            format!("insert-{kind}-{vocal}-{s}")
        })
        .collect();
    for slot in &slots {
        assert_inside(cx, slot, cell);
        assert_inside(cx, slot, row);
    }
    assert_apart(cx, &slots);
    let sends: Vec<String> = (0..5)
        .map(|s| {
            let kind = if s == 0 { "chip" } else { "plus" };
            format!("send-{kind}-{vocal}-{s}")
        })
        .collect();
    let cell = bounds(cx, &format!("send-cell-{vocal}"));
    for slot in &sends {
        assert_inside(cx, slot, cell);
    }
    assert_apart(cx, &sends);

    click(cx, &format!("insert-chip-{vocal}-0"));
    assert!(events.borrow().iter().any(|e| matches!(
        e,
        SongEvent::OpenEffect { track, slot: 0 } if track.0 == vocal
    )));
    click(cx, &format!("insert-plus-{vocal}-3"));
    page.read_with(cx, |p, _| {
        assert_eq!(p.open_insert_slot(), Some((TrackId(vocal), 3)));
    });
}

#[gpui::test]
fn a_send_track_has_no_send_slots_and_its_name_as_input(cx: &mut TestAppContext) {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let (page, _, cx) = open(project(), 1920.0, cx);
    let tracks = ids(&page, cx);
    let hall = tracks[2].0;
    for slot in 0..5 {
        for id in [
            format!("send-plus-{hall}-{slot}"),
            format!("send-chip-{hall}-{slot}"),
        ] {
            let id: &'static str = Box::leak(id.into_boxed_str());
            assert!(cx.debug_bounds(id).is_none(), "{id}");
        }
    }
    page.read_with(cx, |p, _| {
        use crate::song::big_cells::input_text;
        let project = p.project();
        assert_eq!(input_text(&project.tracks[2], None), "Hall");
        assert_eq!(input_text(&project.tracks[0], None), "Wie global");
        assert_eq!(input_text(&project.tracks[1], None), "MIDI");
    });
}

#[gpui::test]
fn dragging_vol_and_pan_is_one_undo_step_each(cx: &mut TestAppContext) {
    let (page, events, cx) = open(project(), 1920.0, cx);
    let vocal = ids(&page, cx)[0];
    for field in [ValueField::Volume, ValueField::Pan] {
        events.borrow_mut().clear();
        page.update(cx, |p, cx| {
            p.value_down(Some(vocal), field, 500.0, 1, false, cx);
            p.value_move(490.0, false, true, cx);
            p.value_move(480.0, false, true, cx);
            p.value_move(470.0, false, true, cx);
            p.value_up(cx);
        });
        let edits: Vec<_> = events
            .borrow()
            .iter()
            .filter(|e| matches!(e, SongEvent::Volume(_) | SongEvent::Pan(_)))
            .cloned()
            .collect();
        assert_eq!(edits.len(), 1, "{field:?}");
        page.read_with(cx, |p, _| {
            let track = p.project().track(vocal).expect("Spur");
            match (&edits[0], field) {
                (SongEvent::Volume(e), ValueField::Volume) => {
                    assert_eq!((e.from, e.to), (0.0, track.volume_db));
                    assert!(e.to > 0.0, "nach oben ist lauter");
                }
                (SongEvent::Pan(e), ValueField::Pan) => {
                    assert_eq!((e.from, e.to), (0.0, track.pan));
                    assert!(e.to > 0.0, "nach oben geht nach rechts");
                }
                other => panic!("falscher Edit {other:?}"),
            }
        });
    }
}

#[gpui::test]
fn a_double_click_on_a_value_types_it(cx: &mut TestAppContext) {
    let (page, events, cx) = open(project(), 1920.0, cx);
    let vocal = ids(&page, cx)[0];
    for (field, text) in [(ValueField::Volume, "-6,5"), (ValueField::Pan, "L 30")] {
        page.update(cx, |p, cx| {
            p.value_down(Some(vocal), field, 500.0, 2, false, cx);
            p.type_value(text, cx);
            p.commit_value(cx);
        });
    }
    page.read_with(cx, |p, _| {
        let track = p.project().track(vocal).expect("Spur");
        assert_eq!(track.volume_db, -6.5);
        assert_eq!(track.pan, -0.3);
    });
    let edits = events
        .borrow()
        .iter()
        .filter(|e| matches!(e, SongEvent::Volume(_) | SongEvent::Pan(_)))
        .count();
    assert_eq!(edits, 2);
}

#[gpui::test]
fn a_view_shows_the_curve_in_the_row_and_the_first_point_adds_one_lane(cx: &mut TestAppContext) {
    let (page, events, cx) = open(project(), 1920.0, cx);
    let vocal = ids(&page, cx)[0];
    page.update(cx, |p, cx| {
        p.set_row_view(vocal, Some(AutoTarget::TrackVolume(vocal)), cx);
    });
    cx.run_until_parked();
    page.read_with(cx, |p, _| {
        assert!(p.project().track(vocal).expect("Spur").lanes.is_empty());
    });
    assert_rows_match(&page, cx);
    // Ein Klick in die Zeile setzt einen Punkt: genau ein Schritt, der die Lane anlegt.
    let row = bounds(cx, &format!("track-row-{}", vocal.0));
    let area = bounds(cx, "song-timeline");
    let at = gpui::point(area.left() + px(200.0), row.center().y);
    cx.simulate_click(at, Modifiers::default());
    cx.run_until_parked();
    let edits = events
        .borrow()
        .iter()
        .filter(|e| matches!(e, SongEvent::AddLane(_) | SongEvent::LaneEdit(_)))
        .count();
    assert_eq!(edits, 1);
    page.read_with(cx, |p, _| {
        let track = p.project().track(vocal).expect("Spur");
        assert_eq!(track.lanes.len(), 1);
        assert_eq!(track.lanes[0].points.len(), 1);
    });
    assert_rows_match(&page, cx);
}

#[gpui::test]
fn the_mode_field_cycles_the_lane_of_the_view(cx: &mut TestAppContext) {
    let (page, events, cx) = open(project(), 1920.0, cx);
    let vocal = ids(&page, cx)[0];
    let mode = |page: &Entity<SongPage>, cx: &mut VisualTestContext| {
        page.read_with(cx, |p, _| {
            p.project()
                .track(vocal)
                .and_then(|t| t.lanes.first())
                .map(|l| l.mode)
        })
    };
    click(cx, &format!("row-mode-{}", vocal.0));
    assert_eq!(mode(&page, cx), Some(AutoMode::Touch));
    click(cx, &format!("row-mode-{}", vocal.0));
    assert_eq!(mode(&page, cx), Some(AutoMode::Latch));
    let added = events
        .borrow()
        .iter()
        .filter(|e| matches!(e, SongEvent::AddLane(_)))
        .count();
    assert_eq!(added, 1);
}

#[gpui::test]
fn meters_follow_the_level_events(cx: &mut TestAppContext) {
    let (page, _, cx) = open(project(), 1920.0, cx);
    let vocal = ids(&page, cx)[0];
    page.update(cx, |p, cx| {
        let level = Level {
            peak_l: 0.5,
            peak_r: 0.25,
            rms_l: 0.1,
            rms_r: 0.1,
        };
        p.apply_engine_events(
            &[Event::Level {
                target: MeterTarget::Track(vocal),
                level,
            }],
            cx,
        );
    });
    page.read_with(cx, |p, _| {
        let strip = p.meters().track(vocal).expect("Pegel");
        assert!(strip.left.peak_db() > strip.right.peak_db());
    });
    page.update(cx, |p, cx| p.tick_meters(10.0, cx));
    page.read_with(cx, |p, _| {
        let strip = p.meters().track(vocal).expect("Pegel");
        assert_eq!(strip.left.peak_db(), f32::NEG_INFINITY);
    });
}

#[gpui::test]
fn the_list_fits_next_to_the_timeline_at_1280_and_1920(cx: &mut TestAppContext) {
    for width in [1280.0, 1920.0] {
        let (page, _, cx) = open(project(), width, cx);
        let tracks = ids(&page, cx);
        let vocal = tracks[0].0;
        let row = bounds(cx, &format!("track-row-{vocal}"));
        assert!(row.size.width <= px(width / 2.0), "{width}: Liste zu breit");
        let cells: Vec<String> = ["track-head", "insert-cell", "send-cell", "io-cell"]
            .iter()
            .map(|c| format!("{c}-{vocal}"))
            .collect();
        for cell in &cells {
            assert_inside(cx, cell, row);
        }
        assert_apart(cx, &cells);
        let head = bounds(cx, &format!("track-head-{vocal}"));
        for id in ["track-rec", "track-monitor", "track-solo", "track-mute"] {
            assert_inside(cx, &format!("{id}-{vocal}"), head);
        }
        for id in ["row-view", "row-mode", "track-meter"] {
            assert_inside(cx, &format!("{id}-{vocal}"), head);
        }
        let io = bounds(cx, &format!("io-cell-{vocal}"));
        for id in ["io-input", "io-output", "io-vol", "io-pan"] {
            assert_inside(cx, &format!("{id}-{vocal}"), io);
        }
        let master = bounds(cx, "master-row");
        assert_eq!(master.size.height, px(TRACK_BIG_ROW_H));
        for id in ["io-output-master", "io-vol-master", "track-meter-master"] {
            assert_inside(cx, id, master);
        }
        assert!(cx.debug_bounds("io-pan-master").is_none());
    }
}

#[gpui::test]
fn only_visible_big_rows_are_built(cx: &mut TestAppContext) {
    let mut p = Project::new("viele");
    for i in 0..60 {
        let id = p.next_track_id();
        p.tracks.push(Track::new(
            id,
            format!("S{i}"),
            Rgb(1, 2, 3),
            TrackKind::Audio,
        ));
    }
    let (page, _, cx) = open(p, 1920.0, cx);
    let tracks = ids(&page, cx);
    assert!(cx.debug_bounds("track-head-0").is_some());
    let last: &'static str = Box::leak(format!("track-head-{}", tracks[59].0).into_boxed_str());
    assert!(cx.debug_bounds(last).is_none());
    // Die Höhe bleibt trotzdem die ganze: die Zeitleiste zeigt dieselben Zeilen.
    let timeline = page.read_with(cx, |p, _| p.timeline().clone());
    timeline.read_with(cx, |tl, _| {
        assert_eq!(tl.row_layout().height(59), TRACK_BIG_ROW_H);
    });
}

#[gpui::test]
fn the_header_titles_stay_clear_of_the_window_toggles(cx: &mut TestAppContext) {
    let (_, _, cx) = open(project(), 1280.0, cx);
    for column in ["inserts", "sends"] {
        let parts = [format!("header-title-{column}"), format!("{column}-window")];
        assert_apart(cx, &parts);
    }
}

#[gpui::test]
fn the_master_output_names_the_audio_device(cx: &mut TestAppContext) {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let (page, _, cx) = open(project(), 1920.0, cx);
    page.read_with(cx, |p, _| assert_eq!(p.master_output(), "Systemstandard"));
    page.update(cx, |p, cx| p.set_master_output("Volt 1".into(), cx));
    page.read_with(cx, |p, _| assert_eq!(p.master_output(), "Volt 1"));
}

#[gpui::test]
fn the_input_field_opens_the_choice_only_for_audio_tracks(cx: &mut TestAppContext) {
    let (page, events, cx) = open(project(), 1920.0, cx);
    let ids = ids(&page, cx);
    let asked = |events: &Events| {
        events
            .borrow()
            .iter()
            .filter_map(|e| match e {
                SongEvent::InputMenu { track, .. } => Some(*track),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    // MIDI und Send Spuren haben keinen Audio Eingang.
    click(cx, &format!("io-input-{}", ids[1].0));
    click(cx, &format!("io-input-{}", ids[2].0));
    assert!(asked(&events).is_empty());
    click(cx, &format!("io-input-{}", ids[0].0));
    assert_eq!(asked(&events), [ids[0]]);
}
