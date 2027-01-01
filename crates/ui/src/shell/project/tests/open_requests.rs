//! Ein Doppelklick im Dateimanager öffnet das Projekt im laufenden Fenster (ADR 0099).

use super::*;
use crate::persist::OpenRequests;

const FILE: &str = "/p/Lied/Lied.arpeo";

fn watching(cx: &mut TestAppContext) -> (Entity<Shell>, &mut VisualTestContext, OpenRequests) {
    let (shell, cx, store) = shell(cx);
    put(&store, FILE, stored("/p/Lied/Audio Files/take.wav"), &[]);
    let requests = OpenRequests::default();
    let queue = requests.clone();
    shell.update_in(cx, |shell, window, cx| {
        shell.watch_open_requests(queue, window, cx);
    });
    (shell, cx, requests)
}

/// Lässt die Shell nach dem Auftrag schauen.
fn wait(cx: &mut VisualTestContext) {
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    cx.run_until_parked();
}

fn file(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Option<PathBuf> {
    shell.read_with(cx, |s, _| s.project_file().map(Path::to_path_buf))
}

fn status(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> String {
    shell.read_with(cx, |s, _| {
        s.status
            .as_ref()
            .map_or_else(String::new, |(text, _)| text.to_string())
    })
}

#[gpui::test]
fn a_request_opens_the_project(cx: &mut TestAppContext) {
    let (shell, cx, requests) = watching(cx);
    requests.push(FILE.into());
    wait(cx);
    assert_eq!(file(&shell, cx), Some(FILE.into()));
    assert!(!cx.has_pending_prompt());
}

#[gpui::test]
fn unsaved_changes_are_asked_about_first(cx: &mut TestAppContext) {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let (shell, cx, requests) = watching(cx);
    add_track(&shell, cx);
    requests.push(FILE.into());
    wait(cx);
    assert!(prompt_text(cx).contains("speichern"));
    assert_eq!(file(&shell, cx), None);
    answer(cx, "Abbrechen");
    assert_eq!(file(&shell, cx), None);
    assert_eq!(track_count(&shell, cx), 1);
}

#[gpui::test]
fn nothing_is_opened_during_a_recording(cx: &mut TestAppContext) {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let (shell, cx, requests) = watching(cx);
    // Auch eine reine MIDI Aufnahme, die nichts in eine Datei schreibt.
    for midi_only in [false, true] {
        shell.update(cx, |s, _| {
            s.capturing = !midi_only;
            s.chrome.recording = midi_only;
            s.status = None;
        });
        requests.push(FILE.into());
        wait(cx);
        assert_eq!(file(&shell, cx), None, "{midi_only}");
        assert!(status(&shell, cx).contains("Aufnahme"), "{midi_only}");
        assert!(!cx.has_pending_prompt());
    }
    // Der Auftrag ist damit erledigt, er kommt nicht später von selbst.
    shell.update(cx, |s, _| {
        s.capturing = false;
        s.chrome.recording = false;
    });
    wait(cx);
    assert_eq!(file(&shell, cx), None);
}

#[gpui::test]
fn a_request_waits_for_a_running_dialog_and_the_latest_wins(cx: &mut TestAppContext) {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let (shell, cx, requests) = watching(cx);
    add_track(&shell, cx);
    command(&shell, cx, FileCommand::New);
    assert!(cx.has_pending_prompt());
    requests.push("/p/weg.arpeo".into());
    requests.push(FILE.into());
    wait(cx);
    assert_eq!(file(&shell, cx), None);
    answer(cx, "Verwerfen");
    wait(cx);
    assert_eq!(file(&shell, cx), Some(FILE.into()));
}

#[gpui::test]
fn the_open_project_is_not_opened_again(cx: &mut TestAppContext) {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let (shell, cx, requests) = watching(cx);
    requests.push(FILE.into());
    wait(cx);
    add_track(&shell, cx);
    requests.push(FILE.into());
    wait(cx);
    assert!(!cx.has_pending_prompt());
    assert_eq!(track_count(&shell, cx), 2);
    assert!(status(&shell, cx).contains("schon offen"));
}
