//! Insert Effekte mit der Maus ziehen: verschieben, tauschen, mit Umschalt kopieren (ADR 0091).

use std::cell::RefCell;

use gpui::{Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext, point, px};
use rustdaw_model::{
    AutoLane, AutoTarget, Clip, ClipContent, ParamId, PluginRef, PluginState, Project, Tick,
};

use super::*;
use crate::link::RecordingLink;
use crate::mock::demo_rows;
use crate::plugin_instances::PluginView;
use crate::plugin_settings::EntryKind;
use crate::song::plugin_choice::{self, tests::entry};

const COMP: FxKind = FxKind::Compressor;
const LIMITER: FxKind = FxKind::Limiter;

/// Merkt sich, welche Instanz wessen Zustand bekam.
#[derive(Default)]
struct Copies(RefCell<Vec<(u64, u64)>>);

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
        self.0.borrow_mut().push((from, to.instance));
    }
}

struct Setup<'a> {
    shell: Entity<Shell>,
    plugins: Rc<Copies>,
    a: TrackId,
    b: TrackId,
    cx: &'a mut VisualTestContext,
}

/// Demo Projekt, die erste Spur trägt `a`, die zweite `b` ab Platz A.
fn setup<'a>(cx: &'a mut TestAppContext, a: &[&str], b: &[&str]) -> Setup<'a> {
    cx.update(|cx| cx.bind_keys(crate::global_key_bindings()));
    let link = Box::new(RecordingLink::new());
    let plugins = Rc::new(Copies::default());
    let (shell, cx) = cx.add_window_view(|_, cx| Shell::new(link, demo_rows(), cx));
    cx.simulate_resize(gpui::size(px(1600.0), px(1000.0)));
    let tracks = shell.update(cx, |shell, cx| {
        shell.set_plugin_instances(plugins.clone());
        shell.song_page.update(cx, |page, cx| {
            page.edit_project(cx, |project| {
                *project = crate::song::demo::demo_project();
                for track in &mut project.tracks {
                    track.inserts.fill(Slot::Empty);
                }
                project.master_inserts.fill(Slot::Empty);
                for (track, names) in project.tracks.iter_mut().zip([a, b]) {
                    for (slot, name) in track.inserts.iter_mut().zip(names) {
                        *slot = Slot::built_in(*name);
                    }
                }
                [project.tracks[0].id, project.tracks[1].id]
            })
        })
    });
    cx.run_until_parked();
    let [a, b] = tracks;
    Setup {
        shell,
        plugins,
        a,
        b,
        cx,
    }
}

fn chip(track: TrackId, slot: usize) -> String {
    format!("insert-chip-{}-{slot}", track.0)
}

fn plus(track: TrackId, slot: usize) -> String {
    format!("insert-plus-{}-{slot}", track.0)
}

fn key(track: TrackId, slot: usize) -> Key {
    (InsertOwner::Track(track), slot)
}

impl Setup<'_> {
    fn act(&mut self, act: impl FnOnce(&mut Shell, &mut Context<Shell>)) {
        self.shell.update(self.cx, |s, cx| {
            act(s, cx);
            cx.notify();
        });
        self.cx.run_until_parked();
    }

    fn project(&mut self) -> Project {
        self.shell
            .read_with(self.cx, |s, cx| s.song_page.read(cx).project().clone())
    }

    /// Die Namen auf den ersten fünf Plätzen der Spur.
    fn names(&mut self, track: TrackId) -> Vec<String> {
        let project = self.project();
        let slots = &project.track(track).expect("Spur").inserts;
        let name = |s: &Slot| match s {
            Slot::Plugin { name, .. } => name.clone(),
            Slot::Empty => "-".into(),
        };
        slots.iter().take(5).map(name).collect()
    }

    fn turn(&mut self, key: Key, kind: FxKind, value: f32) {
        self.act(|s, cx| s.set_effect_param(key, kind, 0, value, cx));
    }

    fn value(&mut self, key: Key, kind: FxKind) -> f32 {
        let there = self.shell.read_with(self.cx, |s, cx| s.effect_at(key, cx));
        assert_eq!(there.map(|(_, k)| k), Some(kind), "{key:?}");
        self.shell
            .read_with(self.cx, |s, _| s.effects.values().values(key, kind)[0])
    }

    fn windows(&mut self) -> Vec<Key> {
        self.shell
            .read_with(self.cx, |s, _| s.effects.keys().to_vec())
    }

    fn status(&mut self) -> String {
        self.shell.read_with(self.cx, |s, _| {
            s.status
                .as_ref()
                .map_or_else(String::new, |s| s.0.to_string())
        })
    }

    fn at(&mut self, id: &str) -> Point<Pixels> {
        let id: &'static str = Box::leak(id.to_owned().into_boxed_str());
        self.cx.debug_bounds(id).expect(id).center()
    }

    fn sees(&mut self, id: &str) -> bool {
        let id: &'static str = Box::leak(id.to_owned().into_boxed_str());
        self.cx.debug_bounds(id).is_some()
    }

    /// Drückt auf `from` und führt den Zeiger auf `to`, die Taste bleibt unten.
    fn lift(&mut self, from: &str, to: &str, modifiers: Modifiers) -> Point<Pixels> {
        let (from, to) = (self.at(from), self.at(to));
        self.cx
            .simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        self.cx.run_until_parked();
        let nudge = point(from.x + px(8.0), from.y);
        for at in [nudge, to] {
            self.cx
                .simulate_mouse_move(at, MouseButton::Left, modifiers);
            self.cx.run_until_parked();
        }
        to
    }

    fn release(&mut self, at: Point<Pixels>, modifiers: Modifiers) {
        self.cx.simulate_mouse_up(at, MouseButton::Left, modifiers);
        self.cx.run_until_parked();
    }

    /// Zieht mit der Maus, `modifiers` gelten beim Loslassen.
    fn drag(&mut self, from: &str, to: &str, modifiers: Modifiers) {
        let at = self.lift(from, to, modifiers);
        self.release(at, modifiers);
    }

    fn undo(&mut self) {
        self.act(|s, cx| s.undo(cx));
    }

    fn redo(&mut self) {
        self.act(|s, cx| s.redo(cx));
    }
}

#[gpui::test]
fn a_click_opens_the_window_and_a_drag_does_not(cx: &mut TestAppContext) {
    let mut t = setup(cx, &["Comp"], &[]);
    let a = t.a;
    let at = t.at(&chip(a, 0));
    t.cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    // Ein Zittern unter der Schwelle bleibt ein Klick.
    let shaky = point(at.x + px(1.0), at.y);
    t.cx.simulate_mouse_move(shaky, MouseButton::Left, Modifiers::default());
    t.release(shaky, Modifiers::default());
    assert_eq!(t.windows(), [key(a, 0)]);
    t.cx.simulate_keystrokes("escape");
    t.cx.run_until_parked();
    assert!(t.windows().is_empty());
    t.drag(&chip(a, 0), &plus(a, 2), Modifiers::default());
    assert_eq!(t.names(a), ["-", "-", "Comp", "-", "-"]);
    assert!(t.windows().is_empty(), "{:?}", t.windows());
}

#[gpui::test]
fn dragging_onto_an_effect_swaps_both_in_one_step(cx: &mut TestAppContext) {
    let mut t = setup(cx, &["Comp", "Limiter"], &[]);
    let a = t.a;
    t.turn(key(a, 0), COMP, -40.0);
    t.turn(key(a, 1), LIMITER, -6.0);
    let lane = |slot| AutoTarget::Insert {
        track: a,
        slot,
        param: ParamId(0),
    };
    t.act(|s, cx| {
        s.song_page.update(cx, |page, cx| {
            page.edit_project(cx, |p| {
                let id = p.next_lane_id();
                p.track_mut(a).unwrap().lanes = vec![AutoLane::new(id, lane(0))];
            });
        });
        s.effects.request(key(a, 0));
    });
    t.drag(&chip(a, 0), &chip(a, 1), Modifiers::default());
    let swapped = |t: &mut Setup| {
        assert_eq!(t.names(a)[..2], ["Limiter", "Comp"]);
        assert_eq!(t.value(key(a, 1), COMP), -40.0);
        assert_eq!(t.value(key(a, 0), LIMITER), -6.0);
        assert_eq!(t.project().track(a).unwrap().lanes[0].target, lane(1));
        assert_eq!(t.windows(), [key(a, 1)]);
    };
    swapped(&mut t);
    t.undo();
    assert_eq!(t.names(a)[..2], ["Comp", "Limiter"]);
    assert_eq!(t.value(key(a, 0), COMP), -40.0);
    assert_eq!(t.project().track(a).unwrap().lanes[0].target, lane(0));
    assert_eq!(t.windows(), [key(a, 0)]);
    t.redo();
    swapped(&mut t);
}

#[gpui::test]
fn a_swap_across_tracks_takes_values_lanes_and_windows_along(cx: &mut TestAppContext) {
    let mut t = setup(cx, &["Comp"], &["Limiter"]);
    let (a, b) = (t.a, t.b);
    t.turn(key(a, 0), COMP, -40.0);
    t.turn(key(b, 0), LIMITER, -6.0);
    let lane = |track, param| AutoTarget::Insert {
        track,
        slot: 0,
        param: ParamId(param),
    };
    t.act(|s, cx| {
        s.song_page.update(cx, |page, cx| {
            page.edit_project(cx, |p| {
                for (track, param) in [(a, 0), (b, 1)] {
                    let id = p.next_lane_id();
                    let lanes = vec![AutoLane::new(id, lane(track, param))];
                    let clip = p.next_clip_id();
                    let track = p.track_mut(track).unwrap();
                    track.lanes = lanes.clone();
                    track.clips.push(Clip {
                        comp_of: None,
                        muted: false,
                        loop_len: None,
                        loop_phase: Tick::ZERO,
                        lanes,
                        id: clip,
                        start: Tick(3840 * 40),
                        length: Tick(3840),
                        offset: Tick::ZERO,
                        name: "Automation".into(),
                        color: None,
                        content: ClipContent::Midi { notes: Vec::new() },
                    });
                }
            });
        });
        s.effects.request(key(a, 0));
    });
    // Die Sidechain Quelle gehört zum Effekt und zieht mit.
    let source = t.project().tracks[2].id;
    t.act(|s, cx| {
        s.song_page.update(cx, |page, cx| {
            page.edit_project(cx, |p| {
                if let Slot::Plugin { sidechain, .. } = &mut p.track_mut(a).unwrap().inserts[0] {
                    *sidechain = Some(source);
                }
            });
        });
    });
    let before = t.project();
    let wired = before.track(a).unwrap().inserts[0].clone();
    t.drag(&chip(a, 0), &chip(b, 0), Modifiers::default());
    let after = |t: &mut Setup| {
        assert_eq!(t.names(a)[0], "Limiter");
        assert_eq!(t.names(b)[0], "Comp");
        assert_eq!(t.value(key(b, 0), COMP), -40.0);
        assert_eq!(t.value(key(a, 0), LIMITER), -6.0);
        let project = t.project();
        let targets = |id| {
            let lanes = &project.track(id).unwrap().lanes;
            lanes.iter().map(|l| l.target).collect::<Vec<_>>()
        };
        // Die Automation zieht mit ihrem Effekt, die der Clips bleibt nicht (ADR 0089).
        assert_eq!(targets(a), [lane(a, 1)]);
        assert_eq!(targets(b), [lane(b, 0)]);
        let clips = project.tracks.iter().flat_map(|t| &t.clips);
        assert!(clips.flat_map(|c| &c.lanes).all(|l| !matches!(
            l.target,
            AutoTarget::Insert { slot: 0, track, .. } if track == a || track == b
        )));
        assert_eq!(t.windows(), [key(b, 0)]);
    };
    after(&mut t);
    assert_eq!(t.project().track(b).unwrap().inserts[0], wired);
    t.undo();
    assert_eq!(t.project(), before);
    assert_eq!(t.value(key(a, 0), COMP), -40.0);
    assert_eq!(t.value(key(b, 0), LIMITER), -6.0);
    assert_eq!(t.windows(), [key(a, 0)]);
    t.redo();
    after(&mut t);
}

#[gpui::test]
fn shift_copies_and_replaces_what_is_in_the_way(cx: &mut TestAppContext) {
    // Gleiche Art: die Werte des ersetzten Effekts müssen zurückkommen.
    for target in ["Comp", "Limiter"] {
        let mut t = setup(cx, &["Comp"], &[target]);
        let (a, b) = (t.a, t.b);
        let kind = FxKind::from_name(target).unwrap();
        t.turn(key(a, 0), COMP, -40.0);
        t.turn(key(b, 0), kind, -6.0);
        // Die Automation des ersetzten Effekts gehört nicht zur Kopie.
        t.act(|s, cx| {
            s.song_page.update(cx, |page, cx| {
                page.edit_project(cx, |p| {
                    let target = AutoTarget::Insert {
                        track: b,
                        slot: 0,
                        param: ParamId(0),
                    };
                    let id = p.next_lane_id();
                    p.track_mut(b).unwrap().lanes = vec![AutoLane::new(id, target)];
                });
            });
        });
        let before = t.project();
        t.drag(&chip(a, 0), &chip(b, 0), Modifiers::shift());
        assert_eq!(
            (t.names(a)[0].clone(), t.names(b)[0].clone()),
            ("Comp".into(), "Comp".into())
        );
        assert_eq!(t.value(key(b, 0), COMP), -40.0);
        assert_eq!(t.value(key(a, 0), COMP), -40.0);
        assert!(t.project().track(b).unwrap().lanes.is_empty());
        t.undo();
        assert_eq!(t.project(), before);
        assert_eq!(t.value(key(b, 0), kind), -6.0, "{target}");
        t.redo();
        assert_eq!(t.value(key(b, 0), COMP), -40.0, "{target}");
    }
}

#[gpui::test]
fn shift_on_a_free_slot_copies_within_the_chain(cx: &mut TestAppContext) {
    let mut t = setup(cx, &["Comp"], &[]);
    let a = t.a;
    t.turn(key(a, 0), COMP, -40.0);
    // Es zählt die Taste beim Loslassen.
    let at = t.lift(&chip(a, 0), &plus(a, 3), Modifiers::default());
    t.release(at, Modifiers::shift());
    assert_eq!(t.names(a), ["Comp", "-", "-", "Comp", "-"]);
    assert_eq!(t.value(key(a, 3), COMP), -40.0);
    t.undo();
    assert_eq!(t.names(a), ["Comp", "-", "-", "-", "-"]);
}

#[gpui::test]
fn the_preview_names_the_action_and_follows_shift(cx: &mut TestAppContext) {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let mut t = setup(cx, &["Comp", "Limiter"], &[]);
    let a = t.a;
    t.lift(&chip(a, 0), &chip(a, 1), Modifiers::default());
    assert!(t.sees("fx-preview-Tauschen"));
    t.cx.simulate_modifiers_change(Modifiers::shift());
    t.cx.run_until_parked();
    assert!(t.sees("fx-preview-Kopieren"));
    t.cx.simulate_modifiers_change(Modifiers::default());
    t.cx.run_until_parked();
    assert!(t.sees("fx-preview-Tauschen"));
    let free = t.at(&plus(a, 3));
    t.cx.simulate_mouse_move(free, MouseButton::Left, Modifiers::default());
    t.cx.run_until_parked();
    assert!(t.sees("fx-preview-Verschieben"));
    // Über dem eigenen Platz geschieht nichts.
    let own = t.at(&chip(a, 0));
    t.cx.simulate_mouse_move(own, MouseButton::Left, Modifiers::default());
    t.cx.run_until_parked();
    for verb in ["Verschieben", "Tauschen", "Kopieren"] {
        assert!(!t.sees(&format!("fx-preview-{verb}")), "{verb}");
    }
    t.release(own, Modifiers::default());
    assert_eq!(t.names(a)[..2], ["Comp", "Limiter"]);
    assert!(t.windows().is_empty());
}

#[gpui::test]
fn escape_cancels_the_drag(cx: &mut TestAppContext) {
    let mut t = setup(cx, &["Comp"], &[]);
    let a = t.a;
    let before = t.project();
    let at = t.lift(&chip(a, 0), &plus(a, 2), Modifiers::default());
    assert!(t.cx.update(|_, cx| cx.has_active_drag()));
    t.cx.simulate_keystrokes("escape");
    t.cx.run_until_parked();
    assert!(!t.cx.update(|_, cx| cx.has_active_drag()));
    t.release(at, Modifiers::default());
    assert_eq!(t.project(), before);
    assert!(t.windows().is_empty());
}

#[gpui::test]
fn the_master_takes_part_in_moves_and_swaps(cx: &mut TestAppContext) {
    let mut t = setup(cx, &["Comp"], &[]);
    let a = t.a;
    let master = (InsertOwner::Master, 0);
    t.turn(key(a, 0), COMP, -40.0);
    t.drag(&chip(a, 0), "master-insert-plus-0", Modifiers::default());
    assert_eq!(t.names(a)[0], "-");
    assert_eq!(t.value(master, COMP), -40.0);
    t.drag("master-insert-chip-0", &plus(a, 1), Modifiers::default());
    assert_eq!(t.names(a)[..2], ["-", "Comp"]);
    assert_eq!(t.value(key(a, 1), COMP), -40.0);
    t.undo();
    t.undo();
    assert_eq!(t.names(a)[0], "Comp");
    assert_eq!(t.value(key(a, 0), COMP), -40.0);
}

#[gpui::test]
fn a_moved_plugin_keeps_its_instance_and_a_copy_gets_its_state(cx: &mut TestAppContext) {
    plugin_choice::set_plugins(&[entry("Fremd", EntryKind::AudioEffect)]);
    let mut t = setup(cx, &[], &[]);
    let (a, b) = (t.a, t.b);
    let slot = plugin_choice::choice(crate::song::inserts::EFFECTS.len())
        .unwrap()
        .slot();
    let original = slot.external().unwrap().instance;
    t.act(|s, cx| {
        s.song_page.update(cx, |page, cx| {
            page.edit_project(cx, |p| p.track_mut(a).unwrap().inserts[0] = slot.clone());
        });
    });
    let instance = |t: &mut Setup, track, slot: usize| {
        let project = t.project();
        let slot = &project.track(track).unwrap().inserts[slot];
        slot.external().map(|p| p.instance)
    };
    t.drag(&chip(a, 0), &plus(b, 1), Modifiers::default());
    assert_eq!(instance(&mut t, b, 1), Some(original));
    assert_eq!(instance(&mut t, a, 0), None);
    t.act(|s, cx| s.tick(cx));
    assert!(t.plugins.0.borrow().is_empty());
    t.drag(&chip(b, 1), &plus(a, 2), Modifiers::shift());
    let copy = instance(&mut t, a, 2).expect("Kopie");
    assert_ne!(copy, original);
    assert_eq!(instance(&mut t, b, 1), Some(original));
    t.act(|s, cx| {
        s.tick(cx);
        s.project_tick(Instant::now() + Duration::from_secs(1), cx);
    });
    assert_eq!(*t.plugins.0.borrow(), [(original, copy)]);
}

#[gpui::test]
fn what_cannot_move_says_so_and_changes_nothing(cx: &mut TestAppContext) {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let mut t = setup(cx, &["Comp"], &["Limiter"]);
    let (a, b) = (t.a, t.b);
    // Eine volle Spur nimmt über ihren Kopf nichts mehr an.
    t.act(|s, cx| {
        s.song_page.update(cx, |page, cx| {
            page.edit_project(cx, |p| {
                p.track_mut(b).unwrap().inserts.fill(Slot::built_in("Comp"));
            });
        });
    });
    let before = t.project();
    t.drag(
        &chip(a, 0),
        &format!("row-view-{}", b.0),
        Modifiers::default(),
    );
    assert_eq!(t.project(), before);
    assert!(t.status().ends_with("kein Platz frei"), "{}", t.status());
}

#[gpui::test]
fn both_mixers_move_and_swap(cx: &mut TestAppContext) {
    let mut t = setup(cx, &["Comp", "Limiter"], &[]);
    let (a, b) = (t.a, t.b);
    t.turn(key(a, 0), COMP, -40.0);
    // Mixer unten.
    t.act(|s, cx| s.run_command(crate::commands::VIEW_MIXER, cx));
    let low = |track: TrackId, slot| format!("mixer-insert-{}-{slot}", track.0);
    t.drag(&low(a, 0), &low(a, 1), Modifiers::default());
    assert_eq!(t.names(a)[..2], ["Limiter", "Comp"]);
    t.drag(&low(a, 1), &low(b, 0), Modifiers::default());
    assert_eq!(t.names(b)[0], "Comp");
    assert_eq!(t.value(key(b, 0), COMP), -40.0);
    t.undo();
    t.undo();
    // Vollbild Mixer.
    t.act(|s, cx| {
        s.song_page
            .update(cx, |page, cx| page.select_track(Some(a), cx));
        s.toggle_full_mixer(cx);
    });
    let full = |track: TrackId, slot| format!("fm-ins-{}-{slot}", track.0);
    t.drag(&full(a, 0), &full(b, 0), Modifiers::shift());
    assert_eq!(
        (t.names(a)[0].as_str(), t.names(b)[0].as_str()),
        ("Comp", "Comp")
    );
    t.undo();
    // Ein belegter Platz tauscht.
    t.drag(&full(a, 0), &full(a, 1), Modifiers::default());
    assert_eq!(t.names(a)[..2], ["Limiter", "Comp"]);
    assert_eq!(t.value(key(a, 1), COMP), -40.0);
    // Im Reiter Inserts auch auf einen bestimmten freien Platz.
    t.act(|s, cx| {
        s.full_mixer.update(cx, |mixer, cx| {
            mixer.set_tab(crate::mixer::full::filter::MixerTab::Inserts, cx)
        })
    });
    t.drag(&full(a, 1), &full(a, 3), Modifiers::default());
    assert_eq!(t.names(a), ["Limiter", "-", "-", "Comp", "-"]);
}
