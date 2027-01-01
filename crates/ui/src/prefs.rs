//! Speicher für Einstellungen der Oberfläche ohne gpui: das Trait [`Preferences`] und sein
//! Arbeitsspeicher Ersatz.
//!
//! Wo die Einstellungen liegen, weiß `ui` nicht (kein Dateizugriff, siehe TECHSTACK): die app setzt
//! das Trait mit einer Datei um, so wie `AudioProbe` beim Audio Import.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::bpm_ask::BpmAnswer;
use crate::i18n::Lang;
use crate::mixer::full::chain_layout::DEFAULT_H;
use crate::song::publish::ClickSettings;
use crate::song::track_view::TrackView;
use crate::theme::{Accent, ThemeMode};
use crate::timeline::viewport::Snap;

/// Speicher für Einstellungen der Oberfläche. Die app setzt ihn mit einer Datei um. Der Aufruf
/// läuft im Oberflächen Thread und darf kurz blockieren, nie im Audio Thread.
pub trait Preferences {
    /// Die gemerkte Antwort, `None` heißt: immer fragen.
    fn bpm_answer(&self) -> Option<BpmAnswer>;
    /// Merkt die Antwort oder vergisst sie mit `None`.
    fn set_bpm_answer(&self, answer: Option<BpmAnswer>);
    /// Die Favoriten des Browsers in ihrer Reihenfolge.
    fn favorites(&self) -> Vec<PathBuf>;
    /// Merkt die Favoriten, ersetzt die bisherigen.
    fn set_favorites(&self, favorites: &[PathBuf]);
    /// Die zuletzt benutzten Projektdateien, die neueste zuerst.
    fn recent_projects(&self) -> Vec<PathBuf>;
    /// Merkt die zuletzt benutzten Projektdateien, ersetzt die bisherigen.
    fn set_recent_projects(&self, projects: &[PathBuf]);
    /// Die gezogenen Zeilenhöhen zur Projektdatei (ADR 0094), leer ohne eigene.
    fn row_heights(&self, project: &Path) -> String;
    /// Merkt die Zeilenhöhen zur Projektdatei, leer vergisst sie.
    fn set_row_heights(&self, project: &Path, heights: &str);
    /// Eigene Plugin Ordner in ihrer Reihenfolge, ohne Angabe keine. Sie werden nach den
    /// Standardordnern nach Plugins durchsucht.
    fn plugin_dirs(&self) -> Vec<PathBuf>;
    /// Merkt die eigenen Plugin Ordner, ersetzt die bisherigen.
    fn set_plugin_dirs(&self, dirs: &[PathBuf]);
    /// Das Theme beim Start, ohne Angabe das dunkle.
    fn theme_mode(&self) -> ThemeMode;
    /// Merkt das Theme.
    fn set_theme_mode(&self, mode: ThemeMode);
    /// Die Akzentfarbe, ohne Angabe Orange.
    fn accent(&self) -> Accent;
    /// Merkt die Akzentfarbe.
    fn set_accent(&self, accent: Accent);
    /// Auto BPM beim Start, ohne Angabe an.
    fn auto_bpm(&self) -> bool;
    /// Merkt, ob Auto BPM beim Start an ist.
    fn set_auto_bpm(&self, on: bool);
    /// Ob importierte Loops ans Projekt Tempo angepasst werden, ohne Angabe an.
    fn warp_import(&self) -> bool;
    /// Merkt, ob importierte Loops ans Projekt Tempo angepasst werden.
    fn set_warp_import(&self, on: bool);
    /// Ob überlappende Audio Clips von selbst überblendet werden, ohne Angabe an.
    fn auto_crossfade(&self) -> bool;
    /// Merkt, ob überlappende Clips von selbst überblendet werden.
    fn set_auto_crossfade(&self, on: bool);
    /// Ob eine Aufnahme über vorhandenem Material eine Unterspur anlegt (ADR 0096), ohne
    /// Angabe ja.
    fn record_layers(&self) -> bool;
    /// Merkt sich die Wahl.
    fn set_record_layers(&self, on: bool);
    /// Das Standard Raster neuer Sitzungen, nie [`Snap::Off`], ohne Angabe [`Snap::DEFAULT`].
    fn default_grid(&self) -> Snap;
    /// Merkt das Standard Raster. [`Snap::Off`] ist kein Raster und wird übergangen.
    fn set_default_grid(&self, grid: Snap);
    /// Ob das Einrasten in neuen Sitzungen an ist, ohne Angabe an.
    fn default_snap_on(&self) -> bool;
    /// Merkt, ob das Einrasten in neuen Sitzungen an ist.
    fn set_default_snap_on(&self, on: bool);
    /// Die Ansicht der Spurliste (Spalten Inserts und Sends, Spalten oder Seitenleiste), ohne
    /// Angabe [`TrackView::default`].
    fn track_view(&self) -> TrackView;
    /// Merkt die Ansicht der Spurliste.
    fn set_track_view(&self, view: TrackView);
    /// Ob die Plugin Reihe im Vollbild Mixer aufgeklappt ist, ohne Angabe ja.
    fn mixer_chain_open(&self) -> bool;
    /// Merkt, ob die Plugin Reihe aufgeklappt ist.
    fn set_mixer_chain_open(&self, open: bool);
    /// Höhe der Plugin Reihe in Pixeln, ohne Angabe [`DEFAULT_H`].
    fn mixer_chain_height(&self) -> u32;
    /// Merkt die Höhe der Plugin Reihe.
    fn set_mixer_chain_height(&self, height: u32);
    /// Ob die Übersichtsleiste unter der Zeitleiste sichtbar ist, ohne Angabe ja.
    fn overview_strip(&self) -> bool;
    /// Merkt, ob die Übersichtsleiste sichtbar ist.
    fn set_overview_strip(&self, on: bool);
    /// Lautstärke und Akzent des Metronoms und der Vorzähler, ohne Angabe [`ClickSettings::default`].
    fn click_settings(&self) -> ClickSettings;
    /// Merkt Lautstärke und Akzent des Metronoms.
    fn set_click_settings(&self, click: ClickSettings);
    /// Minuten, die der Audio Logger vom Master mitschneidet, 0 ist aus (Vorgabe, ADR 0030).
    fn audio_log_minutes(&self) -> u32;
    /// Merkt die Länge des Audio Loggers, 0 schaltet ihn aus.
    fn set_audio_log_minutes(&self, minutes: u32);
    /// Ob Effektfenster mit einfacher Ansicht alle Regler zeigen, ohne Angabe nein (ADR 0070).
    fn advanced_effects(&self) -> bool;
    /// Merkt die Ansicht der Effektfenster.
    fn set_advanced_effects(&self, on: bool);
    /// Ob die Piano Roll angeklickte Tasten und Noten spielt, ohne Angabe ja.
    fn note_audition(&self) -> bool;
    /// Merkt den Schalter "Noten anhören" der Piano Roll.
    fn set_note_audition(&self, on: bool);
    /// Ob beim Start nach Updates gesucht wird, `None` heißt noch nie gefragt.
    fn update_check(&self) -> Option<bool>;
    /// Merkt die Antwort.
    fn set_update_check(&self, on: bool);
    /// Wann zuletzt gesucht wurde, in Sekunden seit 1970.
    fn update_checked_at(&self) -> Option<u64>;
    /// Merkt den Zeitpunkt der Suche.
    fn set_update_checked_at(&self, secs: u64);
    /// Die übersprungene Version.
    fn update_skipped(&self) -> Option<String>;
    /// Merkt die übersprungene Version.
    fn set_update_skipped(&self, version: &str);
    /// Sprache der Oberfläche, ohne Wahl Englisch.
    fn language(&self) -> Lang;
    /// Merkt die Sprache.
    fn set_language(&self, lang: Lang);
}

/// Speicher nur im Arbeitsspeicher: Vorgabe ohne app, Mock Engine und Tests.
#[derive(Debug)]
pub struct MemoryPreferences {
    bpm: Cell<Option<BpmAnswer>>,
    favorites: RefCell<Vec<PathBuf>>,
    recent: RefCell<Vec<PathBuf>>,
    plugin_dirs: RefCell<Vec<PathBuf>>,
    theme: Cell<ThemeMode>,
    accent: Cell<Accent>,
    auto_bpm: Cell<bool>,
    warp_import: Cell<bool>,
    crossfade: Cell<bool>,
    record_layers: Cell<bool>,
    grid: Cell<Snap>,
    snap_on: Cell<bool>,
    track_view: Cell<TrackView>,
    chain_open: Cell<bool>,
    chain_height: Cell<u32>,
    overview: Cell<bool>,
    click: Cell<ClickSettings>,
    audio_log: Cell<u32>,
    advanced_effects: Cell<bool>,
    note_audition: Cell<bool>,
    row_heights: RefCell<HashMap<PathBuf, String>>,
    update_check: Cell<Option<bool>>,
    update_checked: Cell<Option<u64>>,
    update_skipped: RefCell<Option<String>>,
    language: Cell<Lang>,
}

impl Default for MemoryPreferences {
    fn default() -> Self {
        Self {
            row_heights: RefCell::default(),
            update_check: Cell::default(),
            update_checked: Cell::default(),
            update_skipped: RefCell::default(),
            language: Cell::default(),
            bpm: Cell::new(None),
            favorites: RefCell::new(Vec::new()),
            recent: RefCell::new(Vec::new()),
            plugin_dirs: RefCell::new(Vec::new()),
            theme: Cell::new(ThemeMode::default()),
            accent: Cell::default(),
            auto_bpm: Cell::new(true),
            warp_import: Cell::new(true),
            crossfade: Cell::new(true),
            record_layers: Cell::new(true),
            grid: Cell::new(Snap::DEFAULT),
            snap_on: Cell::new(true),
            track_view: Cell::new(TrackView::default()),
            chain_open: Cell::new(true),
            chain_height: Cell::new(DEFAULT_H as u32),
            click: Cell::new(ClickSettings::default()),
            overview: Cell::new(true),
            audio_log: Cell::new(0),
            advanced_effects: Cell::new(false),
            note_audition: Cell::new(true),
        }
    }
}

impl Preferences for MemoryPreferences {
    fn bpm_answer(&self) -> Option<BpmAnswer> {
        self.bpm.get()
    }

    fn set_bpm_answer(&self, answer: Option<BpmAnswer>) {
        self.bpm.set(answer);
    }

    fn favorites(&self) -> Vec<PathBuf> {
        self.favorites.borrow().clone()
    }

    fn set_favorites(&self, favorites: &[PathBuf]) {
        *self.favorites.borrow_mut() = favorites.to_vec();
    }

    fn recent_projects(&self) -> Vec<PathBuf> {
        self.recent.borrow().clone()
    }

    fn set_recent_projects(&self, projects: &[PathBuf]) {
        *self.recent.borrow_mut() = projects.to_vec();
    }

    fn plugin_dirs(&self) -> Vec<PathBuf> {
        self.plugin_dirs.borrow().clone()
    }

    fn set_plugin_dirs(&self, dirs: &[PathBuf]) {
        *self.plugin_dirs.borrow_mut() = dirs.to_vec();
    }

    fn theme_mode(&self) -> ThemeMode {
        self.theme.get()
    }

    fn set_theme_mode(&self, mode: ThemeMode) {
        self.theme.set(mode);
    }

    fn accent(&self) -> Accent {
        self.accent.get()
    }

    fn set_accent(&self, accent: Accent) {
        self.accent.set(accent);
    }

    fn auto_bpm(&self) -> bool {
        self.auto_bpm.get()
    }

    fn set_auto_bpm(&self, on: bool) {
        self.auto_bpm.set(on);
    }

    fn warp_import(&self) -> bool {
        self.warp_import.get()
    }

    fn set_warp_import(&self, on: bool) {
        self.warp_import.set(on);
    }

    fn auto_crossfade(&self) -> bool {
        self.crossfade.get()
    }

    fn set_auto_crossfade(&self, on: bool) {
        self.crossfade.set(on);
    }

    fn row_heights(&self, project: &Path) -> String {
        let heights = self.row_heights.borrow();
        heights.get(project).cloned().unwrap_or_default()
    }

    fn set_row_heights(&self, project: &Path, heights: &str) {
        let mut all = self.row_heights.borrow_mut();
        if heights.is_empty() {
            all.remove(project);
        } else {
            all.insert(project.to_path_buf(), heights.to_owned());
        }
    }

    fn record_layers(&self) -> bool {
        self.record_layers.get()
    }

    fn set_record_layers(&self, on: bool) {
        self.record_layers.set(on);
    }

    fn default_grid(&self) -> Snap {
        self.grid.get()
    }

    fn set_default_grid(&self, grid: Snap) {
        if grid != Snap::Off {
            self.grid.set(grid);
        }
    }

    fn default_snap_on(&self) -> bool {
        self.snap_on.get()
    }

    fn set_default_snap_on(&self, on: bool) {
        self.snap_on.set(on);
    }

    fn track_view(&self) -> TrackView {
        self.track_view.get()
    }

    fn set_track_view(&self, view: TrackView) {
        self.track_view.set(view);
    }

    fn mixer_chain_open(&self) -> bool {
        self.chain_open.get()
    }

    fn set_mixer_chain_open(&self, open: bool) {
        self.chain_open.set(open);
    }

    fn mixer_chain_height(&self) -> u32 {
        self.chain_height.get()
    }

    fn set_mixer_chain_height(&self, height: u32) {
        self.chain_height.set(height);
    }

    fn click_settings(&self) -> ClickSettings {
        self.click.get()
    }

    fn set_click_settings(&self, click: ClickSettings) {
        self.click.set(click);
    }

    fn overview_strip(&self) -> bool {
        self.overview.get()
    }

    fn set_overview_strip(&self, on: bool) {
        self.overview.set(on);
    }

    fn advanced_effects(&self) -> bool {
        self.advanced_effects.get()
    }

    fn set_advanced_effects(&self, on: bool) {
        self.advanced_effects.set(on);
    }

    fn note_audition(&self) -> bool {
        self.note_audition.get()
    }

    fn set_note_audition(&self, on: bool) {
        self.note_audition.set(on);
    }

    fn update_check(&self) -> Option<bool> {
        self.update_check.get()
    }

    fn set_update_check(&self, on: bool) {
        self.update_check.set(Some(on));
    }

    fn update_checked_at(&self) -> Option<u64> {
        self.update_checked.get()
    }

    fn set_update_checked_at(&self, secs: u64) {
        self.update_checked.set(Some(secs));
    }

    fn update_skipped(&self) -> Option<String> {
        self.update_skipped.borrow().clone()
    }

    fn set_update_skipped(&self, version: &str) {
        *self.update_skipped.borrow_mut() = Some(version.to_owned());
    }

    fn language(&self) -> Lang {
        self.language.get()
    }

    fn set_language(&self, lang: Lang) {
        self.language.set(lang);
    }

    fn audio_log_minutes(&self) -> u32 {
        self.audio_log.get()
    }

    fn set_audio_log_minutes(&self, minutes: u32) {
        self.audio_log.set(minutes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_preferences_start_with_the_defaults() {
        let prefs = MemoryPreferences::default();
        assert_eq!(prefs.theme_mode(), ThemeMode::Dark);
        assert!(prefs.auto_bpm());
        assert_eq!(prefs.default_grid(), Snap::DEFAULT);
        assert!(prefs.default_snap_on());
    }

    #[test]
    fn memory_preferences_keep_every_setting_apart() {
        let prefs = MemoryPreferences::default();
        prefs.set_theme_mode(ThemeMode::Light);
        prefs.set_auto_bpm(false);
        prefs.set_default_grid(Snap::Triplet(8));
        prefs.set_default_snap_on(false);
        prefs.set_bpm_answer(Some(BpmAnswer::Detect));
        assert_eq!(prefs.theme_mode(), ThemeMode::Light);
        assert!(!prefs.auto_bpm());
        assert_eq!(prefs.default_grid(), Snap::Triplet(8));
        assert!(!prefs.default_snap_on());
        assert_eq!(prefs.bpm_answer(), Some(BpmAnswer::Detect));
    }

    #[test]
    fn memory_preferences_keep_the_track_view() {
        use crate::song::track_view::TrackViewMode;
        let prefs = MemoryPreferences::default();
        assert_eq!(prefs.track_view(), TrackView::default());
        let view = TrackView {
            inserts: false,
            sends: true,
            mode: TrackViewMode::Sidebar,
            inserts_all: true,
            sends_all: false,
            ..TrackView::default()
        };
        prefs.set_track_view(view);
        prefs.set_auto_bpm(false);
        assert_eq!(prefs.track_view(), view);
    }

    #[test]
    fn memory_preferences_keep_the_click_settings() {
        use crate::song::publish::CountIn;
        let prefs = MemoryPreferences::default();
        assert_eq!(prefs.click_settings(), ClickSettings::default());
        let quiet = ClickSettings {
            volume_db: -6,
            accent: false,
            count_in: CountIn::ThreeBeats,
            count_in_play: true,
        };
        prefs.set_click_settings(quiet);
        assert_eq!(prefs.click_settings(), quiet);
    }

    #[test]
    fn memory_preferences_keep_the_update_settings() {
        let prefs = MemoryPreferences::default();
        assert_eq!(prefs.update_check(), None, "noch nie gefragt");
        assert_eq!(prefs.update_checked_at(), None);
        assert_eq!(prefs.update_skipped(), None);
        prefs.set_update_check(false);
        prefs.set_update_checked_at(1_700_000_000);
        prefs.set_update_skipped("0.2.0");
        assert_eq!(prefs.update_check(), Some(false));
        assert_eq!(prefs.update_checked_at(), Some(1_700_000_000));
        assert_eq!(prefs.update_skipped().as_deref(), Some("0.2.0"));
    }

    #[test]
    fn memory_preferences_ignore_snap_off_as_default_grid() {
        let prefs = MemoryPreferences::default();
        prefs.set_default_grid(Snap::Bar);
        prefs.set_default_grid(Snap::Off);
        assert_eq!(prefs.default_grid(), Snap::Bar);
    }

    #[test]
    fn memory_preferences_store_and_forget() {
        let prefs = MemoryPreferences::default();
        assert_eq!(prefs.bpm_answer(), None);
        prefs.set_bpm_answer(Some(BpmAnswer::Skip));
        assert_eq!(prefs.bpm_answer(), Some(BpmAnswer::Skip));
        prefs.set_bpm_answer(None);
        assert_eq!(prefs.bpm_answer(), None);
    }

    #[test]
    fn memory_preferences_keep_plugin_dirs_apart_from_favorites() {
        let prefs = MemoryPreferences::default();
        assert!(prefs.plugin_dirs().is_empty());
        prefs.set_plugin_dirs(&[PathBuf::from("/p"), PathBuf::from("/q")]);
        prefs.set_favorites(&[PathBuf::from("/f")]);
        assert_eq!(
            prefs.plugin_dirs(),
            [PathBuf::from("/p"), PathBuf::from("/q")]
        );
        assert_eq!(prefs.favorites(), [PathBuf::from("/f")]);
        prefs.set_plugin_dirs(&[]);
        assert!(prefs.plugin_dirs().is_empty());
    }

    #[test]
    fn memory_preferences_keep_favorites_apart_from_the_answer() {
        let prefs = MemoryPreferences::default();
        assert!(prefs.favorites().is_empty());
        prefs.set_favorites(&[PathBuf::from("/a"), PathBuf::from("/b")]);
        prefs.set_bpm_answer(Some(BpmAnswer::Skip));
        assert_eq!(
            prefs.favorites(),
            [PathBuf::from("/a"), PathBuf::from("/b")]
        );
        prefs.set_favorites(&[]);
        assert_eq!(prefs.bpm_answer(), Some(BpmAnswer::Skip));
        assert!(prefs.favorites().is_empty());
    }
}
