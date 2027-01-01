//! Tests des gemeinsamen Kopfs der Spurliste: Titel, Fensterwahl, das Ansichtsmenü, Höhen und
//! schmale Spalten.

use gpui::{Bounds, Entity, Modifiers, Pixels, TestAppContext, VisualTestContext, point, px, size};
use rustdaw_model::{Project, Rgb, Track, TrackKind};

use crate::design::{RULER_H, SECTION_TOP};
use crate::layout_tests::{assert_apart, assert_inside, bounds};
use crate::pages::song::SongPage;
use crate::song::track_view::TrackViewMode;
use crate::theme::Theme;

fn project() -> Project {
    let mut p = Project::new("t");
    for name in ["Vocal", "Keys"] {
        let id = p.next_track_id();
        p.tracks
            .push(Track::new(id, name, Rgb(200, 80, 80), TrackKind::Audio));
    }
    p
}

fn open(theme: Theme, cx: &mut TestAppContext) -> (Entity<SongPage>, &mut VisualTestContext) {
    let (page, cx) = cx.add_window_view(|_, cx| SongPage::with_project(project(), theme, cx));
    cx.simulate_resize(size(px(1920.0), px(1000.0)));
    cx.run_until_parked();
    (page, cx)
}

fn click(cx: &mut VisualTestContext, id: &str) {
    let at = bounds(cx, id).center();
    cx.simulate_click(at, Modifiers::default());
    cx.run_until_parked();
}

fn shown(cx: &mut VisualTestContext, id: &str) -> bool {
    let id: &'static str = Box::leak(id.to_owned().into_boxed_str());
    cx.debug_bounds(id).is_some()
}

const COLUMNS: [&str; 4] = ["tracks", "inserts", "sends", "io"];

/// Titel und zweite Reihe jeder gezeigten Spalte liegen in ihr und übereinander.
fn assert_header_fits(cx: &mut VisualTestContext) {
    let header = bounds(cx, "list-header");
    for column in COLUMNS {
        let cell = format!("header-column-{column}");
        if !shown(cx, &cell) {
            continue;
        }
        let cell = bounds(cx, &cell);
        assert_inside_of(cell, header);
        assert_inside(cx, &format!("header-title-{column}"), cell);
    }
    let tracks = bounds(cx, "header-column-tracks");
    let mut parts = vec![
        "header-title-tracks".to_owned(),
        "section-lane-label".to_owned(),
    ];
    for id in ["view-menu-button", "view-mode-columns", "view-mode-sidebar"] {
        if shown(cx, id) {
            assert_inside(cx, id, tracks);
            parts.push(id.to_owned());
        }
    }
    assert_inside(cx, "section-lane-label", tracks);
    assert_apart(cx, &parts);
    for column in ["inserts", "sends"] {
        let toggle = format!("{column}-window");
        if !shown(cx, &toggle) {
            continue;
        }
        let cell = bounds(cx, &format!("header-column-{column}"));
        assert_inside(cx, &toggle, cell);
        assert_apart(cx, &[format!("header-title-{column}"), toggle]);
    }
}

fn assert_inside_of(inner: Bounds<Pixels>, outer: Bounds<Pixels>) {
    assert!(inner.left() >= outer.left() && inner.right() <= outer.right());
    assert!(inner.top() >= outer.top() && inner.bottom() <= outer.bottom());
}

#[gpui::test]
fn one_header_with_titles_above_the_toggles(cx: &mut TestAppContext) {
    for theme in [Theme::dark(), Theme::light()] {
        let (page, cx) = open(theme, cx);
        assert_header_fits(cx);
        let area = bounds(cx, "song-timeline");
        let header = bounds(cx, "list-header");
        let head = page.read_with(cx, |p, cx| {
            p.timeline().read(cx).header_height() - crate::design::TRACK_BIG_ROW_H
        });
        assert_eq!(header.top(), area.top());
        assert_eq!(header.size.height, px(head));
        assert!(head >= RULER_H);
        // Die zweite Reihe liegt auf der Höhe der Übersichtsleiste.
        for id in ["section-lane-label", "inserts-window", "sends-window"] {
            let row = bounds(cx, id);
            assert_eq!(row.top(), area.top() + px(SECTION_TOP), "{id}");
        }
        for gone in ["track-view-inserts", "track-view-sends"] {
            assert!(!shown(cx, gone), "{gone}");
        }
    }
}

#[gpui::test]
fn the_view_menu_stays_open_while_toggling(cx: &mut TestAppContext) {
    let (page, cx) = open(Theme::dark(), cx);
    let view = |cx: &mut VisualTestContext| page.read_with(cx, |p, _| p.track_view());
    assert!(!shown(cx, "view-menu"));
    click(cx, "view-menu-button");
    assert!(shown(cx, "view-menu"));
    click(cx, "view-menu-inserts");
    assert!(!view(cx).inserts && shown(cx, "view-menu"));
    assert!(!shown(cx, "header-column-inserts"));
    click(cx, "view-menu-sends");
    assert!(!view(cx).sends && shown(cx, "view-menu"));
    assert_header_fits(cx);
    click(cx, "view-menu-button");
    assert!(!shown(cx, "view-menu"), "Symbol schließt");
    click(cx, "view-menu-button");
    let outside = bounds(cx, "song-timeline").center();
    cx.simulate_click(outside, Modifiers::default());
    cx.run_until_parked();
    assert!(!shown(cx, "view-menu"), "Klick daneben schließt");
    // Die Symbole wechseln die Ansicht, dort gibt es kein Menü.
    click(cx, "view-mode-sidebar");
    assert_eq!(view(cx).mode, TrackViewMode::Sidebar);
    // Dort bietet das Menü nur die Master Spur.
    click(cx, "view-menu-button");
    assert!(shown(cx, "view-menu-master"));
    assert!(!shown(cx, "view-menu-inserts") && !shown(cx, "view-menu-sends"));
    click(cx, "view-menu-button");
    assert_header_fits(cx);
    click(cx, "view-mode-columns");
    assert_eq!(view(cx).mode, TrackViewMode::Columns);
    click(cx, "view-menu-button");
    page.update(cx, |p, cx| assert!(p.close_dropdowns(cx)));
    cx.run_until_parked();
    assert!(!shown(cx, "view-menu"), "Escape schließt");
}

#[gpui::test]
fn narrow_columns_do_not_overflow(cx: &mut TestAppContext) {
    let (_, cx) = open(Theme::light(), cx);
    // Alle Grenzen ganz nach links ziehen, die Spalten stehen auf ihrer Mindestbreite.
    for grip in [
        "track-col-handle-1",
        "track-col-handle-2",
        "track-col-handle-end",
    ] {
        let from = bounds(cx, grip).center();
        let left = gpui::MouseButton::Left;
        cx.simulate_mouse_down(from, left, Modifiers::default());
        let to = point(px(0.0), from.y);
        cx.simulate_mouse_move(to, Some(left), Modifiers::default());
        cx.simulate_mouse_up(to, left, Modifiers::default());
        cx.run_until_parked();
        assert_header_fits(cx);
    }
}

#[gpui::test]
fn the_line_between_sends_and_io_runs_through_the_header(cx: &mut TestAppContext) {
    let (_, cx) = open(Theme::dark(), cx);
    let line = bounds(cx, "column-separator-io");
    let header = bounds(cx, "list-header");
    let io = bounds(cx, "header-column-io");
    assert_eq!(line.top(), header.top());
    assert_eq!(line.left(), io.left() - px(1.0));
}
