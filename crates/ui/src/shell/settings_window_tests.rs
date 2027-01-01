//! Das gemeinsame Einstellungsfenster durch die ganze Shell (ADR 0101): Menü, Reiter, Suche,
//! Tastatur, Größe, Sperre bei Aufnahme und dass jede Einstellung wirkt.

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, ScrollDelta, ScrollEvent, TestAppContext,
    VisualTestContext, point, size,
};

use super::*;
use crate::audio_settings::{AudioDevices, mock::MockDevices};
use crate::chrome::menu::Menu;
use crate::commands::{AUDIO_SETTINGS, HELP_SHORTCUTS, SETTINGS_OPEN};
use crate::layout_tests::{assert_apart, assert_inside, bounds, window};
use crate::link::RecordingLink;
use crate::mock::demo_rows;
use crate::settings_tabs::{ENTRIES, Tab};
use crate::settings_view::SettingsWindow;
use crate::song::publish::{ClickSettings, CountIn};
use crate::song::track_view::TrackViewMode;
use crate::theme::{Accent, ThemeMode};
use crate::timeline::viewport::Snap;
use crate::update::mock::MockUpdater;

fn open_at(w: f32, h: f32, cx: &mut TestAppContext) -> (Entity<Shell>, &mut VisualTestContext) {
    cx.update(|cx| cx.bind_keys(crate::global_key_bindings()));
    let link = Box::new(RecordingLink::new());
    let (shell, cx) = cx.add_window_view(|_, cx| Shell::new(link, demo_rows(), cx));
    cx.simulate_resize(size(px(w), px(h)));
    shell.update_in(cx, |shell, window, cx| {
        window.focus(&shell.focus, cx);
        shell.set_audio_devices(Rc::new(MockDevices::new()));
        shell.set_updater(Arc::new(MockUpdater::default()), cx);
        shell.prefs.set_update_check(false);
    });
    cx.run_until_parked();
    (shell, cx)
}

fn open(cx: &mut TestAppContext) -> (Entity<Shell>, &mut VisualTestContext) {
    open_at(1280.0, 720.0, cx)
}

fn view(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Option<Entity<SettingsWindow>> {
    shell.read_with(cx, |s, _| s.settings.as_ref().map(|(v, _)| v.clone()))
}

/// Der Reiter des offenen Fensters.
fn tab(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Option<Tab> {
    view(shell, cx).map(|v| v.read_with(cx, |v, _| v.tab()))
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

fn keys(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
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

/// Öffnet das Fenster auf dem Reiter.
fn show(shell: &Entity<Shell>, cx: &mut VisualTestContext, want: Tab) {
    run(shell, cx, want.command());
    assert_eq!(tab(shell, cx), Some(want));
}

/// Öffnet den Reiter, rollt bei Bedarf bis zum Element und klickt es.
fn set(shell: &Entity<Shell>, cx: &mut VisualTestContext, on: Tab, id: &str) {
    show(shell, cx, on);
    let content = bounds(cx, "settings-content");
    let below = bounds(cx, id).bottom() - content.bottom();
    if below > px(0.0) {
        cx.simulate_event(ScrollEvent {
            position: content.center(),
            delta: ScrollDelta::Pixels(point(px(0.0), -below)),
            ..Default::default()
        });
        cx.run_until_parked();
    }
    click(cx, id);
}

#[gpui::test]
fn every_entry_of_the_settings_menu_opens_its_tab(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    for want in Tab::ALL {
        click(cx, "menu-Settings");
        click(cx, &format!("menu-entry-{}", want.label()));
        assert_eq!(tab(&shell, cx), Some(want), "{}", want.label());
        assert_eq!(shell.read_with(cx, |s, _| s.chrome.open_menu), None);
        keys(cx, "escape");
        assert!(view(&shell, cx).is_none(), "{}", want.label());
    }
}

#[gpui::test]
fn the_settings_menu_sits_right_of_tools_and_the_bar_still_fits(cx: &mut TestAppContext) {
    let (_, cx) = open(cx);
    let tools = bounds(cx, "menu-Tools");
    let settings = bounds(cx, "menu-Settings");
    assert!(settings.left() >= tools.right());
    let all = window(cx);
    assert_inside(cx, "menu-Settings", all);
    assert_inside(cx, "audio-status", all);
    assert_eq!(Menu::ALL.last(), Some(&Menu::Settings));
}

#[gpui::test]
fn without_an_updater_the_keyboard_skips_the_update_search(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    shell.update(cx, |s, cx| {
        s.set_updater(Arc::new(crate::update::NoUpdater), cx);
    });
    click(cx, "menu-Tools");
    assert!(cx.debug_bounds("menu-entry-Nach Updates suchen").is_none());
    // "Hoch" wählt die letzte Zeile.
    keys(cx, "up");
    let selected = shell.read_with(cx, |s, _| s.title_menu.nav.selected);
    assert_eq!(
        Menu::Tools.items()[selected.expect("Auswahl")],
        crate::chrome::menu::MenuItem::Command(crate::commands::TRANSPORT_TOGGLE_PUNCH)
    );
}

#[gpui::test]
fn ctrl_comma_toggles_the_window_and_the_last_tab_is_kept(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    keys(cx, "ctrl-,");
    assert_eq!(tab(&shell, cx), Some(Tab::General));
    click(cx, "settings-tab-editing");
    assert_eq!(tab(&shell, cx), Some(Tab::Editing));
    keys(cx, "ctrl-,");
    assert!(view(&shell, cx).is_none());
    keys(cx, "ctrl-,");
    assert_eq!(tab(&shell, cx), Some(Tab::Editing));
    click(cx, "settings-close");
    run(&shell, cx, SETTINGS_OPEN);
    assert_eq!(tab(&shell, cx), Some(Tab::Editing));
}

#[gpui::test]
fn f1_shows_the_shortcuts_with_their_filter(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    keys(cx, "f1");
    assert_eq!(tab(&shell, cx), Some(Tab::Shortcuts));
    assert!(cx.debug_bounds("settings-row-shortcuts-list").is_some());
    cx.simulate_input("transport");
    cx.run_until_parked();
    let typed = view(&shell, cx)
        .unwrap()
        .read_with(cx, |v, cx| v.shortcut_query(cx));
    assert_eq!(typed, "transport", "Tippen filtert wie früher");
    keys(cx, "f1");
    assert!(view(&shell, cx).is_none());
    // Aus einem anderen Reiter wechselt F1 dorthin, statt zu schließen.
    run(&shell, cx, AUDIO_SETTINGS);
    keys(cx, "f1");
    assert_eq!(tab(&shell, cx), Some(Tab::Shortcuts));
    keys(cx, "escape");
    run(&shell, cx, HELP_SHORTCUTS);
    assert_eq!(tab(&shell, cx), Some(Tab::Shortcuts));
}

#[gpui::test]
fn the_audio_device_in_the_title_bar_opens_the_audio_tab(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    let at = bounds(cx, "audio-status").center();
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    assert_eq!(tab(&shell, cx), Some(Tab::Audio));
    assert!(cx.debug_bounds("audio-settings").is_some());
}

#[gpui::test]
fn escape_closes_and_the_keys_reach_the_shell_again(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    for want in Tab::ALL {
        show(&shell, cx, want);
        keys(cx, "escape");
        assert!(view(&shell, cx).is_none(), "{}", want.label());
        let focused = shell.update_in(cx, |s, window, _| s.focus.is_focused(window));
        assert!(focused, "{}", want.label());
    }
}

#[gpui::test]
fn every_search_entry_has_its_row_on_its_tab(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    for entry in ENTRIES {
        show(&shell, cx, entry.tab);
        let row = format!("settings-row-{}", entry.id);
        assert!(
            cx.debug_bounds(Box::leak(row.clone().into_boxed_str()))
                .is_some(),
            "{row} fehlt auf {}",
            entry.tab.label()
        );
    }
    for tab in Tab::ALL {
        let count = ENTRIES.iter().filter(|e| e.tab == tab).count();
        assert!(count >= 1, "{}", tab.label());
    }
}

#[gpui::test]
fn the_search_finds_settings_on_all_tabs_and_jumps_there(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    keys(cx, "ctrl-,");
    cx.simulate_input("vorzähl");
    cx.run_until_parked();
    assert!(
        cx.debug_bounds("settings-result-recording-count-in")
            .is_some()
    );
    keys(cx, "enter");
    assert_eq!(tab(&shell, cx), Some(Tab::Recording));
    let settings = view(&shell, cx).unwrap();
    settings.read_with(cx, |v, _| {
        assert_eq!(v.query(), "", "die Suche ist wieder leer");
        assert_eq!(v.highlighted(), Some("recording-count-in"));
    });
    let content = bounds(cx, "settings-content");
    assert_inside(cx, "settings-row-recording-count-in", content);

    click(cx, "settings-search");
    cx.simulate_input("akzent");
    cx.run_until_parked();
    // Zwei Treffer auf zwei Reitern, der zweite per Klick.
    assert!(
        cx.debug_bounds("settings-result-appearance-accent")
            .is_some()
    );
    click(cx, "settings-result-recording-click-accent");
    assert_eq!(tab(&shell, cx), Some(Tab::Recording));

    click(cx, "settings-search");
    cx.simulate_input("gibt es nicht");
    cx.run_until_parked();
    assert!(cx.debug_bounds("settings-no-result").is_some());
    // Escape leert erst die Suche, dann schließt es.
    keys(cx, "escape");
    assert!(cx.debug_bounds("settings-no-result").is_none());
    assert!(view(&shell, cx).is_some());
    keys(cx, "escape");
    assert!(view(&shell, cx).is_none());
}

#[gpui::test]
fn the_search_brings_a_row_far_down_into_view(cx: &mut TestAppContext) {
    let (shell, cx) = open_at(1240.0, 600.0, cx);
    keys(cx, "ctrl-,");
    cx.simulate_input("alle regler");
    cx.run_until_parked();
    keys(cx, "enter");
    assert_eq!(tab(&shell, cx), Some(Tab::Appearance));
    cx.run_until_parked();
    let content = bounds(cx, "settings-content");
    assert_inside(cx, "settings-row-appearance-advanced-effects", content);
}

#[gpui::test]
fn tabs_and_fields_are_reachable_with_the_keyboard(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    keys(cx, "ctrl-,");
    // Suche, dann die Reiter: der zweite ist Appearance.
    keys(cx, "tab tab");
    press(cx, "enter");
    assert_eq!(tab(&shell, cx), Some(Tab::Appearance));
    // Nach den Reitern folgen die Felder: Thema dunkel, Thema hell.
    for _ in Tab::ALL.iter().skip(1) {
        keys(cx, "tab");
    }
    keys(cx, "tab");
    press(cx, "space");
    assert_eq!(shell.read_with(cx, |s, _| s.mode), ThemeMode::Light);
}

#[gpui::test]
fn the_window_has_a_fixed_size_that_fits_and_only_the_content_scrolls(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    for (w, h) in [(1280.0, 720.0), (1240.0, 600.0), (1920.0, 1080.0)] {
        cx.simulate_resize(size(px(w), px(h)));
        for want in Tab::ALL {
            show(&shell, cx, want);
            let all = window(cx);
            assert_inside(cx, "settings-window", all);
            let panel = bounds(cx, "settings-window");
            assert_eq!(panel.size.width, px(860.0), "{}", want.label());
            assert_eq!(
                panel.size.height,
                px(if h < 664.0 { h - 24.0 } else { 640.0 })
            );
            let fixed = ["settings-title", "settings-sidebar", "settings-content"];
            for id in fixed {
                assert_inside(cx, id, panel);
            }
            assert_apart(cx, &fixed.map(String::from));
            let head = bounds(cx, "settings-title");
            let side = bounds(cx, "settings-sidebar");
            let content = bounds(cx, "settings-content");
            cx.simulate_event(ScrollEvent {
                position: content.center(),
                delta: ScrollDelta::Pixels(point(px(0.0), px(-1.0e5))),
                ..Default::default()
            });
            cx.run_until_parked();
            assert_eq!(bounds(cx, "settings-title"), head);
            assert_eq!(bounds(cx, "settings-sidebar"), side);
        }
    }
}

#[gpui::test]
fn appearance_settings_work_at_once(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    set(&shell, cx, Tab::Appearance, "settings-theme-1");
    set(&shell, cx, Tab::Appearance, "settings-accent-1");
    set(&shell, cx, Tab::Appearance, "settings-insert-slots-1");
    set(&shell, cx, Tab::Appearance, "settings-send-slots-1");
    set(&shell, cx, Tab::Appearance, "settings-track-mode-1");
    set(&shell, cx, Tab::Appearance, "settings-insert-column");
    set(&shell, cx, Tab::Appearance, "settings-send-column");
    set(&shell, cx, Tab::Appearance, "settings-overview");
    set(&shell, cx, Tab::Appearance, "settings-advanced-effects");
    shell.read_with(cx, |s, cx| {
        assert_eq!(s.mode, ThemeMode::Light);
        assert_eq!(s.accent, Accent::Green);
        let view = s.prefs.track_view();
        assert!(view.inserts_all && view.sends_all);
        assert_eq!(view.mode, TrackViewMode::Sidebar);
        assert!(!view.inserts && !view.sends);
        assert_eq!(s.song_page.read(cx).track_view(), view);
        assert!(!s.song_page.read(cx).overview_on() && !s.prefs.overview_strip());
        assert!(s.prefs.advanced_effects());
    });
}

#[gpui::test]
fn editing_and_recording_settings_work_at_once(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    set(&shell, cx, Tab::Editing, "settings-grid-0");
    set(&shell, cx, Tab::Editing, "settings-snap-on");
    set(&shell, cx, Tab::Editing, "settings-auto-bpm");
    set(&shell, cx, Tab::Editing, "settings-answer-1");
    set(&shell, cx, Tab::Editing, "settings-warp-import");
    set(&shell, cx, Tab::Editing, "settings-auto-crossfade");
    set(&shell, cx, Tab::Editing, "settings-note-audition");
    set(&shell, cx, Tab::Recording, "settings-record-layers");
    set(&shell, cx, Tab::Recording, "settings-count-in-3");
    set(&shell, cx, Tab::Recording, "settings-count-in-play");
    set(&shell, cx, Tab::Recording, "settings-click-volume-0");
    set(&shell, cx, Tab::Recording, "settings-click-accent");
    shell.read_with(cx, |s, cx| {
        let p = &s.prefs;
        assert_eq!(s.song_page.read(cx).snap(cx), Snap::Off);
        assert_eq!(s.chrome.last_grid, p.default_grid());
        assert!(!p.default_snap_on() && !s.chrome.auto_bpm && !p.auto_bpm());
        assert_eq!(p.bpm_answer(), Some(BpmAnswer::Skip));
        assert!(!p.warp_import() && !p.auto_crossfade() && !p.note_audition());
        assert!(!p.record_layers());
        assert_eq!(s.chrome.click, p.click_settings());
        assert_eq!(s.chrome.click.count_in, CountIn::TwoBars);
        assert!(s.chrome.click.count_in_play);
        assert_eq!(s.chrome.click.volume_db, ClickSettings::VOLUMES[0]);
        assert_ne!(s.chrome.click.accent, ClickSettings::default().accent);
    });
}

#[gpui::test]
fn general_and_audio_settings_work_at_once(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    shell.update(cx, |s, cx| {
        s.prefs.set_favorites(&[PathBuf::from("/a")]);
        s.browser
            .update(cx, |b, cx| b.set_preferences(s.prefs.clone(), cx));
    });
    set(&shell, cx, Tab::General, "settings-update-check");
    set(&shell, cx, Tab::General, "settings-fav-remove-0");
    set(&shell, cx, Tab::Audio, "settings-audio-log-2");
    shell.read_with(cx, |s, _| {
        assert_eq!(s.prefs.update_check(), Some(true));
        assert!(s.prefs.favorites().is_empty());
        assert_eq!(s.prefs.audio_log_minutes(), 5);
    });
}

/// Fenster mit Mock Geräten auf dem Audio Reiter, die Liste ist schon da.
fn with_devices(
    cx: &mut TestAppContext,
) -> (Entity<Shell>, Rc<MockDevices>, &mut VisualTestContext) {
    let (shell, cx) = open(cx);
    let devices = Rc::new(MockDevices::new());
    shell.update(cx, |s, _| s.set_audio_devices(devices.clone()));
    show(&shell, cx, Tab::Audio);
    shell.update(cx, |s, cx| s.tick(cx));
    cx.run_until_parked();
    (shell, devices, cx)
}

/// Wählt das zweite Ausgabegerät und drückt "Anwenden".
fn apply_second_output(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    let audio = shell
        .read_with(cx, |s, _| s.audio_settings.view())
        .expect("Audio Ansicht");
    audio.update(cx, |a, cx| a.pick_output(1, cx));
    cx.run_until_parked();
    click(cx, "audio-settings-apply");
    shell.update(cx, |s, cx| s.tick(cx));
    cx.run_until_parked();
}

#[gpui::test]
fn apply_is_in_sight_without_scrolling_at_720(cx: &mut TestAppContext) {
    let (shell, _, cx) = with_devices(cx);
    for want in [Tab::Audio, Tab::Midi] {
        show(&shell, cx, want);
        let content = bounds(cx, "settings-content");
        assert_inside(cx, "audio-settings-apply", content);
    }
}

#[gpui::test]
fn the_device_changes_after_apply(cx: &mut TestAppContext) {
    let (shell, devices, cx) = with_devices(cx);
    assert_eq!(
        devices.current().output.as_deref(),
        Some(MockDevices::SYSTEM)
    );
    apply_second_output(&shell, cx);
    assert_eq!(
        devices.current().output.as_deref(),
        Some("Mock Lautsprecher")
    );
    assert_eq!(
        tab(&shell, cx),
        Some(Tab::Audio),
        "das Fenster bleibt offen"
    );
}

#[gpui::test]
fn the_device_cannot_change_while_recording(cx: &mut TestAppContext) {
    let (shell, devices, cx) = with_devices(cx);
    keys(cx, "escape");
    shell.update(cx, |s, cx| s.toggle_recording(cx));
    show(&shell, cx, Tab::Audio);
    shell.update(cx, |s, cx| s.tick(cx));
    cx.run_until_parked();
    apply_second_output(&shell, cx);
    assert_eq!(
        devices.current().output.as_deref(),
        Some(MockDevices::SYSTEM)
    );
    assert!(cx.debug_bounds("audio-settings-locked").is_some());
    shell.update(cx, |s, cx| s.toggle_recording(cx));
    shell.update(cx, |s, cx| s.tick(cx));
    cx.run_until_parked();
    assert!(cx.debug_bounds("audio-settings-locked").is_none());
    click(cx, "audio-settings-apply");
    assert_eq!(
        devices.current().output.as_deref(),
        Some("Mock Lautsprecher")
    );
}

#[gpui::test]
fn the_midi_tab_lists_the_assignments_and_releases_them(cx: &mut TestAppContext) {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let (shell, cx) = open(cx);
    let control = MidiControl::new(0, 21).unwrap();
    shell.update(cx, |s, cx| {
        let mut map = crate::midi_learn::MidiMap::default();
        map.assign(control, ControlTarget::MasterVolume);
        s.set_midi_map(map, cx);
    });
    show(&shell, cx, Tab::Midi);
    assert!(cx.debug_bounds("settings-midi-release-0").is_some());
    assert!(cx.debug_bounds("audio-label-midi-input").is_some());
    assert!(cx.debug_bounds("audio-label-audio-output").is_none());
    click(cx, "settings-midi-release-0");
    assert!(cx.debug_bounds("settings-midi-release-0").is_none());
    assert!(shell.read_with(cx, |s, cx| s.midi_map(cx).entries().is_empty()));
}

#[gpui::test]
fn a_new_command_switches_the_open_window(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    show(&shell, cx, Tab::Plugins);
    let first = view(&shell, cx).unwrap().entity_id();
    show(&shell, cx, Tab::Audio);
    assert_eq!(view(&shell, cx).unwrap().entity_id(), first);
}
