//! Reiter des Einstellungsfensters ohne gpui (ADR 0101): ihre Namen, Befehle und das Verzeichnis
//! aller Einstellungen für die Suche. Die Texte stehen als [`SettingsKey`] in [`crate::i18n`].

use crate::commands::{
    AUDIO_SETTINGS, CommandId, HELP_SHORTCUTS, SETTINGS_APPEARANCE, SETTINGS_EDITING,
    SETTINGS_GENERAL, SETTINGS_MIDI, SETTINGS_PLUGINS, SETTINGS_RECORDING,
};
use crate::i18n::{Lang, SettingsKey};

/// Ein Reiter des Fensters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Tab {
    /// Updates und Browser.
    #[default]
    General,
    /// Theme, Akzent, Spurliste.
    Appearance,
    /// Audio Gerät und Logger.
    Audio,
    /// MIDI Gerät und Zuweisungen.
    Midi,
    /// Raster, Tempo, Blenden.
    Editing,
    /// Unterspuren, Vorzähler, Metronom.
    Recording,
    /// Plugin Ordner und Sperren.
    Plugins,
    /// Tastenkürzel.
    Shortcuts,
}

impl Tab {
    /// Alle Reiter in der Reihenfolge der Liste und des Menüs.
    pub const ALL: [Tab; 8] = [
        Tab::General,
        Tab::Appearance,
        Tab::Audio,
        Tab::Midi,
        Tab::Editing,
        Tab::Recording,
        Tab::Plugins,
        Tab::Shortcuts,
    ];

    /// Name in Liste und Menü in der gewählten Sprache.
    pub fn label(self) -> &'static str {
        self.name_key().t()
    }

    /// Der Schlüssel des Namens.
    const fn name_key(self) -> SettingsKey {
        match self {
            Tab::General => SettingsKey::TabGeneral,
            Tab::Appearance => SettingsKey::TabAppearance,
            Tab::Audio => SettingsKey::TabAudio,
            Tab::Midi => SettingsKey::TabMidi,
            Tab::Editing => SettingsKey::TabEditing,
            Tab::Recording => SettingsKey::TabRecording,
            Tab::Plugins => SettingsKey::TabPlugins,
            Tab::Shortcuts => SettingsKey::TabShortcuts,
        }
    }

    /// Kennung für die Oberfläche.
    pub const fn id(self) -> &'static str {
        match self {
            Tab::General => "general",
            Tab::Appearance => "appearance",
            Tab::Audio => "audio",
            Tab::Midi => "midi",
            Tab::Editing => "editing",
            Tab::Recording => "recording",
            Tab::Plugins => "plugins",
            Tab::Shortcuts => "shortcuts",
        }
    }

    /// Der Befehl, der das Fenster auf diesem Reiter öffnet.
    pub const fn command(self) -> CommandId {
        match self {
            Tab::General => SETTINGS_GENERAL,
            Tab::Appearance => SETTINGS_APPEARANCE,
            Tab::Audio => AUDIO_SETTINGS,
            Tab::Midi => SETTINGS_MIDI,
            Tab::Editing => SETTINGS_EDITING,
            Tab::Recording => SETTINGS_RECORDING,
            Tab::Plugins => SETTINGS_PLUGINS,
            Tab::Shortcuts => HELP_SHORTCUTS,
        }
    }

    /// Der Reiter zum Befehl.
    pub fn from_command(id: CommandId) -> Option<Tab> {
        Tab::ALL.into_iter().find(|tab| tab.command() == id)
    }
}

/// Eine Einstellung im Verzeichnis der Suche.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Reiter, auf dem sie steht.
    pub tab: Tab,
    /// Kennung der Zeile.
    pub id: &'static str,
    /// Beschriftung.
    pub label: SettingsKey,
    /// Weitere Suchwörter, nie sichtbar.
    pub words: SettingsKey,
}

const fn entry(tab: Tab, id: &'static str, label: SettingsKey, words: SettingsKey) -> Entry {
    Entry {
        tab,
        id,
        label,
        words,
    }
}

/// Alle Einstellungen in der Reihenfolge der Reiter.
pub const ENTRIES: &[Entry] = &[
    entry(
        Tab::General,
        "general-language",
        SettingsKey::LanguageRow,
        SettingsKey::WordsLanguage,
    ),
    entry(
        Tab::General,
        "general-update-check",
        SettingsKey::UpdateCheck,
        SettingsKey::WordsUpdateCheck,
    ),
    entry(
        Tab::General,
        "general-version",
        SettingsKey::Version,
        SettingsKey::WordsVersion,
    ),
    entry(
        Tab::General,
        "general-favorites",
        SettingsKey::Favorites,
        SettingsKey::WordsFavorites,
    ),
    entry(
        Tab::Appearance,
        "appearance-theme",
        SettingsKey::Theme,
        SettingsKey::WordsTheme,
    ),
    entry(
        Tab::Appearance,
        "appearance-accent",
        SettingsKey::Accent,
        SettingsKey::WordsAccent,
    ),
    entry(
        Tab::Appearance,
        "appearance-track-mode",
        SettingsKey::TrackMode,
        SettingsKey::WordsTrackMode,
    ),
    entry(
        Tab::Appearance,
        "appearance-insert-column",
        SettingsKey::InsertColumn,
        SettingsKey::WordsColumn,
    ),
    entry(
        Tab::Appearance,
        "appearance-send-column",
        SettingsKey::SendColumn,
        SettingsKey::WordsColumn,
    ),
    entry(
        Tab::Appearance,
        "appearance-inserts",
        SettingsKey::InsertSlots,
        SettingsKey::WordsInsertSlots,
    ),
    entry(
        Tab::Appearance,
        "appearance-sends",
        SettingsKey::SendSlots,
        SettingsKey::WordsSendSlots,
    ),
    entry(
        Tab::Appearance,
        "appearance-overview",
        SettingsKey::Overview,
        SettingsKey::WordsOverview,
    ),
    entry(
        Tab::Appearance,
        "appearance-advanced-effects",
        SettingsKey::AdvancedFx,
        SettingsKey::WordsAdvancedFx,
    ),
    entry(
        Tab::Audio,
        "audio-output",
        SettingsKey::AudioOutput,
        SettingsKey::WordsAudioOutput,
    ),
    entry(
        Tab::Audio,
        "audio-input",
        SettingsKey::AudioInput,
        SettingsKey::WordsAudioInput,
    ),
    entry(
        Tab::Audio,
        "audio-channels",
        SettingsKey::AudioChannels,
        SettingsKey::WordsAudioChannels,
    ),
    entry(
        Tab::Audio,
        "audio-rate",
        SettingsKey::AudioRate,
        SettingsKey::WordsAudioRate,
    ),
    entry(
        Tab::Audio,
        "audio-buffer",
        SettingsKey::AudioBuffer,
        SettingsKey::WordsAudioBuffer,
    ),
    entry(
        Tab::Audio,
        "audio-latency",
        SettingsKey::AudioLatency,
        SettingsKey::WordsAudioLatency,
    ),
    entry(
        Tab::Audio,
        "audio-dropouts",
        SettingsKey::AudioDropouts,
        SettingsKey::WordsAudioDropouts,
    ),
    entry(
        Tab::Audio,
        "audio-log",
        SettingsKey::AudioLog,
        SettingsKey::WordsAudioLog,
    ),
    entry(
        Tab::Midi,
        "midi-input",
        SettingsKey::MidiInput,
        SettingsKey::WordsMidiInput,
    ),
    entry(
        Tab::Midi,
        "midi-assignments",
        SettingsKey::MidiAssignments,
        SettingsKey::WordsMidiAssignments,
    ),
    entry(
        Tab::Editing,
        "editing-grid",
        SettingsKey::GridDefault,
        SettingsKey::WordsGridDefault,
    ),
    entry(
        Tab::Editing,
        "editing-snap",
        SettingsKey::SnapDefault,
        SettingsKey::WordsSnapDefault,
    ),
    entry(
        Tab::Editing,
        "editing-auto-bpm",
        SettingsKey::AutoBpmDefault,
        SettingsKey::WordsAutoBpm,
    ),
    entry(
        Tab::Editing,
        "editing-bpm-answer",
        SettingsKey::BpmQuestion,
        SettingsKey::WordsBpmQuestion,
    ),
    entry(
        Tab::Editing,
        "editing-warp-import",
        SettingsKey::WarpImport,
        SettingsKey::WordsWarpImport,
    ),
    entry(
        Tab::Editing,
        "editing-crossfade",
        SettingsKey::Crossfade,
        SettingsKey::WordsCrossfade,
    ),
    entry(
        Tab::Editing,
        "editing-audition",
        SettingsKey::Audition,
        SettingsKey::WordsAudition,
    ),
    entry(
        Tab::Recording,
        "recording-layers",
        SettingsKey::RecordLayers,
        SettingsKey::WordsRecordLayers,
    ),
    entry(
        Tab::Recording,
        "recording-count-in",
        SettingsKey::CountIn,
        SettingsKey::WordsCountIn,
    ),
    entry(
        Tab::Recording,
        "recording-count-in-play",
        SettingsKey::CountInPlay,
        SettingsKey::WordsCountInPlay,
    ),
    entry(
        Tab::Recording,
        "recording-click-volume",
        SettingsKey::ClickVolume,
        SettingsKey::WordsClickVolume,
    ),
    entry(
        Tab::Recording,
        "recording-click-accent",
        SettingsKey::ClickAccent,
        SettingsKey::WordsClickAccent,
    ),
    entry(
        Tab::Plugins,
        "plugins-default-dirs",
        SettingsKey::DefaultDirs,
        SettingsKey::WordsDefaultDirs,
    ),
    entry(
        Tab::Plugins,
        "plugins-own-dirs",
        SettingsKey::OwnDirs,
        SettingsKey::WordsOwnDirs,
    ),
    entry(
        Tab::Plugins,
        "plugins-scan",
        SettingsKey::ScanRow,
        SettingsKey::WordsScanRow,
    ),
    entry(
        Tab::Plugins,
        "plugins-found",
        SettingsKey::FoundPlugins,
        SettingsKey::WordsFoundPlugins,
    ),
    entry(
        Tab::Plugins,
        "plugins-blocked",
        SettingsKey::Blocked,
        SettingsKey::WordsBlocked,
    ),
    entry(
        Tab::Shortcuts,
        "shortcuts-list",
        SettingsKey::ShortcutsRow,
        SettingsKey::WordsShortcutsRow,
    ),
];

/// Die Beschriftung der Zeile `id`. Suche und Reiter nehmen dieselbe, sie steht nur hier (die
/// Zeilen der Audio Ansicht ausgenommen).
pub fn label(id: &str) -> &'static str {
    ENTRIES
        .iter()
        .find(|e| e.id == id)
        .map_or("", |e| e.label.t())
}

/// Die Einstellungen, in deren Beschriftung, Suchwörtern oder Reiter jedes Wort aus `query`
/// vorkommt, Groß und Klein egal, in beiden Sprachen. Treffer in der Beschriftung stehen zuerst.
/// Leer bei leerer Anfrage.
pub fn find(query: &str) -> Vec<&'static Entry> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    if words.is_empty() {
        return Vec::new();
    }
    let mut found: Vec<(bool, &Entry)> = ENTRIES
        .iter()
        .filter_map(|e| {
            let labels = Lang::ALL.map(|l| e.label.text(l).to_lowercase());
            let rest = Lang::ALL.map(|l| {
                format!("{} {}", e.words.text(l), e.tab.name_key().text(l)).to_lowercase()
            });
            let all = format!("{} {}", labels.join(" "), rest.join(" "));
            let hit = words.iter().all(|w| all.contains(w));
            let in_label = labels.iter().any(|l| words.iter().all(|w| l.contains(w)));
            hit.then_some((!in_label, e))
        })
        .collect();
    found.sort_by_key(|(elsewhere, _)| *elsewhere);
    found.into_iter().map(|(_, e)| e).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tab_has_entries_and_ids_are_unique() {
        for tab in Tab::ALL {
            assert!(ENTRIES.iter().any(|e| e.tab == tab), "{}", tab.label());
            assert_eq!(Tab::from_command(tab.command()), Some(tab));
        }
        for (i, e) in ENTRIES.iter().enumerate() {
            assert!(
                !ENTRIES[i + 1..].iter().any(|o| o.id == e.id),
                "{} doppelt",
                e.id
            );
        }
    }

    #[test]
    fn every_entry_has_a_label_for_its_row() {
        for e in ENTRIES {
            assert_eq!(label(e.id), e.label.t());
            assert!(!label(e.id).is_empty(), "{}", e.id);
        }
        assert_eq!(label("gibt-es-nicht"), "");
    }

    #[test]
    fn the_search_ignores_case_and_puts_label_hits_first() {
        assert!(find("").is_empty());
        assert!(find("   ").is_empty());
        assert!(find("gibt es nicht").is_empty());
        assert_eq!(find("VORZÄHL")[0].id, "recording-count-in");
        assert_eq!(find("latenz")[0].id, "audio-latency");
        let accent: Vec<&str> = find("akzent").iter().map(|e| e.id).collect();
        assert_eq!(accent, ["appearance-accent", "recording-click-accent"]);
        // Der Reiter zählt mit.
        assert!(find("midi eingang").iter().any(|e| e.id == "midi-input"));
    }
}
