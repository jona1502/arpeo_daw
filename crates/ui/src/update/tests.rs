//! Zustände und Übergänge des Updaters mit der Attrappe.

use super::mock::{MockUpdater, offer};
use super::*;

fn available(flow: &mut UpdateFlow, port: &MockUpdater) {
    assert!(flow.start_check(false));
    flow.checked(port.check(), None);
}

fn ready(port: &MockUpdater) -> UpdateFlow {
    let mut flow = UpdateFlow::default();
    available(&mut flow, port);
    let (offer, progress) = flow.start_download().expect("Angebot liegt vor");
    flow.downloaded(port.download(&offer, &progress));
    flow
}

#[test]
fn no_updater_is_off_and_never_offers_anything() {
    assert_eq!(NoUpdater.mode(), Mode::Off);
    assert_eq!(NoUpdater.check(), Ok(None));
}

#[test]
fn a_check_is_due_at_most_every_24_hours() {
    let day = CHECK_EVERY.as_secs();
    assert!(check_due(1_000, None));
    assert!(!check_due(day + 999, Some(1_000)));
    assert!(check_due(day + 1_000, Some(1_000)));
    // Eine Uhr, die zurückgestellt wurde, sperrt die Suche nicht für immer.
    assert!(check_due(1_000, Some(day * 100)));
}

#[test]
fn a_found_version_is_offered_and_only_shown_when_asked_for() {
    let port = MockUpdater::offering("0.2.0");
    let mut flow = UpdateFlow::default();
    assert!(flow.start_check(false));
    assert!(flow.checking());
    assert!(!flow.start_check(false), "es läuft schon eine");
    assert_eq!(flow.checked(port.check(), None), Outcome::Silent);
    assert_eq!(flow.phase(), &Phase::Available(offer("0.2.0")));

    assert!(flow.start_check(true));
    assert_eq!(flow.checked(port.check(), None), Outcome::Show);
}

#[test]
fn a_manual_click_during_an_automatic_check_gets_the_answer() {
    let port = MockUpdater::offering("0.2.0");
    let mut flow = UpdateFlow::default();
    assert!(flow.start_check(false));
    assert!(!flow.start_check(true));
    assert_eq!(flow.checked(port.check(), None), Outcome::Show);
}

#[test]
fn an_up_to_date_answer_is_only_told_on_a_manual_check() {
    let port = MockUpdater::default();
    let mut flow = UpdateFlow::default();
    flow.start_check(false);
    assert_eq!(flow.checked(port.check(), None), Outcome::Silent);
    flow.start_check(true);
    assert_eq!(flow.checked(port.check(), None), Outcome::UpToDate);
    assert_eq!(flow.phase(), &Phase::Idle);
}

#[test]
fn errors_are_silent_on_the_automatic_check_except_a_bad_signature() {
    let mut flow = UpdateFlow::default();
    flow.start_check(false);
    assert_eq!(
        flow.checked(Err(UpdateError::Offline), None),
        Outcome::Silent
    );
    flow.start_check(true);
    assert_eq!(
        flow.checked(Err(UpdateError::Offline), None),
        Outcome::Failed(UpdateError::Offline)
    );
    flow.start_check(false);
    assert_eq!(
        flow.checked(Err(UpdateError::Signature), None),
        Outcome::Failed(UpdateError::Signature)
    );
    assert_eq!(flow.phase(), &Phase::Idle);
}

#[test]
fn a_skipped_version_stays_quiet_but_only_that_one() {
    let port = MockUpdater::offering("0.2.0");
    let mut flow = UpdateFlow::default();
    available(&mut flow, &port);
    assert_eq!(flow.skip(), Some("0.2.0".to_owned()));
    assert_eq!(flow.phase(), &Phase::Idle);

    flow.start_check(false);
    flow.checked(port.check(), Some("0.2.0"));
    assert_eq!(flow.phase(), &Phase::Idle);
    // Wer selbst sucht, sieht sie trotzdem.
    flow.start_check(true);
    assert_eq!(flow.checked(port.check(), Some("0.2.0")), Outcome::Show);

    let next = MockUpdater::offering("0.3.0");
    let mut flow = UpdateFlow::default();
    flow.start_check(false);
    flow.checked(next.check(), Some("0.2.0"));
    assert_eq!(flow.phase(), &Phase::Available(offer("0.3.0")));
}

#[test]
fn a_download_reports_progress_and_ends_ready() {
    let port = MockUpdater::offering("0.2.0");
    let mut flow = UpdateFlow::default();
    assert!(flow.start_download().is_none(), "ohne Angebot nichts");
    available(&mut flow, &port);
    let (wanted, progress) = flow.start_download().expect("Angebot liegt vor");
    assert_eq!(flow.percent(), Some(0));
    progress.set(wanted.size / 4, wanted.size);
    assert_eq!(flow.percent(), Some(25));
    assert!(!flow.start_check(true), "während des Ladens keine Suche");
    assert!(flow.skip().is_none());
    assert_eq!(
        flow.downloaded(port.download(&wanted, &progress)),
        Outcome::Staged
    );
    assert!(matches!(
        flow.phase(),
        Phase::Ready {
            installed: false,
            ..
        }
    ));
    assert_eq!(flow.percent(), None);
}

#[test]
fn cancelling_goes_back_to_the_offer_even_if_the_download_still_succeeds() {
    let port = MockUpdater::offering("0.2.0");
    let mut flow = UpdateFlow::default();
    available(&mut flow, &port);
    let (wanted, progress) = flow.start_download().unwrap();
    flow.cancel();
    assert!(progress.cancelled());
    assert!(flow.cancelling());
    assert_eq!(
        flow.downloaded(port.download(&wanted, &Progress::default())),
        Outcome::Cancelled
    );
    assert_eq!(flow.phase(), &Phase::Available(offer("0.2.0")));
}

#[test]
fn a_failed_download_can_be_tried_again_but_a_bad_signature_drops_the_offer() {
    let port = MockUpdater::offering("0.2.0");
    let mut flow = UpdateFlow::default();
    available(&mut flow, &port);
    flow.start_download().unwrap();
    assert_eq!(
        flow.downloaded(Err(UpdateError::DiskFull)),
        Outcome::Failed(UpdateError::DiskFull)
    );
    assert_eq!(flow.phase(), &Phase::Available(offer("0.2.0")));
    flow.start_download().unwrap();
    assert_eq!(
        flow.downloaded(Err(UpdateError::Signature)),
        Outcome::Failed(UpdateError::Signature)
    );
    assert_eq!(flow.phase(), &Phase::Idle);
    assert!(flow.start_download().is_none(), "kein Weg daran vorbei");
}

#[test]
fn installing_happens_once_and_errors_lead_back() {
    let port = MockUpdater::offering("0.2.0");
    let mut flow = ready(&port);
    let staged = flow.to_install().expect("noch nicht installiert");
    assert_eq!(flow.installed(port.install(&staged)), Outcome::Silent);
    assert!(flow.to_install().is_none(), "nicht zweimal");
    assert!(matches!(
        flow.phase(),
        Phase::Ready {
            installed: true,
            ..
        }
    ));

    let mut flow = ready(&port);
    assert_eq!(
        flow.installed(Err(UpdateError::ReadOnly)),
        Outcome::Failed(UpdateError::ReadOnly)
    );
    assert!(flow.to_install().is_some(), "später noch einmal");
    flow.installed(Err(UpdateError::Signature));
    assert_eq!(flow.phase(), &Phase::Idle);
}

#[test]
fn a_manual_check_with_a_staged_update_just_shows_it() {
    let port = MockUpdater::offering("0.2.0");
    let mut flow = ready(&port);
    assert!(!flow.start_check(true));
    assert!(matches!(flow.phase(), Phase::Ready { .. }));
}

/// Setzt eine Sperre.
type Block = fn(&mut Blockers);

#[test]
fn every_blocker_has_its_reason() {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    assert_eq!(block_reason(&Blockers::default()), None);
    let all: [(Block, &str); 6] = [
        (|b| b.playing = true, "Erst die Wiedergabe stoppen"),
        (|b| b.recording = true, "Erst die Aufnahme stoppen"),
        (
            |b| b.pending_take = true,
            "Erst wird noch die Aufnahme eingelesen",
        ),
        (
            |b| b.exporting = true,
            "Erst den Export abschließen oder abbrechen",
        ),
        (
            |b| b.job = true,
            "Erst läuft noch ein Import, Dehnen oder Einfrieren",
        ),
        (|b| b.saving = true, "Erst wird noch gespeichert"),
    ];
    for (set, reason) in all {
        let mut blockers = Blockers::default();
        set(&mut blockers);
        assert_eq!(block_reason(&blockers), Some(reason));
    }
}

#[test]
fn the_size_reads_in_german() {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    assert_eq!(size_text(12_345_678), "12,4 MB");
    assert_eq!(size_text(900), "0,1 MB");
    assert_eq!(size_text(0), "0,0 MB");
}

#[test]
fn notes_are_plain_text_of_limited_length() {
    assert_eq!(notes_lines("a\r\n\r\n\tb\u{7}c"), ["a", "", "  bc"]);
    let long = "x".repeat(NOTES_MAX_CHARS * 3);
    let total: usize = notes_lines(&long).iter().map(|l| l.chars().count()).sum();
    assert!(total <= NOTES_MAX_CHARS + 1, "{total}");
    let many = "z\n".repeat(NOTES_MAX_LINES * 2);
    let lines = notes_lines(&many);
    assert_eq!(lines.len(), NOTES_MAX_LINES + 1);
    assert_eq!(lines.last().map(String::as_str), Some("…"));
}

#[test]
fn notes_lose_their_markdown_signs() {
    let notes = "## Neu seit 0.1.2\n\n- **Mixer:** neu\n  * innen\n`arpeo` a*b - c #1";
    assert_eq!(
        notes_lines(notes),
        [
            "Neu seit 0.1.2",
            "",
            "• Mixer: neu",
            "  • innen",
            "arpeo a*b - c #1"
        ]
    );
}

#[test]
fn every_error_has_a_german_text() {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    for error in [
        UpdateError::Signature,
        UpdateError::Offline,
        UpdateError::RateLimited,
        UpdateError::DiskFull,
        UpdateError::ReadOnly,
        UpdateError::MissingTool("zstd".into()),
    ] {
        assert!(!error.title().is_empty() && !error.detail().is_empty());
    }
    assert!(
        UpdateError::Signature
            .detail()
            .contains("nicht installiert")
    );
    assert!(
        UpdateError::MissingTool("zstd".into())
            .detail()
            .contains("zstd")
    );
}

#[test]
fn a_remembered_offer_shows_the_mark_again() {
    let mut flow = UpdateFlow::default();
    flow.remembered(offer("0.2.0"), Some("0.1.9"));
    assert_eq!(flow.phase(), &Phase::Available(offer("0.2.0")));
    // Was inzwischen bekannt ist, ersetzt es nicht.
    flow.remembered(offer("0.3.0"), None);
    assert_eq!(flow.phase(), &Phase::Available(offer("0.2.0")));

    let mut flow = UpdateFlow::default();
    flow.remembered(offer("0.2.0"), Some("0.2.0"));
    assert_eq!(
        flow.phase(),
        &Phase::Idle,
        "übersprungen bleibt übersprungen"
    );
}

#[test]
fn an_install_by_hand_is_told_even_after_an_automatic_check() {
    let error = UpdateError::ManualInstall("0.5.0".to_owned());
    assert!(error.detail().contains("0.5.0"));
    assert!(error.detail().contains("install.sh"));
    for (skipped, told) in [(None, true), (Some("0.5.0"), false)] {
        let mut flow = UpdateFlow::default();
        flow.start_check(false);
        let outcome = flow.checked(Err(error.clone()), skipped);
        assert_eq!(outcome == Outcome::Failed(error.clone()), told);
    }
    let mut flow = UpdateFlow::default();
    flow.start_check(true);
    assert_eq!(
        flow.checked(Err(error.clone()), Some("0.5.0")),
        Outcome::Failed(error)
    );
}

/// Die Suche läuft noch, während das gemerkte Angebot geladen wird oder schon da ist.
fn searching_while_loading(manual: bool, ready: bool) -> UpdateFlow {
    let port = MockUpdater::offering("0.2.0");
    let mut flow = UpdateFlow::default();
    flow.remembered(offer("0.2.0"), None);
    assert!(flow.start_check(manual));
    let (chosen, progress) = flow.start_download().expect("Angebot");
    if ready {
        flow.downloaded(port.download(&chosen, &progress));
    }
    flow
}

/// Eine Suche, die erst nach dem Klick auf "Herunterladen" antwortet, ändert nichts mehr.
#[test]
fn a_late_search_leaves_the_download_alone() {
    let answers = [
        Ok(Some(offer("0.3.0"))),
        Ok(None),
        Err(UpdateError::Offline),
        Err(UpdateError::Signature),
    ];
    for ready in [false, true] {
        for answer in &answers {
            let mut flow = searching_while_loading(false, ready);
            let phase = flow.phase().clone();
            let outcome = flow.checked(answer.clone(), None);
            if *answer == Err(UpdateError::Signature) {
                // Die Warnung bleibt sichtbar.
                assert_eq!(outcome, Outcome::Failed(UpdateError::Signature));
            } else {
                assert_eq!(outcome, Outcome::Silent, "{answer:?}");
            }
            assert_eq!(flow.phase(), &phase, "{answer:?}");
            assert!(flow.start_download().is_none(), "kein zweiter Download");
        }
    }
}

/// Nach "Jetzt suchen" während einer laufenden Suche öffnet ein geladenes Update seinen Dialog.
#[test]
fn a_wanted_late_search_shows_what_is_ready() {
    let mut flow = searching_while_loading(true, true);
    assert_eq!(flow.checked(Ok(Some(offer("0.3.0"))), None), Outcome::Show);
    assert!(matches!(flow.phase(), Phase::Ready { offer, .. } if offer.version == "0.2.0"));
}

#[test]
fn a_failed_restart_prepares_again() {
    let port = MockUpdater::offering("0.2.0");
    let mut flow = ready(&port);
    flow.installed(Ok(()));
    assert_eq!(flow.to_install(), None);
    flow.restart_failed();
    assert!(flow.to_install().is_some());
}
