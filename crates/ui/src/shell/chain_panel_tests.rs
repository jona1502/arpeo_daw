//! Die Plugin Reihe des gewählten Kanals unten im Vollbild Mixer (ADR 0097).

use gpui::{
    Modifiers, MouseButton, MouseDownEvent, Pixels, Point, ScrollDelta, ScrollEvent,
    TestAppContext, VisualTestContext, point, px,
};

use super::*;
use crate::link::RecordingLink;
use crate::mock::demo_rows;
use crate::prefs::{MemoryPreferences, Preferences};
use crate::song::plugin_choice::{self, tests::entry};

const COMP: FxKind = FxKind::Compressor;
/// Schwelle des Kompressors.
const THRESHOLD: usize = 0;

struct Setup<'a> {
    shell: Entity<Shell>,
    probe: RecordingLink,
    a: TrackId,
    b: TrackId,
    cx: &'a mut VisualTestContext,
}

/// Demo Projekt im Vollbild Mixer: Spur `a` gewählt mit den Effekten `a` ab Platz A (ein leerer
/// Name lässt den Platz frei), Spur `b` leer.
fn setup<'a>(cx: &'a mut TestAppContext, a: &[&str], size: (f32, f32)) -> Setup<'a> {
    cx.update(|cx| cx.bind_keys(crate::global_key_bindings()));
    let link = RecordingLink::new();
    let probe = link.clone();
    let (shell, cx) = cx.add_window_view(|_, cx| Shell::new(Box::new(link), demo_rows(), cx));
    cx.simulate_resize(gpui::size(px(size.0), px(size.1)));
    let tracks = shell.update(cx, |shell, cx| {
        let tracks = shell.song_page.update(cx, |page, cx| {
            let tracks = page.edit_project(cx, |project| {
                *project = crate::song::demo::demo_project();
                for track in &mut project.tracks {
                    track.inserts.fill(Slot::Empty);
                }
                project.master_inserts.fill(Slot::Empty);
                for (slot, name) in a.iter().enumerate() {
                    if !name.is_empty() {
                        project.tracks[0].inserts[slot] = Slot::built_in(*name);
                    }
                }
                [project.tracks[0].id, project.tracks[1].id]
            });
            page.select_track(Some(tracks[0]), cx);
            tracks
        });
        shell.toggle_full_mixer(cx);
        tracks
    });
    cx.run_until_parked();
    Setup {
        shell,
        probe,
        a: tracks[0],
        b: tracks[1],
        cx,
    }
}

const WIDE: (f32, f32) = (1600.0, 1000.0);

impl Setup<'_> {
    fn bounds(&mut self, id: &str) -> Option<gpui::Bounds<Pixels>> {
        let id: &'static str = Box::leak(id.to_owned().into_boxed_str());
        self.cx.debug_bounds(id)
    }

    fn rect(&mut self, id: &str) -> gpui::Bounds<Pixels> {
        self.bounds(id).expect(id)
    }

    fn sees(&mut self, id: &str) -> bool {
        self.bounds(id).is_some()
    }

    fn at(&mut self, id: &str) -> Point<Pixels> {
        self.rect(id).center()
    }

    fn act(&mut self, f: impl FnOnce(&mut Shell, &mut Context<Shell>)) {
        self.shell.update(self.cx, f);
        self.cx.run_until_parked();
    }

    fn undo(&mut self) {
        self.act(|s, cx| s.undo(cx));
    }

    fn click(&mut self, id: &str) {
        let at = self.at(id);
        self.cx.simulate_click(at, Modifiers::default());
        self.cx.run_until_parked();
    }

    fn right_click(&mut self, id: &str) {
        let at = self.at(id);
        self.cx
            .simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
        self.cx
            .simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
        self.cx.run_until_parked();
    }

    /// Drückt bei `from`, führt den Zeiger in zwei Schritten nach `to` und lässt los.
    fn drag_points(&mut self, from: Point<Pixels>, to: Point<Pixels>, modifiers: Modifiers) {
        self.cx
            .simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        self.cx.run_until_parked();
        let nudge = point(from.x + px(8.0), from.y);
        for at in [nudge, to] {
            self.cx
                .simulate_mouse_move(at, MouseButton::Left, modifiers);
            self.cx.run_until_parked();
        }
        self.cx.simulate_mouse_up(to, MouseButton::Left, modifiers);
        self.cx.run_until_parked();
    }

    fn drag(&mut self, from: &str, to: &str, modifiers: Modifiers) {
        let (from, to) = (self.at(from), self.at(to));
        self.drag_points(from, to, modifiers);
    }

    /// Zieht den Regler `id` um `dy` Pixel nach oben.
    fn turn_knob(&mut self, id: &str, dy: f32) {
        let from = self.at(id);
        let to = point(from.x, from.y - px(dy));
        self.cx
            .simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        self.cx.run_until_parked();
        for at in [point(from.x, from.y - px(dy / 2.0)), to] {
            self.cx
                .simulate_mouse_move(at, MouseButton::Left, Modifiers::default());
            self.cx.run_until_parked();
        }
        self.cx
            .simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        self.cx.run_until_parked();
    }

    fn names(&mut self, track: TrackId) -> Vec<String> {
        self.shell.read_with(self.cx, |s, cx| {
            let project = s.song_page.read(cx).project();
            let slots = &project.track(track).unwrap().inserts;
            slots
                .iter()
                .take(5)
                .map(|slot| match slot {
                    Slot::Plugin { name, .. } => name.clone(),
                    Slot::Empty => "-".into(),
                })
                .collect()
        })
    }

    fn value(&mut self, key: Key, kind: FxKind, index: usize) -> f32 {
        self.shell
            .read_with(self.cx, |s, _| s.effects.values().values(key, kind)[index])
    }

    /// Was der Regler der Karte zeigt.
    fn card_knob(&mut self, slot: usize, index: usize) -> f32 {
        self.shell.read_with(self.cx, |s, cx| {
            let mixer = s.full_mixer.read(cx);
            mixer.chain_knob(slot, index, cx).expect("Regler")
        })
    }

    /// Was der Regler im Effektfenster zeigt.
    fn window_knob(&mut self, key: Key, index: usize) -> f32 {
        self.shell.read_with(self.cx, |s, cx| {
            s.effects.knob_value(key, index, cx).expect("Fenster")
        })
    }

    fn windows(&mut self) -> Vec<Key> {
        self.shell
            .read_with(self.cx, |s, _| s.effects.keys().to_vec())
    }

    fn undo_len(&mut self) -> usize {
        self.shell
            .read_with(self.cx, |s, _| s.state.history().undo_len())
    }
}

fn key(track: TrackId, slot: usize) -> Key {
    (InsertOwner::Track(track), slot)
}

#[gpui::test]
fn the_cards_show_the_selected_channel_in_slot_order(cx: &mut TestAppContext) {
    let mut t = setup(cx, &["Comp", "", "Limiter"], WIDE);
    let a = t.a;
    assert!(t.sees("chain-panel"));
    assert!(t.sees(&format!("chain-owner-{}", a.0)));
    assert!(t.sees("chain-count-2"));
    let order = ["chain-card-0", "chain-gap-1", "chain-card-2", "chain-add-3"];
    let lefts: Vec<f32> = order
        .iter()
        .map(|id| f32::from(t.rect(id).left()))
        .collect();
    assert!(lefts.windows(2).all(|w| w[0] < w[1]), "{lefts:?}");
    assert!(t.rect("chain-gap-1").size.width < px(30.0));
    assert!(!t.sees("chain-card-1"));
}

#[gpui::test]
fn the_panel_follows_the_selection_and_knows_the_master(cx: &mut TestAppContext) {
    let mut t = setup(cx, &["Comp"], WIDE);
    let (a, b) = (t.a, t.b);
    t.act(|s, cx| {
        s.song_page
            .update(cx, |page, cx| page.select_track(Some(b), cx));
    });
    assert!(t.sees(&format!("chain-owner-{}", b.0)));
    assert!(t.sees("chain-add-0"), "leerer Kanal hat nur die Plus Karte");
    assert!(!t.sees("chain-card-0"));
    t.click("chain-master-strip");
    assert!(t.sees("chain-owner-master"));
    // Ein Klick auf die schon gewählte Spur führt vom Master zurück.
    t.click(&format!("full-mixer-thumb-{}", b.0));
    assert!(t.sees(&format!("chain-owner-{}", b.0)));
    t.act(|s, cx| {
        s.song_page
            .update(cx, |page, cx| page.select_track(None, cx));
    });
    assert!(t.sees("chain-hint"));
    assert!(!t.sees("chain-add-0"));
    t.act(|s, cx| {
        s.song_page
            .update(cx, |page, cx| page.select_track(Some(a), cx));
    });
    assert!(t.sees("chain-card-0"));
}

#[gpui::test]
fn a_knob_drag_is_one_undo_step_and_stays_level_with_the_window(cx: &mut TestAppContext) {
    let mut t = setup(cx, &["Comp"], WIDE);
    let key = key(t.a, 0);
    t.act(|s, _| s.effects.request(key));
    let before = t.value(key, COMP, THRESHOLD);
    let steps = t.undo_len();
    let knob = format!("chain-knob-0-{THRESHOLD}");
    t.turn_knob(&knob, 30.0);
    let after = t.value(key, COMP, THRESHOLD);
    assert!(after > before, "{before} {after}");
    assert_eq!(t.card_knob(0, THRESHOLD), after);
    assert_eq!(t.window_knob(key, THRESHOLD), after);
    assert_eq!(t.undo_len(), steps + 1);
    t.undo();
    assert_eq!(t.value(key, COMP, THRESHOLD), before);
    assert_eq!(t.card_knob(0, THRESHOLD), before);
    assert_eq!(t.window_knob(key, THRESHOLD), before);
    // Werte aus dem Fenster kommen in der Karte an.
    t.act(|s, cx| s.set_effect_param(key, COMP, THRESHOLD, -33.0, cx));
    assert_eq!(t.card_knob(0, THRESHOLD), -33.0);
}

#[gpui::test]
fn a_double_click_gives_the_default_and_a_right_click_offers_midi(cx: &mut TestAppContext) {
    let mut t = setup(cx, &["Comp"], WIDE);
    let key = key(t.a, 0);
    let default = t.value(key, COMP, THRESHOLD);
    let knob = format!("chain-knob-0-{THRESHOLD}");
    t.turn_knob(&knob, 30.0);
    let at = t.at(&knob);
    t.cx.simulate_event(MouseDownEvent {
        button: MouseButton::Left,
        position: at,
        modifiers: Modifiers::default(),
        click_count: 2,
        first_mouse: false,
    });
    t.cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    t.cx.run_until_parked();
    assert_eq!(t.value(key, COMP, THRESHOLD), default);
    assert!(t.windows().is_empty(), "Doppelklick öffnet kein Fenster");
    t.right_click(&knob);
    let target = crate::midi_learn::ControlTarget::Effect {
        key,
        kind: COMP,
        index: THRESHOLD,
    };
    assert!(t.sees(&format!("FullMixerView:{target:?}")));
    assert!(t.sees("midi-assign"), "Menü MIDI zuweisen");
}

#[gpui::test]
fn dragging_a_card_moves_swaps_and_copies_like_an_insert(cx: &mut TestAppContext) {
    let mut t = setup(cx, &["Comp", "Limiter"], WIDE);
    let (a, b) = (t.a, t.b);
    t.drag("chain-head-0", "chain-card-1", Modifiers::default());
    assert_eq!(t.names(a)[..2], ["Limiter", "Comp"]);
    t.undo();
    t.drag("chain-head-1", "chain-add-2", Modifiers::default());
    assert_eq!(t.names(a)[..3], ["Comp", "-", "Limiter"]);
    t.undo();
    let other = format!("fm-ins-{}-0", b.0);
    t.drag("chain-head-0", &other, Modifiers::shift());
    assert_eq!(
        (t.names(a)[0].as_str(), t.names(b)[0].as_str()),
        ("Comp", "Comp")
    );
    t.undo();
    t.drag("chain-head-0", &other, Modifiers::default());
    assert_eq!(
        (t.names(a)[0].as_str(), t.names(b)[0].as_str()),
        ("-", "Comp")
    );
}

#[gpui::test]
fn the_ring_bypasses_and_the_right_click_acts_like_on_an_insert(cx: &mut TestAppContext) {
    let mut t = setup(cx, &["Comp"], WIDE);
    let a = t.a;
    let bypassed = |t: &mut Setup| {
        t.shell.read_with(t.cx, |s, cx| {
            let project = s.song_page.read(cx).project();
            matches!(
                project.track(a).unwrap().inserts[0],
                Slot::Plugin { bypass: true, .. }
            )
        })
    };
    t.click("chain-ring-0");
    assert!(bypassed(&mut t));
    assert!(t.windows().is_empty(), "der Ring öffnet kein Fenster");
    t.undo();
    assert!(!bypassed(&mut t));
    // Wie auf dem Insert Platz im Mixer: das Menü des Effekts.
    t.right_click("chain-head-0");
    assert_eq!(t.names(a)[0], "Comp", "nichts entfernt");
    t.click("insert-context-remove");
    assert_eq!(t.names(a)[0], "-");
}

#[gpui::test]
fn a_click_opens_the_window_and_the_plus_card_inserts(cx: &mut TestAppContext) {
    let mut t = setup(cx, &["Comp"], WIDE);
    let a = t.a;
    t.click("chain-head-0");
    assert_eq!(t.windows(), [key(a, 0)]);
    t.cx.simulate_keystrokes("escape");
    t.cx.run_until_parked();
    t.click("chain-add-1");
    assert!(t.sees("effect-menu"));
    let slot = t
        .shell
        .read_with(t.cx, |s, cx| s.full_mixer.read(cx).open_insert_slot());
    assert_eq!(slot, Some((InsertOwner::Track(a), 1)));
}

#[gpui::test]
fn the_master_shows_its_effects(cx: &mut TestAppContext) {
    let mut t = setup(cx, &[], WIDE);
    t.act(|s, cx| {
        s.song_page.update(cx, |page, cx| {
            page.edit_project(cx, |p| p.master_inserts[0] = Slot::built_in("Comp"));
        });
    });
    t.click("chain-master-strip");
    assert!(t.sees("chain-card-0"));
    let key = (InsertOwner::Master, 0);
    let before = t.value(key, COMP, THRESHOLD);
    t.turn_knob(&format!("chain-knob-0-{THRESHOLD}"), 30.0);
    assert!(t.value(key, COMP, THRESHOLD) > before);
}

#[gpui::test]
fn collapsing_and_the_height_are_remembered(cx: &mut TestAppContext) {
    let mut t = setup(cx, &["Comp"], WIDE);
    let prefs = Rc::new(MemoryPreferences::default());
    let saved = prefs.clone();
    t.act(|s, cx| s.set_preferences(saved, cx));
    let start = t.rect("chain-panel").size.height;
    let handle = t.at("chain-handle");
    let up = point(handle.x, handle.y - px(60.0));
    t.drag_points(handle, up, Modifiers::default());
    let tall = t.rect("chain-panel").size.height;
    assert!(
        (f32::from(tall - start) - 60.0).abs() < 1.0,
        "{start:?} {tall:?}"
    );
    assert!((prefs.mixer_chain_height() as f32 - f32::from(tall)).abs() < 1.0);
    t.click("chain-toggle");
    assert!(!prefs.mixer_chain_open());
    assert!(!t.sees("chain-card-0"));
    assert!(t.rect("chain-panel").size.height < px(50.0));
    // Ein neuer Start liest beides wieder.
    let again = Rc::new(MemoryPreferences::default());
    again.set_mixer_chain_height(prefs.mixer_chain_height());
    again.set_mixer_chain_open(false);
    t.act(|s, cx| s.set_preferences(again, cx));
    assert!(!t.sees("chain-card-0"));
    t.click("chain-toggle");
    assert_eq!(t.rect("chain-panel").size.height, tall);
}

#[gpui::test]
fn many_effects_scroll_sideways_and_only_visible_cards_are_drawn(cx: &mut TestAppContext) {
    let mut t = setup(cx, &["Comp"; 10], (1280.0, 720.0));
    assert!(t.sees("chain-card-0"));
    assert!(!t.sees("chain-card-9"));
    // Über dem Kopf einer Karte: über einem Regler dreht das Rad ihn.
    let at = t.at("chain-head-0");
    // Das Mausrad allein, ohne Umschalt.
    t.cx.simulate_event(ScrollEvent {
        position: at,
        delta: ScrollDelta::Pixels(point(px(0.0), px(-5000.0))),
        ..Default::default()
    });
    t.cx.run_until_parked();
    assert!(t.sees("chain-card-9"));
    assert!(!t.sees("chain-card-0"));
    assert!(t.sees("chain-header"), "der Kopf bleibt stehen");
}

#[gpui::test]
fn everything_fits_into_1280_by_720(cx: &mut TestAppContext) {
    let mut t = setup(cx, &["EQ", "Comp"], (1280.0, 720.0));
    let panel = t.rect("chain-panel");
    assert!(panel.bottom() <= px(720.0), "{panel:?}");
    let master = t.rect("chain-master-strip");
    assert!(panel.right() <= master.left(), "{panel:?} {master:?}");
    let card = t.rect("chain-card-0");
    assert!(card.bottom() <= panel.bottom() && card.top() >= panel.top());
    let knob = t.rect("chain-knob-0-2");
    assert!(knob.bottom() <= card.bottom(), "{knob:?} {card:?}");
    assert!(t.sees("chain-card-1"));
}

#[gpui::test]
fn an_external_plugin_shows_its_name_maker_and_open(cx: &mut TestAppContext) {
    plugin_choice::set_plugins(&[entry(
        "Fremd",
        crate::plugin_settings::EntryKind::AudioEffect,
    )]);
    let mut t = setup(cx, &[], WIDE);
    let a = t.a;
    let slot = plugin_choice::choice(crate::song::inserts::EFFECTS.len())
        .unwrap()
        .slot();
    t.act(|s, cx| {
        s.song_page.update(cx, |page, cx| {
            page.edit_project(cx, |p| p.track_mut(a).unwrap().inserts[0] = slot);
        });
    });
    assert!(t.sees("chain-vendor-0"));
    assert!(t.sees("chain-ring-0"));
    t.click("chain-external-open-0");
    assert_eq!(t.windows(), [key(a, 0)]);
}

#[gpui::test]
fn the_reduction_is_read_per_tick_and_only_while_open(cx: &mut TestAppContext) {
    let mut t = setup(cx, &["Comp"], WIDE);
    let key = key(t.a, 0);
    t.probe.set_reduction(key, 6.0);
    let shown = |t: &mut Setup| {
        t.shell
            .read_with(t.cx, |s, cx| s.full_mixer.read(cx).chain_reduction(0, cx))
    };
    assert_eq!(shown(&mut t), Some(0.0));
    t.act(|s, cx| s.tick(cx));
    assert_eq!(shown(&mut t), Some(6.0));
    t.click("chain-toggle");
    assert_eq!(shown(&mut t), None);
}

#[gpui::test]
fn a_right_click_on_a_free_place_and_on_the_master_column_opens_the_menu(cx: &mut TestAppContext) {
    let mut t = setup(cx, &["Comp", "", "Comp"], WIDE);
    t.act(|s, cx| {
        s.song_page.update(cx, |page, cx| {
            page.edit_project(cx, |p| p.master_inserts[0] = Slot::built_in("EQ"));
        });
    });
    // Mit etwas in der Zwischenablage gibt es auch auf freien Plätzen ein Menü.
    t.right_click("chain-head-0");
    t.click("insert-context-copy");
    for free in ["chain-gap-1", "chain-add-3"] {
        t.right_click(free);
        assert!(t.sees("insert-context-paste"), "{free}");
        t.cx.simulate_keystrokes("escape");
        t.cx.run_until_parked();
    }
    t.right_click("fm-ins-master-0");
    assert!(t.sees("insert-context-remove"), "Master Spalte");
}
