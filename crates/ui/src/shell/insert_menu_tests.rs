//! Rechtsklick auf einen Insert Platz öffnet das Menü des Effekts, nie das Spurmenü (ADR 0091).

use std::cell::RefCell;
use std::time::{Duration, Instant};

use gpui::{Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext, point, px};
use rustdaw_model::{PluginRef, PluginState, Project, TrackKind};

use super::*;
use crate::fx_params::FxKind;
use crate::link::RecordingLink;
use crate::mock::demo_rows;
use crate::plugin_instances::{PluginInstances, PluginView};
use crate::plugin_settings::EntryKind;
use crate::song::plugin_choice::{self, tests::entry};
use crate::song::track_view::TrackViewMode;

const ENTRIES: [&str; 6] = [
    "insert-context-open",
    "insert-context-bypass",
    "insert-context-copy",
    "insert-context-paste",
    "insert-context-replace",
    "insert-context-remove",
];

/// Merkt sich, welche Instanz wessen Zustand bekam und welche gehalten wird.
#[derive(Default)]
struct Copies {
    states: RefCell<Vec<(u64, u64)>>,
    held: RefCell<Vec<u64>>,
}

impl PluginInstances for Copies {
    fn revision(&self) -> u64 {
        0
    }
    fn state_revision(&self) -> u64 {
        0
    }
    fn view(&self, _: u64) -> Option<PluginView> {
        None
    }
    fn set_param(&self, _: u64, _: u32, _: f64) {}
    fn load_preset(&self, _: u64, _: usize) {}
    fn open_window(&self, _: u64, _: &str) {}
    fn close_window(&self, _: u64) {}
    fn reload(&self, _: u64) {}
    fn states(&self) -> Vec<PluginState> {
        Vec::new()
    }
    fn refresher(&self) -> Box<dyn FnOnce() + Send> {
        Box::new(|| {})
    }
    fn replace(&self, _: &Project, _: &[PluginState]) {}
    fn copy_state(&self, from: u64, to: &PluginRef) {
        self.states.borrow_mut().push((from, to.instance));
    }
    fn hold(&self, instance: u64) {
        self.held.borrow_mut().push(instance);
    }
}

struct Setup<'a> {
    shell: Entity<Shell>,
    plugins: Rc<Copies>,
    track: TrackId,
    other: TrackId,
    cx: &'a mut VisualTestContext,
}

/// Demo Projekt: erste Spur mit EQ und Comp, die zweite leer, der Master mit einem EQ.
fn setup(cx: &mut TestAppContext) -> Setup<'_> {
    cx.update(|cx| {
        cx.bind_keys(crate::global_key_bindings());
        crate::song::track_actions::bind_keys(cx);
    });
    let link = Box::new(RecordingLink::new());
    let plugins = Rc::new(Copies::default());
    let (shell, cx) = cx.add_window_view(|_, cx| Shell::new(link, demo_rows(), cx));
    cx.simulate_resize(gpui::size(px(1920.0), px(1000.0)));
    let [track, other] = shell.update(cx, |shell, cx| {
        shell.set_plugin_instances(plugins.clone());
        shell.song_page.update(cx, |page, cx| {
            page.edit_project(cx, |project| {
                *project = crate::song::demo::demo_project();
                for track in &mut project.tracks {
                    track.inserts.fill(Slot::Empty);
                    track.kind = TrackKind::Audio;
                }
                project.master_inserts.fill(Slot::Empty);
                project.tracks[0].inserts[0] = Slot::built_in("EQ");
                project.tracks[0].inserts[1] = Slot::built_in("Comp");
                project.master_inserts[0] = Slot::built_in("EQ");
                [project.tracks[0].id, project.tracks[1].id]
            })
        })
    });
    cx.run_until_parked();
    Setup {
        shell,
        plugins,
        track,
        other,
        cx,
    }
}

fn leak(id: &str) -> &'static str {
    Box::leak(id.to_owned().into_boxed_str())
}

impl Setup<'_> {
    fn act(&mut self, act: impl FnOnce(&mut Shell, &mut Context<Shell>)) {
        self.shell.update(self.cx, |s, cx| {
            act(s, cx);
            cx.notify();
        });
        self.cx.run_until_parked();
    }

    fn sees(&mut self, id: &str) -> bool {
        self.cx.debug_bounds(leak(id)).is_some()
    }

    fn right_click_at(&mut self, at: Point<Pixels>) {
        let none = Modifiers::default();
        self.cx.simulate_mouse_down(at, MouseButton::Right, none);
        self.cx.simulate_mouse_up(at, MouseButton::Right, none);
        self.cx.run_until_parked();
    }

    fn right_click(&mut self, id: &str) {
        let bounds = self.cx.debug_bounds(leak(id)).expect(id);
        // Vom Spurkopf der linke Rand, sonst läge der Klick auf einem Platz der Spalten.
        let at = if id.starts_with("track-row") {
            point(bounds.left() + px(8.0), bounds.center().y)
        } else {
            bounds.center()
        };
        self.right_click_at(at);
    }

    fn click(&mut self, id: &str) {
        let at = self.cx.debug_bounds(leak(id)).expect(id).center();
        self.cx.simulate_click(at, Modifiers::default());
        self.cx.run_until_parked();
    }

    fn keys(&mut self, keys: &str) {
        self.cx.simulate_keystrokes(keys);
        self.cx.run_until_parked();
    }

    fn slot(&mut self, owner: Option<TrackId>, slot: usize) -> Slot {
        self.shell.read_with(self.cx, |s, cx| {
            let project = s.song_page.read(cx).project();
            match owner {
                Some(id) => project.track(id).expect("Spur").inserts[slot].clone(),
                None => project.master_inserts[slot].clone(),
            }
        })
    }

    fn status(&mut self) -> Option<String> {
        self.shell.read_with(self.cx, |s, _| {
            s.status.as_ref().map(|(text, _)| text.to_string())
        })
    }

    fn open(&mut self) -> bool {
        self.sees("insert-context")
    }

    /// Kein Spurmenü und keine Effektauswahl.
    fn no_other_menu(&mut self, what: &str) {
        for id in [
            "track-menu",
            "effect-menu-chains",
            "mixer-insert-menu-chains",
            "full-mixer-menu-0",
        ] {
            assert!(!self.sees(id), "{what}: {id}");
        }
    }

    fn key(&mut self, owner: Option<TrackId>, slot: usize) -> Key {
        (owner.map_or(InsertOwner::Master, InsertOwner::Track), slot)
    }

    fn values(&mut self, key: Key, kind: FxKind) -> Vec<f32> {
        self.shell
            .read_with(self.cx, |s, _| s.effects.values().values(key, kind))
    }

    /// Ein freier Platz tut nichts, ein belegter öffnet das Menü für genau diesen Effekt.
    fn check(&mut self, what: &str, filled: &str, free: &str, owner: Option<TrackId>) {
        let before = self.slot(owner, 0);
        assert_ne!(before, Slot::Empty, "{what}");
        self.right_click(free);
        assert!(!self.open(), "{what}: frei ohne Zwischenablage");
        self.no_other_menu(what);
        self.right_click(filled);
        assert!(self.open(), "{what}");
        self.no_other_menu(what);
        assert_eq!(self.slot(owner, 0), before, "{what}: nichts entfernt");
        for id in ENTRIES {
            assert_eq!(self.sees(id), id != "insert-context-paste", "{what}: {id}");
        }
        let at = self.shell.read_with(self.cx, |s, _| s.inserts.target());
        assert_eq!(at, Some(self.key(owner, 0)), "{what}: Platz");
        self.keys("escape");
        assert!(!self.open(), "{what}: Escape");
    }
}

#[gpui::test]
fn the_big_row_and_the_master_open_the_menu(cx: &mut TestAppContext) {
    let mut t = setup(cx);
    let id = t.track.0;
    t.check(
        "große Zeile",
        &format!("insert-chip-{id}-0"),
        &format!("insert-plus-{id}-3"),
        Some(t.track),
    );
    t.check(
        "Master groß",
        "master-insert-chip-0",
        "master-insert-plus-1",
        None,
    );
}

#[gpui::test]
fn the_low_master_row_opens_the_menu(cx: &mut TestAppContext) {
    let mut t = setup(cx);
    t.act(|s, cx| {
        s.song_page
            .update(cx, |page, cx| page.toggle_master_collapsed(cx))
    });
    t.check(
        "Master klein",
        "master-insert-chip-0",
        "master-insert-plus-1",
        None,
    );
}

#[gpui::test]
fn the_sidebar_opens_the_menu(cx: &mut TestAppContext) {
    let mut t = setup(cx);
    let id = t.track;
    t.act(|s, cx| {
        s.song_page.update(cx, |page, cx| {
            page.set_track_view_mode(TrackViewMode::Sidebar, cx)
        })
    });
    let row = t.cx.debug_bounds("track-row-0").expect("Zeile");
    let head = point(row.left() + px(40.0), row.top() + px(8.0));
    t.cx.simulate_click(head, Modifiers::default());
    t.cx.run_until_parked();
    let key = id.0;
    t.check(
        "Seitenleiste",
        &format!("insert-row-{key}-0"),
        &format!("insert-row-{key}-3"),
        Some(id),
    );
}

#[gpui::test]
fn both_mixers_and_the_plugin_row_open_the_menu(cx: &mut TestAppContext) {
    let mut t = setup(cx);
    let id = t.track;
    t.act(|s, cx| s.show_bottom_tab(BottomTab::Mixer, cx));
    let key = id.0;
    t.check(
        "Mixer",
        &format!("mixer-insert-{key}-0"),
        &format!("mixer-insert-{key}-3"),
        Some(id),
    );
    t.check(
        "Mixer Master",
        "mixer-insert-master-0",
        "mixer-insert-master-1",
        None,
    );
    t.act(|s, cx| {
        s.song_page
            .update(cx, |page, cx| page.select_track(Some(id), cx));
        s.toggle_full_mixer(cx);
    });
    t.check(
        "Vollbild Mixer",
        &format!("fm-ins-{key}-0"),
        &format!("fm-ins-{key}-2"),
        Some(id),
    );
    t.check(
        "Vollbild Master",
        "fm-ins-master-0",
        "fm-ins-master-1",
        None,
    );
    t.check("Plugin Reihe", "chain-head-0", "chain-add-2", Some(id));
    // Die Master Spalte zeigt die Master Plätze, die Reihe nach einem Klick auf sie auch.
    t.click("fm-master-device");
    t.check("Plugin Reihe Master", "chain-head-0", "chain-add-1", None);
}

#[gpui::test]
fn the_track_settings_open_the_menu(cx: &mut TestAppContext) {
    let mut t = setup(cx);
    let id = t.track;
    t.act(|s, _| s.track_settings.request(id));
    let key = id.0;
    t.check(
        "Spur Einstellungen",
        &format!("ts-insert-{key}-0"),
        &format!("ts-insert-{key}-3"),
        Some(id),
    );
}

#[gpui::test]
fn the_track_head_still_opens_the_track_menu(cx: &mut TestAppContext) {
    let mut t = setup(cx);
    let id = t.track.0;
    t.right_click(&format!("track-row-{id}"));
    assert!(t.sees("track-menu"));
    assert!(!t.open());
    // Nur ein Menü gleichzeitig, in beide Richtungen.
    t.right_click(&format!("insert-chip-{id}-0"));
    assert!(t.open());
    assert!(!t.sees("track-menu"));
    t.right_click(&format!("track-row-{id}"));
    assert!(!t.open());
    assert!(t.sees("track-menu"));
}

#[gpui::test]
fn open_bypass_and_remove_work(cx: &mut TestAppContext) {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let mut t = setup(cx);
    let id = t.track.0;
    let chip = format!("insert-chip-{id}-1");
    t.right_click(&chip);
    t.click("insert-context-open");
    assert!(!t.open());
    let comp: Key = (InsertOwner::Track(t.track), 1);
    assert!(
        t.shell
            .read_with(t.cx, |s, _| s.effects.keys().contains(&comp))
    );
    let before = t.slot(Some(t.track), 1);
    let bypassed = |slot: &Slot| matches!(slot, Slot::Plugin { bypass: true, .. });
    t.right_click(&chip);
    t.click("insert-context-bypass");
    assert!(bypassed(&t.slot(Some(t.track), 1)));
    t.right_click(&chip);
    t.click("insert-context-bypass");
    assert_eq!(t.slot(Some(t.track), 1), before);
    t.right_click(&chip);
    t.click("insert-context-remove");
    assert_eq!(t.slot(Some(t.track), 1), Slot::Empty);
    assert_eq!(t.status().as_deref(), Some("Comp entfernt"));
    assert_ne!(t.slot(Some(t.track), 0), Slot::Empty);
    t.act(|s, cx| s.undo(cx));
    assert_eq!(t.slot(Some(t.track), 1), before);
}

#[gpui::test]
fn the_master_bypass_and_remove_work(cx: &mut TestAppContext) {
    let mut t = setup(cx);
    t.right_click("master-insert-chip-0");
    t.click("insert-context-bypass");
    assert!(matches!(t.slot(None, 0), Slot::Plugin { bypass: true, .. }));
    t.right_click("master-insert-chip-0");
    t.click("insert-context-remove");
    assert_eq!(t.slot(None, 0), Slot::Empty);
}

#[gpui::test]
fn paste_keeps_values_and_bypass_and_survives_the_original(cx: &mut TestAppContext) {
    let mut t = setup(cx);
    let eq = FxKind::from_name("EQ").expect("EQ");
    let source: Key = (InsertOwner::Track(t.track), 0);
    let target: Key = (InsertOwner::Track(t.other), 3);
    t.act(|s, cx| {
        s.set_effect_param(source, eq, 0, 0.9, cx);
        s.effect_bypass(source, cx);
    });
    let turned = t.values(source, eq);
    let original = t.slot(Some(t.track), 0);
    let (id, other) = (t.track.0, t.other.0);
    t.right_click(&format!("insert-chip-{id}-0"));
    t.click("insert-context-copy");
    // Nach der Kopie geändert: die Zwischenablage behält den Stand beim Kopieren.
    t.act(|s, cx| {
        s.set_effect_param(source, eq, 0, 0.1, cx);
        s.effect_remove(source, cx);
    });
    t.right_click(&format!("insert-plus-{other}-3"));
    assert!(t.open());
    for id in ENTRIES {
        assert_eq!(t.sees(id), id == "insert-context-paste", "{id}");
    }
    t.click("insert-context-paste");
    assert_eq!(t.slot(Some(t.other), 3), original);
    assert_eq!(t.values(target, eq), turned);
    t.act(|s, cx| s.undo(cx));
    assert_eq!(t.slot(Some(t.other), 3), Slot::Empty);
    t.act(|s, cx| s.redo(cx));
    assert_eq!(t.values(target, eq), turned);
}

#[gpui::test]
fn paste_replaces_a_taken_slot_in_one_step(cx: &mut TestAppContext) {
    let mut t = setup(cx);
    let eq = FxKind::from_name("EQ").expect("EQ");
    let master: Key = (InsertOwner::Master, 0);
    t.act(|s, cx| s.set_effect_param(master, eq, 0, 0.8, cx));
    let was = t.values(master, eq);
    let comp = t.slot(Some(t.track), 1);
    let id = t.track.0;
    t.right_click(&format!("insert-chip-{id}-1"));
    t.click("insert-context-copy");
    t.right_click("master-insert-chip-0");
    t.click("insert-context-paste");
    assert_eq!(t.slot(None, 0), comp);
    t.act(|s, cx| s.undo(cx));
    assert_eq!(t.slot(None, 0), Slot::built_in("EQ"));
    assert_eq!(t.values(master, eq), was);
}

#[gpui::test]
fn a_plugin_copy_gets_its_own_instance_and_state(cx: &mut TestAppContext) {
    let mut t = setup(cx);
    plugin_choice::set_plugins(&[entry("Space", EntryKind::AudioEffect)]);
    let choice = plugin_choice::choices(false).pop().expect("Plugin");
    let space = plugin_choice::choice(choice).expect("Plugin").slot();
    let track = t.track;
    t.act(|s, cx| {
        let slot = space.clone();
        s.song_page.update(cx, |page, cx| {
            page.edit_project(cx, |p| p.track_mut(track).expect("Spur").inserts[2] = slot)
        });
    });
    let original = space.external().expect("Plugin").instance;
    let id = track.0;
    t.right_click(&format!("insert-chip-{id}-2"));
    t.click("insert-context-copy");
    let held = *t.plugins.held.borrow().last().expect("gehalten");
    assert_eq!(t.plugins.states.borrow().as_slice(), [(original, held)]);
    let other = t.other.0;
    t.right_click(&format!("insert-plus-{other}-0"));
    t.click("insert-context-paste");
    t.act(|s, cx| {
        s.tick(cx);
        s.project_tick(Instant::now() + Duration::from_secs(1), cx);
    });
    let pasted = t.slot(Some(t.other), 0);
    let pasted = pasted.external().expect("Plugin").instance;
    assert!(pasted != original && pasted != held);
    assert_eq!(t.plugins.states.borrow().last(), Some(&(held, pasted)));
}

#[gpui::test]
fn an_instrument_pastes_only_onto_midi_tracks(cx: &mut TestAppContext) {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let mut t = setup(cx);
    plugin_choice::set_plugins(&[entry("Synth", EntryKind::Instrument)]);
    let choice = plugin_choice::choices(true).pop().expect("Plugin");
    let synth = plugin_choice::choice(choice).expect("Plugin").slot();
    let track = t.track;
    t.act(|s, cx| {
        s.song_page.update(cx, |page, cx| {
            page.edit_project(cx, |p| {
                let track = p.track_mut(track).expect("Spur");
                track.kind = TrackKind::Midi;
                track.inserts[2] = synth;
            })
        });
    });
    let id = track.0;
    t.right_click(&format!("insert-chip-{id}-2"));
    t.click("insert-context-copy");
    let other = t.other.0;
    t.right_click(&format!("insert-plus-{other}-0"));
    t.click("insert-context-paste");
    assert_eq!(t.slot(Some(t.other), 0), Slot::Empty);
    assert_eq!(
        t.status().as_deref(),
        Some("Synth ist ein Instrument und geht nur auf eine MIDI Spur")
    );
}

#[gpui::test]
fn replace_opens_the_effect_picker_for_this_slot(cx: &mut TestAppContext) {
    let mut t = setup(cx);
    let id = t.track.0;
    t.right_click(&format!("insert-chip-{id}-1"));
    t.click("insert-context-replace");
    assert!(t.sees("effect-menu-chains"));
    assert!(!t.open());
    t.keys("l i m i t enter");
    assert_eq!(t.slot(Some(t.track), 1), Slot::built_in("Limiter"));
    assert_eq!(t.slot(Some(t.track), 0), Slot::built_in("EQ"));
    t.act(|s, cx| s.undo(cx));
    assert_eq!(t.slot(Some(t.track), 1), Slot::built_in("Comp"));
}

#[gpui::test]
fn a_click_outside_closes_the_menu(cx: &mut TestAppContext) {
    let mut t = setup(cx);
    let id = t.track.0;
    t.right_click(&format!("insert-chip-{id}-0"));
    let at = point(px(1500.0), px(900.0));
    t.cx.simulate_click(at, Modifiers::default());
    t.cx.run_until_parked();
    assert!(!t.open());
}

#[gpui::test]
fn the_menu_stays_inside_the_window(cx: &mut TestAppContext) {
    let mut t = setup(cx);
    let id = t.track;
    let size = gpui::size(px(1920.0), px(1000.0));
    let key: Key = (InsertOwner::Track(id), 0);
    for at in [
        point(size.width - px(2.0), size.height - px(2.0)),
        point(px(2.0), size.height - px(2.0)),
        point(size.width - px(2.0), px(2.0)),
    ] {
        t.act(|s, cx| s.open_insert_context(key, at, cx));
        let menu = t.cx.debug_bounds("insert-context").expect("Menü");
        assert!(menu.left() >= px(0.0) && menu.top() >= px(0.0), "{menu:?}");
        assert!(menu.right() <= size.width, "{menu:?}");
        assert!(menu.bottom() <= size.height, "{menu:?}");
    }
}

/// Ein beim Rechtsklick schon geplanter Hinweis darf nicht über dem Menü erscheinen.
#[gpui::test]
fn the_hint_of_the_slot_stays_away_from_the_menu(cx: &mut TestAppContext) {
    let mut t = setup(cx);
    let id = format!("insert-chip-{}-0", t.track.0);
    let at = t.cx.debug_bounds(leak(&id)).expect("Chip").center();
    let wait = |t: &mut Setup| {
        t.cx.executor().advance_clock(Duration::from_secs(2));
        t.cx.run_until_parked();
    };
    t.cx.simulate_mouse_move(at, None, Modifiers::default());
    t.cx.run_until_parked();
    t.right_click_at(at);
    wait(&mut t);
    assert!(t.open());
    assert!(!t.sees("slot-tip"));
    t.keys("escape");
    assert!(!t.open());
    let away = point(px(1500.0), px(900.0));
    t.cx.simulate_mouse_move(away, None, Modifiers::default());
    wait(&mut t);
    t.cx.simulate_mouse_move(at, None, Modifiers::default());
    wait(&mut t);
    assert!(t.sees("slot-tip"), "ohne Menü wieder da");
}
