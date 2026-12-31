//! Die Anordnung im Einstellungsfenster.

use std::path::Path;

use gpui::{
    Entity, Focusable, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, Point, ScrollDelta,
    ScrollEvent, TestAppContext, VisualTestContext, size,
};

use super::*;
use crate::layout_tests::{SMALLEST, assert_apart, assert_inside, bounds, window};
use crate::plugin_settings::{
    BlockedEntry, EntryFormat, EntryKind, NoPlugins, PluginEntry, ScanReport,
};
use crate::prefs::MemoryPreferences;
use crate::theme::{Accent, ThemeMode};

const SECTIONS: [&str; 5] = ["Allgemein", "Bearbeiten", "Browser", "Plugins", "Audio"];

const LABELS: [&str; 7] = [
    "Theme",
    "Akzentfarbe",
    "Insert Plätze in der Spurliste",
    "Send Plätze in der Spurliste",
    "BPM automatisch erkennen?",
    "Audio Logger (Master, im Speicher)",
    "Standard-Raster",
];

fn long(name: &str) -> PathBuf {
    PathBuf::from(format!("/home/{}/{name}", "sehr-langer-ordner/".repeat(12)))
}

/// Plugins mit langen Namen, Pfaden und Gründen.
struct LongPlugins;

impl PluginPort for LongPlugins {
    fn default_dirs(&self) -> Vec<PathBuf> {
        vec![long("standard")]
    }

    fn plugins(&self) -> Vec<PluginEntry> {
        vec![PluginEntry {
            id: "a".into(),
            name: "Ein Plugin mit sehr langem Namen ".repeat(5),
            vendor: "Ein Hersteller mit langem Namen".into(),
            kind: EntryKind::Instrument,
            format: EntryFormat::Clap,
            path: long("plugin.clap"),
        }]
    }

    fn blocked(&self) -> Vec<BlockedEntry> {
        vec![BlockedEntry {
            path: long("gesperrt.clap"),
            reason: "Absturz beim Laden, die Datei antwortet nicht. ".repeat(5),
        }]
    }

    fn unblock(&self, _: &Path) -> bool {
        false
    }

    fn start_scan(&self, _: &[PathBuf]) {}

    fn poll(&self) -> Option<ScanReport> {
        None
    }
}

fn open(
    full: bool,
    (w, h): (f32, f32),
    cx: &mut TestAppContext,
) -> (Entity<SettingsWindow>, &mut VisualTestContext) {
    let prefs = MemoryPreferences::default();
    let plugins: Rc<dyn PluginPort> = if full {
        prefs.set_favorites(&[long("eins"), long("zwei")]);
        prefs.set_plugin_dirs(&[long("eigene")]);
        Rc::new(LongPlugins)
    } else {
        Rc::new(NoPlugins)
    };
    let prefs = Rc::new(prefs);
    let (view, cx) =
        cx.add_window_view(|_, cx| SettingsWindow::new(prefs, plugins, Theme::dark(), cx));
    cx.simulate_resize(size(px(w), px(h)));
    cx.run_until_parked();
    (view, cx)
}

/// Alle Beschriftungen und Bedienelemente des Inhalts.
fn content(full: bool) -> Vec<String> {
    let mut ids: Vec<String> = SECTIONS.map(|s| format!("settings-section-{s}")).into();
    for label in LABELS {
        ids.push(format!("settings-label-{label}"));
    }
    for (name, count) in [
        ("theme", 2),
        ("accent", 2),
        ("insert-slots", 2),
        ("send-slots", 2),
        ("answer", bpm_answer_choices().len()),
        ("grid", grid_choices().len()),
        ("audio-log", AUDIO_LOG_CHOICES.len()),
    ] {
        ids.extend((0..count).map(|ix| format!("settings-{name}-{ix}")));
    }
    for id in [
        "auto-bpm",
        "warp-import",
        "snap-on",
        "audio",
        "plugin-dir-add",
        "plugin-rescan",
    ] {
        ids.push(format!("settings-{id}"));
    }
    if full {
        for name in ["standard", "eigene", "eins", "zwei"] {
            ids.push(format!("settings-path-{}", long(name).display()));
        }
        for id in [
            "fav-remove-0",
            "fav-remove-1",
            "plugin-dir-remove-0",
            "plugin-unblock-0",
        ] {
            ids.push(format!("settings-{id}"));
        }
    }
    ids
}

#[gpui::test]
fn no_rows_overlap(cx: &mut TestAppContext) {
    for full in [false, true] {
        for size in [(1280.0, 800.0), SMALLEST] {
            let (_, cx) = open(full, size, cx);
            assert_apart(cx, &content(full));
            // Quer passt alles in den Inhalt, nach unten scrollt er.
            let mut wide = bounds(cx, "settings-content");
            wide.origin.y = px(0.0);
            wide.size.height = px(1.0e5);
            for id in content(full) {
                assert_inside(cx, &id, wide);
            }
        }
    }
}

#[gpui::test]
fn title_and_close_stay_visible_and_the_end_can_be_reached(cx: &mut TestAppContext) {
    // 400 ist kleiner als erlaubt: das Fenster schrumpft trotzdem mit.
    for size in [(1280.0, 800.0), SMALLEST, (1240.0, 400.0)] {
        let (_, cx) = open(true, size, cx);
        let all = window(cx);
        assert_inside(cx, "settings-window", all);
        let panel = bounds(cx, "settings-window");
        let fixed = ["settings-title", "settings-content", "settings-close"];
        for id in fixed {
            assert_inside(cx, id, panel);
        }
        assert_apart(cx, &fixed.map(String::from));
        let view = bounds(cx, "settings-content");
        cx.simulate_event(ScrollEvent {
            position: view.center(),
            delta: ScrollDelta::Pixels(Point::new(px(0.0), px(-1.0e5))),
            ..Default::default()
        });
        cx.run_until_parked();
        assert_inside(cx, "settings-audio", view);
    }
}

const CHECKS: [&str; 3] = [
    "settings-auto-bpm",
    "settings-warp-import",
    "settings-snap-on",
];

#[gpui::test]
fn check_rows_look_like_the_other_rows(cx: &mut TestAppContext) {
    let (_, cx) = open(false, SMALLEST, cx);
    let label = bounds(cx, "settings-label-Theme");
    // Eine Zeile Text in der Schrift eines Knopfs, der ohne Rand so hoch ist wie sie.
    let line = cx.update(|window, _| {
        let style = window.text_style();
        style.line_height_in_pixels(window.rem_size()) * (FONT_CHIP / 16.0)
    });
    for id in CHECKS {
        assert_eq!(
            bounds(cx, &format!("{id}-box")).left(),
            label.left(),
            "{id}"
        );
        let text = bounds(cx, &format!("{id}-label")).size.height;
        assert!(
            (text - line).abs() < px(1.0),
            "{id}: {text:?} statt {line:?}"
        );
    }
}

#[gpui::test]
fn wrapped_buttons_stay_in_their_column(cx: &mut TestAppContext) {
    let (_, cx) = open(false, SMALLEST, cx);
    let column = bounds(cx, "settings-theme-0").left();
    let label = bounds(cx, "settings-label-Theme");
    assert!(column > label.right());
    for (name, count) in [
        ("theme", 2),
        ("answer", bpm_answer_choices().len()),
        ("grid", grid_choices().len()),
        ("audio-log", AUDIO_LOG_CHOICES.len()),
    ] {
        let mut line = None;
        for ix in 0..count {
            let b = bounds(cx, &format!("settings-{name}-{ix}"));
            // Der erste Knopf jeder Zeile steht am Anfang der Spalte.
            if line != Some(b.top()) {
                assert_eq!(b.left(), column, "settings-{name}-{ix}");
                line = Some(b.top());
            }
        }
    }
}

#[gpui::test]
fn long_labels_wrap_before_the_buttons(cx: &mut TestAppContext) {
    let (_, cx) = open(false, SMALLEST, cx);
    for label in LABELS {
        let cell = bounds(cx, &format!("settings-label-{label}"));
        assert_inside(cx, &format!("settings-text-{label}"), cell);
    }
}

fn accent_of(view: &Entity<SettingsWindow>, cx: &mut VisualTestContext) -> Accent {
    view.read_with(cx, |w, _| w.settings.accent)
}

#[gpui::test]
fn a_click_on_a_swatch_picks_the_accent_at_once(cx: &mut TestAppContext) {
    let (view, cx) = open(false, (1280.0, 800.0), cx);
    let at = cx.debug_bounds("settings-accent-1").expect("Grün").center();
    cx.simulate_click(at, Modifiers::default());
    cx.run_until_parked();
    assert_eq!(accent_of(&view, cx), Accent::Green);
    view.read_with(cx, |w, _| {
        assert_eq!(w.theme, Theme::new(ThemeMode::Dark, Accent::Green));
    });
    // Der Modus wechselt, der Akzent bleibt.
    let at = cx.debug_bounds("settings-theme-1").expect("Hell").center();
    cx.simulate_click(at, Modifiers::default());
    cx.run_until_parked();
    view.read_with(cx, |w, _| {
        assert_eq!(w.theme, Theme::new(ThemeMode::Light, Accent::Green));
    });
}

/// Drückt und lässt die Taste los, `on_click` reagiert erst beim Loslassen.
fn press(cx: &mut VisualTestContext, key: &'static str) {
    let keystroke = Keystroke::parse(key).unwrap();
    cx.simulate_event(KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.simulate_event(KeyUpEvent { keystroke });
    cx.run_until_parked();
}

#[gpui::test]
fn the_swatches_are_reachable_with_the_keyboard(cx: &mut TestAppContext) {
    let (view, cx) = open(false, (1280.0, 800.0), cx);
    view.update_in(cx, |w, window, cx| window.focus(&w.focus_handle(cx), cx));
    cx.run_until_parked();
    press(cx, "tab");
    press(cx, "tab");
    press(cx, "enter");
    assert_eq!(accent_of(&view, cx), Accent::Green);
    press(cx, "shift-tab");
    press(cx, "space");
    assert_eq!(accent_of(&view, cx), Accent::Orange);
}
