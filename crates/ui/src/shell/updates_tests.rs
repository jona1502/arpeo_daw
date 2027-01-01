//! Updates in der Shell: erste Frage, Suche, Marke, Dialog, Fortschritt und Neustart.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use gpui::{Modifiers, TestAppContext, VisualTestContext, px, size};

use super::beat_timeline_tests::open_demo;
use super::*;
use crate::commands::{
    SETTINGS_OPEN, TRACK_ADD_AUDIO, TRANSPORT_PLAY, TRANSPORT_STOP, UPDATE_CHECK,
};
use crate::layout_tests::{SMALLEST, assert_inside, bounds, window};
use crate::settings_view::SettingsEvent;
use crate::update::mock::MockUpdater;
use crate::update::{Mode, Phase, UpdateError};

const QUESTION: &str = "Beim Start nach Updates suchen?";

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

fn tick(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    shell.update(cx, |shell, cx| shell.tick(cx));
    cx.run_until_parked();
}

/// Ein Fenster mit dem Updater `port`, `consent` ist die gemerkte Antwort.
fn with(
    port: MockUpdater,
    consent: Option<bool>,
    cx: &mut TestAppContext,
) -> (Entity<Shell>, Arc<MockUpdater>, &mut VisualTestContext) {
    let port = Arc::new(port);
    let (shell, cx) = open_demo(cx);
    cx.simulate_resize(size(px(1280.0), px(720.0)));
    shell.update(cx, |shell, cx| {
        if let Some(on) = consent {
            shell.prefs.set_update_check(on);
        }
        shell.set_updater(port.clone(), cx);
    });
    tick(&shell, cx);
    (shell, port, cx)
}

fn prompt(cx: &mut VisualTestContext) -> Option<(String, String)> {
    cx.cx.pending_prompt()
}

fn click(cx: &mut VisualTestContext, id: &'static str) {
    let at = bounds(cx, id).center();
    cx.simulate_click(at, Modifiers::default());
    cx.run_until_parked();
}

fn phase(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Phase {
    shell.read_with(cx, |shell, _| shell.updates.flow.phase().clone())
}

fn manual(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    shell.update(cx, |shell, cx| shell.run_command(UPDATE_CHECK, cx));
    cx.run_until_parked();
    tick(shell, cx);
}

/// Bis zur geladenen Version mit offenem Dialog.
fn ready(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    manual(shell, cx);
    click(cx, "update-download");
    tick(shell, cx);
    click(cx, "update-mark");
}

#[gpui::test]
fn without_an_updater_nothing_appears_and_nothing_is_asked(cx: &mut TestAppContext) {
    for mode in [Mode::Off, Mode::PackageManager] {
        let port = MockUpdater {
            mode,
            ..MockUpdater::offering("0.2.0")
        };
        let (shell, port, cx) = with(port, None, cx);
        assert!(prompt(cx).is_none());
        manual(&shell, cx);
        assert!(port.calls().is_empty());
        assert!(cx.debug_bounds("update-mark").is_none());
        assert!(cx.debug_bounds("update-dialog").is_none());
    }
}

#[gpui::test]
fn the_first_start_asks_once_and_yes_searches(cx: &mut TestAppContext) {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let (shell, port, cx) = with(MockUpdater::offering("0.2.0"), None, cx);
    let (title, detail) = prompt(cx).expect("die Frage");
    assert_eq!(title, QUESTION);
    assert!(detail.contains("IP-Adresse"));
    assert!(port.calls().is_empty(), "vorher keine Anfrage");
    cx.simulate_prompt_answer("Ja, suchen");
    cx.run_until_parked();
    tick(&shell, cx);
    assert_eq!(port.calls(), ["check"]);
    assert_eq!(
        shell.read_with(cx, |s, _| s.prefs.update_check()),
        Some(true)
    );
    assert!(cx.debug_bounds("update-mark").is_some());
    assert!(prompt(cx).is_none(), "nie zweimal");
}

#[gpui::test]
fn no_stops_every_automatic_request(cx: &mut TestAppContext) {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let (shell, port, cx) = with(MockUpdater::offering("0.2.0"), None, cx);
    cx.simulate_prompt_answer("Nein");
    cx.run_until_parked();
    tick(&shell, cx);
    assert!(port.calls().is_empty());
    assert!(prompt(cx).is_none());
    assert_eq!(
        shell.read_with(cx, |s, _| s.prefs.update_check()),
        Some(false)
    );
    // Selbst suchen geht weiter.
    manual(&shell, cx);
    assert_eq!(port.calls(), ["check"]);
}

#[gpui::test]
fn the_question_waits_for_playback_and_recording(cx: &mut TestAppContext) {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let port = Arc::new(MockUpdater::default());
    let (shell, cx) = open_demo(cx);
    shell.update(cx, |shell, cx| shell.run_command(TRANSPORT_PLAY, cx));
    cx.run_until_parked();
    shell.update(cx, |shell, cx| shell.set_updater(port.clone(), cx));
    tick(&shell, cx);
    assert!(prompt(cx).is_none(), "nicht während der Wiedergabe");
    shell.update(cx, |shell, cx| {
        shell.run_command(TRANSPORT_STOP, cx);
        shell.chrome.recording = true;
    });
    tick(&shell, cx);
    assert!(prompt(cx).is_none(), "nicht während der Aufnahme");
    shell.update(cx, |shell, _| shell.chrome.recording = false);
    tick(&shell, cx);
    assert_eq!(prompt(cx).expect("jetzt").0, QUESTION);
}

#[gpui::test]
fn an_automatic_check_runs_at_most_once_a_day(cx: &mut TestAppContext) {
    let recent = Arc::new(MockUpdater::default());
    let (shell, cx) = open_demo(cx);
    shell.update(cx, |shell, cx| {
        shell.prefs.set_update_check(true);
        shell.prefs.set_update_checked_at(now() - 3600);
        shell.set_updater(recent.clone(), cx);
    });
    tick(&shell, cx);
    assert!(recent.calls().is_empty(), "vor einer Stunde gesucht");

    let due = Arc::new(MockUpdater::default());
    shell.update(cx, |shell, cx| {
        shell.prefs.set_update_checked_at(now() - 90_000);
        shell.set_updater(due.clone(), cx);
    });
    tick(&shell, cx);
    tick(&shell, cx);
    assert_eq!(due.calls(), ["check"]);
    let last = shell.read_with(cx, |s, _| s.prefs.update_checked_at().unwrap());
    assert!(last >= now() - 5, "Zeitpunkt gemerkt");
    assert!(prompt(cx).is_none(), "aktuell wird nicht gemeldet");
}

#[gpui::test]
fn a_manual_check_reports_up_to_date_and_errors(cx: &mut TestAppContext) {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let (shell, port, cx) = with(MockUpdater::default(), Some(false), cx);
    manual(&shell, cx);
    let (title, detail) = prompt(cx).expect("Meldung");
    assert_eq!(title, "Arpeo ist aktuell");
    assert!(detail.contains("0.1.2"));
    cx.simulate_prompt_answer("OK");
    *port.check.lock().unwrap() = Err(UpdateError::Offline);
    manual(&shell, cx);
    assert!(
        prompt(cx)
            .expect("Meldung")
            .1
            .contains("Internetverbindung")
    );
}

#[gpui::test]
fn a_bad_signature_warns_even_on_the_automatic_check_after_playback(cx: &mut TestAppContext) {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let port = Arc::new(MockUpdater::default());
    *port.check.lock().unwrap() = Err(UpdateError::Signature);
    let (shell, cx) = open_demo(cx);
    shell.update(cx, |shell, cx| {
        shell.prefs.set_update_check(true);
        shell.run_command(TRANSPORT_PLAY, cx);
    });
    cx.run_until_parked();
    shell.update(cx, |shell, cx| shell.set_updater(port.clone(), cx));
    tick(&shell, cx);
    assert!(prompt(cx).is_none(), "nicht mitten in der Wiedergabe");
    shell.update(cx, |shell, cx| shell.run_command(TRANSPORT_STOP, cx));
    tick(&shell, cx);
    assert!(prompt(cx).expect("Warnung").0.contains("Signatur"));
}

#[gpui::test]
fn the_mark_opens_a_dialog_that_fits_the_window(cx: &mut TestAppContext) {
    let (shell, _, cx) = with(MockUpdater::offering("9.0.0"), Some(true), cx);
    assert!(
        cx.debug_bounds("update-dialog").is_none(),
        "kein Popup von selbst"
    );
    for (w, h) in [(1280.0, 720.0), SMALLEST] {
        cx.simulate_resize(size(px(w), px(h)));
        cx.run_until_parked();
        let all = window(cx);
        assert_inside(cx, "update-mark", all);
    }
    cx.simulate_resize(size(px(1280.0), px(720.0)));
    click(cx, "update-mark");
    let all = window(cx);
    for id in [
        "update-dialog",
        "update-notes",
        "update-download",
        "update-later",
        "update-skip",
    ] {
        assert_inside(cx, id, all);
    }
    assert!(cx.debug_bounds("update-format").is_none());
    click(cx, "update-later");
    assert!(cx.debug_bounds("update-dialog").is_none());
    assert!(cx.debug_bounds("update-mark").is_some());
    let _ = shell;
}

#[gpui::test]
fn long_notes_scroll_and_a_newer_project_format_is_named(cx: &mut TestAppContext) {
    let port = MockUpdater::offering("0.2.0");
    if let Ok(Some(offer)) = &mut *port.check.lock().unwrap() {
        offer.notes = "Zeile\n".repeat(500);
        offer.project_format = 5;
    }
    let (shell, _, cx) = with(port, Some(false), cx);
    manual(&shell, cx);
    let all = window(cx);
    for id in ["update-format", "update-download", "update-later"] {
        assert_inside(cx, id, all);
    }
}

#[gpui::test]
fn escape_closes_the_dialog_and_space_does_not_play_behind_it(cx: &mut TestAppContext) {
    let (shell, _, cx) = with(MockUpdater::offering("0.2.0"), Some(false), cx);
    manual(&shell, cx);
    assert!(cx.debug_bounds("update-dialog").is_some());
    cx.simulate_keystrokes("space");
    assert!(!shell.read_with(cx, |s, _| s.state.transport.playing
        || s.state.play_waiting()));
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(cx.debug_bounds("update-dialog").is_none());
}

#[gpui::test]
fn skipping_hides_this_version_only(cx: &mut TestAppContext) {
    let (shell, port, cx) = with(MockUpdater::offering("0.2.0"), Some(false), cx);
    manual(&shell, cx);
    click(cx, "update-skip");
    assert!(cx.debug_bounds("update-mark").is_none());
    assert_eq!(
        shell.read_with(cx, |s, _| s.prefs.update_skipped()),
        Some("0.2.0".to_owned())
    );
    // Die nächste Suche von selbst bleibt still.
    let again = Arc::new(MockUpdater::offering("0.2.0"));
    shell.update(cx, |shell, cx| {
        shell.prefs.set_update_check(true);
        shell.prefs.set_update_checked_at(0);
        shell.set_updater(again.clone(), cx);
    });
    tick(&shell, cx);
    assert_eq!(again.calls(), ["check"]);
    assert!(cx.debug_bounds("update-mark").is_none());
    let _ = port;
}

#[gpui::test]
fn downloading_shows_progress_and_ends_with_restart(cx: &mut TestAppContext) {
    let (shell, port, cx) = with(MockUpdater::offering("0.2.0"), Some(false), cx);
    manual(&shell, cx);
    click(cx, "update-download");
    tick(&shell, cx);
    assert!(cx.debug_bounds("update-dialog").is_none());
    assert!(matches!(phase(&shell, cx), Phase::Ready { .. }));
    assert_eq!(port.calls(), ["check", "download"]);
    click(cx, "update-mark");
    let all = window(cx);
    assert_inside(cx, "update-restart", all);
}

#[gpui::test]
fn cancelling_in_the_title_bar_returns_to_the_offer(cx: &mut TestAppContext) {
    let (shell, _, cx) = with(MockUpdater::offering("0.2.0"), Some(false), cx);
    manual(&shell, cx);
    // Der Download steht noch in der Warteschlange.
    shell.update(cx, |shell, cx| {
        shell.start_update_download(cx);
    });
    shell.update(cx, |shell, cx| shell.cancel_update(cx));
    cx.run_until_parked();
    assert!(matches!(phase(&shell, cx), Phase::Available(_)));
    assert!(prompt(cx).is_none(), "Abbruch ist kein Fehler");
}

#[gpui::test]
fn a_bad_download_signature_warns_and_offers_no_way_around(cx: &mut TestAppContext) {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let port = MockUpdater::offering("0.2.0");
    *port.download_error.lock().unwrap() = Some(UpdateError::Signature);
    let (shell, _, cx) = with(port, Some(false), cx);
    manual(&shell, cx);
    click(cx, "update-download");
    tick(&shell, cx);
    let (title, detail) = prompt(cx).expect("Warnung");
    assert!(title.contains("Signatur"), "{title}");
    assert!(detail.contains("nicht installiert"));
    assert_eq!(phase(&shell, cx), Phase::Idle);
    assert!(cx.debug_bounds("update-mark").is_none());
}

#[gpui::test]
fn restart_is_locked_while_something_runs_and_says_why(cx: &mut TestAppContext) {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let (shell, port, cx) = with(MockUpdater::offering("0.2.0"), Some(false), cx);
    ready(&shell, cx);
    let reason = |shell: &Entity<Shell>, cx: &mut VisualTestContext| {
        shell.read_with(cx, |shell, cx| shell.restart_reason(cx))
    };
    assert_eq!(reason(&shell, cx), None);
    shell.update(cx, |shell, _| shell.chrome.recording = true);
    assert_eq!(reason(&shell, cx), Some("Erst die Aufnahme stoppen"));
    shell.update(cx, |shell, cx| {
        shell.chrome.recording = false;
        shell.run_command(TRANSPORT_PLAY, cx);
    });
    cx.run_until_parked();
    assert_eq!(reason(&shell, cx), Some("Erst die Wiedergabe stoppen"));
    assert!(cx.debug_bounds("update-reason").is_some());
    click(cx, "update-restart");
    assert_eq!(port.calls(), ["check", "download"], "gesperrt");
    shell.update(cx, |shell, cx| {
        shell.run_command(TRANSPORT_STOP, cx);
        shell.pretend_exporting(Some(Default::default()));
    });
    assert_eq!(
        reason(&shell, cx),
        Some("Erst den Export abschließen oder abbrechen")
    );
}

#[gpui::test]
fn restart_installs_and_restarts_an_untouched_project(cx: &mut TestAppContext) {
    let (shell, port, cx) = with(MockUpdater::offering("0.2.0"), Some(false), cx);
    shell.update(cx, |shell, cx| shell.reset_saved_state(cx));
    ready(&shell, cx);
    click(cx, "update-restart");
    assert_eq!(port.calls(), ["check", "download", "install", "restart "]);
}

#[gpui::test]
fn cancelling_the_save_question_keeps_the_download_for_later(cx: &mut TestAppContext) {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let (shell, port, cx) = with(MockUpdater::offering("0.2.0"), Some(false), cx);
    shell.update(cx, |shell, cx| shell.run_command(TRACK_ADD_AUDIO, cx));
    ready(&shell, cx);
    click(cx, "update-restart");
    assert!(prompt(cx).expect("Speichern?").0.contains("speichern"));
    cx.simulate_prompt_answer("Abbrechen");
    cx.run_until_parked();
    assert_eq!(port.calls(), ["check", "download"], "nichts umgeschaltet");
    assert!(matches!(phase(&shell, cx), Phase::Ready { .. }));
    assert!(cx.debug_bounds("update-mark").is_some());

    click(cx, "update-mark");
    click(cx, "update-restart");
    cx.simulate_prompt_answer("Verwerfen");
    cx.run_until_parked();
    assert_eq!(port.calls(), ["check", "download", "install", "restart "]);
}

#[gpui::test]
fn a_failed_install_does_not_restart(cx: &mut TestAppContext) {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let port = MockUpdater::offering("0.2.0");
    *port.install_error.lock().unwrap() = Some(UpdateError::ReadOnly);
    let (shell, port, cx) = with(port, Some(false), cx);
    shell.update(cx, |shell, cx| shell.reset_saved_state(cx));
    ready(&shell, cx);
    click(cx, "update-restart");
    tick(&shell, cx);
    assert_eq!(port.calls(), ["check", "download", "install"]);
    assert!(prompt(cx).expect("Fehler").1.contains("Programmordner"));
}

#[gpui::test]
fn settings_show_version_and_switch_and_pacman_only_a_hint(cx: &mut TestAppContext) {
    let (shell, port, cx) = with(MockUpdater::default(), Some(false), cx);
    shell.update(cx, |shell, cx| shell.run_command(SETTINGS_OPEN, cx));
    cx.run_until_parked();
    let view = shell.read_with(cx, |s, _| s.settings.as_ref().unwrap().0.clone());
    assert!(view.read_with(cx, |v, _| v.update_info().is_some()));
    view.update(cx, |_, cx| cx.emit(SettingsEvent::CheckUpdates));
    cx.run_until_parked();
    assert_eq!(port.calls(), ["check"]);
    assert!(shell.read_with(cx, |s, _| s.settings.is_none()));
}

#[gpui::test]
fn a_remembered_offer_needs_no_request(cx: &mut TestAppContext) {
    let port = MockUpdater::default();
    *port.remembered.lock().unwrap() = Ok(Some(crate::update::mock::offer("0.2.0")));
    let (shell, port, cx) = with(port, Some(false), cx);
    tick(&shell, cx);
    assert!(cx.debug_bounds("update-mark").is_some());
    assert!(port.calls().is_empty(), "keine Anfrage");
    assert!(cx.debug_bounds("update-dialog").is_none(), "nur die Marke");
}

#[gpui::test]
fn an_install_by_hand_is_told_once(cx: &mut TestAppContext) {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let port = MockUpdater::default();
    *port.check.lock().unwrap() = Err(UpdateError::ManualInstall("0.5.0".to_owned()));
    let (shell, _, cx) = with(port, Some(true), cx);
    tick(&shell, cx);
    let (title, detail) = prompt(cx).expect("Meldung");
    assert_eq!(title, "Bitte einmal von Hand installieren");
    assert!(detail.contains("0.5.0"), "{detail}");
    assert_eq!(
        shell.read_with(cx, |s, _| s.prefs.update_skipped()),
        Some("0.5.0".to_owned())
    );
}

#[gpui::test]
fn a_failed_switch_keeps_arpeo_running_and_says_why(cx: &mut TestAppContext) {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let port = MockUpdater::offering("0.2.0");
    *port.restart_error.lock().unwrap() = Some(UpdateError::ReadOnly);
    let (shell, port, cx) = with(port, Some(false), cx);
    shell.update(cx, |shell, cx| shell.reset_saved_state(cx));
    ready(&shell, cx);
    click(cx, "update-restart");
    tick(&shell, cx);
    assert_eq!(port.calls(), ["check", "download", "install", "restart "]);
    let (title, detail) = prompt(cx).expect("Meldung");
    assert_eq!(title, "Update nicht möglich");
    assert!(detail.contains("Programmordner"), "{detail}");
    assert!(cx.debug_bounds("update-mark").is_some(), "Fenster bleibt");
}

#[gpui::test]
fn after_a_failed_restart_the_next_try_prepares_again(cx: &mut TestAppContext) {
    let port = MockUpdater::offering("0.2.0");
    *port.restart_error.lock().unwrap() = Some(UpdateError::ReadOnly);
    let (shell, port, cx) = with(port, Some(false), cx);
    shell.update(cx, |shell, cx| shell.reset_saved_state(cx));
    ready(&shell, cx);
    click(cx, "update-restart");
    tick(&shell, cx);
    cx.simulate_prompt_answer("OK");
    cx.run_until_parked();
    click(cx, "update-mark");
    click(cx, "update-restart");
    tick(&shell, cx);
    assert_eq!(
        port.calls(),
        [
            "check", "download", "install", "restart ", "install", "restart "
        ]
    );
}
