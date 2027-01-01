//! Tests der Wahl "A-J" (ADR 0092): zehn Plätze untereinander, höhere Zeilen, Umschalter und
//! gemerkte Wahl.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, px, size};
use rustdaw_model::{
    AssetId, AutoTarget, Project, Rgb, Send, Slot, Take, TakeGroup, TakeGroupId, TakeId, Tick,
    Track, TrackId, TrackKind,
};

use crate::design::{TRACK_BIG_ROW_H, TRACK_ROW_H, TRACK_TALL_ROW_H};
use crate::layout_tests::{assert_apart, assert_inside, bounds};
use crate::pages::song::{SongEvent, SongPage};
use crate::song::import::AssetTable;
use crate::song::track_layout::COLLAPSED_ROW_H;
use crate::song::track_list::SlotWindow;
use crate::song::track_view::{TrackView, TrackViewMode};
use crate::theme::Theme;
use crate::timeline::rows::RowHeights;

type Events = Rc<RefCell<Vec<SongEvent>>>;

/// Audio Spur mit Plugins auf B und H und Sends auf A und I, eine MIDI und eine Send Spur.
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
    p.tracks[0].inserts[1] = Slot::built_in("EQ");
    p.tracks[0].inserts[7] = Slot::built_in("Comp");
    for slot in [0, 8] {
        p.tracks[0].sends[slot] = Send {
            target: Some(hall),
            level_db: -12.0,
            ..Send::default()
        };
    }
    p.master_inserts[6] = Slot::built_in("Limiter");
    p
}

fn open(
    project: Project,
    (width, height): (f32, f32),
    cx: &mut TestAppContext,
) -> (Entity<SongPage>, Events, &mut VisualTestContext) {
    let (page, cx) = cx.add_window_view(|_, cx| SongPage::with_project(project, Theme::dark(), cx));
    cx.simulate_resize(size(px(width), px(height)));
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

const WIDE: (f32, f32) = (1920.0, 1600.0);

fn ids(page: &Entity<SongPage>, cx: &mut VisualTestContext) -> Vec<TrackId> {
    page.read_with(cx, |p, _| p.project().tracks.iter().map(|t| t.id).collect())
}

fn click(cx: &mut VisualTestContext, id: &str) {
    let at = bounds(cx, id).center();
    cx.simulate_click(at, Modifiers::default());
    cx.run_until_parked();
}

fn shown(cx: &mut VisualTestContext, id: &str) -> bool {
    cx.debug_bounds(Box::leak(id.to_owned().into_boxed_str()))
        .is_some()
}

fn height_of(cx: &mut VisualTestContext, id: &str) -> f32 {
    f32::from(bounds(cx, id).size.height)
}

fn row_height(cx: &mut VisualTestContext, track: TrackId) -> f32 {
    height_of(cx, &format!("track-row-{}", track.0))
}

fn set_windows(
    page: &Entity<SongPage>,
    inserts: SlotWindow,
    sends: SlotWindow,
    cx: &mut VisualTestContext,
) {
    page.update(cx, |p, cx| {
        p.set_insert_window(inserts, cx);
        p.set_send_window(sends, cx);
    });
    cx.run_until_parked();
}

/// Jede gebaute Spurzeile liegt genau neben ihrer Zeile der Zeitleiste.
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
            .map(|(i, t)| {
                let top = tl.header_height() + rows.top(i) - tl.scroll_y();
                (t.id, top, rows.height(i))
            })
            .collect()
    });
    for track in ids(page, cx) {
        let row = bounds(cx, &format!("track-row-{}", track.0));
        let (_, top, height) = *expected
            .iter()
            .find(|(id, ..)| *id == track)
            .expect("Zeile der Zeitleiste");
        assert_eq!(row.size.height, px(height), "Höhe der Spur {}", track.0);
        assert_eq!(row.top(), area.top() + px(top), "Lage der Spur {}", track.0);
    }
}

#[test]
fn all_covers_the_ten_slots() {
    assert_eq!(SlotWindow::All.range(), 0..10);
    assert_eq!(SlotWindow::All.label(), "A-J");
    assert_eq!(
        SlotWindow::ALL,
        [SlotWindow::AE, SlotWindow::FJ, SlotWindow::All]
    );
    assert_eq!(SlotWindow::All.five(), SlotWindow::AE);
    assert_eq!(SlotWindow::FJ.five(), SlotWindow::FJ);
    // Zehn Plätze brauchen fünf mehr als die große Zeile.
    assert_eq!(TRACK_TALL_ROW_H, TRACK_BIG_ROW_H + 5.0 * 23.0);
}

#[gpui::test]
fn a_to_j_makes_every_row_and_the_master_taller(cx: &mut TestAppContext) {
    let (page, _, cx) = open(project(), WIDE, cx);
    for (inserts, sends) in [
        (SlotWindow::All, SlotWindow::AE),
        (SlotWindow::AE, SlotWindow::All),
        (SlotWindow::All, SlotWindow::All),
    ] {
        set_windows(&page, inserts, sends, cx);
        for track in ids(&page, cx) {
            assert_eq!(row_height(cx, track), TRACK_TALL_ROW_H);
        }
        assert_eq!(height_of(cx, "master-row"), TRACK_TALL_ROW_H);
        assert_rows_match(&page, cx);
    }
    page.update(cx, |p, cx| p.add_track(TrackKind::Audio, cx));
    cx.run_until_parked();
    for track in ids(&page, cx) {
        assert_eq!(row_height(cx, track), TRACK_TALL_ROW_H);
    }
    assert_rows_match(&page, cx);
    for back in [SlotWindow::AE, SlotWindow::FJ] {
        set_windows(&page, SlotWindow::All, SlotWindow::All, cx);
        set_windows(&page, back, back, cx);
        for track in ids(&page, cx) {
            assert_eq!(row_height(cx, track), TRACK_BIG_ROW_H);
        }
        assert_eq!(height_of(cx, "master-row"), TRACK_BIG_ROW_H);
        assert_rows_match(&page, cx);
    }
}

#[gpui::test]
fn tall_rows_stay_flush_with_collapsed_tracks_takes_and_lanes(cx: &mut TestAppContext) {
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
    let (page, _, cx) = open(p, WIDE, cx);
    let tracks = ids(&page, cx);
    page.update(cx, |p, cx| {
        p.toggle_takes(tracks[0], cx);
        p.add_lane(AutoTarget::TrackPan(tracks[0]), cx);
        p.add_lane(AutoTarget::MasterVolume, cx);
        p.toggle_collapsed(tracks[1], cx);
    });
    set_windows(&page, SlotWindow::All, SlotWindow::AE, cx);
    assert_eq!(row_height(cx, tracks[0]), TRACK_TALL_ROW_H);
    assert_eq!(row_height(cx, tracks[1]), COLLAPSED_ROW_H);
    assert_rows_match(&page, cx);
    // Eine Spur wieder auf: sie ist gleich hoch wie die anderen.
    page.update(cx, |p, cx| p.toggle_collapsed(tracks[1], cx));
    cx.run_until_parked();
    assert_eq!(row_height(cx, tracks[1]), TRACK_TALL_ROW_H);
    assert_rows_match(&page, cx);
}

#[gpui::test]
fn tall_rows_stay_flush_after_scrolling_to_the_end(cx: &mut TestAppContext) {
    let (page, _, cx) = open(project(), (1920.0, 600.0), cx);
    set_windows(&page, SlotWindow::All, SlotWindow::All, cx);
    let last = *ids(&page, cx).last().expect("Spur");
    page.update(cx, |p, cx| p.select_track(Some(last), cx));
    let at = bounds(cx, "master-row").bottom_left() + gpui::point(px(20.0), px(40.0));
    cx.simulate_event(gpui::ScrollEvent {
        position: at,
        delta: gpui::ScrollDelta::Pixels(gpui::Point::new(px(0.0), px(-5000.0))),
        ..Default::default()
    });
    cx.run_until_parked();
    let timeline = page.read_with(cx, |p, _| p.timeline().clone());
    assert!(timeline.read_with(cx, |tl, _| tl.scroll_y()) > 0.0);
    let row = bounds(cx, &format!("track-row-{}", last.0));
    let area = bounds(cx, "song-timeline");
    let expected = timeline.read_with(cx, |tl, _| {
        let index = tl.project().tracks.iter().position(|t| t.id == last);
        let index = index.expect("Zeile");
        tl.header_height() + tl.row_layout().top(index) - tl.scroll_y()
    });
    assert_eq!(row.top(), area.top() + px(expected));
}

#[gpui::test]
fn all_ten_slots_are_click_targets(cx: &mut TestAppContext) {
    let (page, events, cx) = open(project(), WIDE, cx);
    let vocal = ids(&page, cx)[0].0;
    set_windows(&page, SlotWindow::All, SlotWindow::All, cx);
    let row = bounds(cx, &format!("track-row-{vocal}"));
    for (what, used) in [("insert", [1, 7]), ("send", [0, 8])] {
        let cell = bounds(cx, &format!("{what}-cell-{vocal}"));
        let slots: Vec<String> = (0..10)
            .map(|s| {
                let kind = if used.contains(&s) { "chip" } else { "plus" };
                format!("{what}-{kind}-{vocal}-{s}")
            })
            .collect();
        for slot in &slots {
            assert_inside(cx, slot, cell);
            assert_inside(cx, slot, row);
        }
        assert_apart(cx, &slots);
    }
    let master = bounds(cx, "master-row");
    let slots: Vec<String> = (0..10)
        .map(|s| {
            let kind = if s == 6 { "chip" } else { "plus" };
            format!("master-insert-{kind}-{s}")
        })
        .collect();
    for slot in &slots {
        assert_inside(cx, slot, master);
    }
    assert_apart(cx, &slots);

    click(cx, &format!("insert-chip-{vocal}-7"));
    assert!(events.borrow().iter().any(|e| matches!(
        e,
        SongEvent::OpenEffect { track, slot: 7 } if track.0 == vocal
    )));
    click(cx, &format!("insert-plus-{vocal}-9"));
    page.read_with(cx, |p, _| {
        assert_eq!(p.open_insert_slot(), Some((TrackId(vocal), 9)));
    });
}

#[gpui::test]
fn the_rest_of_a_tall_row_stays_at_the_top_and_the_meter_uses_it(cx: &mut TestAppContext) {
    let (page, _, cx) = open(project(), WIDE, cx);
    let vocal = ids(&page, cx)[0].0;
    let parts = [
        format!("row-view-{vocal}"),
        format!("row-mode-{vocal}"),
        format!("track-mute-{vocal}"),
        format!("io-input-{vocal}"),
        format!("io-output-{vocal}"),
        format!("io-pan-{vocal}"),
        format!("insert-chip-{vocal}-1"),
        format!("send-chip-{vocal}-0"),
    ];
    let offsets = |cx: &mut VisualTestContext| {
        let top = bounds(cx, &format!("track-row-{vocal}")).top();
        parts
            .iter()
            .map(|id| bounds(cx, id).top() - top)
            .collect::<Vec<_>>()
    };
    let before = offsets(cx);
    let meter = height_of(cx, "track-meter-bars");
    // Die Inserts werden höher, die fünf Sends bleiben oben.
    set_windows(&page, SlotWindow::All, SlotWindow::AE, cx);
    assert_eq!(offsets(cx), before);
    assert_eq!(
        height_of(cx, "track-meter-bars") - meter,
        TRACK_TALL_ROW_H - TRACK_BIG_ROW_H
    );
    set_windows(&page, SlotWindow::AE, SlotWindow::AE, cx);
    assert_eq!(height_of(cx, "track-meter-bars"), meter);
}

#[gpui::test]
fn low_rows_show_a_to_e_when_a_to_j_is_chosen(cx: &mut TestAppContext) {
    let (page, _, cx) = open(project(), WIDE, cx);
    let tracks = ids(&page, cx);
    let vocal = tracks[0].0;
    set_windows(&page, SlotWindow::All, SlotWindow::All, cx);
    let check = |cx: &mut VisualTestContext, height: f32| {
        assert_eq!(row_height(cx, TrackId(vocal)), height);
        assert_eq!(height_of(cx, "master-row"), height);
    };
    // Beat Seite: niedrige Zeilen.
    page.update(cx, |p, cx| p.set_compact(true, cx));
    cx.run_until_parked();
    check(cx, TRACK_ROW_H);
    assert!(!shown(cx, &format!("insert-chip-{vocal}-7")));
    assert_rows_match(&page, cx);
    page.update(cx, |p, cx| p.set_compact(false, cx));
    cx.run_until_parked();
    check(cx, TRACK_TALL_ROW_H);
    assert_rows_match(&page, cx);
}

#[gpui::test]
fn the_sidebar_view_has_slim_rows(cx: &mut TestAppContext) {
    let (page, _, cx) = open(project(), WIDE, cx);
    let vocal = ids(&page, cx)[0];
    set_windows(&page, SlotWindow::All, SlotWindow::All, cx);
    page.update(cx, |p, cx| {
        p.set_track_view_mode(TrackViewMode::Sidebar, cx)
    });
    cx.run_until_parked();
    assert_eq!(row_height(cx, vocal), crate::design::TRACK_SLIM_ROW_H);
    assert_rows_match(&page, cx);
    page.update(cx, |p, cx| {
        p.set_track_view_mode(TrackViewMode::Columns, cx)
    });
    cx.run_until_parked();
    assert_eq!(row_height(cx, vocal), TRACK_TALL_ROW_H);
    // Ohne die Spalte INSERTS braucht A-J dort keinen Platz.
    set_windows(&page, SlotWindow::All, SlotWindow::AE, cx);
    page.update(cx, |p, cx| p.toggle_inserts_column(cx));
    cx.run_until_parked();
    assert_eq!(row_height(cx, vocal), TRACK_BIG_ROW_H);
    assert_rows_match(&page, cx);
}

#[gpui::test]
fn the_toggle_is_remembered_except_for_f_to_j(cx: &mut TestAppContext) {
    let (page, events, cx) = open(project(), WIDE, cx);
    let vocal = ids(&page, cx)[0];
    let remembered = |events: &Events| {
        events
            .borrow()
            .iter()
            .filter_map(|e| match e {
                SongEvent::TrackView(v) => Some((v.inserts_all, v.sends_all)),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    click(cx, "inserts-window-A-J");
    assert_eq!(row_height(cx, vocal), TRACK_TALL_ROW_H);
    assert_eq!(remembered(&events), [(true, false)]);
    // F-J gilt nur für die Sitzung, die gemerkte Wahl bleibt.
    click(cx, "inserts-window-F-J");
    assert_eq!(row_height(cx, vocal), TRACK_BIG_ROW_H);
    assert_eq!(remembered(&events), [(true, false)]);
    page.read_with(cx, |p, _| {
        assert!(p.track_view().inserts_all);
        assert_eq!(p.insert_window(), SlotWindow::FJ);
    });
    click(cx, "sends-window-A-J");
    assert_eq!(remembered(&events), [(true, false), (true, true)]);
    click(cx, "inserts-window-A-E");
    click(cx, "sends-window-A-E");
    assert_eq!(row_height(cx, vocal), TRACK_BIG_ROW_H);
    assert_eq!(remembered(&events).last(), Some(&(false, false)));
}

#[gpui::test]
fn a_remembered_choice_applies_and_survives_a_new_project(cx: &mut TestAppContext) {
    let (page, events, cx) = open(project(), WIDE, cx);
    page.update(cx, |p, cx| {
        let view = TrackView {
            inserts_all: true,
            ..TrackView::default()
        };
        p.set_track_view(view, cx);
    });
    cx.run_until_parked();
    let vocal = ids(&page, cx)[0];
    assert_eq!(row_height(cx, vocal), TRACK_TALL_ROW_H);
    page.read_with(cx, |p, _| {
        assert_eq!(p.insert_window(), SlotWindow::All);
        assert_eq!(p.send_window(), SlotWindow::AE);
    });
    page.update(cx, |p, cx| {
        p.set_send_window(SlotWindow::FJ, cx);
        let document = p.project_document(&Default::default(), Vec::new(), 0.0, 120.0, cx);
        p.replace_document(&document, AssetTable::default(), cx);
    });
    cx.run_until_parked();
    let vocal = ids(&page, cx)[0];
    assert_eq!(row_height(cx, vocal), TRACK_TALL_ROW_H);
    assert_rows_match(&page, cx);
    page.read_with(cx, |p, _| {
        assert_eq!(p.insert_window(), SlotWindow::All);
        assert_eq!(p.send_window(), SlotWindow::AE);
    });
    assert!(
        events
            .borrow()
            .iter()
            .all(|e| !matches!(e, SongEvent::TrackView(_))),
        "Setzen aus den Einstellungen wird nicht zurückgemeldet"
    );
}

#[gpui::test]
fn a_to_j_fits_at_1280_and_in_narrow_columns(cx: &mut TestAppContext) {
    for width in [1280.0, 1100.0, 1920.0] {
        let (page, _, cx) = open(project(), (width, 1600.0), cx);
        let vocal = ids(&page, cx)[0].0;
        set_windows(&page, SlotWindow::All, SlotWindow::All, cx);
        let row = bounds(cx, &format!("track-row-{vocal}"));
        assert!(row.size.width <= px(width / 2.0), "{width}: Liste zu breit");
        for column in ["inserts", "sends"] {
            let what = column.trim_end_matches('s');
            let cell_id = format!("{what}-cell-{vocal}");
            if !shown(cx, &cell_id) {
                continue;
            }
            let cell = bounds(cx, &cell_id);
            let toggle = bounds(cx, &format!("{column}-window"));
            assert!(
                toggle.left() >= cell.left() && toggle.right() <= cell.right(),
                "{width}: {column} {toggle:?} ragt aus {cell:?}"
            );
            let items: Vec<String> = SlotWindow::ALL
                .iter()
                .map(|w| format!("{column}-window-{}", w.label()))
                .collect();
            assert_apart(cx, &items);
            let title = format!("header-title-{column}");
            if shown(cx, &title) {
                assert_apart(cx, &[title, format!("{column}-window")]);
            }
        }
        if width >= 1280.0 {
            assert!(shown(cx, &format!("insert-cell-{vocal}")), "{width}");
        }
    }
}
