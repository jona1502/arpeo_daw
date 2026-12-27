//! Notenwerte in den Fenstern der Echos in der ganzen Shell.

use gpui::{Modifiers, MouseButton, TestAppContext, VisualTestContext, px, size};

use super::*;
use crate::link::RecordingLink;
use crate::mock::demo_rows;

const KEY: Key = (InsertOwner::Track(TrackId(0)), 0);

/// Eine Shell bei 120 BPM mit dem offenen Fenster des Effekts `name`.
fn open<'a>(
    name: &str,
    cx: &'a mut TestAppContext,
) -> (Entity<Shell>, RecordingLink, &'a mut VisualTestContext) {
    let probe = RecordingLink::new();
    let link = Box::new(probe.clone());
    let (shell, cx) = cx.add_window_view(|_, cx| Shell::new(link, demo_rows(), cx));
    cx.simulate_resize(size(px(1280.0), px(800.0)));
    shell.update(cx, |shell, cx| {
        shell.song_page.update(cx, |page, cx| {
            page.edit_project(cx, |project| {
                *project = crate::song::demo::demo_project();
                project.tempo_map =
                    rustdaw_model::TempoMap::new(120.0, rustdaw_model::TimeSig::COMMON);
                project.tracks[0].id = TrackId(0);
                project.tracks[0].inserts[0] = Slot::built_in(name);
            });
        });
        shell.effects.request(KEY);
        cx.notify();
    });
    cx.run_until_parked();
    (shell, probe, cx)
}

fn time(shell: &Entity<Shell>, name: &str, cx: &mut VisualTestContext) -> f32 {
    let kind = FxKind::from_name(name).unwrap();
    shell.read_with(cx, |s, _| s.effects.values().values(KEY, kind)[0])
}

fn click(cx: &mut VisualTestContext, id: &'static str) {
    let at = cx.debug_bounds(id).expect(id).center();
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
}

fn a_click_sets_the_time_and_marks_the_note(name: &str, cx: &mut TestAppContext) {
    let (shell, probe, cx) = open(name, cx);
    assert!(cx.debug_bounds("echo-on-1").is_none());
    let sent = probe.insert_params().len();
    click(cx, "echo-note-1");
    assert_eq!(time(&shell, name, cx), 375.0, "{name}");
    assert_eq!(probe.insert_params().len(), sent + 1, "die Engine hört mit");
    assert!(cx.debug_bounds("echo-on-1").is_some(), "{name}");
    assert!(cx.debug_bounds("echo-on-0").is_none());
    let row = cx.debug_bounds("echo-row").expect("Reihe");
    assert!(row.bottom() < px(800.0) && row.right() < px(1280.0));
}

#[gpui::test]
fn delay_takes_a_note_value(cx: &mut TestAppContext) {
    a_click_sets_the_time_and_marks_the_note("Delay", cx);
}

#[gpui::test]
fn tape_echo_takes_a_note_value_in_both_views(cx: &mut TestAppContext) {
    a_click_sets_the_time_and_marks_the_note("Bandecho", cx);
}

#[gpui::test]
fn the_advanced_view_has_the_row_too(cx: &mut TestAppContext) {
    let (shell, _, cx) = open("Bandecho", cx);
    shell.update(cx, |shell, cx| shell.effects.set_advanced(true, cx));
    cx.run_until_parked();
    click(cx, "echo-note-2");
    assert_eq!(time(&shell, "Bandecho", cx), 250.0);
    assert!(cx.debug_bounds("echo-on-2").is_some());
}

#[gpui::test]
fn a_new_tempo_unmarks_the_note_and_leaves_the_time(cx: &mut TestAppContext) {
    let (shell, _, cx) = open("Delay", cx);
    click(cx, "echo-note-0");
    shell.update(cx, |shell, cx| {
        shell.song_page.update(cx, |page, cx| {
            page.change_tempo(93.0, cx);
        });
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("echo-on-0").is_none());
    assert_eq!(time(&shell, "Delay", cx), 500.0);
}

#[gpui::test]
fn other_effects_have_no_row(cx: &mut TestAppContext) {
    let (_, _, cx) = open("Comp", cx);
    assert!(cx.debug_bounds("echo-row").is_none());
}
