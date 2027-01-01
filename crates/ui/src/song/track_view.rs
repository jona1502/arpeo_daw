//! Ansicht der Spurliste ohne gpui: welche Spaltengruppen sichtbar sind, Spalten oder
//! Seitenleiste.
//!
//! Die Wahl ([`TrackView`]) ist eine Einstellung der Oberfläche und wird über
//! [`crate::prefs::Preferences`] gemerkt.

use super::track_layout::Shown;
use crate::i18n::SettingsKey;

/// Breite der zwei Kanalzüge: gewählte Spur und Master.
pub const INSPECTOR_W: f32 = 2.0 * (crate::mixer::full::layout::STRIP_W + 2.0);

/// Wie die Spurliste Inserts und Sends zeigt.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TrackViewMode {
    /// Als Spalten INSERTS und SENDS neben TRACK, die Voreinstellung.
    #[default]
    Columns,
    /// Ohne Spalten, ein Klick auf eine Spur öffnet links die Seitenleiste.
    Sidebar,
}

impl TrackViewMode {
    /// Beide Arten in der Reihenfolge des Umschalters.
    pub const ALL: [TrackViewMode; 2] = [TrackViewMode::Columns, TrackViewMode::Sidebar];

    /// Beschriftung im Umschalter.
    pub fn label(self) -> &'static str {
        match self {
            Self::Columns => SettingsKey::TrackColumns.t(),
            Self::Sidebar => SettingsKey::TrackSidebar.t(),
        }
    }
}

/// Die gemerkte Ansicht der Spurliste: Schalter für die Spalten INSERTS und SENDS und die Art.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrackView {
    /// Spalte INSERTS sichtbar (nur in [`TrackViewMode::Columns`]).
    pub inserts: bool,
    /// Spalte SENDS sichtbar (nur in [`TrackViewMode::Columns`]).
    pub sends: bool,
    /// Spalten oder Seitenleiste.
    pub mode: TrackViewMode,
    /// Die großen Zeilen zeigen alle Insert Plätze A bis J statt A bis E (ADR 0092).
    pub inserts_all: bool,
    /// Die großen Zeilen zeigen alle Send Plätze A bis J statt A bis E.
    pub sends_all: bool,
    /// Die Master Zeile in der Spalten Ansicht.
    pub master_columns: bool,
    /// Die Master Zeile neben den Kanalzügen, dort steht der Master schon links.
    pub master_sidebar: bool,
}

impl Default for TrackView {
    fn default() -> Self {
        Self {
            inserts: true,
            sends: true,
            mode: TrackViewMode::Columns,
            inserts_all: false,
            sends_all: false,
            master_columns: true,
            master_sidebar: false,
        }
    }
}

impl TrackView {
    /// Nur die Spalte TRACK, so steht die Spurliste auf der Beat Seite.
    pub const FOLDED: Self = Self {
        inserts: false,
        sends: false,
        mode: TrackViewMode::Columns,
        inserts_all: false,
        sends_all: false,
        master_columns: true,
        master_sidebar: false,
    };

    /// Ob die Ansicht die Master Zeile zeigt.
    pub fn master(&self) -> bool {
        match self.mode {
            TrackViewMode::Columns => self.master_columns,
            TrackViewMode::Sidebar => self.master_sidebar,
        }
    }

    /// Dieselbe Ansicht mit der Master Zeile an oder aus, die andere Ansicht behält ihre Wahl.
    pub fn with_master(mut self, on: bool) -> Self {
        match self.mode {
            TrackViewMode::Columns => self.master_columns = on,
            TrackViewMode::Sidebar => self.master_sidebar = on,
        }
        self
    }

    /// Die Spalten, die neben TRACK gezeichnet werden. In der Seitenleiste keine.
    pub fn shown(&self) -> Shown {
        match self.mode {
            TrackViewMode::Columns => Shown {
                inserts: self.inserts,
                sends: self.sends,
            },
            TrackViewMode::Sidebar => Shown {
                inserts: false,
                sends: false,
            },
        }
    }

    /// Ob die Schalter Inserts und Sends gerade wirken. In der Seitenleiste nicht, dort stehen
    /// sie gedämpft.
    pub fn toggles_active(&self) -> bool {
        self.mode == TrackViewMode::Columns
    }
}

/// Breite, die der Spurliste und der Zeitleiste neben den Kanalzügen bleibt. Eine unbekannte
/// Seitenbreite (nicht positiv oder ungültig) bleibt unbekannt.
pub fn list_avail(page_w: f32, inspector: bool) -> f32 {
    if inspector && page_w.is_finite() {
        (page_w - INSPECTOR_W).max(0.0)
    } else {
        page_w
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn default_view_shows_both_columns() {
        let v = TrackView::default();
        assert!(v.inserts && v.sends);
        assert_eq!(v.mode, TrackViewMode::Columns);
        assert_eq!(v.shown(), Shown::ALL);
        assert!(v.toggles_active());
    }

    #[test]
    fn mode_labels_are_german_and_in_toggle_order() {
        let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
        let labels: Vec<_> = TrackViewMode::ALL.iter().map(|m| m.label()).collect();
        assert_eq!(labels, ["Spalten", "Seitenleiste"]);
        assert_eq!(TrackViewMode::default(), TrackViewMode::Columns);
    }

    #[test]
    fn toggles_pick_the_columns_in_column_mode() {
        for (inserts, sends) in [(true, true), (true, false), (false, true), (false, false)] {
            let v = TrackView {
                inserts,
                sends,
                mode: TrackViewMode::Columns,
                ..TrackView::default()
            };
            assert_eq!(v.shown(), Shown { inserts, sends });
        }
    }

    #[test]
    fn sidebar_mode_hides_both_columns_and_dims_the_toggles() {
        for (inserts, sends) in [(true, true), (false, true), (false, false)] {
            let v = TrackView {
                inserts,
                sends,
                mode: TrackViewMode::Sidebar,
                ..TrackView::default()
            };
            assert_eq!(
                v.shown(),
                Shown {
                    inserts: false,
                    sends: false
                }
            );
            assert!(!v.toggles_active());
        }
    }

    #[test]
    fn the_master_row_is_chosen_per_view_and_off_beside_the_strips() {
        let columns = TrackView::default();
        assert!(columns.master());
        let sidebar = TrackView {
            mode: TrackViewMode::Sidebar,
            ..columns
        };
        assert!(!sidebar.master());
        let sidebar = sidebar.with_master(true);
        assert!(sidebar.master() && sidebar.master_columns);
        let off = TrackView {
            mode: TrackViewMode::Columns,
            ..sidebar
        }
        .with_master(false);
        assert!(!off.master() && off.master_sidebar);
    }

    #[test]
    fn the_strips_take_their_width_from_the_list() {
        assert_eq!(list_avail(1280.0, true), 1280.0 - INSPECTOR_W);
        assert_eq!(list_avail(1280.0, false), 1280.0);
        assert_eq!(list_avail(100.0, true), 0.0);
    }
}
