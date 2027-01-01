//! Die Sprache durch die ganze Shell (ADR 0102): Umschalten im Reiter General, Neustart, offene
//! Fenster und die Breiten bei 1280 px in beiden Sprachen.

use std::rc::Rc;
use std::sync::Arc;

use gpui::{Modifiers, TestAppContext, VisualTestContext, px, size};

use super::*;
use crate::audio_settings::mock::MockDevices;
use crate::chrome::menu::{Menu, MenuItem};
use crate::commands::{SETTINGS_GENERAL, UPDATE_CHECK, default_registry};
use crate::i18n::{self, Lang, ShellKey};
use crate::layout_tests::{SMALLEST, assert_apart, assert_inside, bounds, window};
use crate::link::RecordingLink;
use crate::mock::demo_rows;
use crate::prefs::{MemoryPreferences, Preferences};
use crate::settings_tabs::{ENTRIES, Tab};
use crate::update::mock::MockUpdater;

/// Eine Shell mit den Einstellungen `prefs` in einem Fenster der Größe `(w, h)`.
fn open(
    prefs: Rc<MemoryPreferences>,
    (w, h): (f32, f32),
    cx: &mut TestAppContext,
) -> (Entity<Shell>, &mut VisualTestContext) {
    cx.update(|cx| cx.bind_keys(crate::global_key_bindings()));
    let link = Box::new(RecordingLink::new());
    let (shell, cx) = cx.add_window_view(|_, cx| Shell::new(link, demo_rows(), cx));
    cx.simulate_resize(size(px(w), px(h)));
    shell.update_in(cx, |shell, window, cx| {
        window.focus(&shell.focus, cx);
        shell.set_preferences(prefs, cx);
        shell.set_audio_devices(Rc::new(MockDevices::new()));
        shell.set_updater(Arc::new(MockUpdater::default()), cx);
        shell.prefs.set_update_check(false);
    });
    cx.run_until_parked();
    (shell, cx)
}

fn prefs_in(lang: Lang) -> Rc<MemoryPreferences> {
    let prefs = Rc::new(MemoryPreferences::default());
    prefs.set_language(lang);
    prefs
}

fn click(cx: &mut VisualTestContext, id: &str) {
    let at = bounds(cx, id).center();
    cx.simulate_click(at, Modifiers::default());
    cx.run_until_parked();
}

fn run(shell: &Entity<Shell>, cx: &mut VisualTestContext, id: CommandId) {
    shell.update(cx, |shell, cx| shell.run_command(id, cx));
    cx.run_until_parked();
}

fn shown(cx: &mut VisualTestContext, id: &str) -> bool {
    let id: &'static str = Box::leak(id.to_owned().into_boxed_str());
    cx.debug_bounds(id).is_some()
}

#[gpui::test]
fn the_switch_in_general_applies_at_once_and_is_stored(cx: &mut TestAppContext) {
    let _lang = i18n::scoped(Lang::En);
    let prefs = prefs_in(Lang::En);
    let (shell, cx) = open(prefs.clone(), (1280.0, 720.0), cx);
    let english = bounds(cx, "menu-File").size.width;
    assert_eq!(
        shell.read_with(cx, |s, _| s.chrome.title_name().to_owned()),
        "Untitled"
    );
    run(&shell, cx, SETTINGS_GENERAL);
    assert!(shown(cx, "settings-section-Language"));
    // Deutsch steht an zweiter Stelle.
    click(cx, "settings-language-1");
    assert_eq!(i18n::current(), Lang::De);
    assert_eq!(prefs.language(), Lang::De);
    // Das offene Fenster und die Titelleiste dahinter zeichnen sofort neu.
    assert!(shown(cx, "settings-section-Sprache"));
    assert!(!shown(cx, "settings-section-Language"));
    assert_ne!(bounds(cx, "menu-File").size.width, english, "Datei");
    assert_eq!(
        shell.read_with(cx, |s, _| s.chrome.title_name().to_owned()),
        "Unbenannt"
    );
    click(cx, "settings-language-0");
    assert_eq!(i18n::current(), Lang::En);
    assert!(shown(cx, "settings-section-Language"));
    assert_eq!(bounds(cx, "menu-File").size.width, english);
}

#[gpui::test]
fn the_stored_language_applies_after_a_restart(cx: &mut TestAppContext) {
    let _lang = i18n::scoped(Lang::En);
    let (shell, cx) = open(prefs_in(Lang::De), (1280.0, 720.0), cx);
    assert_eq!(i18n::current(), Lang::De);
    click(cx, "menu-File");
    assert!(shown(cx, "menu-entry-Neues Projekt"));
    assert_eq!(
        shell.read_with(cx, |s, _| s.chrome.title_name().to_owned()),
        "Unbenannt"
    );
}

#[gpui::test]
fn the_audio_tab_follows_the_language(cx: &mut TestAppContext) {
    let _lang = i18n::scoped(Lang::En);
    let (shell, cx) = open(prefs_in(Lang::En), (1280.0, 720.0), cx);
    run(&shell, cx, Tab::Audio.command());
    shell.update(cx, |shell, cx| shell.tick(cx));
    cx.run_until_parked();
    let items = |shell: &Entity<Shell>, cx: &mut VisualTestContext| {
        let audio = shell.read_with(cx, |s, _| s.audio_settings.view());
        audio
            .expect("Audio Ansicht")
            .read_with(cx, |a, cx| a.buffer_items(cx))
    };
    assert_eq!(items(&shell, cx)[0], "Driver default");
    click(cx, "settings-tab-general");
    click(cx, "settings-language-1");
    click(cx, "settings-tab-audio");
    assert_eq!(items(&shell, cx)[0], "Treiber Standard");
}

#[gpui::test]
fn update_messages_use_the_chosen_language(cx: &mut TestAppContext) {
    let _lang = i18n::scoped(Lang::En);
    for (lang, title) in [
        (Lang::En, "Arpeo is up to date"),
        (Lang::De, "Arpeo ist aktuell"),
    ] {
        let (shell, cx) = open(prefs_in(lang), (1280.0, 720.0), cx);
        run(&shell, cx, UPDATE_CHECK);
        shell.update(cx, |shell, cx| shell.tick(cx));
        cx.run_until_parked();
        assert_eq!(cx.cx.pending_prompt().map(|p| p.0), Some(title.to_owned()));
        cx.simulate_prompt_answer("OK");
        cx.run_until_parked();
    }
}

#[gpui::test]
fn the_title_bar_and_transport_fit_in_both_languages(cx: &mut TestAppContext) {
    let _lang = i18n::scoped(Lang::En);
    for lang in Lang::ALL {
        for size in [(1280.0, 720.0), SMALLEST] {
            let (_, cx) = open(prefs_in(lang), size, cx);
            let all = window(cx);
            let menus: Vec<String> = Menu::ALL.map(|m| format!("menu-{}", m.id())).to_vec();
            assert_apart(cx, &[menus.clone(), vec!["audio-status".into()]].concat());
            for id in menus.iter().map(String::as_str).chain([
                "audio-status",
                "tr-bpm",
                "tr-rec",
                "dock-left",
                "dock-right",
                "full-mixer",
            ]) {
                assert_inside(cx, id, all);
            }
        }
    }
}

#[gpui::test]
fn every_menu_fits_in_both_languages(cx: &mut TestAppContext) {
    let _lang = i18n::scoped(Lang::En);
    let registry = default_registry();
    for lang in Lang::ALL {
        let (shell, cx) = open(prefs_in(lang), (1280.0, 720.0), cx);
        for menu in Menu::ALL {
            click(cx, &format!("menu-{}", menu.id()));
            let all = window(cx);
            let panel = bounds(cx, "menu-dropdown");
            assert_inside(cx, "menu-dropdown", all);
            for item in menu.items() {
                let MenuItem::Command(id) = item else {
                    continue;
                };
                let title = registry.get(*id).expect("Befehl").title();
                let label = menu.entry_label(*id, title);
                // Rückgängig und Wiederholen tragen den Namen des Schritts.
                if shown(cx, &format!("menu-entry-{label}")) {
                    let entry = format!("menu-entry-{label}");
                    assert_inside(cx, &entry, panel);
                }
            }
            shell.update(cx, |shell, cx| {
                shell.chrome.close_menu();
                cx.notify();
            });
            cx.run_until_parked();
        }
    }
}

#[gpui::test]
fn settings_tabs_and_buttons_fit_in_both_languages(cx: &mut TestAppContext) {
    let _lang = i18n::scoped(Lang::En);
    for lang in Lang::ALL {
        for size in [(1280.0, 720.0), SMALLEST] {
            let (shell, cx) = open(prefs_in(lang), size, cx);
            run(&shell, cx, SETTINGS_GENERAL);
            let sidebar = bounds(cx, "settings-sidebar");
            let all = window(cx);
            assert_inside(cx, "settings-close", all);
            assert_inside(cx, "settings-title", all);
            assert_apart(
                cx,
                &[
                    "settings-title".into(),
                    "settings-search".into(),
                    "settings-close".into(),
                ],
            );
            for tab in Tab::ALL {
                assert_inside(cx, &format!("settings-tab-{}", tab.id()), sidebar);
            }
            for id in ENTRIES.iter().filter(|e| e.tab == Tab::General) {
                assert!(shown(cx, &format!("settings-row-{}", id.id)), "{}", id.id);
            }
        }
    }
}

#[gpui::test]
fn a_status_message_is_written_in_the_chosen_language(cx: &mut TestAppContext) {
    let _lang = i18n::scoped(Lang::En);
    let (shell, cx) = open(prefs_in(Lang::De), (1280.0, 720.0), cx);
    shell.update(cx, |shell, cx| shell.toggle_punch(cx));
    let status = shell.read_with(cx, |s, _| s.status.as_ref().map(|(t, _)| t.to_string()));
    assert_eq!(
        status.as_deref(),
        Some(ShellKey::StatusPunchOn.text(Lang::De))
    );
}
