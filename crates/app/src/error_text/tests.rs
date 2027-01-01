use super::*;
#[cfg(feature = "gui")]
use rustdaw_ui::i18n::{self, Lang};

const REASONS: [&str; 21] = [
    reason::NO_STATE_SAVE,
    reason::NO_STATE_LOAD,
    reason::NO_SUCH_PRESET,
    reason::NO_PRESET_LOAD,
    reason::NO_PRESETS,
    reason::PRESET_REJECTED,
    reason::PRESET_FOREIGN,
    reason::PRESET_DAMAGED,
    reason::UNNAMED_PRESET,
    reason::NO_WINDOW,
    reason::NEEDS_X11,
    reason::WINDOW_REFUSED,
    reason::DIALOG_OPEN,
    reason::NO_AUDIO_OUTPUT,
    reason::STATE_TOO_LARGE,
    reason::STATE_UNREADABLE,
    reason::STATE_DAMAGED,
    reason::LV2_FEATURES,
    reason::LINUX_ONLY,
    reason::ON,
    reason::OFF,
];

#[test]
fn the_english_table_says_exactly_what_the_plugin_process_sends() {
    for reason in REASONS {
        assert_eq!(plugin_detail(reason), reason);
    }
    assert_eq!(plugin_detail("dlopen: nix"), "dlopen: nix");
}

#[test]
fn lower_errors_read_english_by_default() {
    assert_eq!(load(&LoadError::Unsupported), "format not supported");
    assert_eq!(midi(&MidiError::NotMidi), "not a MIDI file");
    assert_eq!(write(&WriteError::InvalidRate), "invalid sample rate");
    assert_eq!(host(&HostError::Exited), "plugin process ended");
    assert_eq!(repair(&Repair::Chords), "overlapping chords trimmed");
}

#[cfg(feature = "gui")]
#[test]
fn lower_errors_follow_the_language() {
    let _lang = i18n::scoped(Lang::De);
    assert_eq!(load(&LoadError::Unsupported), "Format nicht unterstützt");
    assert_eq!(midi(&MidiError::NotMidi), "keine MIDI Datei");
    assert_eq!(
        host(&HostError::Failed(reason::NO_WINDOW.into())),
        "Plugin Prozess meldet: Plugin hat kein Fenster"
    );
    assert_eq!(
        project(&ProjectError::IdTooLarge(7)),
        "Kennung 7 ist zu groß"
    );
    for reason in REASONS {
        // Nur der Name eines Schalters ist in beiden Sprachen verschieden geschrieben.
        assert_ne!(plugin_detail(reason), reason);
    }
}
