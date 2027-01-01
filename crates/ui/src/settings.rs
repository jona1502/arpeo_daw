//! Modell des Einstellungsfensters ohne gpui: die Werte, ihre Änderungen und das Anwenden auf
//! den Speicher ([`Preferences`]) und die Leiste ([`crate::chrome::state::ChromeState`]).
//!
//! Die gpui Ansicht steht in [`crate::settings_view`] und zeichnet nur.

use std::path::PathBuf;

use crate::bpm_ask::BpmAnswer;
use crate::i18n::{self, CommonKey, Lang, SettingsKey};
use crate::prefs::Preferences;
use crate::song::publish::{ClickSettings, CountIn};
use crate::song::slot_choice::SlotColumn;
use crate::song::track_list::SlotWindow;
use crate::song::track_view::{TrackView, TrackViewMode};
use crate::theme::{Accent, ThemeMode};
use crate::timeline::viewport::Snap;

/// Die Werte im Fenster, so wie sie gerade gelten.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// Sprache der Oberfläche.
    pub language: Lang,
    /// Theme.
    pub theme: ThemeMode,
    /// Akzentfarbe.
    pub accent: Accent,
    /// Auto BPM an, wenn eine Sitzung beginnt.
    pub auto_bpm: bool,
    /// Loops beim Import ans Projekt Tempo anpassen.
    pub warp_import: bool,
    /// Ob überlappende Audio Clips von selbst überblendet werden.
    pub auto_crossfade: bool,
    /// Ob eine Aufnahme über vorhandenem Material eine Unterspur anlegt (ADR 0096).
    pub record_layers: bool,
    /// Standard Raster, nie [`Snap::Off`].
    pub grid: Snap,
    /// Einrasten an, wenn eine Sitzung beginnt.
    pub snap_on: bool,
    /// Gemerkte Antwort auf "BPM automatisch erkennen?", `None` heißt jedes Mal fragen.
    pub bpm_answer: Option<BpmAnswer>,
    /// Favoriten des Browsers in ihrer Reihenfolge.
    pub favorites: Vec<PathBuf>,
    /// Minuten des Audio Loggers, 0 ist aus.
    pub audio_log: u32,
    /// Eigene Plugin Ordner in ihrer Reihenfolge, nach den Standardordnern durchsucht.
    pub plugin_dirs: Vec<PathBuf>,
    /// Die Spurliste zeigt alle Insert Plätze 1 bis 10.
    pub insert_slots_all: bool,
    /// Die Spurliste zeigt alle Send Plätze A bis J.
    pub send_slots_all: bool,
    /// Beim Start nach Updates suchen.
    pub update_check: bool,
    /// Metronom und Vorzähler, auch in den Popups der Transportleiste.
    pub click: ClickSettings,
    /// Effektfenster zeigen alle Regler (ADR 0070).
    pub advanced_effects: bool,
    /// Die Piano Roll spielt angeklickte Noten.
    pub note_audition: bool,
    /// Die Übersichtsleiste unter der Zeitleiste.
    pub overview_strip: bool,
    /// Spurliste als Spalten oder Seitenleiste.
    pub track_mode: TrackViewMode,
    /// Spalte INSERTS.
    pub insert_column: bool,
    /// Spalte SENDS.
    pub send_column: bool,
}

/// Eine Änderung im Fenster.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// Sprache wählen.
    Language(Lang),
    /// Theme wählen.
    Theme(ThemeMode),
    /// Akzentfarbe wählen.
    Accent(Accent),
    /// Auto BPM Vorgabe ein oder aus.
    AutoBpm(bool),
    /// Loops beim Import ans Projekt Tempo anpassen, ein oder aus.
    WarpImport(bool),
    /// Automatische Überblendungen.
    AutoCrossfade(bool),
    /// Unterspur beim Aufnehmen über vorhandenem Material.
    RecordLayers(bool),
    /// Gemerkte Antwort ändern, `None` vergisst sie.
    BpmAnswer(Option<BpmAnswer>),
    /// Standard Raster wählen.
    Grid(Snap),
    /// Einrasten Vorgabe ein oder aus.
    SnapOn(bool),
    /// Den Favoriten an dieser Stelle entfernen.
    RemoveFavorite(usize),
    /// Länge des Audio Loggers in Minuten wählen, 0 schaltet ihn aus.
    AudioLog(u32),
    /// Einen eigenen Plugin Ordner hinzufügen (nur absolut, keine Doppelten).
    AddPluginDir(PathBuf),
    /// Den eigenen Plugin Ordner an dieser Stelle entfernen.
    RemovePluginDir(usize),
    /// Insert Plätze der Spurliste: 1-10 (`true`) oder 1-5.
    InsertSlotsAll(bool),
    /// Send Plätze der Spurliste: A-J (`true`) oder A-E.
    SendSlotsAll(bool),
    /// Beim Start nach Updates suchen, ein oder aus.
    UpdateCheck(bool),
    /// Was vor der Aufnahme gezählt wird.
    CountIn(CountIn),
    /// Auch das Abspielen zählt erst.
    CountInPlay(bool),
    /// Lautstärke des Metronoms in dB, eine der Stufen.
    ClickVolume(i8),
    /// Akzent des Metronoms auf der Eins.
    ClickAccent(bool),
    /// Alle Regler in Effektfenstern.
    AdvancedEffects(bool),
    /// Noten anhören in der Piano Roll.
    NoteAudition(bool),
    /// Übersichtsleiste unter der Zeitleiste.
    OverviewStrip(bool),
    /// Spurliste als Spalten oder Seitenleiste.
    TrackMode(TrackViewMode),
    /// Spalte INSERTS.
    InsertColumn(bool),
    /// Spalte SENDS.
    SendColumn(bool),
}

/// Name einer Akzentfarbe in der Auswahl.
pub fn accent_label(accent: Accent) -> &'static str {
    match accent {
        Accent::Orange => SettingsKey::Orange.t(),
        Accent::Green => SettingsKey::Green.t(),
    }
}

/// Die Längen zur Wahl für den Audio Logger in Minuten, 0 ist aus (Speicher je Minute: rund
/// 23 MB bei 48 kHz).
pub const AUDIO_LOG_CHOICES: [u32; 5] = [0, 1, 5, 10, 15];

/// Beschriftung einer Länge des Audio Loggers.
pub fn audio_log_label(minutes: u32) -> String {
    if minutes == 0 {
        CommonKey::Off.t().to_owned()
    } else {
        format!("{minutes} min")
    }
}

impl Settings {
    /// Liest alle Werte aus dem Speicher.
    pub fn load(prefs: &dyn Preferences) -> Self {
        Self {
            language: prefs.language(),
            theme: prefs.theme_mode(),
            accent: prefs.accent(),
            auto_bpm: prefs.auto_bpm(),
            warp_import: prefs.warp_import(),
            auto_crossfade: prefs.auto_crossfade(),
            record_layers: prefs.record_layers(),
            grid: prefs.default_grid(),
            snap_on: prefs.default_snap_on(),
            bpm_answer: prefs.bpm_answer(),
            favorites: prefs.favorites(),
            audio_log: prefs.audio_log_minutes(),
            plugin_dirs: prefs.plugin_dirs(),
            insert_slots_all: prefs.track_view().inserts_all,
            send_slots_all: prefs.track_view().sends_all,
            update_check: prefs.update_check() == Some(true),
            click: prefs.click_settings(),
            advanced_effects: prefs.advanced_effects(),
            note_audition: prefs.note_audition(),
            overview_strip: prefs.overview_strip(),
            track_mode: prefs.track_view().mode,
            insert_column: prefs.track_view().inserts,
            send_column: prefs.track_view().sends,
        }
    }

    /// Übernimmt eine geänderte Wahl des Metronoms und schreibt sie.
    fn set_click(&mut self, click: ClickSettings, prefs: &dyn Preferences) -> bool {
        if click == self.click {
            return false;
        }
        self.click = click;
        prefs.set_click_settings(click);
        true
    }

    /// Übernimmt die Änderung und schreibt sie in den Speicher. Ungültiges (Raster `Off`, ein
    /// Favorit außerhalb der Liste) ändert nichts. Gibt zurück, ob sich etwas geändert hat.
    pub fn apply(&mut self, change: &Change, prefs: &dyn Preferences) -> bool {
        match change {
            Change::Language(lang) if *lang != self.language => {
                self.language = *lang;
                i18n::set(*lang);
                prefs.set_language(*lang);
            }
            Change::Theme(mode) if *mode != self.theme => {
                self.theme = *mode;
                prefs.set_theme_mode(*mode);
            }
            Change::Accent(accent) if *accent != self.accent => {
                self.accent = *accent;
                prefs.set_accent(*accent);
            }
            Change::AutoBpm(on) if *on != self.auto_bpm => {
                self.auto_bpm = *on;
                prefs.set_auto_bpm(*on);
            }
            Change::WarpImport(on) if *on != self.warp_import => {
                self.warp_import = *on;
                prefs.set_warp_import(*on);
            }
            Change::AutoCrossfade(on) if *on != self.auto_crossfade => {
                self.auto_crossfade = *on;
                prefs.set_auto_crossfade(*on);
            }
            Change::RecordLayers(on) if *on != self.record_layers => {
                self.record_layers = *on;
                prefs.set_record_layers(*on);
            }
            Change::BpmAnswer(answer) if *answer != self.bpm_answer => {
                self.bpm_answer = *answer;
                prefs.set_bpm_answer(*answer);
            }
            Change::Grid(grid) if *grid != Snap::Off && *grid != self.grid => {
                self.grid = *grid;
                prefs.set_default_grid(*grid);
            }
            Change::SnapOn(on) if *on != self.snap_on => {
                self.snap_on = *on;
                prefs.set_default_snap_on(*on);
            }
            Change::RemoveFavorite(ix) if *ix < self.favorites.len() => {
                self.favorites.remove(*ix);
                prefs.set_favorites(&self.favorites);
            }
            Change::AudioLog(minutes)
                if *minutes != self.audio_log && AUDIO_LOG_CHOICES.contains(minutes) =>
            {
                self.audio_log = *minutes;
                prefs.set_audio_log_minutes(*minutes);
            }
            Change::AddPluginDir(dir) if dir.is_absolute() && !self.plugin_dirs.contains(dir) => {
                self.plugin_dirs.push(dir.clone());
                prefs.set_plugin_dirs(&self.plugin_dirs);
            }
            Change::RemovePluginDir(ix) if *ix < self.plugin_dirs.len() => {
                self.plugin_dirs.remove(*ix);
                prefs.set_plugin_dirs(&self.plugin_dirs);
            }
            Change::InsertSlotsAll(on) if *on != self.insert_slots_all => {
                self.insert_slots_all = *on;
                prefs.set_track_view(TrackView {
                    inserts_all: *on,
                    ..prefs.track_view()
                });
            }
            Change::SendSlotsAll(on) if *on != self.send_slots_all => {
                self.send_slots_all = *on;
                prefs.set_track_view(TrackView {
                    sends_all: *on,
                    ..prefs.track_view()
                });
            }
            Change::UpdateCheck(on) if *on != self.update_check => {
                self.update_check = *on;
                prefs.set_update_check(*on);
            }
            Change::CountIn(count_in) => {
                let click = ClickSettings {
                    count_in: *count_in,
                    ..self.click
                };
                return self.set_click(click, prefs);
            }
            Change::CountInPlay(on) => {
                let click = ClickSettings {
                    count_in_play: *on,
                    ..self.click
                };
                return self.set_click(click, prefs);
            }
            Change::ClickVolume(db) if ClickSettings::VOLUMES.contains(db) => {
                let click = ClickSettings {
                    volume_db: *db,
                    ..self.click
                };
                return self.set_click(click, prefs);
            }
            Change::ClickAccent(on) => {
                let click = ClickSettings {
                    accent: *on,
                    ..self.click
                };
                return self.set_click(click, prefs);
            }
            Change::AdvancedEffects(on) if *on != self.advanced_effects => {
                self.advanced_effects = *on;
                prefs.set_advanced_effects(*on);
            }
            Change::NoteAudition(on) if *on != self.note_audition => {
                self.note_audition = *on;
                prefs.set_note_audition(*on);
            }
            Change::OverviewStrip(on) if *on != self.overview_strip => {
                self.overview_strip = *on;
                prefs.set_overview_strip(*on);
            }
            Change::TrackMode(mode) if *mode != self.track_mode => {
                self.track_mode = *mode;
                prefs.set_track_view(TrackView {
                    mode: *mode,
                    ..prefs.track_view()
                });
            }
            Change::InsertColumn(on) if *on != self.insert_column => {
                self.insert_column = *on;
                prefs.set_track_view(TrackView {
                    inserts: *on,
                    ..prefs.track_view()
                });
            }
            Change::SendColumn(on) if *on != self.send_column => {
                self.send_column = *on;
                prefs.set_track_view(TrackView {
                    sends: *on,
                    ..prefs.track_view()
                });
            }
            _ => return false,
        }
        true
    }

    /// Das Raster, mit dem eine Sitzung beginnt: das Standard Raster oder `Off` bei
    /// ausgeschaltetem Einrasten.
    pub fn startup_snap(&self) -> Snap {
        if self.snap_on { self.grid } else { Snap::Off }
    }
}

/// Die drei Möglichkeiten für "BPM automatisch erkennen?" mit Beschriftung, in der Reihenfolge
/// der Auswahl.
pub fn bpm_answer_choices() -> [(Option<BpmAnswer>, &'static str); 3] {
    [
        (Some(BpmAnswer::Detect), SettingsKey::AnswerDetect.t()),
        (Some(BpmAnswer::Skip), SettingsKey::AnswerSkip.t()),
        (None, SettingsKey::AnswerAsk.t()),
    ]
}

/// Beschriftung der Wahl der Plätze in der Spurliste.
pub fn slot_choice_label(column: SlotColumn, all: bool) -> &'static str {
    if all {
        SlotWindow::All.text(column)
    } else {
        SlotWindow::AE.text(column)
    }
}

/// Beschriftung des Themes.
pub fn theme_label(mode: ThemeMode) -> &'static str {
    match mode {
        ThemeMode::Dark => SettingsKey::ThemeDark.t(),
        ThemeMode::Light => SettingsKey::ThemeLight.t(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prefs::MemoryPreferences;

    fn p(s: &str) -> PathBuf {
        PathBuf::from(s)
    }

    #[test]
    fn load_reads_the_defaults_of_an_empty_store() {
        let s = Settings::load(&MemoryPreferences::default());
        assert_eq!(s.theme, ThemeMode::Dark);
        assert!(s.auto_bpm && s.snap_on && s.warp_import && s.auto_crossfade);
        assert!(s.record_layers);
        assert_eq!(s.grid, Snap::DEFAULT);
        assert_eq!(s.bpm_answer, None);
        assert!(s.favorites.is_empty());
        assert_eq!(s.accent, Accent::Orange);
    }

    #[test]
    fn the_update_search_is_off_until_it_is_switched_on() {
        let prefs = MemoryPreferences::default();
        let mut s = Settings::load(&prefs);
        assert!(!s.update_check);
        assert!(!s.apply(&Change::UpdateCheck(false), &prefs));
        assert_eq!(prefs.update_check(), None, "noch nicht gefragt");
        assert!(s.apply(&Change::UpdateCheck(true), &prefs));
        assert_eq!(prefs.update_check(), Some(true));
        assert_eq!(Settings::load(&prefs), s);
    }

    #[test]
    fn the_accent_is_stored_and_read_back() {
        let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
        let prefs = MemoryPreferences::default();
        let mut s = Settings::load(&prefs);
        assert!(!s.apply(&Change::Accent(Accent::Orange), &prefs));
        assert!(s.apply(&Change::Accent(Accent::Green), &prefs));
        assert_eq!(prefs.accent(), Accent::Green);
        assert_eq!(Settings::load(&prefs), s);
        // Der Modus bleibt davon unberührt und umgekehrt.
        assert!(s.apply(&Change::Theme(ThemeMode::Light), &prefs));
        assert_eq!(prefs.accent(), Accent::Green);
        assert_eq!(accent_label(Accent::Orange), "Orange");
        assert_eq!(accent_label(Accent::Green), "Grün");
    }

    #[test]
    fn every_change_lands_in_the_model_and_in_the_store() {
        let prefs = MemoryPreferences::default();
        prefs.set_favorites(&[p("/a"), p("/b"), p("/c")]);
        let mut s = Settings::load(&prefs);
        assert!(s.apply(&Change::Theme(ThemeMode::Light), &prefs));
        assert!(s.apply(&Change::AutoBpm(false), &prefs));
        assert!(s.apply(&Change::WarpImport(false), &prefs));
        assert!(s.apply(&Change::AutoCrossfade(false), &prefs));
        assert!(s.apply(&Change::Grid(Snap::Beat), &prefs));
        assert!(s.apply(&Change::SnapOn(false), &prefs));
        assert!(s.apply(&Change::BpmAnswer(Some(BpmAnswer::Skip)), &prefs));
        assert!(s.apply(&Change::RemoveFavorite(1), &prefs));
        assert!(s.apply(&Change::InsertSlotsAll(true), &prefs));
        assert!(s.apply(&Change::SendSlotsAll(true), &prefs));
        assert!(!s.apply(&Change::SendSlotsAll(true), &prefs));
        assert!(prefs.track_view().inserts_all && prefs.track_view().sends_all);
        assert_eq!(s, Settings::load(&prefs));
        assert_eq!(s.theme, ThemeMode::Light);
        assert!(!s.auto_bpm && !s.snap_on && !s.warp_import && !s.auto_crossfade);
        assert_eq!(s.grid, Snap::Beat);
        assert_eq!(s.bpm_answer, Some(BpmAnswer::Skip));
        assert_eq!(prefs.favorites(), [p("/a"), p("/c")]);
    }

    #[test]
    fn the_audio_log_is_off_by_default_and_only_takes_listed_lengths() {
        let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
        let prefs = MemoryPreferences::default();
        let mut s = Settings::load(&prefs);
        assert_eq!(s.audio_log, 0);
        assert!(s.apply(&Change::AudioLog(5), &prefs));
        assert_eq!(prefs.audio_log_minutes(), 5);
        assert!(!s.apply(&Change::AudioLog(5), &prefs));
        assert!(!s.apply(&Change::AudioLog(7), &prefs));
        assert_eq!(s.audio_log, 5);
        assert!(s.apply(&Change::AudioLog(0), &prefs));
        assert_eq!(prefs.audio_log_minutes(), 0);
        assert_eq!(audio_log_label(0), "Aus");
        assert_eq!(audio_log_label(5), "5 min");
    }

    #[cfg(unix)]
    #[test]
    fn plugin_dirs_are_added_removed_and_stored() {
        let prefs = MemoryPreferences::default();
        let mut s = Settings::load(&prefs);
        assert!(s.plugin_dirs.is_empty());
        assert!(s.apply(&Change::AddPluginDir(p("/opt/a")), &prefs));
        assert!(s.apply(&Change::AddPluginDir(p("/opt/b")), &prefs));
        assert_eq!(prefs.plugin_dirs(), [p("/opt/a"), p("/opt/b")]);
        assert!(!s.apply(&Change::AddPluginDir(p("/opt/a")), &prefs));
        assert!(!s.apply(&Change::AddPluginDir(p("relativ")), &prefs));
        assert!(!s.apply(&Change::RemovePluginDir(2), &prefs));
        assert!(s.apply(&Change::RemovePluginDir(0), &prefs));
        assert_eq!(s.plugin_dirs, [p("/opt/b")]);
        assert_eq!(s, Settings::load(&prefs));
    }

    #[test]
    fn the_answer_can_be_reset_to_ask_every_time() {
        let prefs = MemoryPreferences::default();
        prefs.set_bpm_answer(Some(BpmAnswer::Detect));
        let mut s = Settings::load(&prefs);
        assert!(s.apply(&Change::BpmAnswer(None), &prefs));
        assert_eq!(s.bpm_answer, None);
        assert_eq!(prefs.bpm_answer(), None);
    }

    #[test]
    fn invalid_changes_and_no_ops_report_no_change() {
        let prefs = MemoryPreferences::default();
        prefs.set_favorites(&[p("/a")]);
        let mut s = Settings::load(&prefs);
        let before = s.clone();
        assert!(!s.apply(&Change::Grid(Snap::Off), &prefs));
        assert!(!s.apply(&Change::RemoveFavorite(5), &prefs));
        assert!(!s.apply(&Change::Theme(ThemeMode::Dark), &prefs));
        assert!(!s.apply(&Change::AutoBpm(true), &prefs));
        assert_eq!(s, before);
        assert_eq!(prefs.favorites(), [p("/a")]);
    }

    #[test]
    fn the_startup_snap_is_the_grid_or_off() {
        let prefs = MemoryPreferences::default();
        let mut s = Settings::load(&prefs);
        assert_eq!(s.startup_snap(), Snap::DEFAULT);
        s.apply(&Change::Grid(Snap::Triplet(16)), &prefs);
        assert_eq!(s.startup_snap(), Snap::Triplet(16));
        s.apply(&Change::SnapOn(false), &prefs);
        assert_eq!(s.startup_snap(), Snap::Off);
    }

    #[test]
    fn the_answer_choices_cover_every_state_once() {
        let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
        let choices = bpm_answer_choices();
        let answers: Vec<_> = choices.iter().map(|c| c.0).collect();
        assert!(answers.contains(&None));
        assert!(answers.contains(&Some(BpmAnswer::Detect)));
        assert!(answers.contains(&Some(BpmAnswer::Skip)));
        assert_eq!(choices[2].1, "Jedes Mal fragen");
    }

    #[test]
    fn the_scattered_settings_are_stored_by_the_window() {
        use crate::song::publish::{ClickSettings, CountIn};
        use crate::song::track_view::TrackViewMode;
        let prefs = MemoryPreferences::default();
        let mut s = Settings::load(&prefs);
        assert!(s.apply(&Change::CountIn(CountIn::TwoBars), &prefs));
        assert!(!s.apply(&Change::CountIn(CountIn::TwoBars), &prefs));
        assert!(s.apply(&Change::CountInPlay(true), &prefs));
        assert!(s.apply(&Change::ClickVolume(ClickSettings::VOLUMES[0]), &prefs));
        assert!(!s.apply(&Change::ClickVolume(7), &prefs), "keine Stufe");
        let accent = !s.click.accent;
        assert!(s.apply(&Change::ClickAccent(accent), &prefs));
        assert!(s.apply(&Change::AdvancedEffects(true), &prefs));
        assert!(s.apply(&Change::NoteAudition(false), &prefs));
        assert!(s.apply(&Change::OverviewStrip(false), &prefs));
        assert!(s.apply(&Change::TrackMode(TrackViewMode::Sidebar), &prefs));
        assert!(s.apply(&Change::InsertColumn(false), &prefs));
        assert!(s.apply(&Change::SendColumn(false), &prefs));
        assert_eq!(s, Settings::load(&prefs));
        assert_eq!(prefs.click_settings(), s.click);
        assert_eq!(prefs.click_settings().count_in, CountIn::TwoBars);
        assert!(prefs.advanced_effects() && !prefs.note_audition() && !prefs.overview_strip());
        let view = prefs.track_view();
        assert_eq!(view.mode, TrackViewMode::Sidebar);
        assert!(!view.inserts && !view.sends);
    }

    #[test]
    fn theme_labels_are_german() {
        let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
        assert_eq!(theme_label(ThemeMode::Light), "Hell");
        assert_eq!(theme_label(ThemeMode::Dark), "Dunkel");
    }
}
