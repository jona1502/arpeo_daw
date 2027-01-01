//! Escape schließt die Aufklappmenüs, die Menüs der Titelleiste gehen unter ihr auf.

use gpui::{Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px};
use rustdaw_model::TrackKind;

use super::beat_timeline_tests::{clip_point, first_clip, on_song, open_demo};
use super::*;
use crate::chrome::menu::Menu;
use crate::layout_tests::bounds;
use crate::timeline::lane_target::LaneOwner;

fn open_title_menu(cx: &mut VisualTestContext, label: &str) {
    let at = bounds(cx, &format!("menu-{label}")).center();
    cx.simulate_click(at, Modifiers::default());
    cx.run_until_parked();
}

fn escape(cx: &mut VisualTestContext) {
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
}

fn title_menu(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Option<Menu> {
    shell.read_with(cx, |shell, _| shell.chrome.open_menu)
}

#[gpui::test]
fn escape_closes_a_title_menu_and_the_focus_stays(cx: &mut TestAppContext) {
    let (shell, cx) = open_demo(cx);
    let timeline = bounds(cx, "song-timeline").center();
    cx.simulate_click(timeline, Modifiers::default());
    cx.run_until_parked();
    let focus = cx.update(|window, cx| window.focused(cx));
    assert!(focus.is_some());
    for menu in Menu::ALL {
        open_title_menu(cx, menu.label());
        assert_eq!(title_menu(&shell, cx), Some(menu));
        assert_eq!(cx.update(|window, cx| window.focused(cx)), focus);
        escape(cx);
        assert_eq!(title_menu(&shell, cx), None, "{}", menu.label());
        assert_eq!(cx.update(|window, cx| window.focused(cx)), focus);
    }
}

#[gpui::test]
fn title_menus_open_below_the_titlebar_so_another_title_switches(cx: &mut TestAppContext) {
    let (shell, cx) = open_demo(cx);
    for (first, next) in [
        ("File", Menu::Edit),
        ("Edit", Menu::File),
        ("View", Menu::Tools),
    ] {
        open_title_menu(cx, first);
        let title = bounds(cx, &format!("menu-{first}"));
        let panel = bounds(cx, "menu-dropdown");
        assert!(
            panel.top() >= title.bottom() - px(1.5),
            "{first}: {panel:?}"
        );
        open_title_menu(cx, next.label());
        assert_eq!(title_menu(&shell, cx), Some(next));
        escape(cx);
    }
}

#[gpui::test]
fn escape_closes_the_menus_of_the_song_page(cx: &mut TestAppContext) {
    let (shell, cx) = open_demo(cx);
    let at = point(px(400.0), px(300.0));
    let track = on_song(&shell, cx, |page, _| page.project().tracks[0].id);
    let has = |shell: &Entity<Shell>, cx: &mut VisualTestContext| {
        shell.read_with(cx, |shell, cx| shell.song_page.read(cx).has_dropdown())
    };

    on_song(&shell, cx, |page, cx| page.open_menu(track, at, cx));
    assert!(has(&shell, cx));
    escape(cx);
    assert!(!has(&shell, cx), "Spur Menü");

    on_song(&shell, cx, |page, cx| {
        page.open_lane_menu(LaneOwner::Track(track), at, cx)
    });
    assert!(has(&shell, cx));
    escape(cx);
    assert!(!has(&shell, cx), "+ Lane");

    on_song(&shell, cx, |page, cx| page.open_master_auto_menu(at, cx));
    assert!(has(&shell, cx));
    escape(cx);
    assert!(!has(&shell, cx), "Master Automation");
}

#[gpui::test]
fn escape_closes_the_clip_menu_of_the_timeline(cx: &mut TestAppContext) {
    let (shell, cx) = open_demo(cx);
    let clip = first_clip(&shell, TrackKind::Audio, cx);
    let at = clip_point(&shell, clip, cx);
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    cx.run_until_parked();
    assert!(cx.debug_bounds("clip-menu").is_some());
    escape(cx);
    assert!(cx.debug_bounds("clip-menu").is_none());
}

#[gpui::test]
fn escape_closes_the_menus_of_the_mixer(cx: &mut TestAppContext) {
    let (shell, cx) = open_demo(cx);
    let at = point(px(400.0), px(300.0));
    let mixer = shell.read_with(cx, |shell, _| shell.mixer.clone());
    let track = on_song(&shell, cx, |page, _| page.project().tracks[0].id);
    shell.update(cx, |shell, cx| shell.show_bottom_tab(BottomTab::Mixer, cx));
    cx.run_until_parked();
    let has = |cx: &mut VisualTestContext| mixer.read_with(cx, |mixer, _| mixer.has_menu());

    mixer.update(cx, |mixer, cx| mixer.open_slot_menu(Some(track), 0, at, cx));
    cx.run_until_parked();
    assert!(has(cx));
    escape(cx);
    assert!(!has(cx), "Insert Platz");

    mixer.update(cx, |mixer, cx| mixer.open_strip_menu(track, at, cx));
    cx.run_until_parked();
    assert!(has(cx));
    escape(cx);
    assert!(!has(cx), "Kanalzug");
}

#[gpui::test]
fn escape_closes_the_view_menu_and_no_hint_lies_above_it(cx: &mut TestAppContext) {
    let (_shell, cx) = open_demo(cx);
    let at = bounds(cx, "view-menu-button").center();
    cx.simulate_click(at, Modifiers::default());
    cx.run_until_parked();
    assert!(cx.debug_bounds("view-menu").is_some());
    assert!(cx.update(|_, cx| crate::widgets::floating::hints_hidden(cx)));
    escape(cx);
    assert!(cx.debug_bounds("view-menu").is_none());
    assert!(!cx.update(|_, cx| crate::widgets::floating::hints_hidden(cx)));
}
