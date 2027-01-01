//! Reiter des Einstellungsfensters ohne gpui (ADR 0101): ihre Namen, Befehle und das Verzeichnis
//! aller Einstellungen für die Suche. Neue Texte des Fensters stehen in [`text`], an einem Ort,
//! damit die Umstellung auf Englisch und Deutsch sie findet.

use crate::commands::{
    AUDIO_SETTINGS, CommandId, HELP_SHORTCUTS, SETTINGS_APPEARANCE, SETTINGS_EDITING,
    SETTINGS_GENERAL, SETTINGS_MIDI, SETTINGS_PLUGINS, SETTINGS_RECORDING,
};

/// Neue Texte des Fensters.
pub mod text {
    /// Titel des Fensters.
    pub const TITLE: &str = "Einstellungen";
    /// Platzhalter im Suchfeld.
    pub const SEARCH_HINT: &str = "Einstellungen suchen";
    /// Suche ohne Treffer.
    pub const NO_RESULT: &str = "Keine Einstellung gefunden";
    /// Knopf unten.
    pub const CLOSE: &str = "Schließen";

    /// Überschriften der Gruppen.
    pub const UPDATES: &str = "Updates";
    /// Favoriten des Browsers.
    pub const BROWSER: &str = "Browser";
    /// Farben.
    pub const LOOK: &str = "Farben";
    /// Die Spurliste.
    pub const TRACK_LIST: &str = "Spurliste";
    /// Weitere Ansicht.
    pub const VIEW: &str = "Ansicht";
    /// Audio Gerät.
    pub const DEVICE: &str = "Gerät";
    /// Audio Logger.
    pub const LOGGER: &str = "Logger";
    /// MIDI Gerät.
    pub const MIDI_DEVICE: &str = "Gerät";
    /// MIDI Zuweisungen.
    pub const ASSIGNMENTS: &str = "Zuweisungen";
    /// Raster.
    pub const GRID: &str = "Raster";
    /// Tempo und Import.
    pub const IMPORT: &str = "Tempo und Import";
    /// Clips und Noten.
    pub const CLIPS: &str = "Clips und Noten";
    /// Aufnahme.
    pub const TAKES: &str = "Aufnahme";
    /// Vorzählen und Metronom.
    pub const CLICK: &str = "Vorzählen und Metronom";
    /// Plugin Ordner.
    pub const FOLDERS: &str = "Ordner";
    /// Plugins.
    pub const PLUGINS: &str = "Plugins";

    /// Ohne aktiven Updater.
    pub const NO_UPDATER: &str = "Updates sind in diesem Build aus";
    /// Keine Zuweisung.
    pub const NO_ASSIGNMENT: &str =
        "Keine Zuweisungen. Rechtsklick auf einen Regler, dann \"MIDI zuweisen\".";
    /// Zuweisung entfernen.
    pub const RELEASE: &str = "Lösen";
    /// Anwenden ist während der Aufnahme gesperrt.
    pub const LOCKED: &str = "Während der Aufnahme lässt sich das Gerät nicht wechseln";
}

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

    /// Name in Liste und Menü.
    pub const fn label(self) -> &'static str {
        match self {
            Tab::General => "General",
            Tab::Appearance => "Appearance",
            Tab::Audio => "Audio",
            Tab::Midi => "MIDI",
            Tab::Editing => "Editing",
            Tab::Recording => "Recording",
            Tab::Plugins => "Plugins",
            Tab::Shortcuts => "Shortcuts",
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
    pub label: &'static str,
    /// Weitere Suchwörter.
    pub words: &'static str,
}

const fn entry(tab: Tab, id: &'static str, label: &'static str, words: &'static str) -> Entry {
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
        "general-update-check",
        "Beim Start nach Updates suchen",
        "version automatisch",
    ),
    entry(
        Tab::General,
        "general-version",
        "Version",
        "nach updates suchen update",
    ),
    entry(
        Tab::General,
        "general-favorites",
        "Favoriten im Browser",
        "ordner entfernen browser",
    ),
    entry(
        Tab::Appearance,
        "appearance-theme",
        "Theme",
        "dunkel hell farbe",
    ),
    entry(
        Tab::Appearance,
        "appearance-accent",
        "Akzentfarbe",
        "orange grün",
    ),
    entry(
        Tab::Appearance,
        "appearance-track-mode",
        "Inserts und Sends zeigen als",
        "spurliste spalten seitenleiste",
    ),
    entry(
        Tab::Appearance,
        "appearance-insert-column",
        "Spalte INSERTS",
        "spurliste",
    ),
    entry(
        Tab::Appearance,
        "appearance-send-column",
        "Spalte SENDS",
        "spurliste",
    ),
    entry(
        Tab::Appearance,
        "appearance-inserts",
        "Insert Plätze in der Spurliste",
        "1-5 1-10",
    ),
    entry(
        Tab::Appearance,
        "appearance-sends",
        "Send Plätze in der Spurliste",
        "a-e a-j",
    ),
    entry(
        Tab::Appearance,
        "appearance-overview",
        "Übersichtsleiste unter der Zeitleiste",
        "overview",
    ),
    entry(
        Tab::Appearance,
        "appearance-advanced-effects",
        "Alle Regler in Effektfenstern",
        "erweitert advanced",
    ),
    entry(
        Tab::Audio,
        "audio-output",
        "Ausgabegerät",
        "output lautsprecher",
    ),
    entry(Tab::Audio, "audio-input", "Eingabegerät", "input mikrofon"),
    entry(
        Tab::Audio,
        "audio-channels",
        "Eingangskanäle",
        "mono stereo",
    ),
    entry(Tab::Audio, "audio-rate", "Sample Rate", "hz khz"),
    entry(Tab::Audio, "audio-buffer", "Puffergröße", "buffer"),
    entry(Tab::Audio, "audio-latency", "Latenz", "gemessen"),
    entry(Tab::Audio, "audio-dropouts", "Aussetzer", "xrun"),
    entry(
        Tab::Audio,
        "audio-log",
        "Audio Logger (Master, im Speicher)",
        "letzte minuten sichern",
    ),
    entry(
        Tab::Midi,
        "midi-input",
        "MIDI Eingang",
        "keyboard gerät controller",
    ),
    entry(
        Tab::Midi,
        "midi-assignments",
        "MIDI Zuweisungen",
        "learn lösen cc controller",
    ),
    entry(Tab::Editing, "editing-grid", "Standard-Raster", "snap"),
    entry(
        Tab::Editing,
        "editing-snap",
        "Einrasten standardmäßig an",
        "snap raster",
    ),
    entry(
        Tab::Editing,
        "editing-auto-bpm",
        "Auto BPM standardmäßig an",
        "tempo",
    ),
    entry(
        Tab::Editing,
        "editing-bpm-answer",
        "BPM automatisch erkennen?",
        "tempo import",
    ),
    entry(
        Tab::Editing,
        "editing-warp-import",
        "Loops beim Import ans Projekt Tempo anpassen",
        "warp",
    ),
    entry(
        Tab::Editing,
        "editing-crossfade",
        "Überlappende Clips automatisch überblenden",
        "blenden crossfade",
    ),
    entry(
        Tab::Editing,
        "editing-audition",
        "Noten anhören",
        "piano roll tasten",
    ),
    entry(
        Tab::Recording,
        "recording-layers",
        "Aufnahme über Material legt eine Unterspur an",
        "take ebene unterspur",
    ),
    entry(
        Tab::Recording,
        "recording-count-in",
        "Vorzählen",
        "count in takt",
    ),
    entry(
        Tab::Recording,
        "recording-count-in-play",
        "Auch beim Abspielen",
        "vorzählen count in",
    ),
    entry(
        Tab::Recording,
        "recording-click-volume",
        "Metronom Lautstärke",
        "click klick",
    ),
    entry(
        Tab::Recording,
        "recording-click-accent",
        "Akzent auf der Eins",
        "metronom click",
    ),
    entry(
        Tab::Plugins,
        "plugins-default-dirs",
        "Standardordner",
        "plugin suchordner",
    ),
    entry(
        Tab::Plugins,
        "plugins-own-dirs",
        "Eigene Ordner",
        "plugin hinzufügen suchordner",
    ),
    entry(Tab::Plugins, "plugins-scan", "Suche", "neu scannen plugin"),
    entry(
        Tab::Plugins,
        "plugins-found",
        "Gefundene Plugins",
        "clap lv2 vst3",
    ),
    entry(
        Tab::Plugins,
        "plugins-blocked",
        "Gesperrt",
        "gesperrte plugins freigeben absturz",
    ),
    entry(
        Tab::Shortcuts,
        "shortcuts-list",
        "Tastenkürzel",
        "shortcuts tasten hilfe",
    ),
];

/// Die Beschriftung der Zeile `id`. Suche und Reiter nehmen dieselbe, sie steht nur hier (die
/// Zeilen der Audio Ansicht ausgenommen).
pub fn label(id: &str) -> &'static str {
    ENTRIES.iter().find(|e| e.id == id).map_or("", |e| e.label)
}

/// Die Einstellungen, in deren Beschriftung, Suchwörtern oder Reiter jedes Wort aus `query`
/// vorkommt, Groß und Klein egal. Treffer in der Beschriftung stehen zuerst. Leer bei leerer
/// Anfrage.
pub fn find(query: &str) -> Vec<&'static Entry> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    if words.is_empty() {
        return Vec::new();
    }
    let mut found: Vec<(bool, &Entry)> = ENTRIES
        .iter()
        .filter_map(|e| {
            let label = e.label.to_lowercase();
            let all = format!("{label} {} {}", e.words, e.tab.label().to_lowercase());
            let hit = words.iter().all(|w| all.contains(w));
            hit.then(|| (!words.iter().all(|w| label.contains(w)), e))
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
            assert_eq!(label(e.id), e.label);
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
