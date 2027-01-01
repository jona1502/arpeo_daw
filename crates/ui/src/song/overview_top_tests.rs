//! Tests der Übersichtsleiste unter dem Lineal: Lage, Höhe des Kopfs, Bündigkeit der Zeilen,
//! Klicks und das Anlegen von Abschnitten, solange die Leiste ihr Band verdeckt.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    Entity, Modifiers, MouseButton, MouseDownEvent, Pixels, Point, TestAppContext,
    VisualTestContext, point, px, size,
};
use rustdaw_model::{Project, Rgb, Section, Tick, Track, TrackKind};

use crate::design::{HEADER_H, MARKER_LANE_TOP, RULER_H, SECTION_H, SECTION_TOP, TRACK_BIG_ROW_H};
use crate::layout_tests::bounds;
use crate::pages::song::{SongEvent, SongPage};
use crate::theme::Theme;
use crate::timeline::rows::RowHeights;

type Events = Rc<RefCell<Vec<SongEvent>>>;

fn project(sections: bool) -> Project {
    let mut p = Project::new("t");
    for name in ["Vocal", "Keys"] {
        let id = p.next_track_id();
        p.tracks
            .push(Track::new(id, name, Rgb(200, 80, 80), TrackKind::Audio));
    }
    if sections {
        let id = p.next_section_id();
        p.sections.push(Section {
            id,
            name: "Intro".into(),
            start: Tick::ZERO,
            length: Tick(4 * 3840),
            color: Rgb(1, 2, 3),
        });
    }
    p
}

fn open(
    project: Project,
    cx: &mut TestAppContext,
) -> (Entity<SongPage>, Events, &mut VisualTestContext) {
    let (page, cx) = cx.add_window_view(|_, cx| SongPage::with_project(project, Theme::dark(), cx));
    cx.simulate_resize(size(px(1920.0), px(1000.0)));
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

/// Höhe des Kopfs der Zeitleiste ohne die Master Zeile darunter.
fn header_h(page: &Entity<SongPage>, cx: &mut VisualTestContext) -> f32 {
    page.read_with(cx, |p, cx| {
        p.timeline().read(cx).header_height() - TRACK_BIG_ROW_H
    })
}

fn set_overview(page: &Entity<SongPage>, cx: &mut VisualTestContext, on: bool) {
    page.update(cx, |p, cx| p.set_overview(on, cx));
    cx.run_until_parked();
}

/// Fensterposition in der Zeitleiste.
fn at(cx: &mut VisualTestContext, x: f32, y: f32) -> Point<Pixels> {
    let area = bounds(cx, "song-timeline");
    point(area.left() + px(x), area.top() + px(y))
}

fn right_click(cx: &mut VisualTestContext, position: Point<Pixels>) {
    cx.simulate_mouse_down(position, MouseButton::Right, Modifiers::default());
    cx.run_until_parked();
}

fn double_click(cx: &mut VisualTestContext, position: Point<Pixels>) {
    cx.simulate_event(MouseDownEvent {
        position,
        button: MouseButton::Left,
        modifiers: Modifiers::default(),
        click_count: 2,
        first_mouse: false,
    });
    cx.simulate_mouse_up(position, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
}

fn sections(page: &Entity<SongPage>, cx: &mut VisualTestContext) -> usize {
    page.read_with(cx, |p, _| p.project().sections.len())
}

fn assert_rows_match(page: &Entity<SongPage>, cx: &mut VisualTestContext) {
    let timeline = page.read_with(cx, |p, _| p.timeline().clone());
    let area = bounds(cx, "song-timeline");
    let expected: Vec<(u32, f32)> = timeline.read_with(cx, |tl, _| {
        let rows = tl.row_layout();
        tl.project()
            .tracks
            .iter()
            .enumerate()
            .take(2)
            .map(|(i, t)| (t.id.0, tl.header_height() + rows.top(i) - tl.scroll_y()))
            .collect()
    });
    for (id, top) in expected {
        let row = bounds(cx, &format!("track-row-{id}"));
        assert_eq!(row.top(), area.top() + px(top), "Spur {id}");
    }
}

#[gpui::test]
fn the_strip_sits_under_the_ruler_and_sections_get_their_own_row(cx: &mut TestAppContext) {
    for with_sections in [false, true] {
        let (page, _, cx) = open(project(with_sections), cx);
        let area = bounds(cx, "song-timeline");
        let strip = bounds(cx, "overview-strip");
        assert_eq!(strip.top(), area.top() + px(SECTION_TOP));
        assert_eq!(strip.size.height, px(SECTION_H));
        let extra = if with_sections { SECTION_H } else { 0.0 };
        assert_eq!(header_h(&page, cx), HEADER_H + extra);
        // Die Beschriftung der Abschnitte liegt auf der Höhe ihrer Zeile.
        let label = bounds(cx, "section-lane-label");
        let row = if with_sections { HEADER_H } else { RULER_H };
        assert_eq!(label.top(), area.top() + px(row));
        set_overview(&page, cx, false);
        assert!(cx.debug_bounds("overview-strip").is_none());
        assert_eq!(header_h(&page, cx), HEADER_H);
    }
}

#[gpui::test]
fn rows_of_both_columns_stay_flush_in_every_combination(cx: &mut TestAppContext) {
    for with_sections in [false, true] {
        let (page, _, cx) = open(project(with_sections), cx);
        for strip in [true, false] {
            set_overview(&page, cx, strip);
            for _chord in 0..2 {
                page.update(cx, |p, cx| p.toggle_chord_lane(cx));
                for _tempo in 0..2 {
                    page.update(cx, |p, cx| p.toggle_tempo_lane(cx));
                    cx.run_until_parked();
                    assert_rows_match(&page, cx);
                }
            }
        }
    }
}

#[gpui::test]
fn clicks_on_the_strip_do_not_reach_the_timeline(cx: &mut TestAppContext) {
    let (page, events, cx) = open(project(false), cx);
    let strip = bounds(cx, "overview-strip").center();
    right_click(cx, strip);
    assert!(cx.debug_bounds("arrange-menu-0").is_none());
    double_click(cx, strip);
    assert_eq!(sections(&page, cx), 0);
    assert!(
        !events
            .borrow()
            .iter()
            .any(|e| matches!(e, SongEvent::Seek(_)))
    );
}

#[gpui::test]
fn without_sections_the_marker_lane_creates_one(cx: &mut TestAppContext) {
    let (page, _, cx) = open(project(false), cx);
    let lane = at(cx, 100.0, MARKER_LANE_TOP + 7.0);
    right_click(cx, lane);
    assert!(cx.debug_bounds("arrange-menu-0").is_some());
    // Neben dem offenen Menü.
    let beside = at(cx, 700.0, MARKER_LANE_TOP + 7.0);
    double_click(cx, beside);
    assert_eq!(sections(&page, cx), 1);
    assert_eq!(header_h(&page, cx), HEADER_H + SECTION_H);
}
