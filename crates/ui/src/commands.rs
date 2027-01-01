//! Befehlsregister und unscharfe Suche ohne gpui.
//!
//! Jeder Befehl der Oberfläche hat eine stabile [`CommandId`], einen Titel, eine Kategorie und
//! Standardkürzel. Die Befehlspalette durchsucht dieses Register, die Shell bildet die Ids auf
//! ihre Aktionen ab. Neue Befehle sind eine Zeile in [`default_registry`].

use std::fmt;

use crate::i18n::{CommandKey, Lang};

/// Stabile Kennung eines Befehls, etwa `transport.toggle_play`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CommandId(pub &'static str);

impl CommandId {
    /// Die Kennung als Text.
    pub fn as_str(&self) -> &'static str {
        self.0
    }
}

/// Beschreibung eines Befehls für Suche und Anzeige.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommandInfo {
    /// Eindeutige Kennung.
    pub id: CommandId,
    /// Anzeigetitel als Schlüssel, siehe [`CommandInfo::title`].
    pub title: CommandKey,
    /// Kategorie zur Gruppierung, siehe [`CommandInfo::category`].
    pub category: CommandKey,
    /// Standardkürzel im gpui Format, etwa `ctrl-shift-p`. Leer, wenn es keines gibt.
    pub default_keys: &'static [&'static str],
}

impl CommandInfo {
    /// Der Titel in der gewählten Sprache.
    pub fn title(&self) -> &'static str {
        self.title.t()
    }

    /// Die Kategorie in der gewählten Sprache.
    pub fn category(&self) -> &'static str {
        self.category.t()
    }
}

/// Fehler beim Registrieren: die Kennung ist schon vergeben.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DuplicateCommand(pub CommandId);

impl fmt::Display for DuplicateCommand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Command {} is already registered", self.0.0)
    }
}

impl std::error::Error for DuplicateCommand {}

/// Alle bekannten Befehle in der Reihenfolge der Registrierung.
#[derive(Clone, Debug, Default)]
pub struct CommandRegistry {
    commands: Vec<CommandInfo>,
}

impl CommandRegistry {
    /// Leeres Register.
    pub fn new() -> Self {
        Self::default()
    }

    /// Nimmt einen Befehl auf. Eine doppelte Kennung wird abgelehnt, das Register bleibt dann
    /// unverändert.
    pub fn register(&mut self, info: CommandInfo) -> Result<(), DuplicateCommand> {
        if self.get(info.id).is_some() {
            return Err(DuplicateCommand(info.id));
        }
        self.commands.push(info);
        Ok(())
    }

    /// Der Befehl zur Kennung, falls bekannt.
    pub fn get(&self, id: CommandId) -> Option<&CommandInfo> {
        self.commands.iter().find(|c| c.id == id)
    }

    /// Das Register ohne den Befehl `id`.
    pub fn without(mut self, id: CommandId) -> Self {
        self.commands.retain(|c| c.id != id);
        self
    }

    /// Alle Befehle in stabiler Reihenfolge (Registrierung).
    pub fn all(&self) -> &[CommandInfo] {
        &self.commands
    }
}

/// Kennung: Wiedergabe umschalten.
pub const TRANSPORT_TOGGLE_PLAY: CommandId = CommandId("transport.toggle_play");
/// Kennung: Wiedergabe starten.
pub const TRANSPORT_PLAY: CommandId = CommandId("transport.play");
/// Kennung: Wiedergabe stoppen.
/// Kennung: Wiedergabe anhalten, der Kopf bleibt stehen.
pub const TRANSPORT_PAUSE: CommandId = CommandId("transport.pause");
/// Kennung: Wiedergabe stoppen, der Kopf springt zum Start zurück.
pub const TRANSPORT_STOP: CommandId = CommandId("transport.stop");
/// Kennung: Schleife ein oder aus.
pub const TRANSPORT_TOGGLE_LOOP: CommandId = CommandId("transport.toggle_loop");
/// Kennung: Punch In und Out ein oder aus.
pub const TRANSPORT_TOGGLE_PUNCH: CommandId = CommandId("transport.toggle_punch");
/// Kennung: Befehlspalette öffnen.
pub const VIEW_COMMAND_PALETTE: CommandId = CommandId("view.command_palette");
/// Wechselt zwischen hellem und dunklem Theme.
pub const VIEW_TOGGLE_THEME: CommandId = CommandId("view.toggle_theme");
/// Kennung: letzte Änderung zurücknehmen.
pub const EDIT_UNDO: CommandId = CommandId("edit.undo");
/// Kennung: zurückgenommene Änderung wiederholen.
pub const EDIT_REDO: CommandId = CommandId("edit.redo");
/// Befehl: die gewählten Clips ausschneiden.
pub const EDIT_CUT: CommandId = CommandId("edit.cut");
/// Befehl: die gewählten Clips kopieren.
pub const EDIT_COPY: CommandId = CommandId("edit.copy");
/// Befehl: die kopierten Clips am Abspielkopf einfügen.
pub const EDIT_PASTE: CommandId = CommandId("edit.paste");
/// Kennung: Edit Modus Grid (Clips rasten auf das Snap Raster).
pub const EDIT_MODE_GRID: CommandId = CommandId("edit.mode_grid");
/// Kennung: Edit Modus Slip (Clips frei ablegen).
pub const EDIT_MODE_SLIP: CommandId = CommandId("edit.mode_slip");
/// Kennung: Edit Modus Shuffle (spätere Clips rücken nach).
pub const EDIT_MODE_SHUFFLE: CommandId = CommandId("edit.mode_shuffle");
/// Kennung: Edit Modus Spot (Klick auf einen Clip fragt nach der Position).
pub const EDIT_MODE_SPOT: CommandId = CommandId("edit.mode_spot");
/// Kennung: gewählten Clip an eine eingetippte Position setzen.
pub const EDIT_SPOT_CLIP: CommandId = CommandId("edit.spot_clip");
/// Kennung: linke Seitenleiste ein oder aus.
pub const VIEW_TOGGLE_LEFT_DOCK: CommandId = CommandId("view.toggle_left_dock");
/// Kennung: rechte Seitenleiste ein oder aus.
pub const VIEW_TOGGLE_RIGHT_DOCK: CommandId = CommandId("view.toggle_right_dock");
/// Kennung: unteren Bereich ein oder aus.
pub const VIEW_TOGGLE_BOTTOM_DOCK: CommandId = CommandId("view.toggle_bottom_dock");
/// Kennung: Mixer im unteren Bereich zeigen oder ausblenden (F9).
pub const VIEW_MIXER: CommandId = CommandId("view.mixer");
/// Kennung: Mixer im Vollbild statt des Hauptbereichs zeigen oder schließen.
pub const VIEW_MIXER_FULL: CommandId = CommandId("view.mixer_full");
/// Kennung: Piano Roll im unteren Bereich zeigen oder ausblenden.
pub const VIEW_PIANO_ROLL: CommandId = CommandId("view.piano_roll");
/// Kennung: Ghost Notes in der Piano Roll ein oder aus.
pub const VIEW_TOGGLE_GHOSTS: CommandId = CommandId("view.toggle_ghosts");
/// Kennung: Skalen Sperre der Piano Roll ein oder aus.
pub const EDIT_TOGGLE_SCALE_LOCK: CommandId = CommandId("edit.toggle_scale_lock");
/// Kennung: gewählte Noten der Piano Roll an die Skala anpassen.
pub const EDIT_SNAP_TO_SCALE: CommandId = CommandId("edit.snap_to_scale");
/// Gewählte Noten der Piano Roll in gleiche Teile schneiden, öffnet den Dialog dafür.
pub const EDIT_SPLIT_NOTES: CommandId = CommandId("edit.split_notes");
/// Kennung: Verlauf im unteren Bereich zeigen oder ausblenden.
pub const VIEW_HISTORY: CommandId = CommandId("view.history");
/// Metering Panel im unteren Dock öffnen.
pub const VIEW_METERING: CommandId = CommandId("view.metering");
/// Akkord Panel im unteren Dock öffnen.
pub const VIEW_CHORDS: CommandId = CommandId("view.chords");
/// Kennung: zur Song Seite wechseln.
pub const VIEW_PAGE_SONG: CommandId = CommandId("view.page_song");
/// Kennung: zur Beat Seite wechseln.
pub const VIEW_PAGE_BEAT: CommandId = CommandId("view.page_beat");
/// Kennung: zwischen Song und Beat Seite wechseln.
pub const VIEW_TOGGLE_PAGE: CommandId = CommandId("view.toggle_page");
/// Kennung: Mitlaufen der Zeitleiste mit dem Abspielkopf ein oder aus.
pub const VIEW_TOGGLE_FOLLOW: CommandId = CommandId("view.toggle_follow");
/// Kennung: Übersichtsleiste unter der Zeitleiste zeigen oder ausblenden.
pub const VIEW_TOGGLE_OVERVIEW: CommandId = CommandId("view.toggle_overview");
/// Kennung: Transienten der Audio Clips in der Zeitleiste zeigen oder ausblenden.
pub const VIEW_TOGGLE_TRANSIENTS: CommandId = CommandId("view.toggle_transients");
/// Kennung: die Akkord Spur (erkannte Akkorde der Bezugsspur) in der Zeitleiste zeigen oder
/// ausblenden.
pub const VIEW_TOGGLE_CHORD_TRACK: CommandId = CommandId("view.toggle_chord_track");
/// Kennung: die Tempo Spur (Tempo Punkte und Taktart Wechsel, ADR 0041) in der Zeitleiste zeigen
/// oder ausblenden.
pub const VIEW_TOGGLE_TEMPO_TRACK: CommandId = CommandId("view.toggle_tempo_track");
/// Kennung: die Master Spur (Lautstärke und Inserts des Masters) ganz oben in der Spurliste
/// zeigen oder ausblenden.
/// Kennung: die gewählten Audio Clips an ihren Transienten teilen.
pub const EDIT_SPLIT_TRANSIENTS: CommandId = CommandId("edit.split_at_transients");
/// Kennung: die gewählten Audio Clips auf das Raster quantisieren.
pub const EDIT_QUANTIZE_AUDIO: CommandId = CommandId("edit.quantize_audio");
/// Kennung: die gewählten Audio Clips auf den Takt ausrichten (erster Taktanfang auf die
/// Taktlinie, ADR 0048).
pub const EDIT_ALIGN_TO_BEAT: CommandId = CommandId("edit.align_to_beat");
/// Kennung: die zuletzt live gespielte Phrase als MIDI Clip erfassen (ADR 0044).
pub const EDIT_CAPTURE_MIDI: CommandId = CommandId("edit.capture_midi");
/// Kennung: die Zeitleiste auf den ganzen Song zoomen.
pub const VIEW_FIT_ALL: CommandId = CommandId("view.fit_all");
/// Kennung: die Zeitleiste auf die gewählten Clips zoomen.
pub const VIEW_FIT_SELECTION: CommandId = CommandId("view.fit_selection");
/// Kennung: einen Marker am Abspielkopf setzen.
pub const MARKER_ADD: CommandId = CommandId("marker.add");
/// Kennung: zum vorigen Marker springen.
pub const MARKER_PREV: CommandId = CommandId("marker.prev");
/// Kennung: zum nächsten Marker springen.
pub const MARKER_NEXT: CommandId = CommandId("marker.next");
/// Kennung: Einstellungsfenster auf dem Reiter Audio.
pub const AUDIO_SETTINGS: CommandId = CommandId("audio.settings");
/// Kennung: Einstellungsfenster auf dem Reiter General.
pub const SETTINGS_GENERAL: CommandId = CommandId("settings.general");
/// Kennung: Einstellungsfenster auf dem Reiter Appearance.
pub const SETTINGS_APPEARANCE: CommandId = CommandId("settings.appearance");
/// Kennung: Einstellungsfenster auf dem Reiter MIDI.
pub const SETTINGS_MIDI: CommandId = CommandId("settings.midi");
/// Kennung: Einstellungsfenster auf dem Reiter Editing.
pub const SETTINGS_EDITING: CommandId = CommandId("settings.editing");
/// Kennung: Einstellungsfenster auf dem Reiter Recording.
pub const SETTINGS_RECORDING: CommandId = CommandId("settings.recording");
/// Kennung: Einstellungsfenster auf dem Reiter Plugins.
pub const SETTINGS_PLUGINS: CommandId = CommandId("settings.plugins");
/// Kennung: Einstellungsfenster auf dem zuletzt benutzten Reiter.
pub const SETTINGS_OPEN: CommandId = CommandId("settings.open");
/// Kennung: Send Spur (Bus) hinzufügen.
pub const TRACK_ADD_SEND: CommandId = CommandId("track.add_send");
/// Kennung: gewählte Spur umbenennen.
pub const TRACK_RENAME: CommandId = CommandId("track.rename");
/// Kennung: gewählte Spur duplizieren.
pub const TRACK_DUPLICATE: CommandId = CommandId("track.duplicate");
/// Kennung: Einstellungsfenster der gewählten Spur öffnen.
pub const TRACK_SETTINGS: CommandId = CommandId("track.settings");
/// Kennung: gewählte Spur löschen.
pub const TRACK_DELETE: CommandId = CommandId("track.delete");
/// Kennung: Audio Spur hinzufügen.
pub const TRACK_ADD_AUDIO: CommandId = CommandId("track.add_audio");
/// Kennung: MIDI Spur hinzufügen.
pub const TRACK_ADD_MIDI: CommandId = CommandId("track.add_midi");
/// Kennung: Übersicht der Tastenkürzel öffnen.
pub const HELP_SHORTCUTS: CommandId = CommandId("help.shortcuts");

/// Kennung: alle Spuren der Spurliste einklappen.
pub const TRACK_COLLAPSE_ALL: CommandId = CommandId("track.collapse_all");
/// Kennung: alle Spuren der Spurliste ausklappen.
pub const TRACK_EXPAND_ALL: CommandId = CommandId("track.expand_all");
/// Kennung: Demo Projekt laden.
pub const FILE_LOAD_DEMO: CommandId = CommandId("file.load_demo");
/// Kennung: den Song als Datei exportieren (ADR 0054).
pub const FILE_EXPORT: CommandId = CommandId("file.export");
/// Kennung: die Spuren einzeln als Dateien exportieren (ADR 0054).
pub const FILE_EXPORT_STEMS: CommandId = CommandId("file.export_stems");
/// Kennung: MIDI Dateien als Clips importieren (ADR 0069).
pub const FILE_IMPORT_MIDI: CommandId = CommandId("file.import_midi");
/// Kennung: die Instrumentenspuren als MIDI Datei exportieren (ADR 0069).
pub const FILE_EXPORT_MIDI: CommandId = CommandId("file.export_midi");
/// Kennung: neues, leeres Projekt anlegen.
pub const FILE_NEW_PROJECT: CommandId = CommandId("file.new_project");
/// Kennung: ein Projekt öffnen.
pub const FILE_OPEN: CommandId = CommandId("file.open");
/// Kennung: das Projekt speichern.
pub const FILE_SAVE: CommandId = CommandId("file.save");
/// Kennung: das Projekt unter einem neuen Namen speichern.
pub const FILE_SAVE_AS: CommandId = CommandId("file.save_as");
/// Das Fenster "Fehlende Dateien" (ADR 0083).
pub const FILE_MISSING: CommandId = CommandId("file.missing_files");

/// Kennung: alle Clip Anzeigen des Mixers löschen.
pub const MIXER_RESET_CLIPS: CommandId = CommandId("mixer.reset_clips");

/// Kennung: Tempo aus dem gewählten Audio Clip erkennen.
pub const TOOLS_DETECT_TEMPO: CommandId = CommandId("tools.detect_tempo");
/// Kennung: Aufnahme des Masters statt des Eingangs ein oder aus (Resampling, ADR 0030).
pub const RECORD_MASTER_TOGGLE: CommandId = CommandId("record.master_toggle");
/// Kennung: die letzten Minuten des Audio Loggers sichern (ADR 0030).
pub const TOOLS_SAVE_AUDIO_LOG: CommandId = CommandId("tools.save_audio_log");

/// Kennung: nach Updates suchen, nur mit aktivem Updater angeboten.
pub const UPDATE_CHECK: CommandId = CommandId("tools.check_updates");

/// Das Register mit allen Befehlen, die es heute gibt. Ein neuer Befehl ist eine Zeile.
pub fn default_registry() -> CommandRegistry {
    const DEFAULTS: [CommandInfo; 81] = [
        CommandInfo {
            id: TRANSPORT_TOGGLE_PLAY,
            title: CommandKey::PlayToggle,
            category: CommandKey::CatTransport,
            default_keys: &["space"],
        },
        CommandInfo {
            id: TRANSPORT_PLAY,
            title: CommandKey::Play,
            category: CommandKey::CatTransport,
            default_keys: &[],
        },
        CommandInfo {
            id: TRANSPORT_PAUSE,
            title: CommandKey::Pause,
            category: CommandKey::CatTransport,
            default_keys: &[],
        },
        CommandInfo {
            id: TRANSPORT_STOP,
            title: CommandKey::Stop,
            category: CommandKey::CatTransport,
            default_keys: &[],
        },
        CommandInfo {
            id: TRANSPORT_TOGGLE_LOOP,
            title: CommandKey::ToggleLoop,
            category: CommandKey::CatTransport,
            default_keys: &[],
        },
        CommandInfo {
            id: TRANSPORT_TOGGLE_PUNCH,
            title: CommandKey::TogglePunch,
            category: CommandKey::CatTransport,
            default_keys: &[],
        },
        CommandInfo {
            id: VIEW_COMMAND_PALETTE,
            title: CommandKey::CommandPalette,
            category: CommandKey::CatView,
            default_keys: &["ctrl-shift-p"],
        },
        CommandInfo {
            id: VIEW_TOGGLE_THEME,
            title: CommandKey::ToggleTheme,
            category: CommandKey::CatView,
            default_keys: &["ctrl-shift-t"],
        },
        CommandInfo {
            id: VIEW_TOGGLE_LEFT_DOCK,
            title: CommandKey::ToggleLeftDock,
            category: CommandKey::CatView,
            default_keys: &["ctrl-b"],
        },
        CommandInfo {
            id: VIEW_TOGGLE_RIGHT_DOCK,
            title: CommandKey::ToggleRightDock,
            category: CommandKey::CatView,
            default_keys: &[],
        },
        CommandInfo {
            id: VIEW_TOGGLE_BOTTOM_DOCK,
            title: CommandKey::ToggleBottomDock,
            category: CommandKey::CatView,
            default_keys: &["ctrl-j"],
        },
        CommandInfo {
            id: VIEW_MIXER_FULL,
            title: CommandKey::MixerFull,
            category: CommandKey::CatView,
            default_keys: &["tab"],
        },
        CommandInfo {
            id: VIEW_MIXER,
            title: CommandKey::MixerBottom,
            category: CommandKey::CatView,
            default_keys: &["f9"],
        },
        CommandInfo {
            id: VIEW_PIANO_ROLL,
            title: CommandKey::PianoRoll,
            category: CommandKey::CatView,
            default_keys: &["f7"],
        },
        CommandInfo {
            id: VIEW_TOGGLE_GHOSTS,
            title: CommandKey::ToggleGhosts,
            category: CommandKey::CatView,
            default_keys: &["ctrl-shift-g"],
        },
        CommandInfo {
            id: EDIT_TOGGLE_SCALE_LOCK,
            title: CommandKey::ToggleScaleLock,
            category: CommandKey::CatEdit,
            default_keys: &[],
        },
        CommandInfo {
            id: EDIT_SNAP_TO_SCALE,
            title: CommandKey::SnapToScale,
            category: CommandKey::CatEdit,
            default_keys: &[],
        },
        CommandInfo {
            id: EDIT_SPLIT_NOTES,
            title: CommandKey::SplitNotes,
            category: CommandKey::CatEdit,
            default_keys: &[],
        },
        CommandInfo {
            id: VIEW_HISTORY,
            title: CommandKey::History,
            category: CommandKey::CatView,
            default_keys: &[],
        },
        CommandInfo {
            id: VIEW_METERING,
            title: CommandKey::Metering,
            category: CommandKey::CatView,
            default_keys: &[],
        },
        CommandInfo {
            id: VIEW_CHORDS,
            title: CommandKey::Chords,
            category: CommandKey::CatView,
            default_keys: &[],
        },
        CommandInfo {
            id: VIEW_PAGE_SONG,
            title: CommandKey::PageSong,
            category: CommandKey::CatView,
            default_keys: &[],
        },
        CommandInfo {
            id: VIEW_PAGE_BEAT,
            title: CommandKey::PageBeat,
            category: CommandKey::CatView,
            default_keys: &[],
        },
        CommandInfo {
            id: VIEW_TOGGLE_PAGE,
            title: CommandKey::TogglePage,
            category: CommandKey::CatView,
            default_keys: &["ctrl-tab"],
        },
        CommandInfo {
            id: VIEW_TOGGLE_FOLLOW,
            title: CommandKey::ToggleFollow,
            category: CommandKey::CatView,
            default_keys: &[],
        },
        CommandInfo {
            id: VIEW_TOGGLE_OVERVIEW,
            title: CommandKey::ToggleOverview,
            category: CommandKey::CatView,
            default_keys: &[],
        },
        CommandInfo {
            id: VIEW_TOGGLE_TRANSIENTS,
            title: CommandKey::ToggleTransients,
            category: CommandKey::CatView,
            default_keys: &[],
        },
        CommandInfo {
            id: VIEW_TOGGLE_CHORD_TRACK,
            title: CommandKey::ToggleChordTrack,
            category: CommandKey::CatView,
            default_keys: &[],
        },
        CommandInfo {
            id: VIEW_TOGGLE_TEMPO_TRACK,
            title: CommandKey::ToggleTempoTrack,
            category: CommandKey::CatView,
            default_keys: &[],
        },
        CommandInfo {
            id: VIEW_FIT_ALL,
            title: CommandKey::FitAll,
            category: CommandKey::CatView,
            default_keys: &[],
        },
        CommandInfo {
            id: VIEW_FIT_SELECTION,
            title: CommandKey::FitSelection,
            category: CommandKey::CatView,
            default_keys: &[],
        },
        CommandInfo {
            id: MARKER_ADD,
            title: CommandKey::MarkerAdd,
            category: CommandKey::CatMarker,
            default_keys: &[],
        },
        CommandInfo {
            id: MARKER_PREV,
            title: CommandKey::MarkerPrev,
            category: CommandKey::CatMarker,
            default_keys: &[],
        },
        CommandInfo {
            id: MARKER_NEXT,
            title: CommandKey::MarkerNext,
            category: CommandKey::CatMarker,
            default_keys: &[],
        },
        CommandInfo {
            id: EDIT_UNDO,
            title: CommandKey::Undo,
            category: CommandKey::CatEdit,
            default_keys: &["ctrl-z"],
        },
        CommandInfo {
            id: EDIT_REDO,
            title: CommandKey::Redo,
            category: CommandKey::CatEdit,
            default_keys: &["ctrl-shift-z", "ctrl-y"],
        },
        CommandInfo {
            id: EDIT_MODE_GRID,
            title: CommandKey::ModeGrid,
            category: CommandKey::CatEdit,
            default_keys: &[],
        },
        CommandInfo {
            id: EDIT_MODE_SLIP,
            title: CommandKey::ModeSlip,
            category: CommandKey::CatEdit,
            default_keys: &[],
        },
        CommandInfo {
            id: EDIT_MODE_SHUFFLE,
            title: CommandKey::ModeShuffle,
            category: CommandKey::CatEdit,
            default_keys: &[],
        },
        CommandInfo {
            id: EDIT_MODE_SPOT,
            title: CommandKey::ModeSpot,
            category: CommandKey::CatEdit,
            default_keys: &[],
        },
        CommandInfo {
            id: EDIT_CUT,
            title: CommandKey::Cut,
            category: CommandKey::CatEdit,
            default_keys: &[],
        },
        CommandInfo {
            id: EDIT_COPY,
            title: CommandKey::Copy,
            category: CommandKey::CatEdit,
            default_keys: &[],
        },
        CommandInfo {
            id: EDIT_PASTE,
            title: CommandKey::Paste,
            category: CommandKey::CatEdit,
            default_keys: &[],
        },
        CommandInfo {
            id: EDIT_SPOT_CLIP,
            title: CommandKey::SpotClip,
            category: CommandKey::CatEdit,
            default_keys: &[],
        },
        CommandInfo {
            id: EDIT_SPLIT_TRANSIENTS,
            title: CommandKey::SplitTransients,
            category: CommandKey::CatEdit,
            default_keys: &[],
        },
        CommandInfo {
            id: EDIT_QUANTIZE_AUDIO,
            title: CommandKey::QuantizeAudio,
            category: CommandKey::CatEdit,
            default_keys: &[],
        },
        CommandInfo {
            id: EDIT_ALIGN_TO_BEAT,
            title: CommandKey::AlignToBeat,
            category: CommandKey::CatEdit,
            default_keys: &[],
        },
        CommandInfo {
            id: TRACK_ADD_AUDIO,
            title: CommandKey::AddAudioTrack,
            category: CommandKey::CatTrack,
            default_keys: &[],
        },
        CommandInfo {
            id: TRACK_ADD_MIDI,
            title: CommandKey::AddMidiTrack,
            category: CommandKey::CatTrack,
            default_keys: &[],
        },
        CommandInfo {
            id: AUDIO_SETTINGS,
            title: CommandKey::AudioSettings,
            category: CommandKey::CatAudio,
            default_keys: &[],
        },
        CommandInfo {
            id: SETTINGS_OPEN,
            title: CommandKey::Settings,
            category: CommandKey::CatSettings,
            default_keys: &["ctrl-,"],
        },
        CommandInfo {
            id: SETTINGS_GENERAL,
            title: CommandKey::SettingsGeneral,
            category: CommandKey::CatSettings,
            default_keys: &[],
        },
        CommandInfo {
            id: SETTINGS_APPEARANCE,
            title: CommandKey::SettingsAppearance,
            category: CommandKey::CatSettings,
            default_keys: &[],
        },
        CommandInfo {
            id: SETTINGS_MIDI,
            title: CommandKey::SettingsMidi,
            category: CommandKey::CatSettings,
            default_keys: &[],
        },
        CommandInfo {
            id: SETTINGS_EDITING,
            title: CommandKey::SettingsEditing,
            category: CommandKey::CatSettings,
            default_keys: &[],
        },
        CommandInfo {
            id: SETTINGS_RECORDING,
            title: CommandKey::SettingsRecording,
            category: CommandKey::CatSettings,
            default_keys: &[],
        },
        CommandInfo {
            id: SETTINGS_PLUGINS,
            title: CommandKey::SettingsPlugins,
            category: CommandKey::CatSettings,
            default_keys: &[],
        },
        CommandInfo {
            id: TOOLS_DETECT_TEMPO,
            title: CommandKey::DetectTempo,
            category: CommandKey::CatAudio,
            default_keys: &[],
        },
        CommandInfo {
            id: RECORD_MASTER_TOGGLE,
            title: CommandKey::RecordMaster,
            category: CommandKey::CatTransport,
            default_keys: &[],
        },
        CommandInfo {
            id: EDIT_CAPTURE_MIDI,
            title: CommandKey::CaptureMidi,
            category: CommandKey::CatEdit,
            default_keys: &["ctrl-shift-m"],
        },
        CommandInfo {
            id: UPDATE_CHECK,
            title: CommandKey::CheckUpdates,
            category: CommandKey::CatSettings,
            default_keys: &[],
        },
        CommandInfo {
            id: TOOLS_SAVE_AUDIO_LOG,
            title: CommandKey::SaveAudioLog,
            category: CommandKey::CatAudio,
            default_keys: &[],
        },
        CommandInfo {
            id: TRACK_ADD_SEND,
            title: CommandKey::AddSendTrack,
            category: CommandKey::CatTrack,
            default_keys: &[],
        },
        CommandInfo {
            id: TRACK_RENAME,
            title: CommandKey::RenameTrack,
            category: CommandKey::CatTrack,
            default_keys: &["f2"],
        },
        CommandInfo {
            id: TRACK_SETTINGS,
            title: CommandKey::TrackSettings,
            category: CommandKey::CatTrack,
            default_keys: &[],
        },
        CommandInfo {
            id: TRACK_DUPLICATE,
            title: CommandKey::DuplicateTrack,
            category: CommandKey::CatTrack,
            default_keys: &[],
        },
        CommandInfo {
            id: TRACK_DELETE,
            title: CommandKey::DeleteTrack,
            category: CommandKey::CatTrack,
            default_keys: &[],
        },
        CommandInfo {
            id: TRACK_COLLAPSE_ALL,
            title: CommandKey::CollapseTracks,
            category: CommandKey::CatTrack,
            default_keys: &[],
        },
        CommandInfo {
            id: TRACK_EXPAND_ALL,
            title: CommandKey::ExpandTracks,
            category: CommandKey::CatTrack,
            default_keys: &[],
        },
        CommandInfo {
            id: MIXER_RESET_CLIPS,
            title: CommandKey::ResetClips,
            category: CommandKey::CatMixer,
            default_keys: &[],
        },
        CommandInfo {
            id: HELP_SHORTCUTS,
            title: CommandKey::Shortcuts,
            category: CommandKey::CatHelp,
            default_keys: &["f1"],
        },
        CommandInfo {
            id: FILE_NEW_PROJECT,
            title: CommandKey::NewProject,
            category: CommandKey::CatFile,
            default_keys: &[],
        },
        CommandInfo {
            id: FILE_OPEN,
            title: CommandKey::Open,
            category: CommandKey::CatFile,
            default_keys: &["ctrl-o"],
        },
        CommandInfo {
            id: FILE_SAVE,
            title: CommandKey::Save,
            category: CommandKey::CatFile,
            default_keys: &["ctrl-s"],
        },
        CommandInfo {
            id: FILE_SAVE_AS,
            title: CommandKey::SaveAs,
            category: CommandKey::CatFile,
            default_keys: &["ctrl-shift-s"],
        },
        CommandInfo {
            id: FILE_MISSING,
            title: CommandKey::Missing,
            category: CommandKey::CatFile,
            default_keys: &[],
        },
        CommandInfo {
            id: FILE_LOAD_DEMO,
            title: CommandKey::LoadDemo,
            category: CommandKey::CatFile,
            default_keys: &[],
        },
        CommandInfo {
            id: FILE_EXPORT,
            title: CommandKey::Export,
            category: CommandKey::CatFile,
            default_keys: &[],
        },
        CommandInfo {
            id: FILE_EXPORT_STEMS,
            title: CommandKey::ExportStems,
            category: CommandKey::CatFile,
            default_keys: &[],
        },
        CommandInfo {
            id: FILE_IMPORT_MIDI,
            title: CommandKey::ImportMidi,
            category: CommandKey::CatFile,
            default_keys: &[],
        },
        CommandInfo {
            id: FILE_EXPORT_MIDI,
            title: CommandKey::ExportMidi,
            category: CommandKey::CatFile,
            default_keys: &[],
        },
    ];
    let mut registry = CommandRegistry::new();
    for info in DEFAULTS {
        // Die Kennungen oben sind verschieden, ein Fehler hieße nur: der Befehl fehlt.
        let _ = registry.register(info);
    }
    registry
}

/// Bewertet, wie gut `query` auf `text` passt. `None`, wenn nicht alle Zeichen der Anfrage in
/// Reihenfolge vorkommen. Je höher, desto besser. Eine leere Anfrage passt auf alles mit 0.
pub fn fuzzy_score(query: &str, text: &str) -> Option<u32> {
    const BASE: u32 = 10;
    const WORD_START: u32 = 15;
    const CONTIGUOUS: u32 = 10;
    let mut wanted = query.chars().flat_map(char::to_lowercase).peekable();
    let mut score = 0u32;
    let mut prev: Option<char> = None;
    let mut prev_matched = false;
    for c in text.chars().flat_map(char::to_lowercase) {
        let is_match = wanted.peek() == Some(&c);
        if is_match {
            wanted.next();
            score += BASE;
            if prev.is_none_or(|p| !p.is_alphanumeric()) {
                score += WORD_START;
            }
            if prev_matched {
                score += CONTIGUOUS;
            }
        }
        prev_matched = is_match;
        prev = Some(c);
    }
    wanted.peek().is_none().then_some(score)
}

/// Früherer Titel eines umbenannten Befehls, damit die Suche ihn noch findet.
fn former_title(id: CommandId) -> Option<CommandKey> {
    match id {
        EDIT_MODE_SLIP => Some(CommandKey::FormerModeSlip),
        EDIT_MODE_SHUFFLE => Some(CommandKey::FormerModeShuffle),
        EDIT_MODE_SPOT => Some(CommandKey::FormerModeSpot),
        _ => None,
    }
}

/// Der beste Treffer von `query` im Text des Schlüssels in einer der Sprachen.
fn score_of(query: &str, key: CommandKey) -> Option<u32> {
    Lang::ALL
        .into_iter()
        .filter_map(|lang| fuzzy_score(query, key.text(lang)))
        .max()
}

/// Befehle, die zur Anfrage passen, bester Treffer zuerst, bei Gleichstand nach dem Titel der
/// gewählten Sprache. Gesucht wird in den Titeln beider Sprachen und in der Kennung.
pub fn search(registry: &CommandRegistry, query: &str) -> Vec<CommandId> {
    let mut hits: Vec<(u32, &CommandInfo)> = registry
        .all()
        .iter()
        .filter_map(|c| {
            let by_title = score_of(query, c.title);
            let by_id = fuzzy_score(query, c.id.as_str());
            let by_old = former_title(c.id).and_then(|old| score_of(query, old));
            by_title.max(by_id).max(by_old).map(|score| (score, c))
        })
        .collect();
    hits.sort_by(|(sa, a), (sb, b)| sb.cmp(sa).then_with(|| a.title().cmp(b.title())));
    hits.into_iter().map(|(_, c)| c.id).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(id: &'static str, title: CommandKey) -> CommandInfo {
        CommandInfo {
            id: CommandId(id),
            title,
            category: CommandKey::CatHelp,
            default_keys: &[],
        }
    }

    #[test]
    fn duplicate_id_is_rejected_and_registry_unchanged() {
        let mut r = CommandRegistry::new();
        assert_eq!(r.register(info("a.b", CommandKey::Undo)), Ok(()));
        assert_eq!(
            r.register(info("a.b", CommandKey::Redo)),
            Err(DuplicateCommand(CommandId("a.b")))
        );
        assert_eq!(r.all().len(), 1);
        assert_eq!(
            r.get(CommandId("a.b")).map(|c| c.title),
            Some(CommandKey::Undo)
        );
    }

    #[test]
    fn order_is_stable_and_get_finds_commands() {
        let mut r = CommandRegistry::new();
        for (id, t) in [
            ("c", CommandKey::Cut),
            ("a", CommandKey::Copy),
            ("b", CommandKey::Paste),
        ] {
            assert!(r.register(info(id, t)).is_ok());
        }
        let ids: Vec<_> = r.all().iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["c", "a", "b"]);
        assert!(r.get(CommandId("zzz")).is_none());
    }

    #[test]
    fn default_registry_has_the_dock_toggles() {
        let r = default_registry();
        let keys = |id: &str| {
            r.all()
                .iter()
                .find(|c| c.id.as_str() == id)
                .map(|c| c.default_keys)
        };
        assert_eq!(keys("view.toggle_left_dock"), Some(&["ctrl-b"][..]));
        assert_eq!(keys("view.toggle_bottom_dock"), Some(&["ctrl-j"][..]));
        assert_eq!(keys("view.toggle_right_dock"), Some(&[][..]));
    }

    #[test]
    fn default_registry_has_full_mixer_on_tab_bottom_mixer_on_f9_and_piano_roll_on_f7() {
        let r = default_registry();
        let info = |id: CommandId| r.all().iter().find(|c| c.id == id).copied();
        let full = info(VIEW_MIXER_FULL).expect("full mixer");
        let mixer = info(VIEW_MIXER).expect("mixer");
        let piano = info(VIEW_PIANO_ROLL).expect("piano roll");
        assert_eq!(
            (full.title, full.default_keys, full.category),
            (CommandKey::MixerFull, &["tab"][..], CommandKey::CatView)
        );
        assert_eq!(
            (mixer.title, mixer.default_keys),
            (CommandKey::MixerBottom, &["f9"][..])
        );
        assert_eq!(
            (piano.title, piano.default_keys),
            (CommandKey::PianoRoll, &["f7"][..])
        );
        assert_eq!(mixer.category, CommandKey::CatView);
        assert_eq!(piano.category, CommandKey::CatView);
    }

    #[test]
    fn default_registry_has_cut_copy_and_paste() {
        let r = default_registry();
        for id in [EDIT_CUT, EDIT_COPY, EDIT_PASTE] {
            let info = r.get(id).expect("Befehl");
            // Die Kürzel bindet die Song Seite, im Shell Kontext nähmen sie der Piano Roll
            // die Tasten weg.
            assert!(info.default_keys.is_empty());
            assert_eq!(info.category, CommandKey::CatEdit);
        }
    }

    #[test]
    fn default_registry_has_undo_and_redo() {
        let r = default_registry();
        let keys = |id: &str| {
            r.all()
                .iter()
                .find(|c| c.id.as_str() == id)
                .map(|c| c.default_keys)
        };
        assert_eq!(keys("edit.undo"), Some(&["ctrl-z"][..]));
        assert_eq!(keys("edit.redo"), Some(&["ctrl-shift-z", "ctrl-y"][..]));
    }

    #[test]
    fn default_registry_has_add_send_track_without_a_shortcut() {
        let r = default_registry();
        let info = r.get(TRACK_ADD_SEND);
        assert_eq!(info.map(|c| c.title), Some(CommandKey::AddSendTrack));
        assert_eq!(info.map(|c| c.category), Some(CommandKey::CatTrack));
        assert_eq!(info.map(|c| c.default_keys), Some(&[][..]));
    }

    #[test]
    fn default_registry_has_add_audio_and_midi_track() {
        let r = default_registry();
        let audio = r.get(TRACK_ADD_AUDIO);
        assert_eq!(audio.map(|c| c.id.as_str()), Some("track.add_audio"));
        assert_eq!(audio.map(|c| c.title), Some(CommandKey::AddAudioTrack));
        let midi = r.get(TRACK_ADD_MIDI);
        assert_eq!(midi.map(|c| c.id.as_str()), Some("track.add_midi"));
        assert_eq!(midi.map(|c| c.title), Some(CommandKey::AddMidiTrack));
        for info in [audio, midi] {
            assert_eq!(info.map(|c| c.category), Some(CommandKey::CatTrack));
            assert_eq!(info.map(|c| c.default_keys), Some(&[][..]));
        }
    }

    #[test]
    fn default_registry_has_collapse_and_expand_all_tracks_without_shortcuts() {
        let r = default_registry();
        for (id, text, title) in [
            (
                TRACK_COLLAPSE_ALL,
                "track.collapse_all",
                CommandKey::CollapseTracks,
            ),
            (
                TRACK_EXPAND_ALL,
                "track.expand_all",
                CommandKey::ExpandTracks,
            ),
        ] {
            let info = r.get(id);
            assert_eq!(info.map(|c| c.id.as_str()), Some(text));
            assert_eq!(info.map(|c| c.title), Some(title));
            assert_eq!(info.map(|c| c.category), Some(CommandKey::CatTrack));
            assert_eq!(info.map(|c| c.default_keys), Some(&[][..]));
        }
    }

    #[test]
    fn default_registry_has_new_project_without_a_shortcut() {
        let r = default_registry();
        let info = r.get(FILE_NEW_PROJECT);
        assert_eq!(info.map(|c| c.id.as_str()), Some("file.new_project"));
        assert_eq!(info.map(|c| c.title), Some(CommandKey::NewProject));
        assert_eq!(info.map(|c| c.category), Some(CommandKey::CatFile));
        assert_eq!(info.map(|c| c.default_keys), Some(&[][..]));
    }

    #[test]
    fn default_registry_has_load_demo_project_without_a_shortcut() {
        let r = default_registry();
        let info = r.get(FILE_LOAD_DEMO);
        assert_eq!(info.map(|c| c.id.as_str()), Some("file.load_demo"));
        assert_eq!(info.map(|c| c.title), Some(CommandKey::LoadDemo));
        assert_eq!(info.map(|c| c.category), Some(CommandKey::CatFile));
        assert_eq!(info.map(|c| c.default_keys), Some(&[][..]));
    }

    #[test]
    fn default_registry_has_the_track_commands_and_only_f2_as_shortcut() {
        let r = default_registry();
        let keys = |id| r.get(id).map(|c| c.default_keys);
        assert_eq!(keys(TRACK_RENAME), Some(&["f2"][..]));
        assert_eq!(keys(TRACK_DUPLICATE), Some(&[][..]));
        assert_eq!(keys(TRACK_DELETE), Some(&[][..]));
        assert_eq!(TRACK_RENAME.as_str(), "track.rename");
        assert_eq!(TRACK_DUPLICATE.as_str(), "track.duplicate");
        assert_eq!(TRACK_DELETE.as_str(), "track.delete");
        // F2 gehört nur dem Umbenennen.
        let f2 = r
            .all()
            .iter()
            .filter(|c| c.default_keys.contains(&"f2"))
            .count();
        assert_eq!(f2, 1);
    }

    #[test]
    fn default_registry_has_the_page_commands() {
        let r = default_registry();
        let keys = |id| r.get(id).map(|c| c.default_keys);
        assert_eq!(keys(VIEW_PAGE_SONG), Some(&[][..]));
        assert_eq!(keys(VIEW_PAGE_BEAT), Some(&[][..]));
        assert_eq!(keys(VIEW_TOGGLE_PAGE), Some(&["ctrl-tab"][..]));
        // Tab gehört dem Mixer, nur ein Befehl darf die Taste haben.
        let tab = r
            .all()
            .iter()
            .filter(|c| c.default_keys.contains(&"tab"))
            .count();
        assert_eq!(tab, 1);
        for id in [VIEW_PAGE_SONG, VIEW_PAGE_BEAT, VIEW_TOGGLE_PAGE] {
            assert_eq!(r.get(id).map(|c| c.category), Some(CommandKey::CatView));
        }
    }

    #[test]
    fn default_registry_has_the_follow_and_fit_commands_without_global_keys() {
        let r = default_registry();
        for (id, text, title) in [
            (
                VIEW_TOGGLE_FOLLOW,
                "view.toggle_follow",
                CommandKey::ToggleFollow,
            ),
            (VIEW_FIT_ALL, "view.fit_all", CommandKey::FitAll),
            (
                VIEW_FIT_SELECTION,
                "view.fit_selection",
                CommandKey::FitSelection,
            ),
        ] {
            let info = r.get(id).expect("Befehl fehlt");
            assert_eq!(info.id.as_str(), text);
            assert_eq!(info.title, title);
            assert_eq!(info.category, CommandKey::CatView);
            // Die Tasten gelten nur im Kontext der Zeitleiste.
            assert!(info.default_keys.is_empty());
        }
    }

    #[test]
    fn default_registry_has_the_marker_commands_without_global_keys() {
        let r = default_registry();
        for (id, text, title) in [
            (MARKER_ADD, "marker.add", CommandKey::MarkerAdd),
            (MARKER_PREV, "marker.prev", CommandKey::MarkerPrev),
            (MARKER_NEXT, "marker.next", CommandKey::MarkerNext),
        ] {
            let info = r.get(id).expect("Befehl fehlt");
            assert_eq!(info.id.as_str(), text);
            assert_eq!(info.title, title);
            assert_eq!(info.category, CommandKey::CatMarker);
            // M, Komma und Punkt gelten nur im Kontext der Zeitleiste.
            assert!(info.default_keys.is_empty());
        }
        assert!(search(&r, "marker").contains(&MARKER_ADD));
    }

    #[test]
    fn default_registry_has_the_ghost_notes_toggle_on_ctrl_shift_g() {
        let r = default_registry();
        let info = r.get(VIEW_TOGGLE_GHOSTS).expect("Befehl fehlt");
        assert_eq!(info.id.as_str(), "view.toggle_ghosts");
        assert_eq!(info.title, CommandKey::ToggleGhosts);
        assert_eq!(info.category, CommandKey::CatView);
        assert_eq!(info.default_keys, &["ctrl-shift-g"]);
        // Kein anderer Befehl belegt dasselbe Kürzel.
        let same = r
            .all()
            .iter()
            .filter(|c| c.default_keys.contains(&"ctrl-shift-g"))
            .count();
        assert_eq!(same, 1);
        assert!(search(&r, "ghost").contains(&VIEW_TOGGLE_GHOSTS));
    }

    #[test]
    fn default_registry_has_the_scale_commands_without_keys() {
        let r = default_registry();
        for (id, text, title) in [
            (
                EDIT_TOGGLE_SCALE_LOCK,
                "edit.toggle_scale_lock",
                CommandKey::ToggleScaleLock,
            ),
            (
                EDIT_SNAP_TO_SCALE,
                "edit.snap_to_scale",
                CommandKey::SnapToScale,
            ),
        ] {
            let info = r.get(id).expect("Befehl fehlt");
            assert_eq!(info.id.as_str(), text);
            assert_eq!(info.title, title);
            assert_eq!(info.category, CommandKey::CatEdit);
            assert!(info.default_keys.is_empty());
        }
        assert!(search(&r, "skala").contains(&EDIT_SNAP_TO_SCALE));
        assert!(search(&r, "sperre").contains(&EDIT_TOGGLE_SCALE_LOCK));
    }

    #[test]
    fn default_registry_has_the_edit_modes_without_global_keys() {
        let r = default_registry();
        for (id, text, title) in [
            (EDIT_MODE_GRID, "edit.mode_grid", CommandKey::ModeGrid),
            (EDIT_MODE_SLIP, "edit.mode_slip", CommandKey::ModeSlip),
            (
                EDIT_MODE_SHUFFLE,
                "edit.mode_shuffle",
                CommandKey::ModeShuffle,
            ),
            (EDIT_MODE_SPOT, "edit.mode_spot", CommandKey::ModeSpot),
            (EDIT_SPOT_CLIP, "edit.spot_clip", CommandKey::SpotClip),
        ] {
            let info = r.get(id).expect("Befehl fehlt");
            assert_eq!(info.id.as_str(), text);
            assert_eq!(info.title, title);
            assert_eq!(info.category, CommandKey::CatEdit);
            // 1 bis 4 und P gelten nur im Kontext der Zeitleiste.
            assert!(info.default_keys.is_empty());
        }
        assert!(search(&r, "shuffle").contains(&EDIT_MODE_SHUFFLE));
        // Die alten Namen finden die Modi weiter.
        for (old, id) in [
            ("modus slip", EDIT_MODE_SLIP),
            ("modus shuffle", EDIT_MODE_SHUFFLE),
            ("modus spot", EDIT_MODE_SPOT),
            ("modus ripple", EDIT_MODE_SHUFFLE),
        ] {
            assert_eq!(search(&r, old).first(), Some(&id), "{old}");
        }
    }

    #[test]
    fn default_registry_has_the_chord_track_toggle_without_keys() {
        let r = default_registry();
        let info = r.get(VIEW_TOGGLE_CHORD_TRACK).expect("Befehl fehlt");
        assert_eq!(info.id.as_str(), "view.toggle_chord_track");
        assert_eq!(info.title, CommandKey::ToggleChordTrack);
        assert_eq!(info.category, CommandKey::CatView);
        assert!(info.default_keys.is_empty());
        assert!(search(&r, "akkord spur").contains(&VIEW_TOGGLE_CHORD_TRACK));
    }

    #[test]
    fn default_registry_has_the_tempo_track_toggle_without_keys() {
        let r = default_registry();
        let info = r.get(VIEW_TOGGLE_TEMPO_TRACK).expect("Befehl fehlt");
        assert_eq!(info.id.as_str(), "view.toggle_tempo_track");
        assert_eq!(info.title, CommandKey::ToggleTempoTrack);
        assert_eq!(info.category, CommandKey::CatView);
        assert!(info.default_keys.is_empty());
        assert!(search(&r, "tempo spur").contains(&VIEW_TOGGLE_TEMPO_TRACK));
    }

    #[test]
    fn default_registry_has_the_transient_commands_without_keys() {
        let r = default_registry();
        for (id, text, title, category) in [
            (
                VIEW_TOGGLE_TRANSIENTS,
                "view.toggle_transients",
                CommandKey::ToggleTransients,
                CommandKey::CatView,
            ),
            (
                EDIT_SPLIT_TRANSIENTS,
                "edit.split_at_transients",
                CommandKey::SplitTransients,
                CommandKey::CatEdit,
            ),
            (
                EDIT_QUANTIZE_AUDIO,
                "edit.quantize_audio",
                CommandKey::QuantizeAudio,
                CommandKey::CatEdit,
            ),
        ] {
            let info = r.get(id).expect("Befehl fehlt");
            assert_eq!(info.id.as_str(), text);
            assert_eq!(info.title, title);
            assert_eq!(info.category, category);
            assert!(info.default_keys.is_empty());
        }
        assert!(search(&r, "transient").contains(&VIEW_TOGGLE_TRANSIENTS));
        assert!(search(&r, "transient").contains(&EDIT_SPLIT_TRANSIENTS));
        assert!(search(&r, "quantis").contains(&EDIT_QUANTIZE_AUDIO));
    }

    #[test]
    fn default_registry_has_the_theme_toggle() {
        let r = default_registry();
        let theme = r
            .all()
            .iter()
            .find(|c| c.id.as_str() == "view.toggle_theme");
        assert_eq!(theme.map(|c| c.default_keys), Some(&["ctrl-shift-t"][..]));
    }

    #[test]
    fn default_registry_has_the_loop_command_without_a_global_key() {
        let r = default_registry();
        let info = r.get(TRANSPORT_TOGGLE_LOOP).expect("Befehl fehlt");
        assert_eq!(info.category, CommandKey::CatTransport);
        assert_eq!(info.title, CommandKey::ToggleLoop);
        // L gilt nur in der Zeitleiste, global bliebe es beim Tippen im Weg.
        assert!(info.default_keys.is_empty());
        assert!(search(&r, "schleife").contains(&TRANSPORT_TOGGLE_LOOP));
    }

    #[test]
    fn default_registry_has_the_punch_command_without_a_global_key() {
        let r = default_registry();
        let info = r.get(TRANSPORT_TOGGLE_PUNCH).expect("Befehl fehlt");
        assert_eq!(info.id.as_str(), "transport.toggle_punch");
        assert_eq!(info.category, CommandKey::CatTransport);
        assert!(info.default_keys.is_empty());
        assert!(search(&r, "punch").contains(&TRANSPORT_TOGGLE_PUNCH));
        assert_eq!(info.title, CommandKey::TogglePunch);
    }

    #[test]
    fn default_registry_has_the_transport_and_palette_commands() {
        let r = default_registry();
        for id in [
            TRANSPORT_TOGGLE_PLAY,
            TRANSPORT_PLAY,
            TRANSPORT_PAUSE,
            TRANSPORT_STOP,
            VIEW_COMMAND_PALETTE,
        ] {
            assert!(r.get(id).is_some(), "{} fehlt", id.as_str());
        }
        assert_eq!(
            r.get(TRANSPORT_TOGGLE_PLAY).map(|c| c.default_keys),
            Some(&["space"][..])
        );
        assert_eq!(
            r.get(VIEW_COMMAND_PALETTE).map(|c| c.default_keys),
            Some(&["ctrl-shift-p"][..])
        );
    }

    #[test]
    fn fuzzy_matches_in_order_only() {
        assert!(fuzzy_score("wst", "Wiedergabe starten").is_some());
        assert!(fuzzy_score("xw", "Wiedergabe starten").is_none());
        assert!(fuzzy_score("zzz", "Wiedergabe").is_none());
        assert!(fuzzy_score("aa", "a").is_none());
    }

    #[test]
    fn fuzzy_ignores_case_including_unicode() {
        assert!(fuzzy_score("WIE", "wiedergabe").is_some());
        assert!(fuzzy_score("befehl", "Befehlspalette").is_some());
        assert!(fuzzy_score("ÄÖ", "äöl").is_some());
    }

    #[test]
    fn word_start_beats_middle_and_contiguous_beats_scattered() {
        let start = fuzzy_score("s", "Stop");
        let middle = fuzzy_score("s", "Mist");
        assert!(start > middle, "{start:?} {middle:?}");
        let word = fuzzy_score("p", "Wiedergabe play");
        let mid = fuzzy_score("p", "Wiedergabe apl");
        assert!(word > mid, "{word:?} {mid:?}");
        let tight = fuzzy_score("ab", "xxabxx");
        let loose = fuzzy_score("ab", "xaxxbx");
        assert!(tight > loose, "{tight:?} {loose:?}");
    }

    #[test]
    fn empty_query_matches_everything_with_zero() {
        assert_eq!(fuzzy_score("", "irgendwas"), Some(0));
        assert_eq!(fuzzy_score("", ""), Some(0));
    }

    #[test]
    fn search_sorts_by_score_then_title() {
        let _lang = crate::i18n::scoped(Lang::En);
        let mut r = CommandRegistry::new();
        // "Paste clips", "Stop playback", "Start playback"
        assert!(r.register(info("z", CommandKey::Paste)).is_ok());
        assert!(r.register(info("y", CommandKey::Stop)).is_ok());
        assert!(r.register(info("x", CommandKey::Play)).is_ok());
        let ids: Vec<_> = search(&r, "s").iter().map(|c| c.as_str()).collect();
        // Wortanfang zuerst, bei Gleichstand nach Titel.
        assert_eq!(ids, ["x", "y", "z"]);
        assert_eq!(search(&r, "qqq"), Vec::<CommandId>::new());
    }

    #[test]
    fn empty_search_lists_everything_sorted_by_the_title_of_the_language() {
        let _lang = crate::i18n::scoped(Lang::En);
        let mut r = CommandRegistry::new();
        // "Start playback" / "Wiedergabe starten", "Stop playback" / "Wiedergabe stoppen"
        assert!(r.register(info("b", CommandKey::Stop)).is_ok());
        assert!(r.register(info("a", CommandKey::Play)).is_ok());
        let ids: Vec<_> = search(&r, "").iter().map(|c| c.as_str()).collect();
        assert_eq!(ids, ["a", "b"]);
    }

    #[test]
    fn default_registry_has_the_audio_settings_without_a_shortcut() {
        let registry = default_registry();
        let info = registry.get(AUDIO_SETTINGS).expect("Befehl fehlt");
        assert_eq!(info.id.as_str(), "audio.settings");
        assert_eq!(info.title, CommandKey::AudioSettings);
        assert_eq!(info.category, CommandKey::CatAudio);
        assert!(info.default_keys.is_empty());
        // Die Palette findet ihn über den Titel.
        assert!(search(&registry, "audio ein").contains(&AUDIO_SETTINGS));
    }

    #[test]
    fn default_registry_has_the_shortcut_overview_on_f1() {
        let r = default_registry();
        let info = r.get(HELP_SHORTCUTS).expect("Befehl fehlt");
        assert_eq!(info.id.as_str(), "help.shortcuts");
        assert_eq!(info.title, CommandKey::Shortcuts);
        assert_eq!(info.default_keys, &["f1"]);
        assert!(search(&r, "tastenk").contains(&HELP_SHORTCUTS));
        let f1 = r
            .all()
            .iter()
            .filter(|c| c.default_keys.contains(&"f1"))
            .count();
        assert_eq!(f1, 1);
    }

    #[test]
    fn default_registry_has_align_to_beat_without_a_shortcut() {
        let r = default_registry();
        let info = r.get(EDIT_ALIGN_TO_BEAT).expect("Befehl fehlt");
        assert_eq!(info.id.as_str(), "edit.align_to_beat");
        assert_eq!(info.title, CommandKey::AlignToBeat);
        assert_eq!(info.category, CommandKey::CatEdit);
        assert!(info.default_keys.is_empty());
        assert!(search(&r, "takt").contains(&EDIT_ALIGN_TO_BEAT));
    }

    #[test]
    fn default_registry_has_detect_tempo_without_a_shortcut() {
        let r = default_registry();
        let info = r.get(TOOLS_DETECT_TEMPO).expect("Befehl fehlt");
        assert_eq!(info.id.as_str(), "tools.detect_tempo");
        assert_eq!(info.title, CommandKey::DetectTempo);
        assert_eq!(info.category, CommandKey::CatAudio);
        assert!(info.default_keys.is_empty());
        assert!(search(&r, "tempo").contains(&TOOLS_DETECT_TEMPO));
    }

    #[test]
    fn default_registry_has_the_master_recording_switch_without_a_shortcut() {
        let r = default_registry();
        let info = r.get(RECORD_MASTER_TOGGLE).expect("Befehl fehlt");
        assert_eq!(info.id.as_str(), "record.master_toggle");
        assert!(info.default_keys.is_empty());
        assert!(search(&r, "resampl").contains(&RECORD_MASTER_TOGGLE));
    }

    #[test]
    fn default_registry_has_the_audio_log_save_without_a_shortcut() {
        let r = default_registry();
        let info = r.get(TOOLS_SAVE_AUDIO_LOG).expect("Befehl fehlt");
        assert_eq!(info.id.as_str(), "tools.save_audio_log");
        assert_eq!(info.title, CommandKey::SaveAudioLog);
        assert!(info.default_keys.is_empty());
        assert!(search(&r, "letzte min").contains(&TOOLS_SAVE_AUDIO_LOG));
    }

    #[test]
    fn default_registry_has_capture_midi_on_a_free_shortcut() {
        let r = default_registry();
        let info = r.get(EDIT_CAPTURE_MIDI).expect("Befehl fehlt");
        assert_eq!(info.id.as_str(), "edit.capture_midi");
        assert_eq!(info.title, CommandKey::CaptureMidi);
        assert_eq!(info.default_keys, &["ctrl-shift-m"]);
        assert!(search(&r, "erfass").contains(&EDIT_CAPTURE_MIDI));
        let taken = r
            .all()
            .iter()
            .filter(|c| c.default_keys.contains(&"ctrl-shift-m"))
            .count();
        assert_eq!(taken, 1);
    }

    #[test]
    fn default_registry_has_the_settings_on_ctrl_comma() {
        let r = default_registry();
        let info = r.get(SETTINGS_OPEN).expect("Befehl fehlt");
        assert_eq!(info.id.as_str(), "settings.open");
        assert_eq!(info.title, CommandKey::Settings);
        assert_eq!(info.default_keys, &["ctrl-,"]);
        assert!(search(&r, "einstell").contains(&SETTINGS_OPEN));
        let taken = r
            .all()
            .iter()
            .filter(|c| c.default_keys.contains(&"ctrl-,"))
            .count();
        assert_eq!(taken, 1);
    }

    #[test]
    fn default_registry_has_reset_clips_in_the_palette() {
        let r = default_registry();
        let info = r.get(MIXER_RESET_CLIPS).expect("Befehl fehlt");
        assert_eq!(info.id.as_str(), "mixer.reset_clips");
        assert_eq!(info.title, CommandKey::ResetClips);
        assert_eq!(info.category, CommandKey::CatMixer);
        assert!(search(&r, "clip").contains(&MIXER_RESET_CLIPS));
        assert!(search(&r, "zurücks").contains(&MIXER_RESET_CLIPS));
    }

    #[test]
    fn default_registry_has_the_history_view_without_a_shortcut() {
        let r = default_registry();
        let info = r.all().iter().find(|c| c.id.as_str() == "view.history");
        assert_eq!(info.map(|c| c.title), Some(CommandKey::History));
        assert_eq!(info.map(|c| c.category), Some(CommandKey::CatView));
        assert_eq!(info.map(|c| c.default_keys), Some(&[][..]));
    }
}
