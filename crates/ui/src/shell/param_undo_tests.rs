//! Regler von Effekten, Master und Plugins sind Undo Schritte.

use std::time::Duration;

use gpui::{Modifiers, Pixels, Point, TestAppContext, VisualTestContext, point};
use rustdaw_model::{AutoMode, AutoTarget, ParamId};

use super::*;
use crate::link::{MASTER_VOLUME, RecordingLink};
use crate::midi_learn::ControlTarget;
use crate::mock::demo_rows;
use crate::timeline::autolane_edit::add_lane_edit;
use crate::timeline::lane_target::LaneOwner;

const COMP: FxKind = FxKind::Compressor;
/// Die Schwelle ist der erste Parameter des Kompressors.
const THRESHOLD: usize = 0;

struct Setup<'a> {
    shell: Entity<Shell>,
    probe: RecordingLink,
    track: TrackId,
    key: Key,
    cx: &'a mut VisualTestContext,
}

/// Eine Shell mit dem Demo Projekt, ohne Effekte auf der ersten Spur und ohne Schritte im
/// Verlauf.
fn setup(cx: &mut TestAppContext) -> Setup<'_> {
    cx.update(|cx| cx.bind_keys(crate::global_key_bindings()));
    let probe = RecordingLink::new();
    let link = Box::new(probe.clone());
    let (shell, cx) = cx.add_window_view(|_, cx| Shell::new(link, demo_rows(), cx));
    cx.simulate_resize(gpui::size(px(1600.0), px(1000.0)));
    let track = shell.update(cx, |shell, cx| {
        let track = shell.song_page.update(cx, |page, cx| {
            page.edit_project(cx, |project| {
                *project = crate::song::demo::demo_project();
                for track in &mut project.tracks {
                    track.inserts = std::array::from_fn(|_| Slot::Empty);
                    track.lanes.clear();
                }
                project.tracks[0].id
            })
        });
        cx.notify();
        track
    });
    cx.run_until_parked();
    let key = (InsertOwner::Track(track), 0);
    Setup {
        shell,
        probe,
        track,
        key,
        cx,
    }
}

impl Setup<'_> {
    /// Setzt den Kompressor über den Mixer ein, ein Undo Schritt, sein Fenster geht auf.
    fn insert_comp(&mut self) {
        let choice = (0..64)
            .find(|&i| {
                crate::song::plugin_choice::choice(i)
                    .is_some_and(|c| c.slot() == Slot::built_in("Comp"))
            })
            .expect("Kompressor in der Auswahl");
        let track = self.track;
        self.shell.update(self.cx, |shell, cx| {
            let event = MixerEvent::Insert {
                track,
                slot: 0,
                choice: InsertChoice::Effect(choice),
            };
            shell.apply_mixer(&event, cx);
        });
        self.cx.run_until_parked();
    }

    fn value(&mut self, key: Key) -> f32 {
        self.shell.read_with(self.cx, |s, _| {
            s.effects.values().values(key, COMP)[THRESHOLD]
        })
    }

    fn labels(&mut self) -> Vec<String> {
        let list = self
            .shell
            .read_with(self.cx, |s, _| s.state.history().list());
        list.labels[1..=list.current].to_vec()
    }

    fn undo(&mut self) {
        self.shell.update(self.cx, |s, cx| s.undo(cx));
        self.cx.run_until_parked();
    }

    fn redo(&mut self) {
        self.shell.update(self.cx, |s, cx| s.redo(cx));
        self.cx.run_until_parked();
    }

    /// Ein Takt der Controller und Gesten, `later` nach jetzt.
    fn tick(&mut self, later: Duration) {
        self.shell
            .update(self.cx, |s, cx| s.midi_tick(Instant::now() + later, cx));
        self.cx.run_until_parked();
    }

    /// Der letzte Wert, den die Engine für die Schwelle bekam.
    fn engine_value(&self) -> f32 {
        self.probe
            .insert_params()
            .iter()
            .rev()
            .find(|p| p.0 == self.track && p.3 == THRESHOLD)
            .expect("Wert an die Engine")
            .4
    }

    fn engine_master(&self) -> f32 {
        self.probe
            .sent()
            .iter()
            .rev()
            .find_map(|cmd| match *cmd {
                Command::SetParam { param, value } if param == MASTER_VOLUME => Some(value),
                _ => None,
            })
            .expect("Master an die Engine")
    }

    fn at(&mut self, target: ControlTarget) -> Point<Pixels> {
        let selector = Box::leak(format!("Shell:{target:?}").into_boxed_str());
        self.cx.debug_bounds(selector).expect(selector).center()
    }

    fn knob(&mut self) -> Point<Pixels> {
        let (key, kind, index) = (self.key, COMP, THRESHOLD);
        self.at(ControlTarget::Effect { key, kind, index })
    }

    fn press(&mut self, at: Point<Pixels>) {
        self.cx
            .simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
        self.cx.run_until_parked();
    }

    fn drag(&mut self, to: Point<Pixels>) {
        self.cx
            .simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
        self.cx.run_until_parked();
    }

    fn release(&mut self, at: Point<Pixels>) {
        self.cx
            .simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
        self.cx.run_until_parked();
    }

    fn set(&mut self, key: Key, value: f32) {
        self.shell.update(self.cx, |s, cx| {
            s.set_effect_param(key, COMP, THRESHOLD, value, cx);
            cx.notify();
        });
        self.cx.run_until_parked();
    }
}

#[gpui::test]
fn a_drag_is_one_step_and_undo_reaches_engine_and_window(cx: &mut TestAppContext) {
    let mut s = setup(cx);
    let key = s.key;
    s.insert_comp();
    let start = s.value(key);
    let at = s.knob();
    s.press(at);
    s.drag(at - point(px(0.0), px(20.0)));
    // Eine Pause mit gedrückter Taste beendet den Zug nicht.
    s.tick(Duration::from_secs(2));
    s.drag(at - point(px(0.0), px(50.0)));
    s.release(at - point(px(0.0), px(50.0)));
    let turned = s.value(key);
    assert!(turned > start);
    let labels = s.labels();
    assert_eq!(labels.len(), 2, "{labels:?}");
    assert!(labels[1].contains("Schwelle"), "{labels:?}");

    s.undo();
    assert_eq!(s.value(key), start);
    assert_eq!(s.engine_value(), start);
    s.redo();
    assert_eq!(s.value(key), turned);
    assert_eq!(s.engine_value(), turned);

    // Einsetzen, Drehen, Undo, Undo: erst der Wert, dann der Effekt.
    s.undo();
    let track = s.track;
    let filled = |s: &mut Setup| {
        s.shell.read_with(s.cx, |shell, cx| {
            let project = shell.song_page.read(cx).project();
            project
                .track(track)
                .is_some_and(|t| t.inserts[0] != Slot::Empty)
        })
    };
    assert!(filled(&mut s), "erstes Undo lässt den Effekt stehen");
    s.undo();
    assert!(!filled(&mut s));
    s.redo();
    s.redo();
    assert_eq!(s.value(key), turned);
}

/// Wie ein Knoten des EQ: ein Zug führt zwei Werte.
#[gpui::test]
fn a_drag_that_moves_two_values_is_one_step(cx: &mut TestAppContext) {
    let mut s = setup(cx);
    let key = s.key;
    s.insert_comp();
    let start = s.value(key);
    let at = s.knob();
    s.press(at);
    s.shell.update(s.cx, |shell, cx| {
        shell.set_inspector_param(key, COMP, THRESHOLD, -30.0, cx);
        shell.set_inspector_param(key, COMP, 1, 8.0, cx);
        shell.set_inspector_param(key, COMP, THRESHOLD, -36.0, cx);
    });
    s.release(at);
    assert_eq!(s.labels().len(), 2, "{:?}", s.labels());
    s.undo();
    assert_eq!(s.value(key), start);
}

#[gpui::test]
fn two_drags_are_two_steps(cx: &mut TestAppContext) {
    let mut s = setup(cx);
    s.insert_comp();
    for _ in 0..2 {
        let at = s.knob();
        s.press(at);
        s.drag(at - point(px(0.0), px(20.0)));
        s.release(at - point(px(0.0), px(20.0)));
    }
    assert_eq!(s.labels().len(), 3);
}

#[gpui::test]
fn wheel_like_moves_are_merged_until_they_rest(cx: &mut TestAppContext) {
    let mut s = setup(cx);
    let key = s.key;
    s.insert_comp();
    let start = s.value(key);
    s.set(key, -20.0);
    s.set(key, -22.0);
    s.tick(Duration::from_secs(1));
    s.set(key, -30.0);
    s.tick(Duration::from_secs(1));
    assert_eq!(s.labels().len(), 3);
    s.undo();
    assert_eq!(s.value(key), -22.0);
    s.undo();
    assert_eq!(s.value(key), start);
}

#[gpui::test]
fn undo_follows_a_moved_effect_with_a_closed_window(cx: &mut TestAppContext) {
    let mut s = setup(cx);
    let (key, track) = (s.key, s.track);
    s.insert_comp();
    let start = s.value(key);
    s.set(key, -30.0);
    let owner = crate::fxdrop::FxOwner::Track(track);
    s.shell.update_in(s.cx, |shell, window, cx| {
        shell.apply_mixer(
            &MixerEvent::MoveInsert {
                owner,
                from: 0,
                to: 3,
            },
            cx,
        );
        let fallback = shell.focus_handle().clone();
        for key in shell.effects.keys().to_vec() {
            shell.effects.close(key, &fallback, window, cx);
        }
        cx.notify();
    });
    s.cx.run_until_parked();
    let moved = (InsertOwner::Track(track), 3);
    assert_eq!(s.value(moved), -30.0);
    s.undo();
    s.undo();
    assert_eq!(s.value(key), start);
    assert_eq!(s.engine_value(), start);
}

#[gpui::test]
fn reset_is_one_step(cx: &mut TestAppContext) {
    let mut s = setup(cx);
    let key = s.key;
    s.insert_comp();
    let start = s.value(key);
    s.set(key, -30.0);
    s.tick(Duration::from_secs(1));
    s.shell
        .update(s.cx, |shell, cx| shell.reset_effect_params(key, cx));
    s.cx.run_until_parked();
    assert_eq!(s.value(key), start);
    assert_eq!(s.labels().len(), 3);
    s.undo();
    assert_eq!(s.value(key), -30.0);
    assert_eq!(s.engine_value(), -30.0);
    s.redo();
    assert_eq!(s.value(key), start);
}

#[gpui::test]
fn the_master_fader_is_one_step_per_drag(cx: &mut TestAppContext) {
    let mut s = setup(cx);
    let master = |s: &mut Setup| s.shell.read_with(s.cx, |shell, _| shell.chrome.master_db);
    let start = master(&mut s);
    let at = s.at(ControlTarget::MasterVolume);
    s.press(at - point(px(10.0), px(0.0)));
    s.drag(at - point(px(20.0), px(0.0)));
    s.drag(at - point(px(30.0), px(0.0)));
    s.release(at - point(px(30.0), px(0.0)));
    let turned = master(&mut s);
    assert_ne!(turned, start);
    let gain = s.engine_master();
    assert_eq!(s.labels().len(), 1);
    s.undo();
    assert_eq!(master(&mut s), start);
    assert_eq!(s.engine_master(), 1.0);
    s.redo();
    assert_eq!(master(&mut s), turned);
    assert_eq!(s.engine_master(), gain);
}

#[gpui::test]
fn a_preset_and_a_knob_are_separate_steps(cx: &mut TestAppContext) {
    let mut s = setup(cx);
    let key = s.key;
    s.insert_comp();
    let start = s.value(key);
    s.set(key, -30.0);
    s.shell.update(s.cx, |shell, cx| {
        shell.set_tune_params(key, COMP, &[(THRESHOLD, -12.0)], "Preset", cx);
    });
    s.cx.run_until_parked();
    s.undo();
    assert_eq!(s.value(key), -30.0);
    s.undo();
    assert_eq!(s.value(key), start);
}

#[gpui::test]
fn a_recorded_drag_is_one_step_with_its_automation(cx: &mut TestAppContext) {
    let mut s = setup(cx);
    let (key, track) = (s.key, s.track);
    s.insert_comp();
    let target = AutoTarget::Insert {
        track,
        slot: 0,
        param: ParamId(0),
    };
    s.shell.update(s.cx, |shell, cx| {
        shell.song_page.update(cx, |page, cx| {
            page.edit_project(cx, |p| {
                let add = add_lane_edit(p, LaneOwner::Track(track), target).expect("Lane");
                add.apply_project(p);
                p.track_mut(track).expect("Spur").lanes[0].mode = AutoMode::Touch;
            });
        });
        shell.state.transport.playing = true;
        cx.notify();
    });
    s.cx.run_until_parked();
    let points = |s: &mut Setup| {
        s.shell.read_with(s.cx, |shell, cx| {
            let project = shell.song_page.read(cx).project();
            project.track(track).expect("Spur").lanes[0].points.len()
        })
    };
    let start = s.value(key);
    let at = s.knob();
    s.press(at);
    s.drag(at - point(px(0.0), px(20.0)));
    // Die Wiedergabe läuft weiter, sonst hat die Strecke keine Länge.
    s.shell.update(s.cx, |shell, cx| {
        shell
            .song_page
            .update(cx, |page, cx| page.set_playhead(Tick(1920), cx));
    });
    s.drag(at - point(px(0.0), px(40.0)));
    s.release(at - point(px(0.0), px(40.0)));
    s.tick(Duration::from_secs(1));
    assert!(points(&mut s) > 0, "Automation geschrieben");
    assert_eq!(s.labels().len(), 2, "{:?}", s.labels());
    s.undo();
    assert_eq!(points(&mut s), 0);
    assert_eq!(s.value(key), start);
}

#[gpui::test]
fn a_plugin_parameter_is_one_step(cx: &mut TestAppContext) {
    let mut s = setup(cx);
    let track = s.track;
    let plugin = std::rc::Rc::new(crate::shell::project::tests::OnePlugin::default());
    s.shell.update(s.cx, |shell, cx| {
        shell.set_plugin_instances(plugin.clone());
        shell.song_page.update(cx, |page, cx| {
            page.edit_project(cx, |p| {
                p.track_mut(track).expect("Spur").inserts[0] = Slot::Plugin {
                    name: "Hall".to_owned(),
                    bypass: false,
                    external: Some(rustdaw_model::PluginRef {
                        id: "a.b".to_owned(),
                        path: "/x.vst3".into(),
                        instance: 5,
                        instrument: false,
                        cables: Default::default(),
                    }),
                    sidechain: None,
                };
            });
        });
        shell.set_plugin_param(5, 700, -2.0, cx);
        shell.set_plugin_param(5, 700, -4.0, cx);
    });
    s.cx.run_until_parked();
    s.tick(Duration::from_secs(1));
    assert_eq!(s.labels().len(), 1);
    s.undo();
    assert_eq!(plugin.0.borrow().last(), Some(&(700, 5.0)));
    s.redo();
    assert_eq!(plugin.0.borrow().last(), Some(&(700, -4.0)));
}

#[gpui::test]
fn a_recording_without_a_stroke_still_leaves_a_step(cx: &mut TestAppContext) {
    let mut s = setup(cx);
    let key = s.key;
    s.insert_comp();
    let start = s.value(key);
    s.shell.update(s.cx, |shell, cx| {
        shell.state.transport.playing = true;
        shell.state.values.ride(
            AutoTarget::MasterVolume,
            crate::param_undo::ValueChange {
                target: ControlTarget::Effect {
                    key,
                    kind: COMP,
                    index: THRESHOLD,
                },
                from: f64::from(start),
                to: -30.0,
            },
            crate::param_undo::Names {
                param: "Schwelle".to_owned(),
                window: "Comp".to_owned(),
            },
        );
        shell.settle_values(cx);
    });
    s.cx.run_until_parked();
    assert_eq!(s.labels().len(), 2);
}
