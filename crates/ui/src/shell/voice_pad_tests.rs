//! Das XY Feld im Fenster von "Pitch" in der ganzen Shell.

use gpui::{
    Modifiers, MouseButton, MouseDownEvent, Pixels, TestAppContext, VisualTestContext, point, px,
    size,
};

use super::*;
use crate::link::RecordingLink;
use crate::mock::demo_rows;

const KEY: Key = (InsertOwner::Track(TrackId(0)), 0);
/// Abstand der Fläche, in der der Punkt liegt, vom Rand des Felds samt Rahmen.
const EDGE: f32 = 10.0;

fn pitch() -> FxKind {
    FxKind::from_name("Pitch").unwrap()
}

fn param(name: &str) -> usize {
    let index = (0..pitch().param_count()).find(|&i| pitch().param(i).unwrap().name == name);
    index.expect(name)
}

/// Eine Shell mit dem offenen Fenster von Pitch.
fn open(cx: &mut TestAppContext) -> (Entity<Shell>, RecordingLink, &mut VisualTestContext) {
    let probe = RecordingLink::new();
    let link = Box::new(probe.clone());
    let (shell, cx) = cx.add_window_view(|_, cx| Shell::new(link, demo_rows(), cx));
    cx.simulate_resize(size(px(1280.0), px(800.0)));
    shell.update(cx, |shell, cx| {
        shell.song_page.update(cx, |page, cx| {
            page.edit_project(cx, |project| {
                *project = crate::song::demo::demo_project();
                project.tracks[0].id = TrackId(0);
                project.tracks[0].inserts[0] = Slot::built_in("Pitch");
            });
        });
        shell.effects.request(KEY);
        cx.notify();
    });
    cx.run_until_parked();
    (shell, probe, cx)
}

/// Halbtöne, Formant und Cent.
fn values(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> (f32, f32, f32) {
    let values = shell.read_with(cx, |s, _| s.effects.values().values(KEY, pitch()));
    (
        values[param("Halbtöne")],
        values[param("Formant")],
        values[param("Cent")],
    )
}

fn set(shell: &Entity<Shell>, cx: &mut VisualTestContext, name: &str, value: f32) {
    shell.update(cx, |shell, cx| {
        shell.set_inspector_param(KEY, pitch(), param(name), value, cx);
    });
    cx.run_until_parked();
}

/// Die Stelle im Fenster, an der der Punkt bei diesen Werten liegt.
fn spot(cx: &mut VisualTestContext, semitones: f32, formant: f32) -> gpui::Point<Pixels> {
    let b = cx.debug_bounds("voice-pad").expect("Feld");
    let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
    let x = EDGE + (semitones + 12.0) / 24.0 * (w - 2.0 * EDGE);
    let y = EDGE + (12.0 - formant) / 24.0 * (h - 2.0 * EDGE);
    point(b.origin.x + px(x), b.origin.y + px(y))
}

fn press(cx: &mut VisualTestContext, at: gpui::Point<Pixels>, modifiers: Modifiers) {
    cx.simulate_mouse_down(at, MouseButton::Left, modifiers);
    cx.run_until_parked();
}

fn drag(cx: &mut VisualTestContext, to: gpui::Point<Pixels>, modifiers: Modifiers) {
    cx.simulate_mouse_move(to, MouseButton::Left, modifiers);
    cx.run_until_parked();
}

fn release(cx: &mut VisualTestContext, at: gpui::Point<Pixels>) {
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
}

#[gpui::test]
fn the_window_with_the_pad_fits_on_a_small_screen(cx: &mut TestAppContext) {
    let (_, _, cx) = open(cx);
    for id in ["voice-pad", "voice-readout", "effect-reset"] {
        let b = cx.debug_bounds(id).expect(id);
        assert!(b.right() < px(1280.0) && b.bottom() < px(800.0), "{b:?}");
    }
    let pad = cx.debug_bounds("voice-pad").unwrap();
    assert!(pad.size.width > px(500.0) && pad.size.height > px(150.0));
}

#[gpui::test]
fn dragging_sets_pitch_and_formant_and_leaves_the_cents(cx: &mut TestAppContext) {
    let (shell, probe, cx) = open(cx);
    set(&shell, cx, "Cent", 37.0);
    let sent = probe.insert_params().len();
    let none = Modifiers::default();
    let from = spot(cx, -3.0, -6.0);
    press(cx, from, none);
    assert_eq!(values(&shell, cx), (-3.0, -6.0, 37.0), "schon beim Drücken");
    let to = spot(cx, 5.0, 3.0);
    drag(cx, to, none);
    assert_eq!(values(&shell, cx), (5.0, 3.0, 37.0));
    assert_eq!(probe.insert_params().len(), sent + 4, "die Engine hört mit");
    release(cx, to);
    let elsewhere = spot(cx, -9.0, 9.0);
    cx.simulate_mouse_move(elsewhere, None, none);
    cx.run_until_parked();
    assert_eq!(values(&shell, cx), (5.0, 3.0, 37.0), "losgelassen");
}

#[gpui::test]
fn a_drag_beyond_the_edge_clamps_and_keeps_hold(cx: &mut TestAppContext) {
    let (shell, _, cx) = open(cx);
    let none = Modifiers::default();
    let from = spot(cx, 0.0, 0.0);
    press(cx, from, none);
    drag(cx, point(px(1279.0), px(1.0)), none);
    assert_eq!(values(&shell, cx), (12.0, 12.0, 0.0));
    drag(cx, point(px(1.0), px(799.0)), none);
    assert_eq!(values(&shell, cx), (-12.0, -12.0, 0.0));
    let back = spot(cx, 2.0, -1.0);
    drag(cx, back, none);
    assert_eq!(values(&shell, cx), (2.0, -1.0, 0.0));
    release(cx, back);
}

#[gpui::test]
fn a_double_click_puts_both_back_to_zero(cx: &mut TestAppContext) {
    let (shell, _, cx) = open(cx);
    set(&shell, cx, "Halbtöne", 7.0);
    set(&shell, cx, "Formant", -4.0);
    set(&shell, cx, "Cent", -12.0);
    let at = spot(cx, 9.0, 9.0);
    cx.simulate_event(MouseDownEvent {
        button: MouseButton::Left,
        position: at,
        modifiers: Modifiers::default(),
        click_count: 2,
        first_mouse: false,
    });
    cx.run_until_parked();
    assert_eq!(values(&shell, cx), (0.0, 0.0, -12.0));
    let other = spot(cx, -5.0, -5.0);
    drag(cx, other, Modifiers::default());
    assert_eq!(values(&shell, cx), (0.0, 0.0, -12.0), "kein Ziehen danach");
}

/// Mit Umschalt zählt nur der Weg, ab dem Wert, den Regler oder "Zurücksetzen" gestellt haben.
#[gpui::test]
fn with_shift_the_pad_moves_on_from_what_the_knobs_say(cx: &mut TestAppContext) {
    let (shell, _, cx) = open(cx);
    let shift = Modifiers::shift();
    let fine = |cx: &mut VisualTestContext| {
        let from = spot(cx, 8.0, 8.0);
        press(cx, from, shift);
        let width = spot(cx, 12.0, 0.0).x - spot(cx, -12.0, 0.0).x;
        let to = point(from.x + width * 0.5, from.y);
        drag(cx, to, shift);
        release(cx, to);
    };
    set(&shell, cx, "Halbtöne", -4.0);
    set(&shell, cx, "Formant", 2.0);
    fine(cx);
    let (semitones, formant, _) = values(&shell, cx);
    assert!((semitones + 2.8).abs() < 1e-3, "{semitones}");
    assert_eq!(formant, 2.0);
    let reset = cx.debug_bounds("effect-reset").unwrap().center();
    cx.simulate_click(reset, Modifiers::default());
    cx.run_until_parked();
    fine(cx);
    let (semitones, formant, _) = values(&shell, cx);
    assert!((semitones - 1.2).abs() < 1e-3, "{semitones}");
    assert_eq!(formant, 0.0);
}
