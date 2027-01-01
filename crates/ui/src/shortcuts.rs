//! Übersicht der Tastenkürzel ohne gpui.
//!
//! Die globalen Kürzel werden aus dem Befehlsregister ([`crate::commands::default_registry`])
//! erzeugt, nie von Hand wiederholt. Kürzel, die im Code einzelner Bereiche behandelt werden
//! (Piano Roll, Zeitleiste, Browser, Maus), stehen in [`CONTEXT_GROUPS`]. Ein Test stellt sicher,
//! dass kein Kürzel des Registers in der Übersicht fehlt.

use crate::commands::{CommandRegistry, fuzzy_score};
use crate::i18n::{CommonKey, Lang, ShellKey, ShortcutKey, current};

/// Eine Zeile der Übersicht: Kürzel und Beschreibung.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShortcutRow {
    /// Kürzel oder Geste in der gewählten Sprache, mehrere getrennt durch " / ".
    pub keys: String,
    /// Was das Kürzel tut.
    pub text: String,
}

/// Ein Bereich der Übersicht mit seinen Zeilen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShortcutGroup {
    /// Name des Bereichs.
    pub title: String,
    /// Die Zeilen in fester Reihenfolge.
    pub rows: Vec<ShortcutRow>,
}

/// Ein Bereich mit Kürzeln, die im Code behandelt werden.
#[derive(Clone, Copy, Debug)]
pub struct ContextGroup {
    /// Name des Bereichs.
    pub title: ShellKey,
    /// Je Zeile Kürzel und Beschreibung, siehe [`ShortcutKey`].
    pub rows: &'static [ShortcutKey],
}

/// Kürzel und Gesten, die nicht im Befehlsregister stehen.
pub const CONTEXT_GROUPS: &[ContextGroup] = &[
    ContextGroup {
        title: ShellKey::GroupPianoRoll,
        rows: &[
            ShortcutKey::PrDelete,
            ShortcutKey::PrQuantize,
            ShortcutKey::PrQuantizeDialog,
            ShortcutKey::PrLegato,
            ShortcutKey::PrVelocityLine,
            ShortcutKey::PrVelocityMenu,
            ShortcutKey::PrDialogKeys,
            ShortcutKey::PrSelectAll,
            ShortcutKey::PrCopy,
            ShortcutKey::PrCut,
            ShortcutKey::PrPaste,
            ShortcutKey::PrDuplicate,
            ShortcutKey::PrSplit,
            ShortcutKey::PrSplitMenu,
            ShortcutKey::PrBand,
            ShortcutKey::PrShiftClick,
            ShortcutKey::PrKeyClick,
            ShortcutKey::PrKeyDouble,
            ShortcutKey::PrSemitone,
            ShortcutKey::PrOctave,
            ShortcutKey::PrStepMove,
            ShortcutKey::PrEsc,
            ShortcutKey::PrAltDrag,
            ShortcutKey::PrFit,
            ShortcutKey::PrRuler,
            ShortcutKey::PrGhost,
            ShortcutKey::PrZoom,
            ShortcutKey::PrStepLower,
            ShortcutKey::PrStepUpper,
            ShortcutKey::PrStepOctave,
            ShortcutKey::PrStepCursor,
            ShortcutKey::PrKeyboard,
            ShortcutKey::PrKeyboardOctave,
            ShortcutKey::PrKeyboardVelocity,
        ],
    },
    ContextGroup {
        title: ShellKey::GroupTimeline,
        rows: &[
            ShortcutKey::TlDelete,
            ShortcutKey::TlSelectAll,
            ShortcutKey::TlCopyCut,
            ShortcutKey::TlPaste,
            ShortcutKey::TlDuplicate,
            ShortcutKey::TlSplit,
            ShortcutKey::TlMute,
            ShortcutKey::TlEraser,
            ShortcutKey::TlRange,
            ShortcutKey::TlLoopRange,
            ShortcutKey::TlLoop,
            ShortcutKey::TlFollow,
            ShortcutKey::TlZoomSelection,
            ShortcutKey::TlZoomAll,
            ShortcutKey::TlMarker,
            ShortcutKey::TlMarkerPrev,
            ShortcutKey::TlMarkerNext,
            ShortcutKey::TlWheel,
            ShortcutKey::TlEsc,
            ShortcutKey::TlAltDrag,
            ShortcutKey::TlCtrlDrop,
            ShortcutKey::TlModes,
            ShortcutKey::TlSpot,
            ShortcutKey::TlSlip,
            ShortcutKey::TlGainFine,
            ShortcutKey::TlSectionName,
        ],
    },
    ContextGroup {
        title: ShellKey::GroupTrackList,
        rows: &[
            ShortcutKey::TrSelect,
            ShortcutKey::TrFirstLast,
            ShortcutKey::TrMove,
            ShortcutKey::TrCollapse,
            ShortcutKey::TrMute,
            ShortcutKey::TrSolo,
            ShortcutKey::TrArm,
            ShortcutKey::TrDuplicate,
        ],
    },
    ContextGroup {
        title: ShellKey::GroupBeat,
        rows: &[
            ShortcutKey::BeatPaint,
            ShortcutKey::BeatMenu,
            ShortcutKey::BeatCursor,
            ShortcutKey::BeatToggle,
            ShortcutKey::BeatRow,
        ],
    },
    ContextGroup {
        title: ShellKey::GroupBrowser,
        rows: &[
            ShortcutKey::BrMove,
            ShortcutKey::BrFold,
            ShortcutKey::BrOpen,
            ShortcutKey::BrEsc,
            ShortcutKey::BrType,
            ShortcutKey::BrFavorite,
            ShortcutKey::BrUnfavorite,
        ],
    },
    ContextGroup {
        title: ShellKey::GroupHistory,
        rows: &[
            ShortcutKey::HiJump,
            ShortcutKey::HiStep,
            ShortcutKey::HiEnds,
        ],
    },
    ContextGroup {
        title: ShellKey::GroupInserts,
        rows: &[
            ShortcutKey::InDrag,
            ShortcutKey::InCopy,
            ShortcutKey::InCancel,
        ],
    },
    ContextGroup {
        title: ShellKey::GroupMixer,
        rows: &[
            ShortcutKey::MxSelect,
            ShortcutKey::MxRename,
            ShortcutKey::MxMenu,
            ShortcutKey::MxRenameKeys,
            ShortcutKey::MxInsertMenu,
            ShortcutKey::MxFader,
            ShortcutKey::MxPeak,
            ShortcutKey::MxClipLamp,
            ShortcutKey::MxClipCommand,
        ],
    },
    ContextGroup {
        title: ShellKey::GroupFullMixer,
        rows: &[
            ShortcutKey::FmClose,
            ShortcutKey::FmSections,
            ShortcutKey::FmStrip,
            ShortcutKey::FmRing,
            ShortcutKey::FmInsert,
            ShortcutKey::FmSend,
            ShortcutKey::FmSendWindow,
            ShortcutKey::FmSendWheel,
            ShortcutKey::FmInOut,
            ShortcutKey::FmMenu,
            ShortcutKey::FmPan,
            ShortcutKey::FmFader,
        ],
    },
    ContextGroup {
        title: ShellKey::GroupMouse,
        rows: &[
            ShortcutKey::MoTime,
            ShortcutKey::MoTempo,
            ShortcutKey::MoSignature,
            ShortcutKey::MoTempoWheel,
            ShortcutKey::MoMidiClip,
            ShortcutKey::MoClipSelect,
            ShortcutKey::MoMarquee,
            ShortcutKey::MoFrameTool,
            ShortcutKey::MoRangeTool,
            ShortcutKey::MoEraser,
            ShortcutKey::MoSpot,
            ShortcutKey::MoLoopClip,
            ShortcutKey::MoScissors,
            ShortcutKey::MoGain,
            ShortcutKey::MoGainReset,
            ShortcutKey::MoClipMenu,
            ShortcutKey::MoDrop,
            ShortcutKey::MoAltDrop,
            ShortcutKey::MoRulerLoop,
            ShortcutKey::MoRulerLoopClear,
            ShortcutKey::MoMarkerClick,
            ShortcutKey::MoMarkerDrag,
            ShortcutKey::MoMarkerRename,
            ShortcutKey::MoMarkerMenu,
            ShortcutKey::MoTrackHead,
            ShortcutKey::MoEmptyTrack,
            ShortcutKey::MoSectionNew,
            ShortcutKey::MoSectionRename,
            ShortcutKey::MoTrackArrow,
            ShortcutKey::MoColumnDrag,
            ShortcutKey::MoColumnReset,
        ],
    },
    ContextGroup {
        title: ShellKey::GroupEffectWindow,
        rows: &[
            ShortcutKey::FxDrag,
            ShortcutKey::FxFine,
            ShortcutKey::FxReset,
            ShortcutKey::FxWheel,
            ShortcutKey::FxResetAll,
            ShortcutKey::FxBandValue,
            ShortcutKey::FxBandDrag,
            ShortcutKey::FxBandTab,
            ShortcutKey::FxClose,
        ],
    },
];

/// Macht aus einem Kürzel im gpui Format die Anzeige in der gewählten Sprache, etwa
/// `ctrl-shift-p` zu "Ctrl+Shift+P" oder "Strg+Umschalt+P".
pub fn key_text(keys: &str) -> String {
    keys.split('-')
        .filter(|k| !k.is_empty())
        .map(|key| {
            let name = match key {
                "ctrl" => CommonKey::KeyCtrl,
                "shift" => CommonKey::KeyShift,
                "alt" => CommonKey::KeyAlt,
                "space" => CommonKey::KeySpace,
                "tab" => CommonKey::KeyTab,
                "enter" => CommonKey::KeyEnter,
                "escape" => CommonKey::KeyEsc,
                "delete" => CommonKey::KeyDelete,
                "backspace" => CommonKey::KeyBackspace,
                "up" => CommonKey::KeyUp,
                "down" => CommonKey::KeyDown,
                "left" => CommonKey::KeyLeft,
                "right" => CommonKey::KeyRight,
                other => {
                    let mut chars = other.chars();
                    return chars
                        .next()
                        .map(|c| c.to_uppercase().chain(chars).collect())
                        .unwrap_or_default();
                }
            };
            name.t().to_owned()
        })
        .collect::<Vec<String>>()
        .join("+")
}

/// Alle Gruppen: erst die globalen Befehle aus dem Register nach Kategorie, dann
/// [`CONTEXT_GROUPS`].
pub fn all_groups(registry: &CommandRegistry) -> Vec<ShortcutGroup> {
    let mut groups: Vec<ShortcutGroup> = Vec::new();
    for info in registry.all().iter().filter(|c| !c.default_keys.is_empty()) {
        let row = ShortcutRow {
            keys: info
                .default_keys
                .iter()
                .map(|k| key_text(k))
                .collect::<Vec<_>>()
                .join(" / "),
            text: info.title().to_owned(),
        };
        match groups.iter_mut().find(|g| g.title == info.category()) {
            Some(group) => group.rows.push(row),
            None => groups.push(ShortcutGroup {
                title: info.category().to_owned(),
                rows: vec![row],
            }),
        }
    }
    groups.extend(CONTEXT_GROUPS.iter().map(|g| {
        ShortcutGroup {
            title: g.title.t().to_owned(),
            rows: g
                .rows
                .iter()
                .map(|row| {
                    let (keys, text) = row.t();
                    ShortcutRow {
                        keys: keys.to_owned(),
                        text: text.to_owned(),
                    }
                })
                .collect(),
        }
    }));
    groups
}

/// Zustand der Übersicht: Filtertext und die dazu passenden Gruppen.
#[derive(Clone, Debug)]
pub struct ShortcutsState {
    registry: CommandRegistry,
    /// Die Sprache, in der `groups` gebaut ist.
    lang: Lang,
    groups: Vec<ShortcutGroup>,
    query: String,
}

impl ShortcutsState {
    /// Zustand mit leerem Filter, alles ist sichtbar.
    pub fn new(registry: &CommandRegistry) -> Self {
        Self {
            registry: registry.clone(),
            lang: current(),
            groups: all_groups(registry),
            query: String::new(),
        }
    }

    /// Baut die Gruppen neu, wenn die Sprache gewechselt hat.
    pub fn sync_language(&mut self) {
        if self.lang != current() {
            self.lang = current();
            self.groups = all_groups(&self.registry);
        }
    }

    /// Der Filtertext.
    pub fn query(&self) -> &str {
        &self.query
    }

    /// Hängt Text an den Filter. Steuerzeichen werden ignoriert.
    pub fn push_text(&mut self, text: &str) {
        self.query.extend(text.chars().filter(|c| !c.is_control()));
    }

    /// Löscht das letzte Zeichen des Filters.
    pub fn backspace(&mut self) {
        self.query.pop();
    }

    /// Die Gruppen, die zum Filter passen. Leere Gruppen entfallen.
    pub fn visible(&self) -> Vec<ShortcutGroup> {
        let rebuilt;
        let groups = if self.lang == current() {
            &self.groups
        } else {
            rebuilt = all_groups(&self.registry);
            &rebuilt
        };
        groups
            .iter()
            .filter_map(|g| {
                let rows: Vec<ShortcutRow> = g
                    .rows
                    .iter()
                    .filter(|r| {
                        fuzzy_score(&self.query, &r.text).is_some()
                            || fuzzy_score(&self.query, &r.keys).is_some()
                    })
                    .cloned()
                    .collect();
                (!rows.is_empty()).then(|| ShortcutGroup {
                    title: g.title.clone(),
                    rows,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::default_registry;

    fn rows_of<'a>(groups: &'a [ShortcutGroup], title: &str) -> &'a [ShortcutRow] {
        groups
            .iter()
            .find(|g| g.title == title)
            .map(|g| g.rows.as_slice())
            .unwrap_or_default()
    }

    fn has_row(rows: &[ShortcutRow], keys: &str) -> bool {
        rows.iter().any(|r| r.keys.split(" / ").any(|k| k == keys))
    }

    #[test]
    fn keys_are_shown_in_german() {
        let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
        assert_eq!(key_text("ctrl-shift-p"), "Strg+Umschalt+P");
        assert_eq!(key_text("space"), "Leertaste");
        assert_eq!(key_text("f1"), "F1");
        assert_eq!(key_text("delete"), "Entf");
        assert_eq!(key_text("backspace"), "Rücktaste");
        assert_eq!(key_text("up"), "Pfeil hoch");
        assert_eq!(key_text("down"), "Pfeil runter");
        assert_eq!(key_text("left"), "Pfeil links");
        assert_eq!(key_text("right"), "Pfeil rechts");
        assert_eq!(key_text("enter"), "Eingabe");
        assert_eq!(key_text("escape"), "Esc");
        assert_eq!(key_text("alt-tab"), "Alt+Tab");
        assert_eq!(key_text(""), "");
    }

    #[test]
    fn the_timeline_group_lists_follow_and_fit() {
        let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
        let groups = all_groups(&default_registry());
        let rows = rows_of(&groups, "Zeitleiste");
        let text = |keys: &str| {
            rows.iter()
                .find(|r| r.keys == keys)
                .map(|r| r.text.as_str())
        };
        assert_eq!(
            text("F"),
            Some("Mitlaufen mit dem Abspielkopf ein oder aus")
        );
        assert_eq!(text("Umschalt+Z"), Some("Ganzen Song zeigen"));
        assert_eq!(text("Z"), Some("Gewählte Clips zeigen"));
    }

    #[test]
    fn the_track_list_group_lists_navigation_and_track_keys() {
        let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
        let groups = all_groups(&default_registry());
        let rows = rows_of(&groups, "Spurliste");
        let text = |keys: &str| {
            rows.iter()
                .find(|r| r.keys == keys)
                .map(|r| r.text.as_str())
        };
        assert_eq!(
            text("Pfeil hoch / Pfeil runter"),
            Some("Vorige oder nächste Spur wählen")
        );
        assert_eq!(text("Pos1 / Ende"), Some("Erste oder letzte Spur wählen"));
        assert_eq!(
            text("Strg+Umschalt+Pfeil hoch / Strg+Umschalt+Pfeil runter"),
            Some("Gewählte Spur nach oben oder unten verschieben")
        );
        assert_eq!(
            text("Pfeil links / Pfeil rechts"),
            Some("Gewählte Spur einklappen oder ausklappen")
        );
        assert_eq!(text("Umschalt+M"), Some("Gewählte Spur stumm schalten"));
        assert_eq!(
            text("Umschalt+S"),
            Some("Solo der gewählten Spur umschalten")
        );
        assert_eq!(
            text("Umschalt+R"),
            Some("Aufnahme der gewählten Spur scharf schalten")
        );
        assert_eq!(text("Strg+Umschalt+D"), Some("Gewählte Spur duplizieren"));
    }

    #[test]
    fn the_beat_group_lists_grid_keys_and_gestures() {
        let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
        let groups = all_groups(&default_registry());
        let rows = rows_of(&groups, "Beat");
        let text = |keys: &str| {
            rows.iter()
                .find(|r| r.keys == keys)
                .map(|r| r.text.as_str())
        };
        assert!(text("Pfeiltasten").is_some());
        assert!(text("Eingabe / X").is_some());
        assert!(text("1 bis 9").is_some());
        assert!(text("Ziehen über Steps").is_some());
        assert!(text("Rechtsklick auf einen Spurnamen").is_some());
    }

    #[test]
    fn every_registry_key_appears_in_the_overview() {
        let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
        let registry = default_registry();
        let groups = all_groups(&registry);
        for info in registry.all() {
            for keys in info.default_keys {
                let shown = key_text(keys);
                let found = groups
                    .iter()
                    .flat_map(|g| &g.rows)
                    .any(|r| r.text == info.title() && r.keys.split(" / ").any(|k| k == shown));
                assert!(
                    found,
                    "{} ({keys}) fehlt in der Übersicht",
                    info.id.as_str()
                );
            }
        }
    }

    #[test]
    fn commands_without_keys_are_not_listed_and_f1_is_the_help_key() {
        let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
        let registry = default_registry();
        let groups = all_groups(&registry);
        let texts: Vec<&str> = groups
            .iter()
            .flat_map(|g| &g.rows)
            .map(|r| r.text.as_str())
            .collect();
        assert!(!texts.contains(&"Wiedergabe starten"));
        assert!(has_row(rows_of(&groups, "Hilfe"), "F1"));
    }

    #[test]
    fn the_settings_shortcut_is_in_the_overview() {
        let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
        let groups = all_groups(&default_registry());
        let row = groups
            .iter()
            .flat_map(|g| &g.rows)
            .find(|r| r.keys == "Strg+,")
            .expect("Kürzel fehlt");
        assert_eq!(row.text, "Einstellungen");
    }

    #[test]
    fn context_shortcuts_follow_the_global_ones() {
        let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
        let groups = all_groups(&default_registry());
        let titles: Vec<&str> = groups.iter().map(|g| g.title.as_str()).collect();
        let first_context = titles.iter().position(|t| *t == "Piano Roll");
        let last_global = titles.iter().rposition(|t| *t == "Transport");
        assert!(first_context > last_global, "{titles:?}");
        for title in ["Piano Roll", "Zeitleiste", "Browser", "Mixer", "Maus"] {
            assert!(titles.contains(&title), "{title} fehlt: {titles:?}");
        }
    }

    #[test]
    fn piano_roll_lists_the_keys_handled_in_code() {
        let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
        let groups = all_groups(&default_registry());
        let rows = rows_of(&groups, "Piano Roll");
        for keys in [
            "Entf",
            "Rücktaste",
            "Q",
            "Strg+A",
            "Strg+C",
            "Strg+X",
            "Strg+V",
            "Strg+D",
            "Strg+K",
            "Bild hoch",
            "Umschalt+Pfeil hoch",
            "Pfeil hoch",
            "Esc",
        ] {
            assert!(has_row(rows, keys), "{keys} fehlt: {rows:?}");
        }
    }

    #[test]
    fn piano_roll_lists_the_note_tools() {
        let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
        let groups = all_groups(&default_registry());
        let rows = rows_of(&groups, "Piano Roll");
        for keys in [
            "Strg+Q",
            "Umschalt+Q",
            "Strg+L",
            "Alt+Ziehen in der Velocity Spur",
            "Rechtsklick in der Velocity Spur",
        ] {
            assert!(has_row(rows, keys), "{keys} fehlt: {rows:?}");
        }
    }

    #[test]
    fn timeline_and_browser_list_their_keys() {
        let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
        let groups = all_groups(&default_registry());
        let timeline = rows_of(&groups, "Zeitleiste");
        assert!(has_row(timeline, "Strg+D"));
        assert!(has_row(timeline, "Entf"));
        let browser = rows_of(&groups, "Browser");
        assert!(has_row(browser, "Eingabe"));
        assert!(has_row(browser, "Pfeil hoch"));
    }

    #[test]
    fn timeline_lists_selection_marquee_and_scissors() {
        let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
        let groups = all_groups(&default_registry());
        let timeline = rows_of(&groups, "Zeitleiste");
        assert!(has_row(timeline, "Strg+A"));
        let mouse = rows_of(&groups, "Maus");
        assert!(has_row(
            mouse,
            "Umschalt oder Strg und Klick auf einen Clip"
        ));
        assert!(has_row(mouse, "Ziehen mit dem Rahmenwerkzeug"));
        assert!(has_row(mouse, "Klick mit der Schere"));
    }

    #[test]
    fn timeline_lists_the_split_key_and_the_clip_menu() {
        let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
        let groups = all_groups(&default_registry());
        assert!(has_row(rows_of(&groups, "Zeitleiste"), "S"));
        assert!(has_row(
            rows_of(&groups, "Maus"),
            "Rechtsklick auf einen Clip"
        ));
    }

    #[test]
    fn timeline_lists_the_clip_gain_handle() {
        let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
        let groups = all_groups(&default_registry());
        let mouse = rows_of(&groups, "Maus");
        assert!(has_row(mouse, "Ziehen am Gain Griff eines Audio Clips"));
        assert!(has_row(mouse, "Doppelklick auf den Gain Griff"));
        assert!(has_row(
            rows_of(&groups, "Zeitleiste"),
            "Umschalt beim Ziehen am Gain Griff"
        ));
    }

    #[test]
    fn timeline_lists_the_edit_modes_spot_and_content_slip() {
        let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
        let groups = all_groups(&default_registry());
        let timeline = rows_of(&groups, "Zeitleiste");
        for key in ["1", "2", "3", "4", "P"] {
            assert!(has_row(timeline, key), "{key}");
        }
        assert!(has_row(timeline, "Strg+Alt beim Ziehen im Clip"));
        assert!(has_row(
            rows_of(&groups, "Maus"),
            "Klick auf einen Clip im Modus Position"
        ));
    }

    #[test]
    fn timeline_lists_the_loop_key_and_the_ruler_gestures() {
        let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
        let groups = all_groups(&default_registry());
        assert!(has_row(rows_of(&groups, "Zeitleiste"), "L"));
        let mouse = rows_of(&groups, "Maus");
        assert!(has_row(mouse, "Ziehen im oberen Streifen des Lineals"));
        assert!(has_row(mouse, "Doppelklick auf den Schleifenbereich"));
    }

    #[test]
    fn timeline_lists_the_marker_keys_and_gestures() {
        let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
        let groups = all_groups(&default_registry());
        let timeline = rows_of(&groups, "Zeitleiste");
        assert!(has_row(timeline, "M"));
        assert!(has_row(timeline, ","));
        assert!(has_row(timeline, "."));
        let mouse = rows_of(&groups, "Maus");
        assert!(has_row(mouse, "Klick auf einen Marker"));
        assert!(has_row(mouse, "Ziehen eines Markers"));
        assert!(has_row(mouse, "Doppelklick auf einen Marker"));
        assert!(has_row(mouse, "Rechtsklick auf einen Marker"));
    }

    #[test]
    fn empty_filter_shows_everything() {
        let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
        let registry = default_registry();
        let state = ShortcutsState::new(&registry);
        assert_eq!(state.visible(), all_groups(&registry));
    }

    #[test]
    fn filter_keeps_matching_rows_and_drops_empty_groups() {
        let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
        let mut state = ShortcutsState::new(&default_registry());
        state.push_text("quantis");
        let visible = state.visible();
        assert!(!visible.is_empty());
        assert!(visible.iter().all(|g| !g.rows.is_empty()));
        assert!(has_row(rows_of(&visible, "Piano Roll"), "Q"));
        assert!(rows_of(&visible, "Transport").is_empty());
        state.push_text("zzzqqq");
        assert!(state.visible().is_empty());
    }

    #[test]
    fn filter_matches_the_key_text_and_backspace_widens_again() {
        let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
        let registry = default_registry();
        let mut state = ShortcutsState::new(&registry);
        state.push_text("f9");
        assert!(
            state
                .visible()
                .iter()
                .flat_map(|g| &g.rows)
                .any(|r| r.keys == "F9")
        );
        state.push_text("x\n");
        assert_eq!(state.query(), "f9x");
        state.backspace();
        state.backspace();
        state.backspace();
        assert_eq!(state.query(), "");
        assert_eq!(state.visible(), all_groups(&registry));
    }

    #[test]
    fn full_mixer_group_explains_closing_and_the_strip_gestures() {
        let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
        let groups = all_groups(&default_registry());
        let rows = rows_of(&groups, "Mixer im Vollbild");
        assert!(has_row(rows, "Esc") && has_row(rows, "Tab"));
        let has = |text: &str| rows.iter().any(|r| r.text.contains(text));
        assert!(has("Bypass"));
        assert!(has("Send"));
        assert!(has("Pan"));
    }

    #[test]
    fn mixer_group_explains_the_meter_clicks_and_the_reset_command() {
        let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
        let groups = all_groups(&default_registry());
        let mixer = rows_of(&groups, "Mixer");
        let has = |text: &str| mixer.iter().any(|r| r.text.contains(text));
        assert!(has("Clip-Anzeige"));
        assert!(has("Peak"));
        assert!(
            mixer
                .iter()
                .any(|r| r.keys.contains("Clip-Anzeigen zurücksetzen"))
        );
    }

    #[test]
    fn history_panel_lists_its_keys() {
        let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
        let groups = all_groups(&default_registry());
        let rows = rows_of(&groups, "Verlauf");
        for keys in ["Klick auf einen Schritt", "Pfeil hoch", "Pos1", "Ende"] {
            assert!(
                rows.iter().any(|r| r.keys.contains(keys)),
                "{keys} fehlt: {rows:?}"
            );
        }
    }

    #[test]
    fn effect_window_lists_the_knob_gestures() {
        let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
        let groups = all_groups(&default_registry());
        let rows = rows_of(&groups, "Effektfenster");
        assert!(has_row(rows, "Ziehen an einem Regler"));
        assert!(has_row(rows, "Umschalt beim Ziehen"));
        assert!(has_row(rows, "Doppelklick auf einen Regler"));
        assert!(has_row(rows, "Mausrad auf einem Regler"));
        assert!(has_row(rows, "Zurücksetzen"));
        assert!(has_row(
            rows,
            "Klick auf einen Wert in Multi 4 oder Multi 6"
        ));
        assert!(has_row(rows, "Tab"));
    }
}
