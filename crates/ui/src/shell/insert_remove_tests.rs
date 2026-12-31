//! Rechtsklick auf einen Insert Platz: er entfernt den Effekt, nie öffnet er das Spurmenü.

use gpui::{Modifiers, MouseButton, TestAppContext, VisualTestContext, point};

use super::*;
use crate::fx_params::FxKind;
use crate::link::RecordingLink;
use crate::mock::demo_rows;

struct Setup<'a> {
    shell: Entity<Shell>,
    track: TrackId,
    cx: &'a mut VisualTestContext,
}

/// Demo Projekt: erste Spur mit EQ und Comp, der Master mit einem EQ, sonst leere Plätze.
fn setup(cx: &mut TestAppContext) -> Setup<'_> {
    cx.update(|cx| {
        cx.bind_keys(crate::global_key_bindings());
        crate::song::track_actions::bind_keys(cx);
    });
    let link = Box::new(RecordingLink::new());
    let (shell, cx) = cx.add_window_view(|_, cx| Shell::new(link, demo_rows(), cx));
    cx.simulate_resize(gpui::size(px(1920.0), px(1000.0)));
    let track = shell.update(cx, |shell, cx| {
        shell.song_page.update(cx, |page, cx| {
            page.edit_project(cx, |project| {
                *project = crate::song::demo::demo_project();
                for track in &mut project.tracks {
                    track.inserts.fill(Slot::Empty);
                }
                project.master_inserts.fill(Slot::Empty);
                project.tracks[0].inserts[0] = Slot::built_in("EQ");
                project.tracks[0].inserts[1] = Slot::built_in("Comp");
                project.master_inserts[0] = Slot::built_in("EQ");
                project.tracks[0].id
            })
        })
    });
    cx.run_until_parked();
    Setup { shell, track, cx }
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
        let id: &'static str = Box::leak(id.to_owned().into_boxed_str());
        self.cx.debug_bounds(id).is_some()
    }

    fn right_click(&mut self, id: &str) {
        let id: &'static str = Box::leak(id.to_owned().into_boxed_str());
        let bounds = self.cx.debug_bounds(id).expect(id);
        // Vom Spurkopf der linke Rand, sonst läge der Klick auf einem Platz der Spalten.
        let at = if id.starts_with("track-row") {
            point(bounds.left() + px(8.0), bounds.center().y)
        } else {
            bounds.center()
        };
        let none = Modifiers::default();
        self.cx.simulate_mouse_down(at, MouseButton::Right, none);
        self.cx.simulate_mouse_up(at, MouseButton::Right, none);
        self.cx.run_until_parked();
    }

    /// Belegung der ersten zwei Plätze der ersten Spur, `None` beim Master.
    fn filled(&mut self, master: bool) -> [bool; 2] {
        let track = self.track;
        self.shell.read_with(self.cx, |s, cx| {
            let project = s.song_page.read(cx).project();
            let slots = if master {
                &project.master_inserts
            } else {
                &project.track(track).expect("Spur").inserts
            };
            [0, 1].map(|i| slots[i] != Slot::Empty)
        })
    }

    fn tracks(&mut self) -> usize {
        self.shell
            .read_with(self.cx, |s, cx| s.song_page.read(cx).project().tracks.len())
    }

    fn status(&mut self) -> Option<String> {
        self.shell.read_with(self.cx, |s, _| {
            s.status.as_ref().map(|(text, _)| text.to_string())
        })
    }

    fn no_menu(&mut self, what: &str) {
        for id in [
            "track-menu",
            "insert-menu-chains",
            "effect-menu-chains",
            "mixer-insert-menu-chains",
            "full-mixer-menu-0",
        ] {
            assert!(!self.sees(id), "{what}: {id}");
        }
    }

    /// Freier Platz tut nichts, belegter Platz verliert nur seinen Effekt, Undo holt ihn zurück.
    fn check(&mut self, what: &str, filled: &str, free: &str, master: bool) {
        let tracks = self.tracks();
        let before = self.filled(master);
        assert!(before[0], "{what}");
        self.right_click(free);
        assert_eq!(self.filled(master), before, "{what}: frei");
        self.no_menu(what);
        self.right_click(filled);
        assert_eq!(self.filled(master), [false, before[1]], "{what}");
        assert_eq!(self.status().as_deref(), Some("EQ entfernt"), "{what}");
        assert_eq!(self.tracks(), tracks, "{what}");
        self.no_menu(what);
        self.act(|s, cx| s.undo(cx));
        assert_eq!(self.filled(master), before, "{what}: Undo");
    }
}

#[gpui::test]
fn the_big_row_removes_the_effect(cx: &mut TestAppContext) {
    let mut t = setup(cx);
    let id = t.track.0;
    t.check(
        "große Zeile",
        &format!("insert-chip-{id}-0"),
        &format!("insert-plus-{id}-3"),
        false,
    );
    t.check(
        "Master groß",
        "master-insert-chip-0",
        "master-insert-plus-1",
        true,
    );
}

/// Die niedrige Master Zeile hat ihre eigenen Chips. Niedrige Spurzeilen zählen nur.
#[gpui::test]
fn the_low_master_row_removes_the_effect(cx: &mut TestAppContext) {
    let mut t = setup(cx);
    t.act(|s, cx| {
        s.song_page
            .update(cx, |page, cx| page.toggle_master_collapsed(cx))
    });
    t.check(
        "Master klein",
        "master-insert-chip-0",
        "master-insert-plus-1",
        true,
    );
}

#[gpui::test]
fn the_sidebar_removes_the_effect(cx: &mut TestAppContext) {
    let mut t = setup(cx);
    let id = t.track;
    t.act(|s, cx| {
        s.song_page.update(cx, |page, cx| {
            page.set_track_view_mode(crate::song::track_view::TrackViewMode::Sidebar, cx)
        })
    });
    let row = t.cx.debug_bounds("track-row-0").expect("Zeile");
    let head = point(row.left() + px(40.0), row.top() + px(8.0));
    t.cx.simulate_click(head, Modifiers::default());
    t.cx.run_until_parked();
    let id = id.0;
    t.check(
        "Seitenleiste",
        &format!("insert-row-{id}-0"),
        &format!("insert-row-{id}-3"),
        false,
    );
}

#[gpui::test]
fn both_mixers_and_the_inspector_remove_the_effect(cx: &mut TestAppContext) {
    let mut t = setup(cx);
    let id = t.track;
    t.act(|s, cx| s.show_bottom_tab(BottomTab::Mixer, cx));
    let key = id.0;
    t.check(
        "Mixer",
        &format!("mixer-insert-{key}-0"),
        &format!("mixer-insert-{key}-3"),
        false,
    );
    t.check(
        "Mixer Master",
        "mixer-insert-master-0",
        "mixer-insert-master-1",
        true,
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
        false,
    );
    t.check(
        "Vollbild Master",
        "fm-ins-master-0",
        "fm-ins-master-1",
        true,
    );
    t.check(
        "Inspektor",
        &format!("insert-row-{key}-0"),
        &format!("insert-row-{key}-3"),
        false,
    );
}

#[gpui::test]
fn the_track_head_still_opens_the_track_menu(cx: &mut TestAppContext) {
    let mut t = setup(cx);
    let id = t.track.0;
    t.right_click(&format!("track-row-{id}"));
    assert!(t.sees("track-menu"));
    assert_eq!(t.filled(false), [true, true]);
}

/// Das Fenster schließt, und Undo bringt den Effekt mit seinen Reglerwerten zurück.
#[gpui::test]
fn undo_brings_the_values_back_and_the_window_closes(cx: &mut TestAppContext) {
    let mut t = setup(cx);
    let key: Key = (InsertOwner::Track(t.track), 0);
    let kind = FxKind::from_name("EQ").expect("EQ");
    let values = |t: &mut Setup| {
        t.shell
            .read_with(t.cx, |s, _| s.effects.values().values(key, kind))
    };
    let fresh = values(&mut t);
    t.act(|s, cx| s.set_effect_param(key, kind, 0, 0.9, cx));
    t.act(|s, _| s.effects.request(key));
    let turned = values(&mut t);
    assert_ne!(turned, fresh);
    let id = t.track.0;
    t.right_click(&format!("insert-chip-{id}-0"));
    assert!(t.shell.read_with(t.cx, |s, _| s.effects.keys().is_empty()));
    t.act(|s, cx| s.undo(cx));
    assert_eq!(t.filled(false), [true, true]);
    assert_eq!(values(&mut t), turned);
}
