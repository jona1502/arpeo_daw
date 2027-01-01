//! Die Anordnung im Einstellungsfenster: eine Spalte Beschriftung, eine Spalte Bedienung.

use std::path::{Path, PathBuf};

use gpui::{
    Entity, Focusable, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, TestAppContext,
    VisualTestContext, size,
};

use super::*;
use crate::layout_tests::{SMALLEST, assert_apart, assert_inside, bounds};
use crate::plugin_settings::{
    BlockedEntry, EntryFormat, EntryKind, NoPlugins, PluginEntry, ScanReport,
};
use crate::prefs::MemoryPreferences;
use crate::settings_tabs::{ENTRIES, Tab};
use crate::theme::{Accent, ThemeMode};
use crate::update::Mode;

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
    tab: Tab,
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
    let (view, cx) = cx.add_window_view(|_, cx| {
        SettingsWindow::new(prefs, plugins, Theme::dark(), cx)
            .with_updates(Some(UpdateInfo {
                mode: Mode::Active,
                version: "0.1.1".into(),
            }))
            .with_tab(tab)
    });
    cx.simulate_resize(size(px(w), px(h)));
    cx.run_until_parked();
    (view, cx)
}

/// Die Tabs, deren Zeilen das Fenster selbst zeichnet.
const OWN: [Tab; 5] = [
    Tab::General,
    Tab::Appearance,
    Tab::Editing,
    Tab::Recording,
    Tab::Plugins,
];

fn rows(tab: Tab) -> Vec<String> {
    ENTRIES
        .iter()
        .filter(|e| e.tab == tab)
        .map(|e| format!("settings-row-{}", e.id))
        .collect()
}

#[gpui::test]
fn rows_never_overlap_and_stay_inside_the_content(cx: &mut TestAppContext) {
    for full in [false, true] {
        for size in [(1280.0, 720.0), SMALLEST] {
            for tab in OWN {
                let (_, cx) = open(full, tab, size, cx);
                let ids = rows(tab);
                assert_apart(cx, &ids);
                // Quer passt alles in den Inhalt, nach unten scrollt er.
                let mut wide = bounds(cx, "settings-content");
                wide.origin.y = px(0.0);
                wide.size.height = px(1.0e5);
                for id in ids {
                    assert_inside(cx, &id, wide);
                }
            }
        }
    }
}

#[gpui::test]
fn labels_share_one_column_and_controls_another(cx: &mut TestAppContext) {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let checks: [(Tab, &[(&str, &str)]); 3] = [
        (
            Tab::Appearance,
            &[
                ("appearance-theme", "settings-theme-0"),
                ("appearance-accent", "settings-accent-0"),
                ("appearance-inserts", "settings-insert-slots-0"),
            ],
        ),
        (
            Tab::Editing,
            &[
                ("editing-grid", "settings-grid-0"),
                ("editing-snap", "settings-snap-on"),
                ("editing-bpm-answer", "settings-answer-0"),
            ],
        ),
        (
            Tab::Recording,
            &[
                ("recording-count-in", "settings-count-in-0"),
                ("recording-count-in-play", "settings-count-in-play"),
            ],
        ),
    ];
    let mut label_x = None;
    let mut control_x = None;
    for (tab, pairs) in checks {
        let (_, cx) = open(false, tab, (1280.0, 720.0), cx);
        for (label, control) in pairs {
            let text = bounds(cx, &format!("settings-label-{label}"));
            let field = bounds(cx, control);
            assert_eq!(*label_x.get_or_insert(text.left()), text.left(), "{label}");
            assert_eq!(
                *control_x.get_or_insert(field.left()),
                field.left(),
                "{control}"
            );
            assert!(field.left() > text.right(), "{label}");
            assert_inside(cx, &format!("settings-text-{label}"), text);
        }
    }
}

#[gpui::test]
fn the_general_tab_without_favorites_and_updates_still_shows_something(cx: &mut TestAppContext) {
    let prefs = Rc::new(MemoryPreferences::default());
    let (_, cx) = cx
        .add_window_view(|_, cx| SettingsWindow::new(prefs, Rc::new(NoPlugins), Theme::dark(), cx));
    cx.run_until_parked();
    for id in [
        "settings-row-general-version",
        "settings-row-general-favorites",
    ] {
        assert!(cx.debug_bounds(id).is_some(), "{id}");
    }
}

fn accent_of(view: &Entity<SettingsWindow>, cx: &mut VisualTestContext) -> Accent {
    view.read_with(cx, |w, _| w.settings.accent)
}

#[gpui::test]
fn a_click_on_a_swatch_picks_the_accent_at_once(cx: &mut TestAppContext) {
    let (view, cx) = open(false, Tab::Appearance, (1280.0, 720.0), cx);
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
    let (view, cx) = open(false, Tab::Appearance, (1280.0, 720.0), cx);
    view.update_in(cx, |w, window, cx| window.focus(&w.focus_handle(cx), cx));
    cx.run_until_parked();
    // Suche, acht Reiter, zwei Knöpfe fürs Thema, dann die zwei Farben.
    for _ in 0..1 + Tab::ALL.len() + 2 + 2 {
        press(cx, "tab");
    }
    press(cx, "enter");
    assert_eq!(accent_of(&view, cx), Accent::Green);
    press(cx, "shift-tab");
    press(cx, "space");
    assert_eq!(accent_of(&view, cx), Accent::Orange);
}
