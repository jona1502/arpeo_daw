//! Das grafische Fenster der Kompressoren mit mehreren Bändern.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Modifiers, MouseDownEvent, Pixels, Point, ScrollDelta, ScrollEvent, TestAppContext,
    VisualTestContext, point,
};
use rustdaw_model::Slot;

use super::*;
use crate::band_view::Handle;
use crate::link::{BandLevel, BandLevels, RecordingLink};
use crate::midi_learn::ControlTarget;
use crate::mock::demo_rows;
use crate::popup::band_window::BandWindow;

/// Der kleinste Bildschirm, auf den das Fenster passen muss.
const SCREEN: (f32, f32) = (1280.0, 720.0);

struct Setup<'a> {
    shell: Entity<Shell>,
    probe: RecordingLink,
    key: Key,
    kind: FxKind,
    cx: &'a mut VisualTestContext,
}

/// Multi 4 im ersten Platz der ersten Spur, sein Fenster offen in der erweiterten Ansicht.
fn setup(cx: &mut TestAppContext) -> Setup<'_> {
    setup_with(cx, "Multi 4")
}

/// Wie [`setup`] mit dem Effekt `effect`.
fn setup_with<'a>(cx: &'a mut TestAppContext, effect: &'static str) -> Setup<'a> {
    cx.update(|cx| cx.bind_keys(crate::global_key_bindings()));
    let probe = RecordingLink::new();
    let link = Box::new(probe.clone());
    let (shell, cx) = cx.add_window_view(|_, cx| Shell::new(link, demo_rows(), cx));
    cx.simulate_resize(gpui::size(px(SCREEN.0), px(SCREEN.1)));
    let key = shell.update(cx, |shell, cx| {
        let track = shell.song_page.update(cx, |page, cx| {
            page.edit_project(cx, |project| {
                *project = crate::song::demo::demo_project();
                for track in &mut project.tracks {
                    track.inserts = std::array::from_fn(|_| Slot::Empty);
                    track.lanes.clear();
                }
                project.tracks[0].inserts[0] = Slot::built_in(effect);
                project.tracks[0].id
            })
        });
        let key = (InsertOwner::Track(track), 0);
        shell.effects.request(key);
        cx.notify();
        key
    });
    cx.run_until_parked();
    shell.update(cx, |shell, cx| shell.set_advanced_effects(true, cx));
    cx.run_until_parked();
    Setup {
        shell,
        probe,
        key,
        kind: FxKind::from_name(effect).unwrap(),
        cx,
    }
}

impl Setup<'_> {
    fn window(&mut self) -> Entity<BandWindow> {
        let key = self.key;
        self.shell
            .read_with(self.cx, |s, _| s.effects.band_window(key).cloned())
            .expect("Bandfenster")
    }

    fn value(&mut self, index: usize) -> f32 {
        let (key, kind) = (self.key, self.kind);
        self.shell
            .read_with(self.cx, |s, _| s.effects.values().values(key, kind)[index])
    }

    fn steps(&mut self) -> usize {
        self.shell
            .read_with(self.cx, |s, _| s.state.history().list().current)
    }

    fn handle(&mut self, handle: Handle) -> Point<Pixels> {
        let window = self.window();
        self.cx.run_until_parked();
        window
            .read_with(self.cx, |w, _| w.handle_point(handle))
            .expect("Griff gezeichnet")
    }

    fn selected(&mut self) -> usize {
        let window = self.window();
        window.read_with(self.cx, |w, _| w.selected())
    }

    fn bounds(&mut self, what: &'static str) -> gpui::Bounds<Pixels> {
        self.cx.run_until_parked();
        self.cx.debug_bounds(what).expect(what)
    }

    fn click(&mut self, what: &'static str) {
        let at = self.bounds(what).center();
        self.cx.simulate_click(at, Modifiers::default());
        self.cx.run_until_parked();
    }

    fn keys(&mut self, keys: &str) {
        self.cx.simulate_keystrokes(keys);
        self.cx.run_until_parked();
    }

    /// Zieht von `from` um `(dx, dy)` in zwei Schritten.
    fn drag(&mut self, from: Point<Pixels>, dx: f32, dy: f32) {
        let none = Modifiers::default();
        self.cx.simulate_mouse_down(from, MouseButton::Left, none);
        self.cx.run_until_parked();
        for part in [0.5, 1.0] {
            let to = from + point(px(dx * part), px(dy * part));
            self.cx.simulate_mouse_move(to, MouseButton::Left, none);
            self.cx.run_until_parked();
        }
        let to = from + point(px(dx), px(dy));
        self.cx.simulate_mouse_up(to, MouseButton::Left, none);
        self.cx.run_until_parked();
    }

    fn double_click(&mut self, at: Point<Pixels>) {
        for click_count in [1, 2] {
            self.cx.simulate_event(MouseDownEvent {
                position: at,
                button: MouseButton::Left,
                click_count,
                ..MouseDownEvent::default()
            });
            self.cx.run_until_parked();
            self.cx
                .simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
            self.cx.run_until_parked();
        }
    }
}

/// Selektor aus einem zusammengesetzten Namen.
fn name(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

/// Index des Reglers `knob` (0 Schwelle bis 6 Knie) im Band `band` von Multi 4.
fn param(band: usize, knob: usize) -> usize {
    let per = 14 + 7 * band;
    [3 + band, per, 7 + band, per + 1, per + 2, per + 3, per + 4][knob]
}

#[gpui::test]
fn the_window_fits_a_small_screen(cx: &mut TestAppContext) {
    let mut s = setup(cx);
    let root = s.bounds("band-window");
    for part in ["band-graph", "band-common", "band-col-0", "band-col-3"] {
        let b = s.bounds(part);
        assert!(
            b.left() >= root.left() && b.right() <= root.right(),
            "{part}"
        );
        assert!(
            b.top() >= root.top() && b.bottom() <= root.bottom(),
            "{part}"
        );
    }
    let title = s.bounds("effect-name");
    let remove = s.bounds("effect-remove");
    assert!(title.top() >= px(0.0));
    assert!(remove.bottom() <= px(SCREEN.1), "{remove:?}");
    assert!(
        root.left() >= px(0.0) && root.right() <= px(SCREEN.0),
        "{root:?}"
    );
    let (w, h) = crate::popup::effect_logic::window_size(Some(s.kind));
    assert!(w <= 900.0 && h <= 602.0, "{w} x {h}");
}

#[gpui::test]
fn every_knob_of_every_band_is_there_at_once(cx: &mut TestAppContext) {
    let mut s = setup(cx);
    for band in 0..4 {
        let column = s.bounds(name(format!("band-col-{band}")));
        for knob in 0..7 {
            let what = name(format!("knob-{}", param(band, knob)));
            let b = s.bounds(what);
            assert!(
                b.left() >= column.left() && b.right() <= column.right(),
                "{what}: {b:?} in {column:?}"
            );
            assert!(b.bottom() <= column.bottom(), "{what}");
            // Die Schwelle steht als Zahl unter ihrem Pegel, die anderen sind Regler.
            if knob > 0 {
                assert!(
                    b.size.width >= px(30.0) && b.size.height >= px(30.0),
                    "{what}"
                );
            }
        }
        assert!(
            s.cx.debug_bounds(name(format!("band-extern-{band}")))
                .is_none()
        );
        for switch in ["band-solo", "band-bypass"] {
            let b = s.bounds(name(format!("{switch}-{band}")));
            assert!(
                b.size.width >= px(22.0) && b.size.height >= px(22.0),
                "{switch}"
            );
            assert!(b.right() <= column.right(), "{switch}");
        }
        assert!(
            s.cx.debug_bounds(name(format!("band-meter-{band}")))
                .is_some()
        );
    }
    // Die gemeinsamen Regler: Schwelle und Gain für alle, dann die von Multi 4.
    let common = s.bounds("band-common");
    for what in [
        "knob-all-threshold",
        "knob-all-gain",
        "knob-11",
        "knob-12",
        "knob-13",
        "knob-42",
    ] {
        let b = s.bounds(what);
        assert!(
            b.left() >= common.left() && b.right() <= common.right(),
            "{what}"
        );
        assert!(b.bottom() <= common.bottom(), "{what}");
    }
}

#[gpui::test]
fn a_knob_of_any_band_turns_in_one_step_and_selects_it(cx: &mut TestAppContext) {
    let mut s = setup(cx);
    let at = s.bounds(name(format!("knob-{}", param(2, 4)))).center();
    let before = s.value(param(2, 4));
    s.drag(at, 0.0, -30.0);
    assert!(s.value(param(2, 4)) > before);
    assert_eq!(s.steps(), 1);
    assert_eq!(s.selected(), 2);
}

#[gpui::test]
fn the_meter_of_a_column_drags_its_threshold(cx: &mut TestAppContext) {
    let mut s = setup(cx);
    let meter = s.bounds("band-meter-1");
    s.drag(meter.center(), 0.0, 30.0);
    let turned = s.value(4);
    assert!(turned < -20.0, "{turned}");
    assert_eq!(s.steps(), 1);
    assert_eq!(s.selected(), 1);
    // Die Anzeige oben folgt.
    assert!(s.handle(Handle::Threshold(1)).y > s.handle(Handle::Threshold(0)).y);
    let at = s.bounds("band-meter-1").center();
    s.double_click(at);
    assert_eq!(s.value(4), -20.0);
}

#[gpui::test]
fn the_shared_threshold_moves_every_band_in_one_step(cx: &mut TestAppContext) {
    let mut s = setup(cx);
    let start: Vec<f32> = (3..7).map(|i| s.value(i)).collect();
    let at = s.bounds("knob-all-threshold").center();
    s.drag(at, 0.0, -20.0);
    let moved: Vec<f32> = (3..7).map(|i| s.value(i)).collect();
    let by = moved[0] - start[0];
    assert!(by > 1.0, "{by}");
    for (a, b) in start.iter().zip(&moved) {
        assert!((b - a - by).abs() < 1e-3, "{start:?} {moved:?}");
    }
    assert_eq!(s.steps(), 1);
    // Doppelklick nimmt den Versatz zurück.
    let at = s.bounds("knob-all-threshold").center();
    s.double_click(at);
    assert_eq!((3..7).map(|i| s.value(i)).collect::<Vec<_>>(), start);
}

#[gpui::test]
fn the_shared_gain_starts_from_zero_after_a_single_change(cx: &mut TestAppContext) {
    let mut s = setup(cx);
    let at = s.bounds("knob-all-gain").center();
    s.drag(at, 0.0, -20.0);
    let raised = s.value(8);
    assert!(raised > 2.0);
    // Ein einzelnes Band danach: der Versatz gilt ab hier neu.
    let (key, kind) = (s.key, s.kind);
    s.shell.update(s.cx, |shell, cx| {
        shell.set_effect_param(key, kind, 7, -6.0, cx);
    });
    s.cx.run_until_parked();
    let at = s.bounds("knob-all-gain").center();
    s.double_click(at);
    assert_eq!(s.value(7), -6.0);
    assert_eq!(s.value(8), raised);
}

#[gpui::test]
fn the_simple_view_and_presets_stay_reachable(cx: &mut TestAppContext) {
    let s = setup(cx);
    assert!(s.cx.debug_bounds("effect-presets").is_some());
    s.shell
        .update(s.cx, |shell, cx| shell.set_advanced_effects(false, cx));
    s.cx.run_until_parked();
    assert!(s.cx.debug_bounds("band-window").is_none());
    s.shell
        .update(s.cx, |shell, cx| shell.set_advanced_effects(true, cx));
    s.cx.run_until_parked();
    assert!(s.cx.debug_bounds("band-window").is_some());
}

#[gpui::test]
fn dragging_a_split_line_is_one_undo_step(cx: &mut TestAppContext) {
    let mut s = setup(cx);
    let at = s.handle(Handle::Split(0));
    s.drag(at, 40.0, 0.0);
    assert!(s.handle(Handle::Split(0)).x > at.x);
    let turned = s.value(0);
    assert!(turned > 120.0, "{turned}");
    assert_eq!(s.steps(), 1);
    s.shell.update(s.cx, |shell, cx| shell.undo(cx));
    s.cx.run_until_parked();
    assert_eq!(s.value(0), 120.0);
    // Die Anzeige folgt auch Undo.
    assert_eq!(s.handle(Handle::Split(0)), at);
}

#[gpui::test]
fn the_wheel_and_shift_work_on_the_handles(cx: &mut TestAppContext) {
    let mut s = setup(cx);
    let at = s.handle(Handle::Threshold(1));
    s.cx.simulate_event(ScrollEvent {
        position: at,
        delta: ScrollDelta::Lines(point(0.0, 1.0)),
        ..ScrollEvent::default()
    });
    s.cx.run_until_parked();
    let turned = s.value(4);
    assert!(turned > -20.0, "{turned}");
    // Mit Umschalt bewegt derselbe Weg ein Zehntel.
    let at = s.handle(Handle::Threshold(2));
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    s.cx.simulate_mouse_down(at, MouseButton::Left, shift);
    s.cx.run_until_parked();
    let to = at + point(px(0.0), px(40.0));
    s.cx.simulate_mouse_move(to, MouseButton::Left, shift);
    s.cx.simulate_mouse_up(to, MouseButton::Left, shift);
    s.cx.run_until_parked();
    let fine = s.value(5);
    assert!(fine < -22.0 && fine > -24.0, "{fine}");
}

#[gpui::test]
fn a_double_click_on_a_value_gives_the_default(cx: &mut TestAppContext) {
    let mut s = setup(cx);
    s.click("knob-value-3");
    s.keys("- 3 3 enter");
    let at = s.bounds("knob-value-3").center();
    s.double_click(at);
    assert_eq!(s.value(3), -20.0);
    // Das Fenster hört danach wieder auf Tasten.
    s.keys("tab");
    assert_eq!(s.selected(), 1);
}

#[gpui::test]
fn a_split_stops_at_its_neighbour(cx: &mut TestAppContext) {
    let mut s = setup(cx);
    let at = s.handle(Handle::Split(1));
    s.drag(at, -600.0, 0.0);
    let second = s.value(1);
    assert!((second - 300.0).abs() < 0.5, "Bereich: {second}");
    let at = s.handle(Handle::Split(0));
    s.drag(at, 600.0, 0.0);
    assert!((s.value(0) - 200.0).abs() < 0.5, "Abstand: {}", s.value(0));
    assert!(s.value(0) < s.value(1) && s.value(1) < s.value(2));
}

#[gpui::test]
fn dragging_range_and_threshold_is_one_step_each(cx: &mut TestAppContext) {
    let mut s = setup(cx);
    let at = s.handle(Handle::Range(1));
    s.drag(at, 0.0, -60.0);
    let range = s.value(14 + 7);
    assert!(range > -60.0 && range < 0.0, "{range}");
    assert_eq!(s.steps(), 1);
    // Ziehen wählt auch das Band.
    assert_eq!(s.selected(), 1);
    let at = s.handle(Handle::Threshold(2));
    s.drag(at, 0.0, 30.0);
    assert!(s.value(5) < -22.0, "{}", s.value(5));
    assert_eq!(s.steps(), 2);
    assert_eq!(s.value(14 + 7), range);
    assert_eq!(s.selected(), 2);
}

#[gpui::test]
fn a_double_click_on_a_handle_gives_the_default(cx: &mut TestAppContext) {
    let mut s = setup(cx);
    let at = s.handle(Handle::Threshold(0));
    s.drag(at, 0.0, 40.0);
    assert!(s.value(3) < -20.0);
    let at = s.handle(Handle::Threshold(0));
    s.double_click(at);
    assert_eq!(s.value(3), -20.0);
}

#[gpui::test]
fn a_right_click_on_a_handle_opens_the_midi_menu(cx: &mut TestAppContext) {
    let mut s = setup(cx);
    let at = s.handle(Handle::Threshold(3));
    s.cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    s.cx.run_until_parked();
    let (key, kind) = (s.key, s.kind);
    let target = s.shell.read_with(s.cx, |shell, _| shell.midi_menu_target());
    assert_eq!(
        target,
        Some(ControlTarget::Effect {
            key,
            kind,
            index: 6
        })
    );
}

#[gpui::test]
fn click_and_tab_choose_the_band(cx: &mut TestAppContext) {
    let mut s = setup(cx);
    assert_eq!(s.selected(), 0);
    // Ein Klick in den Kopf der Spalte wählt das Band.
    let column = s.bounds("band-col-2");
    s.cx.simulate_click(
        column.origin + point(px(30.0), px(10.0)),
        Modifiers::default(),
    );
    s.cx.run_until_parked();
    assert_eq!(s.selected(), 2);
    s.keys("tab");
    assert_eq!(s.selected(), 3);
    s.keys("tab");
    assert_eq!(s.selected(), 0);
    s.keys("shift-tab");
    assert_eq!(s.selected(), 3);
}

#[gpui::test]
fn solo_and_bypass_switch_one_band_in_one_step(cx: &mut TestAppContext) {
    let mut s = setup(cx);
    s.click("band-solo-1");
    assert_eq!(s.value(14 + 7 + 5), 1.0);
    assert_eq!(s.steps(), 1);
    s.click("band-bypass-0");
    assert_eq!(s.value(14 + 6), 1.0);
    assert_eq!(s.value(14 + 5), 0.0);
    s.click("band-solo-1");
    assert_eq!(s.value(14 + 7 + 5), 0.0);
}

#[gpui::test]
fn a_typed_value_is_set_and_escape_keeps_the_old_one(cx: &mut TestAppContext) {
    let mut s = setup(cx);
    s.click("knob-value-3");
    s.keys("- 3 3 enter");
    assert_eq!(s.value(3), -33.0);
    // Ohne gehaltene Maustaste schließt der Schritt, sobald der Regler ruht.
    s.shell.update(s.cx, |shell, cx| {
        shell.midi_tick(Instant::now() + Duration::from_secs(1), cx);
    });
    assert_eq!(s.steps(), 1);
    s.click("knob-value-3");
    s.keys("- 4 0 escape");
    assert_eq!(s.value(3), -33.0);
    // Escape beim Tippen schließt das Fenster nicht.
    assert!(s.cx.debug_bounds("band-window").is_some());
}

#[gpui::test]
fn the_display_follows_the_readings_while_it_is_shown(cx: &mut TestAppContext) {
    let mut s = setup(cx);
    let window = s.window();
    let mut levels = BandLevels {
        len: 4,
        ..BandLevels::default()
    };
    levels.bands[1] = BandLevel {
        change_db: -4.0,
        level_db: -12.0,
    };
    let notified = Rc::new(RefCell::new(0));
    let count = notified.clone();
    let _watch =
        s.cx.update(|_, cx| cx.observe(&window, move |_, _| *count.borrow_mut() += 1));
    s.probe.set_bands(s.key, levels);
    s.shell.update(s.cx, |shell, cx| shell.tick(cx));
    s.cx.run_until_parked();
    assert_eq!(window.read_with(s.cx, |w, _| w.levels()), Some(levels));
    let first = *notified.borrow();
    assert!(first > 0, "zeichnet selbst neu");
    // Ohne neue Werte wird nicht neu gezeichnet.
    s.shell.update(s.cx, |shell, cx| shell.tick(cx));
    s.cx.run_until_parked();
    assert_eq!(*notified.borrow(), first);
    // In der einfachen Ansicht ist nichts zu sehen, sie bekommt nichts.
    s.shell
        .update(s.cx, |shell, cx| shell.set_advanced_effects(false, cx));
    levels.bands[1].change_db = -9.0;
    s.probe.set_bands(s.key, levels);
    let before = *notified.borrow();
    s.shell.update(s.cx, |shell, cx| shell.tick(cx));
    s.cx.run_until_parked();
    assert_eq!(*notified.borrow(), before);
}

#[gpui::test]
fn the_analyzer_listens_to_the_slot_only_while_the_graph_is_shown(cx: &mut TestAppContext) {
    let s = setup(cx);
    s.shell.update(s.cx, |shell, cx| shell.tick(cx));
    assert_eq!(s.probe.analyzers().last(), Some(&Some(s.key)));
    s.shell.update(s.cx, |shell, cx| {
        shell.set_advanced_effects(false, cx);
        shell.tick(cx);
    });
    assert_eq!(s.probe.analyzers().last(), Some(&None));
}

/// Index des Reglers `knob` (0 Frequenz bis 10 Bypass) im freien Band `band` (0 ist F1).
fn free(band: usize, knob: usize) -> usize {
    43 + 11 * band + knob
}

#[gpui::test]
fn multi_6_shows_all_six_bands_on_a_small_screen(cx: &mut TestAppContext) {
    let mut s = setup_with(cx, "Multi 6");
    let root = s.bounds("band-window");
    assert!(
        root.left() >= px(0.0) && root.right() <= px(SCREEN.0),
        "{root:?}"
    );
    assert!(s.bounds("effect-remove").bottom() <= px(SCREEN.1));
    let (w, h) = crate::popup::effect_logic::window_size(Some(s.kind));
    assert!(w <= 1240.0 && h <= 602.0, "{w} x {h}");
    for band in 0..6 {
        let column = s.bounds(name(format!("band-col-{band}")));
        assert!(column.right() <= root.right() && column.bottom() <= root.bottom());
        let knobs: Vec<usize> = if band < 4 {
            (0..7).map(|knob| param(band, knob)).collect()
        } else {
            (0..9).map(|knob| free(band - 4, knob)).collect()
        };
        for index in knobs {
            let what = name(format!("knob-{index}"));
            let b = s.bounds(what);
            assert!(
                b.left() >= column.left() && b.right() <= column.right(),
                "{what}"
            );
            assert!(b.bottom() <= column.bottom(), "{what}");
        }
        for switch in ["band-extern", "band-solo", "band-bypass"] {
            let b = s.bounds(name(format!("{switch}-{band}")));
            assert!(
                b.left() >= column.left() && b.right() <= column.right(),
                "{switch}"
            );
            assert!(b.size.width >= px(22.0) && b.size.height >= px(22.0));
        }
    }
}

/// "E" je Band laesst dessen Detektor auf den Sidechain hoeren, die Wahl der Quelle steht dabei.
#[gpui::test]
fn the_e_switch_of_every_band_of_multi_6_turns_extern(cx: &mut TestAppContext) {
    let mut s = setup_with(cx, "Multi 6");
    s.bounds("effect-sidechain");
    for band in 0..6 {
        s.click(name(format!("band-extern-{band}")));
        assert_eq!(s.value(65 + band), 1.0, "{band}");
    }
    assert_eq!(s.steps(), 6);
    s.click("band-extern-5");
    assert_eq!(s.value(70), 0.0);
}

#[gpui::test]
fn the_names_of_the_free_bands_stand_clear_of_their_nodes(cx: &mut TestAppContext) {
    let mut s = setup_with(cx, "Multi 6");
    let graph = s.bounds("band-graph");
    for (label, band) in [("band-name-4", 4), ("band-name-5", 5)] {
        let name = s.bounds(label);
        let node = s.handle(Handle::Node(band));
        // Oben am Rand, unter "Band n", weit über Knoten und Kurve.
        assert!(name.top() <= graph.top() + px(32.0), "{name:?}");
        assert!(name.bottom() + px(20.0) < node.y, "{name:?} {node:?}");
        assert!((name.center().x - node.x).abs() < px(2.0));
    }
    // Auch mit dem größten Gain erreicht der Knoten den Namen nicht.
    let node = s.handle(Handle::Node(4));
    s.drag(node, 0.0, -200.0);
    let node = s.handle(Handle::Node(4));
    assert!(s.bounds("band-name-4").bottom() + px(8.0) < node.y);
}

#[gpui::test]
fn the_rows_of_a_column_have_air_between_them(cx: &mut TestAppContext) {
    let mut s = setup(cx);
    for (above, below) in [(2, 3), (1, 4), (3, 5), (4, 6)] {
        let upper = s.bounds(name(format!("knob-{}", param(0, above))));
        let lower = s.bounds(name(format!("knob-{}", param(0, below))));
        assert!(
            lower.top() - upper.bottom() >= px(6.0),
            "{upper:?} {lower:?}"
        );
    }
    let (_, h) = crate::popup::effect_logic::window_size(Some(s.kind));
    assert!(h <= 600.0, "{h}");
}

#[gpui::test]
fn the_free_bands_of_multi_6_work_in_one_step_each(cx: &mut TestAppContext) {
    let mut s = setup_with(cx, "Multi 6");
    // Ein Regler des zweiten freien Bandes.
    let at = s.bounds(name(format!("knob-{}", free(1, 4)))).center();
    s.drag(at, 0.0, -30.0);
    assert!(s.value(free(1, 4)) > 0.0);
    assert_eq!((s.steps(), s.selected()), (1, 5));
    // Der Knoten des ersten führt Frequenz und Gain.
    let node = s.handle(Handle::Node(4));
    s.drag(node, 60.0, -20.0);
    assert!(s.value(free(0, 0)) > 250.0 && s.value(free(0, 4)) > 0.0);
    assert_eq!((s.steps(), s.selected()), (2, 4));
    // Solo von F1.
    s.click("band-solo-4");
    assert_eq!(s.value(free(0, 9)), 1.0);
    assert_eq!(s.steps(), 3);
    // Die gemeinsame Schwelle führt alle sechs.
    let at = s.bounds("knob-all-threshold").center();
    let before = (s.value(3), s.value(free(1, 2)));
    s.drag(at, 0.0, -10.0);
    assert!(s.value(3) > before.0 && s.value(free(1, 2)) > before.1);
    assert_eq!(s.steps(), 4);
}

#[gpui::test]
fn the_width_of_a_free_band_follows_wheel_and_alt_on_its_node(cx: &mut TestAppContext) {
    let mut s = setup_with(cx, "Multi 6");
    let node = s.handle(Handle::Node(4));
    s.cx.simulate_event(ScrollEvent {
        position: node,
        delta: ScrollDelta::Lines(point(0.0, 1.0)),
        ..ScrollEvent::default()
    });
    s.cx.run_until_parked();
    let wheeled = s.value(free(0, 1));
    assert!(wheeled > 1.0, "{wheeled}");
    let alt = Modifiers {
        alt: true,
        ..Modifiers::default()
    };
    let node = s.handle(Handle::Node(4));
    s.cx.simulate_mouse_down(node, MouseButton::Left, alt);
    s.cx.run_until_parked();
    let to = node + point(px(0.0), px(-30.0));
    s.cx.simulate_mouse_move(to, MouseButton::Left, alt);
    s.cx.simulate_mouse_up(to, MouseButton::Left, alt);
    s.cx.run_until_parked();
    assert!(s.value(free(0, 1)) > wheeled);
    assert_eq!(s.value(free(0, 0)), 250.0);
}

#[gpui::test]
fn the_six_readings_reach_the_window(cx: &mut TestAppContext) {
    let mut s = setup_with(cx, "Multi 6");
    let mut levels = BandLevels {
        len: 6,
        ..BandLevels::default()
    };
    levels.bands[5] = BandLevel {
        change_db: -3.0,
        level_db: -9.0,
    };
    s.probe.set_bands(s.key, levels);
    s.shell.update(s.cx, |shell, cx| shell.tick(cx));
    s.cx.run_until_parked();
    let window = s.window();
    assert_eq!(window.read_with(s.cx, |w, _| w.levels()), Some(levels));
}
