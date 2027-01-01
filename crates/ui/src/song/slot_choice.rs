//! Welche Plätze eine einzelne Spur oder der Master zeigt (ADR 0092), ohne gpui.
//!
//! Der Kopf der Spurliste gibt die Wahl für alle vor. Hier stehen nur die Zeilen, die davon
//! abweichen. Die Wahl ist Ansicht wie die gezogenen Höhen: kein Undo Schritt, gemerkt im
//! selben Text ([`SlotChoices::encode`]).

use std::collections::BTreeMap;

use rustdaw_model::{Project, TrackId};

use super::sends::can_have_sends;
use super::track_list::SlotWindow;

/// Eine der beiden Spalten mit Plätzen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotColumn {
    /// INSERTS.
    Inserts,
    /// SENDS.
    Sends,
}

impl SlotColumn {
    /// Name in Kennungen ("inserts", "sends").
    pub const fn key(self) -> &'static str {
        match self {
            Self::Inserts => "inserts",
            Self::Sends => "sends",
        }
    }

    /// Anfang eines Eintrags im gemerkten Text.
    const fn prefix(self) -> char {
        match self {
            Self::Inserts => 'i',
            Self::Sends => 's',
        }
    }
}

/// Namen der Insert Plätze.
const INSERT_LABELS: [&str; 10] = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "10"];
/// Namen der Send Plätze.
const SEND_LABELS: [&str; 10] = ["A", "B", "C", "D", "E", "F", "G", "H", "I", "J"];

/// Wie der Platz `slot` (ab 0) heißt: Inserts 1 bis 10, Sends A bis J, darüber hinaus "?".
/// Jede Stelle, die einen Platz benennt, nimmt diese Funktion. Gespeichert wird nur die Nummer
/// des Platzes, nie der Name.
pub fn slot_label(column: SlotColumn, slot: usize) -> &'static str {
    let labels = match column {
        SlotColumn::Inserts => &INSERT_LABELS,
        SlotColumn::Sends => &SEND_LABELS,
    };
    labels.get(slot).copied().unwrap_or("?")
}

/// Ob die Zeile (`None` ist der Master) in der Spalte Plätze hat. Unterspuren haben keine,
/// Send Spuren und der Master keine Sends.
pub fn has_slots(project: &Project, column: SlotColumn, owner: Option<TrackId>) -> bool {
    let Some(id) = owner else {
        return column == SlotColumn::Inserts;
    };
    project.track(id).is_some_and(|track| {
        track.parent.is_none() && (column == SlotColumn::Inserts || can_have_sends(track))
    })
}

/// Der Buchstabencode eines Fensters im gemerkten Text.
const fn code(window: SlotWindow) -> &'static str {
    match window {
        SlotWindow::AE => "ae",
        SlotWindow::FJ => "fj",
        SlotWindow::All => "aj",
    }
}

/// Die Zeilen mit eigener Wahl. `None` als Besitzer ist der Master.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SlotChoices {
    inserts: BTreeMap<Option<TrackId>, SlotWindow>,
    sends: BTreeMap<Option<TrackId>, SlotWindow>,
}

impl SlotChoices {
    fn column(&self, column: SlotColumn) -> &BTreeMap<Option<TrackId>, SlotWindow> {
        match column {
            SlotColumn::Inserts => &self.inserts,
            SlotColumn::Sends => &self.sends,
        }
    }

    fn column_mut(&mut self, column: SlotColumn) -> &mut BTreeMap<Option<TrackId>, SlotWindow> {
        match column {
            SlotColumn::Inserts => &mut self.inserts,
            SlotColumn::Sends => &mut self.sends,
        }
    }

    /// Die eigene Wahl der Zeile.
    pub fn get(&self, column: SlotColumn, owner: Option<TrackId>) -> Option<SlotWindow> {
        self.column(column).get(&owner).copied()
    }

    /// Setzt die eigene Wahl der Zeile, `None` folgt wieder dem Kopf.
    pub fn set(&mut self, column: SlotColumn, owner: Option<TrackId>, window: Option<SlotWindow>) {
        match window {
            Some(window) => {
                self.column_mut(column).insert(owner, window);
            }
            None => {
                self.column_mut(column).remove(&owner);
            }
        }
    }

    /// Vergisst alle eigenen Wahlen der Spalte. Gibt zurück, ob es welche gab.
    pub fn clear(&mut self, column: SlotColumn) -> bool {
        let map = self.column_mut(column);
        let any = !map.is_empty();
        map.clear();
        any
    }

    /// Gibt `to` die Wahlen von `from`. Gibt zurück, ob es welche gab.
    pub fn copy(&mut self, from: TrackId, to: TrackId) -> bool {
        let mut any = false;
        for column in [SlotColumn::Inserts, SlotColumn::Sends] {
            let window = self.get(column, Some(from));
            any |= window.is_some();
            self.set(column, Some(to), window);
        }
        any
    }

    /// Das Fenster, das alle Zeilen mit Plätzen in der Spalte zeigen, `None` wenn sie sich
    /// unterscheiden. `base` ist die Wahl des Kopfs.
    pub fn uniform(
        &self,
        project: &Project,
        column: SlotColumn,
        base: SlotWindow,
    ) -> Option<SlotWindow> {
        let owners = std::iter::once(None).chain(project.tracks.iter().map(|t| Some(t.id)));
        let mut shown = owners
            .filter(|&owner| has_slots(project, column, owner))
            .map(|owner| self.get(column, owner).unwrap_or(base));
        let first = shown.next().unwrap_or(base);
        shown.all(|window| window == first).then_some(first)
    }

    /// Die Wahlen als Text ohne Leerzeichen, etwa `i3:aj,sm:fj` (`m` ist der Master), nur für
    /// Spuren von `project`. Leer ohne eigene Wahl.
    pub fn encode(&self, project: &Project) -> String {
        let mut parts = Vec::new();
        for column in [SlotColumn::Sends, SlotColumn::Inserts] {
            for (owner, window) in self.column(column) {
                let key = match owner {
                    None => "m".to_owned(),
                    Some(id) if project.track(*id).is_some() => id.0.to_string(),
                    Some(_) => continue,
                };
                parts.push(format!("{}{key}:{}", column.prefix(), code(*window)));
            }
        }
        parts.join(",")
    }

    /// Liest [`SlotChoices::encode`]. Höhen und unbrauchbare Teile werden übergangen.
    pub fn decode(text: &str) -> Self {
        let mut choices = Self::default();
        for part in text.split(',') {
            let Some((key, value)) = part.split_once(':') else {
                continue;
            };
            let Some(window) = SlotWindow::ALL.into_iter().find(|w| code(*w) == value) else {
                continue;
            };
            let (column, owner) = if let Some(owner) = key.strip_prefix('i') {
                (SlotColumn::Inserts, owner)
            } else if let Some(owner) = key.strip_prefix('s') {
                (SlotColumn::Sends, owner)
            } else {
                continue;
            };
            if owner == "m" {
                // Der Master hat keine Sends.
                if column == SlotColumn::Inserts {
                    choices.set(column, None, Some(window));
                }
            } else if let Ok(id) = owner.parse() {
                choices.set(column, Some(TrackId(id)), Some(window));
            }
        }
        choices
    }
}
