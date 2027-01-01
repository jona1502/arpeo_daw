//! Tests der Ansicht "Seitenleiste": zwei Kanalzüge neben schmalen Spurzeilen.

use gpui::{Modifiers, TestAppContext, VisualTestContext, px, size};
use rustdaw_model::{TrackId, TrackKind};

use super::beat_timeline_tests::{on_song, open_demo};
use super::*;
use crate::design::TRACK_SLIM_ROW_H;
use crate::layout_tests::{assert_inside, bounds, window};
use crate::song::track_view::TrackViewMode;
use crate::timeline::rows::RowHeights;

fn shown(cx: &mut VisualTestContext, id: &str) -> bool {
    let id: &'static str = Box::leak(id.to_owned().into_boxed_str());
    cx.debug_bounds(id).is_some()
}

fn click(cx: &mut VisualTestContext, id: &str) {
    let at = bounds(cx, id).center();
    cx.simulate_click(at, Modifiers::default());
    cx.run_until_parked();
}

fn ids(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<TrackId> {
    on_song(shell, cx, |p, _| {
        p.project().tracks.iter().map(|t| t.id).collect()
    })
}

fn sidebar(cx: &mut TestAppContext) -> (Entity<Shell>, &mut VisualTestContext) {
    let (shell, cx) = open_demo(cx);
    cx.simulate_resize(size(px(1280.0), px(720.0)));
    cx.run_until_parked();
    click(cx, "view-mode-sidebar");
    (shell, cx)
}

fn assert_rows_match(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    let timeline = on_song(shell, cx, |p, _| p.timeline().clone());
    let area = bounds(cx, "song-timeline");
    let (id, top, height) = timeline.read_with(cx, |tl, _| {
        let rows = tl.row_layout();
        let first = tl.project().tracks[0].id;
        (
            first.0,
            tl.header_height() + rows.top(0) - tl.scroll_y(),
            rows.height(0),
        )
    });
    let row = bounds(cx, &format!("track-row-{id}"));
    assert_eq!(row.size.height, px(height));
    assert_eq!(row.top(), area.top() + px(top));
}

#[gpui::test]
fn the_two_strips_show_the_selected_track_and_the_master(cx: &mut TestAppContext) {
    let (shell, cx) = open_demo(cx);
    assert!(!shown(cx, "inspector"), "Spalten Ansicht ohne Kanalzüge");
    click(cx, "view-mode-sidebar");
    let tracks = ids(&shell, cx);
    // Ohne Auswahl steht die erste Spur da.
    assert!(shown(cx, &format!("inspector-strip-{}", tracks[0].0)));
    assert!(shown(cx, "inspector-master"));
    click(cx, &format!("track-row-{}", tracks[1].0));
    let strip = format!("inspector-strip-{}", tracks[1].0);
    assert!(shown(cx, &strip));
    // Ein zweiter Klick schließt nichts.
    click(cx, &format!("track-row-{}", tracks[1].0));
    assert!(shown(cx, &strip));
    click(cx, "view-mode-columns");
    assert!(!shown(cx, "inspector"));
}

#[gpui::test]
fn a_deleted_track_and_undo_update_the_strip(cx: &mut TestAppContext) {
    let (shell, cx) = sidebar(cx);
    let tracks = ids(&shell, cx);
    on_song(&shell, cx, |p, cx| p.select_track(Some(tracks[2]), cx));
    assert!(shown(cx, &format!("inspector-strip-{}", tracks[2].0)));
    on_song(&shell, cx, |p, cx| p.delete_track(tracks[2], cx));
    assert!(!shown(cx, &format!("inspector-strip-{}", tracks[2].0)));
    let next = on_song(&shell, cx, |p, _| p.selected_track()).unwrap_or(tracks[0]);
    assert!(shown(cx, &format!("inspector-strip-{}", next.0)));
    shell.update(cx, |shell, cx| shell.undo(cx));
    cx.run_until_parked();
    assert!(shown(cx, "inspector"));
}

#[gpui::test]
fn a_send_track_has_no_sends(cx: &mut TestAppContext) {
    let (shell, cx) = sidebar(cx);
    let bus = on_song(&shell, cx, |p, cx| {
        p.add_track(TrackKind::Bus, cx);
        let id = p.project().tracks.last().map(|t| t.id);
        p.select_track(id, cx);
        id
    })
    .expect("Send Spur");
    assert!(shown(cx, &format!("inspector-strip-{}", bus.0)));
    assert!(shown(cx, "inspector-no-sends"));
}

#[gpui::test]
fn the_rows_are_slim_and_stay_flush_and_drawn_heights_survive(cx: &mut TestAppContext) {
    let (shell, cx) = open_demo(cx);
    let tracks = ids(&shell, cx);
    let first = tracks[0].0;
    on_song(&shell, cx, |p, cx| {
        p.set_row_heights(&format!("{first}:90"), cx)
    });
    let spec = on_song(&shell, cx, |p, _| p.row_heights_spec());
    click(cx, "view-mode-sidebar");
    let row = bounds(cx, &format!("track-row-{first}"));
    assert_eq!(row.size.height, px(TRACK_SLIM_ROW_H));
    assert_rows_match(&shell, cx);
    for button in ["mute", "solo", "rec", "monitor"] {
        assert_inside(cx, &format!("track-{button}-{first}"), row);
    }
    assert_inside(cx, &format!("SongPage:TrackVolume(TrackId({first}))"), row);
    assert!(!shown(cx, &format!("row-grip-{first}")));
    click(cx, &format!("track-mute-{first}"));
    assert!(on_song(&shell, cx, |p, _| p.project().tracks[0].mute));
    shell.update(cx, |shell, cx| shell.undo(cx));
    cx.run_until_parked();
    click(cx, "view-mode-columns");
    let row = bounds(cx, &format!("track-row-{first}"));
    assert_eq!(row.size.height, px(90.0));
    assert_rows_match(&shell, cx);
    assert_eq!(on_song(&shell, cx, |p, _| p.row_heights_spec()), spec);
    // Der Wechsel selbst ändert das Projekt nicht.
    let before = on_song(&shell, cx, |p, _| p.revision());
    click(cx, "view-mode-sidebar");
    assert_eq!(on_song(&shell, cx, |p, _| p.revision()), before);
}

#[gpui::test]
fn the_strip_buttons_and_the_automation_mode_edit_the_track(cx: &mut TestAppContext) {
    let (shell, cx) = sidebar(cx);
    let first = ids(&shell, cx)[0];
    click(cx, &format!("fm-m-{}", first.0));
    assert!(on_song(&shell, cx, |p, _| p.project().tracks[0].mute));
    click(cx, &format!("inspector-mode-{}", first.0));
    let lanes = on_song(&shell, cx, |p, _| p.project().tracks[0].lanes.len());
    assert_eq!(lanes, 1);
}

#[gpui::test]
fn fader_and_buttons_stay_inside_a_small_window(cx: &mut TestAppContext) {
    let (shell, cx) = sidebar(cx);
    let first = ids(&shell, cx)[0];
    let panel = bounds(cx, "inspector");
    let all = window(cx);
    assert_inside(cx, "inspector", all);
    for id in [
        format!("fm-m-{}", first.0),
        format!("fm-s-{}", first.0),
        format!("full-mixer-fader-{}", first.0),
        "full-mixer-fader-master".to_owned(),
        "fm-master-mono".to_owned(),
    ] {
        assert_inside(cx, &id, panel);
    }
    assert!(bounds(cx, "song-timeline").size.width > px(400.0));
    assert_eq!(
        on_song(&shell, cx, |p, _| p.track_view().mode),
        TrackViewMode::Sidebar
    );
}
