//! Großer Mixer: feste Master Spalte, hohe Kanalzüge und was früher nur im Inspektor stand.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{Bounds, Modifiers, MouseButton, Pixels, TestAppContext, VisualTestContext, px, size};
use rustdaw_model::{Slot, Track, TrackKind};

use super::*;
use crate::link::RecordingLink;
use crate::master_loudness::{LoudnessView, MasterLoudness};
use crate::mock::demo_rows;
use crate::popup::send::SendPopupEvent;

struct Setup<'a> {
    shell: Entity<Shell>,
    link: RecordingLink,
    /// Die erste Spur (Audio), sie sendet an [`Setup::bus`].
    a: TrackId,
    bus: TrackId,
    cx: &'a mut VisualTestContext,
}

/// Demo Projekt mit `inserts` Effekten auf der ersten Spur, einem Bus und einem Send dorthin,
/// der Mixer im Vollbild offen.
fn open(cx: &mut TestAppContext, inserts: usize) -> Setup<'_> {
    let link = RecordingLink::new();
    let boxed = Box::new(link.clone());
    let (shell, cx) = cx.add_window_view(|_, cx| Shell::new(boxed, demo_rows(), cx));
    cx.simulate_resize(size(px(1600.0), px(1000.0)));
    let (a, bus) = shell.update(cx, |shell, cx| {
        let ids = shell.song_page.update(cx, |page, cx| {
            page.edit_project(cx, |project| {
                *project = crate::song::demo::demo_project();
                let bus = project.next_track_id();
                let colour = project.tracks[0].color;
                project
                    .tracks
                    .push(Track::new(bus, "Hall", colour, TrackKind::Bus));
                project.master_inserts.fill(Slot::Empty);
                for track in &mut project.tracks {
                    track.inserts.fill(Slot::Empty);
                }
                let first = &mut project.tracks[0];
                first.kind = TrackKind::Audio;
                for slot in first.inserts.iter_mut().take(inserts) {
                    *slot = Slot::built_in("EQ");
                }
                first.sends[0].target = Some(bus);
                (first.id, bus)
            })
        });
        shell
            .song_page
            .update(cx, |page, cx| page.select_track(Some(ids.0), cx));
        shell.toggle_full_mixer(cx);
        ids
    });
    cx.run_until_parked();
    Setup {
        shell,
        link,
        a,
        bus,
        cx,
    }
}

impl Setup<'_> {
    fn find(&mut self, id: impl Into<String>) -> Option<Bounds<Pixels>> {
        let id: &'static str = Box::leak(id.into().into_boxed_str());
        self.cx.debug_bounds(id)
    }

    fn get(&mut self, id: impl Into<String>) -> Bounds<Pixels> {
        let id = id.into();
        self.find(id.clone())
            .unwrap_or_else(|| panic!("{id} fehlt"))
    }

    fn click(&mut self, id: impl Into<String>) {
        let at = self.get(id).center();
        self.cx.simulate_click(at, Modifiers::default());
        self.cx.run_until_parked();
    }

    fn resize(&mut self, w: f32, h: f32) {
        self.cx.simulate_resize(size(px(w), px(h)));
        self.cx.run_until_parked();
    }

    /// Klappt die Plugin Reihe auf oder zu.
    fn row_open(&mut self, open: bool) {
        let is = self
            .shell
            .read_with(self.cx, |s, cx| s.full_mixer.read(cx).chain_open());
        if is != open {
            self.click("chain-toggle");
        }
    }

    /// Ein Takt der Oberfläche für Spektrum und Stereobild.
    fn tick(&mut self) {
        self.shell
            .update(self.cx, |shell, cx| shell.sync_spectrum(0.016, cx));
        self.cx.run_until_parked();
    }

    fn project(&mut self) -> Project {
        self.shell
            .read_with(self.cx, |s, cx| s.song_page.read(cx).project().clone())
    }

    /// Belegte Zeilen der Insert Liste der ersten Spur, samt "+".
    fn insert_rows_shown(&mut self) -> usize {
        let a = self.a;
        (0..10)
            .filter(|slot| self.find(format!("fm-ins-{}-{slot}", a.0)).is_some())
            .count()
    }
}

#[gpui::test]
fn strips_row_and_master_share_the_height_at_1280(cx: &mut TestAppContext) {
    let mut t = open(cx, 10);
    let a = t.a;
    let mut faders = Vec::new();
    for h in [720.0, 1000.0, 1400.0] {
        for row in [true, false] {
            t.resize(1280.0, h);
            t.row_open(row);
            let case = format!("{h} px, Reihe offen: {row}");
            let lower = t.get("full-mixer-lower");
            assert!(lower.bottom() <= px(h + 0.5), "{case}: unten abgeschnitten");
            let strip = t.get(format!("full-mixer-strip-{}", a.0));
            assert!(strip.bottom() <= lower.top() + px(0.5), "{case}: überlappt");
            assert!(
                lower.top() - strip.bottom() <= px(24.0),
                "{case}: Platz bleibt frei, {:?}",
                lower.top() - strip.bottom()
            );
            let fader = t.get(format!("full-mixer-fader-{}", a.0));
            assert!(fader.bottom() <= lower.top(), "{case}: Fader verdeckt");
            if !row {
                faders.push(fader.size.height);
            }
            // Mindestens drei Zeilen der Inserts, bei Kürzung zählt "+n" mit.
            let mut rows = t.insert_rows_shown();
            rows += usize::from(t.find(format!("fm-ins-more-{}", a.0)).is_some());
            assert!(rows >= 3, "{case}: nur {rows} Zeilen");
            let master = t.get("full-mixer-master");
            assert!(
                lower.right() <= master.left() + px(0.5),
                "{case}: unter Master"
            );
            assert!(master.right() <= px(1280.5), "{case}");
            assert!(master.bottom() <= px(h + 0.5), "{case}");
            for id in ["full-mixer-fader-master", "fm-master-export"] {
                assert!(t.get(id).bottom() <= px(h + 0.5), "{case}: {id}");
            }
            let head = t.get("chain-header");
            assert!(head.bottom() <= lower.bottom() + px(0.5), "{case}");
            if row {
                let card = t.get("chain-card-0");
                assert!(card.bottom() <= lower.bottom() + px(0.5), "{case}: Karte");
                let knob = t.get("chain-knob-0-2");
                assert!(knob.top() >= card.top(), "{case}: {knob:?} {card:?}");
                assert!(knob.bottom() <= card.bottom(), "{case}: {knob:?} {card:?}");
            }
        }
    }
    assert!(faders[2] > faders[1], "Fader wächst mit: {faders:?}");
}

#[gpui::test]
fn at_720_px_three_effects_stay_visible_under_the_open_row(cx: &mut TestAppContext) {
    let mut t = open(cx, 3);
    let a = t.a;
    t.resize(1280.0, 720.0);
    let lower = t.get("full-mixer-lower");
    for slot in 0..3 {
        let row = t.get(format!("fm-ins-{}-{slot}", a.0));
        assert!(row.bottom() <= lower.top(), "Platz {slot}");
    }
}

#[gpui::test]
fn ten_slots_show_when_there_is_room_and_plus_n_when_not(cx: &mut TestAppContext) {
    let mut t = open(cx, 10);
    let a = t.a;
    // Ohne Plugin Reihe ist bei 1000 px Platz für alle.
    t.row_open(false);
    assert_eq!(t.insert_rows_shown(), 10);
    assert!(t.find(format!("fm-ins-more-{}", a.0)).is_none());
    t.row_open(true);
    t.resize(1600.0, 720.0);
    let shown = t.insert_rows_shown();
    assert!((1..10).contains(&shown), "{shown}");
    assert!(t.find(format!("fm-ins-more-{}", a.0)).is_some());
    // Die Sends behalten ihren Platz, auch wenn die Inserts gekürzt sind.
    assert!(t.find(format!("fm-send-{}-0", a.0)).is_some());
}

#[derive(Default)]
struct Counting(Cell<u32>);

impl MasterLoudness for Counting {
    fn read(&self) -> LoudnessView {
        LoudnessView::NONE
    }

    fn reset(&self) {
        self.0.set(self.0.get() + 1);
    }
}

#[gpui::test]
fn the_master_column_is_complete_and_usable(cx: &mut TestAppContext) {
    let mut t = open(cx, 2);
    let port = Rc::new(Counting::default());
    let shared = port.clone();
    t.shell
        .update(t.cx, |shell, cx| shell.set_master_loudness(shared, cx));
    for (w, h) in [(1600.0, 1000.0), (1280.0, 720.0), (1600.0, 1400.0)] {
        t.resize(w, h);
        let panel = t.get("full-mixer-master");
        assert_eq!(panel.size.width, px(300.0));
        assert!(panel.right() <= px(w + 0.5));
        for id in [
            "fm-master-device",
            "fm-master-lufs",
            "fm-master-short",
            "fm-master-peak",
            "full-mixer-fader-master",
            "fm-master-db",
            "fm-master-plugins",
            "fm-ins-master-0",
            "fm-master-spectrum",
            "fm-master-stereo",
            "fm-master-mono",
            "fm-master-dim",
            "fm-master-export",
        ] {
            let b = t.get(id);
            assert!(
                b.left() >= panel.left() && b.right() <= panel.right() + px(0.5),
                "{id} neben der Spalte bei {w}x{h}"
            );
            assert!(b.bottom() <= px(h + 0.5), "{id} unten raus bei {w}x{h}");
        }
        assert!(t.find("fm-ins-master-9").is_some(), "alle zehn Plätze");
    }
    t.click("fm-master-peak");
    t.click("fm-master-lufs");
    assert_eq!(port.0.get(), 2, "Klick setzt zurück");
    let rail = t.get("full-mixer-fader-master");
    let top = gpui::point(rail.center().x, rail.top());
    t.cx.simulate_click(top, Modifiers::default());
    t.cx.run_until_parked();
    t.shell
        .read_with(t.cx, |s, _| assert!(s.chrome.master_db > 5.0));
    t.click("fm-master-export");
    t.shell
        .read_with(t.cx, |s, _| assert!(s.is_exporting(), "Export Fenster"));
}

#[gpui::test]
fn the_master_spectrum_runs_without_a_plugin_and_only_while_the_column_shows(
    cx: &mut TestAppContext,
) {
    let mut t = open(cx, 0);
    t.tick();
    assert!(t.link.master_spectrum_on());
    assert!(
        t.find("fm-master-curve").is_some(),
        "Kurve ohne Master Effekt"
    );
    // Die Sonde eines Insert Platzes gehört weiter allein dem EQ Fenster.
    t.shell.update(t.cx, |shell, cx| {
        shell.song_page.update(cx, |page, cx| {
            page.edit_project(cx, |p| p.master_inserts[2] = Slot::built_in("EQ"));
        });
    });
    t.tick();
    assert_eq!(t.link.analyzers().last(), None);
    t.shell.update(t.cx, |shell, cx| shell.close_full_mixer(cx));
    t.tick();
    assert!(!t.link.master_spectrum_on());
}

#[gpui::test]
fn the_stereo_image_marks_the_correlation(cx: &mut TestAppContext) {
    let mut t = open(cx, 0);
    let mark = |t: &mut Setup<'_>, value| {
        t.link.set_correlation(value);
        t.tick();
        t.cx.run_until_parked();
        t.find("fm-master-stereo-mark").map(|b| b.center().x)
    };
    assert_eq!(mark(&mut t, None), None, "Stille zeigt keine Marke");
    let middle = mark(&mut t, Some(0.0)).expect("Marke");
    let bar = t.get("fm-master-stereo");
    assert!((middle - bar.center().x).abs() < px(1.0));
    assert!(mark(&mut t, Some(1.0)).unwrap() > bar.right() - px(12.0));
    assert!(mark(&mut t, Some(-1.0)).unwrap() < bar.left() + px(12.0));
}

#[gpui::test]
fn mono_and_dim_switch_the_listening_without_touching_the_project(cx: &mut TestAppContext) {
    let mut t = open(cx, 0);
    let before = t.project();
    let undo = |t: &mut Setup<'_>| {
        t.shell
            .read_with(t.cx, |s, _| s.state.history().undo_label())
    };
    let history = undo(&mut t);
    assert!(!t.link.listens().iter().any(|&l| l != (false, false)));
    assert!(t.find("listen-mono").is_none() && t.find("listen-dim").is_none());
    t.click("fm-master-mono");
    assert_eq!(t.link.listens().last(), Some(&(true, false)));
    assert!(t.find("fm-master-mono-on").is_some(), "sichtbar an");
    t.click("fm-master-dim");
    assert_eq!(t.link.listens().last(), Some(&(true, true)));
    assert!(t.find("fm-master-dim-on").is_some());
    t.click("fm-master-mono");
    assert_eq!(t.link.listens().last(), Some(&(false, true)));
    assert!(t.find("fm-master-mono-on").is_none());
    assert_eq!(t.project(), before);
    assert_eq!(undo(&mut t), history, "kein Undo Schritt");
}

#[gpui::test]
fn an_active_listen_stage_shows_with_the_mixer_closed_and_a_click_ends_it(cx: &mut TestAppContext) {
    let mut t = open(cx, 0);
    t.click("fm-master-mono");
    t.click("fm-master-dim");
    t.shell.update(t.cx, |shell, cx| shell.close_full_mixer(cx));
    t.cx.run_until_parked();
    t.resize(1280.0, 720.0);
    for id in ["listen-mono", "listen-dim"] {
        assert!(t.get(id).right() <= px(1280.0), "{id}");
    }
    t.click("listen-mono");
    assert_eq!(t.link.listens().last(), Some(&(false, true)));
    assert!(t.find("listen-mono").is_none());
    t.click("listen-dim");
    assert_eq!(t.link.listens().last(), Some(&(false, false)));
    assert!(t.find("listen-dim").is_none());
}

#[gpui::test]
fn input_and_output_are_fields_of_the_strip(cx: &mut TestAppContext) {
    let mut t = open(cx, 1);
    let (a, bus) = (t.a, t.bus);
    assert!(t.find("inspector-input").is_none(), "kein Inspektor mehr");
    t.click(format!("full-mixer-input-{}", a.0));
    assert!(t.find("input-menu").is_some());
    t.cx.simulate_keystrokes("escape");
    t.cx.run_until_parked();
    assert!(t.find(format!("full-mixer-input-{}", bus.0)).is_none());
    t.click(format!("full-mixer-output-{}", a.0));
    assert!(t.find("full-mixer-menu-0").is_some());
}

#[gpui::test]
fn a_send_opens_its_panel_with_pan_and_pre_post(cx: &mut TestAppContext) {
    let mut t = open(cx, 1);
    let a = t.a;
    let other = t.shell.update(t.cx, |shell, cx| {
        let id = shell.song_page.update(cx, |page, cx| {
            page.edit_project(cx, |project| {
                let id = project.next_track_id();
                let colour = project.tracks[0].color;
                project
                    .tracks
                    .push(Track::new(id, "Echo", colour, TrackKind::Bus));
                id
            })
        });
        cx.notify();
        id
    });
    t.cx.run_until_parked();
    t.click(format!("fm-send-ring-{}-0", a.0));
    assert!(t.project().track(a).unwrap().sends[0].mute, "Stumm am Zug");
    assert!(t.find("fm-send-panel").is_none(), "der Ring öffnet nichts");
    t.click(format!("fm-send-{}-0", a.0));
    assert!(t.find("fm-send-panel").is_some());
    let popup = t.shell.read_with(t.cx, |s, cx| {
        s.full_mixer.read(cx).send_popup().expect("Send Fenster")
    });
    let mut send = t.project().track(a).unwrap().sends[0];
    send.pan = -0.5;
    send.pre_fader = !send.pre_fader;
    send.mute = false;
    send.level_db = -9.0;
    assert_ne!(send.target, Some(other));
    send.target = Some(other);
    popup.update(t.cx, |_, cx| cx.emit(SendPopupEvent::Changed(send)));
    t.cx.run_until_parked();
    assert_eq!(t.project().track(a).unwrap().sends[0], send);
    t.cx.simulate_keystrokes("escape");
    t.cx.run_until_parked();
    assert!(t.find("fm-send-panel").is_none());
    t.shell.read_with(t.cx, |s, _| {
        assert!(s.full_mixer_open, "Escape nur das Fenster")
    });
}

#[gpui::test]
fn the_strip_menu_reaches_the_track_settings(cx: &mut TestAppContext) {
    let mut t = open(cx, 1);
    let a = t.a;
    let strip = t.get(format!("full-mixer-strip-{}", a.0));
    let head = gpui::point(strip.center().x, strip.top() + px(8.0));
    t.cx.simulate_mouse_down(head, MouseButton::Right, Modifiers::default());
    t.cx.simulate_mouse_up(head, MouseButton::Right, Modifiers::default());
    t.cx.run_until_parked();
    // Umbenennen, Farbe, Spur Einstellungen, Duplizieren, Löschen.
    assert!(t.find("full-mixer-strip-menu-4").is_some());
    t.click("full-mixer-strip-menu-2");
    t.shell
        .read_with(t.cx, |s, _| assert!(s.track_settings.is_open(a)));
}

#[gpui::test]
fn many_tracks_scroll_and_nothing_overlaps_at_1280(cx: &mut TestAppContext) {
    let mut t = open(cx, 10);
    t.shell.update(t.cx, |shell, cx| {
        shell.song_page.update(cx, |page, cx| {
            page.edit_project(cx, |project| {
                for i in 0..30 {
                    let id = project.next_track_id();
                    let colour = project.tracks[0].color;
                    project.tracks.push(Track::new(
                        id,
                        format!("Spur {i}"),
                        colour,
                        TrackKind::Audio,
                    ));
                }
            });
        });
        cx.notify();
    });
    t.resize(1280.0, 800.0);
    let strips = t.get("full-mixer-strips");
    let master = t.get("full-mixer-master");
    assert!(strips.right() <= master.left() + px(0.5), "überlappt");
    assert!(master.right() <= px(1280.5));
    let last = t.project().tracks.iter().map(|t| t.id.0).max().unwrap();
    let far = t.get(format!("full-mixer-strip-{last}"));
    assert!(
        far.left() > strips.right(),
        "erst nach dem Scrollen zu sehen"
    );
}
