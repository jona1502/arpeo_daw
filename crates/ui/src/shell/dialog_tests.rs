//! Solange eine Rückfrage offen ist, erreicht nichts die App dahinter.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    Modifiers, MouseButton, PromptButton, PromptLevel, ScrollDelta, ScrollEvent, TestAppContext,
    VisualTestContext, point, px,
};
use rustdaw_model::TrackKind;

use super::beat_timeline_tests::{
    clip_count, clip_point, drag, drop_files, first_clip, open_demo, undo_len,
};
use super::*;
use crate::commands::TRACK_ADD_AUDIO;
use crate::layout_tests::{assert_inside, bounds, window};
use crate::link::RecordingLink;
use crate::mock::demo_rows;

/// Die Rückfrage, die im Test gezeichnet wird.
fn install(cx: &mut TestAppContext) {
    cx.update(crate::dialog::install);
}

fn is_open(cx: &mut VisualTestContext) -> bool {
    cx.update(|window, _| window.has_active_prompt())
}

/// Demo Projekt mit ungespeicherter Änderung und der Frage "speichern?" aus "Neues Projekt".
fn asking(cx: &mut TestAppContext) -> (Entity<Shell>, &mut VisualTestContext) {
    install(cx);
    let (shell, cx) = open_demo(cx);
    shell.update(cx, |shell, cx| {
        shell.run_command(TRACK_ADD_AUDIO, cx);
    });
    cx.run_until_parked();
    shell.update(cx, |shell, cx| shell.file_command(FileCommand::New, cx));
    cx.run_until_parked();
    assert!(is_open(cx), "eine Rückfrage");
    (shell, cx)
}

#[gpui::test]
fn dropping_files_while_a_dialog_is_open_imports_nothing(cx: &mut TestAppContext) {
    let (shell, cx) = asking(cx);
    let before = clip_count(&shell, cx);
    let at = bounds(cx, "song-timeline").center();
    drop_files(&["/musik/take.wav"], at, cx);
    assert_eq!(clip_count(&shell, cx), before);
    assert!(shell.read_with(cx, |shell, _| shell.bpm_dialog.is_none()));
    assert!(is_open(cx));
}

#[gpui::test]
fn mouse_and_wheel_do_not_reach_the_app_behind_a_dialog(cx: &mut TestAppContext) {
    let (shell, cx) = asking(cx);
    let clip = first_clip(&shell, TrackKind::Audio, cx);
    let at = clip_point(&shell, clip, cx);
    let before = undo_len(&shell, cx);
    drag(at, 200.0, cx);
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    cx.run_until_parked();
    assert_eq!(undo_len(&shell, cx), before);
    assert!(cx.debug_bounds("clip-menu").is_none());
    // Die Titelleiste: kein Menü.
    cx.simulate_click(point(px(20.0), px(20.0)), Modifiers::default());
    let file = bounds(cx, "menu-File").center();
    cx.simulate_click(file, Modifiers::default());
    assert_eq!(shell.read_with(cx, |s, _| s.chrome.open_menu), None);
    assert!(is_open(cx));
}

#[gpui::test]
fn shortcuts_do_not_reach_the_app_behind_a_dialog(cx: &mut TestAppContext) {
    let (shell, cx) = asking(cx);
    let before = undo_len(&shell, cx);
    cx.simulate_keystrokes("ctrl-z ctrl-s f1");
    cx.run_until_parked();
    assert_eq!(undo_len(&shell, cx), before);
    shell.read_with(cx, |shell, _| {
        assert!(shell.shortcuts.is_none());
        assert!(shell.status.is_none(), "Speichern kam nicht an");
    });
    // Auch wenn etwas in der App den Fokus an sich zieht.
    let focus = shell.read_with(cx, |shell, _| shell.focus.clone());
    cx.update(|window, cx| window.focus(&focus, cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("ctrl-z");
    cx.run_until_parked();
    assert_eq!(undo_len(&shell, cx), before);
}

#[gpui::test]
fn the_space_bar_does_not_start_playback_behind_a_dialog(cx: &mut TestAppContext) {
    install(cx);
    cx.update(|cx| cx.bind_keys(crate::global_key_bindings()));
    let link = RecordingLink::new();
    let port = Box::new(link.clone());
    let (shell, cx) = cx.add_window_view(|_, cx| Shell::new(port, demo_rows(), cx));
    let focus = shell.read_with(cx, |shell, _| shell.focus.clone());
    cx.update(|window, cx| window.focus(&focus, cx));
    shell.update(cx, |shell, cx| shell.run_command(TRACK_ADD_AUDIO, cx));
    shell.update(cx, |shell, cx| shell.file_command(FileCommand::New, cx));
    cx.run_until_parked();
    assert!(is_open(cx));
    cx.simulate_keystrokes("space");
    cx.run_until_parked();
    assert!(!link.sent().contains(&rustdaw_protocol::Command::Play));
}

/// Die Antwort einer Rückfrage, `None` solange sie offen ist.
type Answer = Rc<Cell<Option<usize>>>;

/// Zeigt eine Rückfrage direkt.
fn ask(cx: &mut VisualTestContext, detail: &str, buttons: &[PromptButton]) -> Answer {
    let got = Answer::default();
    let seen = got.clone();
    cx.update(|window, cx| {
        let answer = window.prompt(PromptLevel::Warning, "Frage", Some(detail), buttons, cx);
        cx.spawn(async move |_| seen.set(answer.await.ok()))
            .detach();
    });
    cx.run_until_parked();
    assert!(is_open(cx));
    got
}

/// Die Antwort auf `keys`.
fn press(cx: &mut TestAppContext, buttons: &[PromptButton], keys: &str) -> Option<usize> {
    install(cx);
    let (_shell, cx) = open_demo(cx);
    let answer = ask(cx, "Einzelheiten", buttons);
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
    answer.get()
}

fn save_question() -> [PromptButton; 3] {
    [
        PromptButton::ok("Speichern"),
        PromptButton::new("Verwerfen"),
        PromptButton::cancel("Abbrechen"),
    ]
}

#[gpui::test]
fn enter_takes_the_primary_action_and_escape_cancels(cx: &mut TestAppContext) {
    assert_eq!(press(cx, &save_question(), "enter"), Some(0));
    assert_eq!(press(cx, &save_question(), "escape"), Some(2));
    assert_eq!(
        press(cx, &save_question(), "space"),
        None,
        "Leertaste tut nichts"
    );
}

#[gpui::test]
fn tab_moves_the_focus_between_the_buttons(cx: &mut TestAppContext) {
    // Reihenfolge im Dialog: Verwerfen, Abbrechen, Speichern.
    assert_eq!(press(cx, &save_question(), "tab enter"), Some(1));
    assert_eq!(press(cx, &save_question(), "tab tab enter"), Some(2));
    assert_eq!(press(cx, &save_question(), "shift-tab enter"), Some(2));
    assert_eq!(press(cx, &save_question(), "tab tab tab enter"), Some(0));
}

#[gpui::test]
fn escape_never_discards(cx: &mut TestAppContext) {
    let no_cancel = [
        PromptButton::ok("Wiederherstellen"),
        PromptButton::new("Verwerfen"),
    ];
    assert_eq!(press(cx, &no_cancel, "escape"), Some(usize::MAX));
    assert_eq!(press(cx, &[PromptButton::ok("OK")], "escape"), Some(0));
    let overwrite = [
        PromptButton::new("Überschreiben"),
        PromptButton::cancel("Abbrechen"),
    ];
    assert_eq!(press(cx, &overwrite, "enter"), Some(0));
    assert_eq!(press(cx, &overwrite, "escape"), Some(1));
}

#[gpui::test]
fn the_focused_button_is_marked(cx: &mut TestAppContext) {
    install(cx);
    let (_shell, cx) = open_demo(cx);
    let _answer = ask(cx, "", &save_question());
    let ring = |cx: &mut VisualTestContext| bounds(cx, "dialog-focus");
    assert!(ring(cx).contains(&bounds(cx, "dialog-button-0").center()));
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    assert!(ring(cx).contains(&bounds(cx, "dialog-button-1").center()));
}

#[gpui::test]
fn a_long_list_scrolls_and_keeps_the_buttons_in_the_window(cx: &mut TestAppContext) {
    install(cx);
    let (_shell, cx) = open_demo(cx);
    cx.simulate_resize(gpui::size(px(1240.0), px(600.0)));
    let lines: Vec<String> = (0..200).map(|n| format!("/musik/take-{n}.wav")).collect();
    let _answer = ask(cx, &lines.join("\n"), &[PromptButton::ok("OK")]);
    let screen = window(cx);
    let card = bounds(cx, "dialog-card");
    assert_inside(cx, "dialog-card", screen);
    assert_inside(cx, "dialog-button-0", card);
    let first = bounds(cx, "dialog-text").origin.y;
    let position = bounds(cx, "dialog-detail").center();
    cx.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(0.0), px(-100.0))),
        ..Default::default()
    });
    cx.run_until_parked();
    assert!(bounds(cx, "dialog-text").origin.y < first, "gescrollt");
}
