//! Die Song Seite bei schmalem Fenster: die Zeitleiste behält etwa die halbe Breite.

use gpui::{Modifiers, TestAppContext, VisualTestContext, size};

use super::*;
use crate::layout_tests::{assert_apart, assert_inside, bounds, window};
use crate::mock::{MockEngine, demo_rows};
use crate::song::column_fit::{NARROW_INSERTS_W, NARROW_SENDS_W};

fn open(cx: &mut TestAppContext) -> (Entity<Shell>, &mut VisualTestContext) {
    cx.update(|cx| cx.bind_keys(crate::global_key_bindings()));
    let link = Box::new(MockEngine::new(demo_rows()));
    let (shell, cx) = cx.add_window_view(|_, cx| Shell::new(link, demo_rows(), cx));
    (shell, cx)
}

fn resize(cx: &mut VisualTestContext, w: f32, h: f32) {
    cx.simulate_resize(size(px(w), px(h)));
    cx.run_until_parked();
}

/// INSERTS, SENDS, I/O.
fn cols(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> (f32, f32, f32) {
    shell.read_with(cx, |shell, cx| {
        let w = shell.song_page.read(cx).column_widths();
        (w.inserts, w.sends, w.io)
    })
}

fn timeline_w(cx: &mut VisualTestContext) -> f32 {
    f32::from(bounds(cx, "song-timeline").size.width)
}

fn click(cx: &mut VisualTestContext, id: &str) {
    let at = bounds(cx, id).center();
    cx.simulate_click(at, Modifiers::default());
    cx.run_until_parked();
}

#[gpui::test]
fn the_timeline_keeps_half_the_window(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    for browser in [true, false] {
        for (w, h) in [
            (1280.0, 720.0),
            (1280.0, 800.0),
            (1680.0, 1000.0),
            (1920.0, 1080.0),
        ] {
            resize(cx, w, h);
            let width = timeline_w(cx);
            assert!(width >= w / 2.0 - 8.0, "{browser} {w}x{h}: {width}");
            let all = window(cx);
            assert_inside(cx, "song-timeline", all);
        }
        shell.update(cx, |shell, cx| shell.toggle_dock(DockSide::Left, cx));
        cx.run_until_parked();
    }
}

#[gpui::test]
fn columns_give_way_at_1280_and_come_back_with_room(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    resize(cx, 1920.0, 1080.0);
    let wide = cols(&shell, cx);
    assert!(wide.0 > 0.0 && wide.1 > 0.0 && wide.2 > 0.0, "{wide:?}");
    resize(cx, 1280.0, 800.0);
    // I/O und SENDS sind zu, die Inserts bleiben mit allen fünf Plätzen.
    let (inserts, sends, io) = cols(&shell, cx);
    assert!(inserts >= NARROW_INSERTS_W, "{inserts}");
    assert_eq!((sends, io), (0.0, 0.0));
    shell.update(cx, |shell, cx| {
        shell
            .song_page
            .update(cx, |page, cx| page.add_track(TrackKind::Audio, cx));
    });
    cx.run_until_parked();
    let track = shell.read_with(cx, |s, cx| {
        s.song_page.read(cx).project().tracks.last().map(|t| t.id.0)
    });
    let track = track.expect("Spur");
    for slot in 0..5 {
        let all = window(cx);
        assert_inside(cx, &format!("insert-plus-{track}-{slot}"), all);
    }
    let chosen = shell.read_with(cx, |s, cx| s.song_page.read(cx).track_view());
    assert!(chosen.inserts && chosen.sends);
    resize(cx, 1920.0, 1080.0);
    assert_eq!(cols(&shell, cx), wide);
}

#[gpui::test]
fn a_click_wins_over_the_automatic_and_keeps_the_choice(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    resize(cx, 1100.0, 720.0);
    assert_eq!(cols(&shell, cx).1, 0.0);
    // Der Schalter zeigt "aus", ein Klick holt die Spalte her, ohne die Wahl zu ändern.
    click(cx, "view-menu-button");
    click(cx, "view-menu-sends");
    assert!(cols(&shell, cx).1 >= NARROW_SENDS_W);
    let view = shell.read_with(cx, |s, cx| s.song_page.read(cx).track_view());
    assert!(view.sends);
    click(cx, "view-menu-sends");
    assert_eq!(cols(&shell, cx).1, 0.0);
    click(cx, "view-menu-sends");
    assert!(cols(&shell, cx).1 >= NARROW_SENDS_W);
}

#[gpui::test]
fn the_transport_fits_at_1280(cx: &mut TestAppContext) {
    let (_shell, cx) = open(cx);
    for (w, h) in [
        (1280.0, 720.0),
        (1280.0, 800.0),
        (1680.0, 1000.0),
        (1920.0, 1080.0),
    ] {
        resize(cx, w, h);
        let ids = ["tr-rec", "tr-bpm", "dock-left", "dock-right", "full-mixer"].map(str::to_owned);
        assert_apart(cx, &ids);
        let right = bounds(cx, "full-mixer").right();
        assert!(right <= px(w - 8.0), "{w}: {right:?}");
    }
}

#[gpui::test]
fn the_punch_mark_shows_only_while_punch_is_on(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    resize(cx, 1280.0, 720.0);
    assert!(cx.debug_bounds("tr-punch").is_none());
    shell.update(cx, |shell, cx| shell.toggle_punch(cx));
    cx.run_until_parked();
    let ids = ["tr-rec", "tr-punch", "tr-bpm", "dock-left"].map(str::to_owned);
    assert_apart(cx, &ids);
    assert!(bounds(cx, "full-mixer").right() <= px(1272.0));
    click(cx, "tr-punch");
    assert!(!shell.read_with(cx, |s, _| s.chrome.punch));
    assert!(cx.debug_bounds("tr-punch").is_none());
}

#[gpui::test]
fn the_setting_and_the_header_toggle_mean_the_same_value(cx: &mut TestAppContext) {
    use crate::song::track_list::SlotWindow;
    let (shell, cx) = open(cx);
    resize(cx, 1920.0, 1080.0);
    let window_of = |cx: &mut VisualTestContext| {
        shell.read_with(cx, |s, cx| s.song_page.read(cx).insert_window())
    };
    let stored =
        |cx: &mut VisualTestContext| shell.read_with(cx, |s, _| s.prefs.track_view().inserts_all);
    shell.update(cx, |shell, cx| {
        shell.run_command(crate::commands::SETTINGS_APPEARANCE, cx)
    });
    cx.run_until_parked();
    click(cx, "settings-insert-slots-1");
    assert_eq!((window_of(cx), stored(cx)), (SlotWindow::All, true));
    shell.update_in(cx, |shell, window, cx| shell.toggle_settings(window, cx));
    cx.run_until_parked();
    click(cx, "inserts-window-A-E");
    assert_eq!((window_of(cx), stored(cx)), (SlotWindow::AE, false));
}
