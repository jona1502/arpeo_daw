//! Sprache der Oberfläche (ADR 0102): Englisch ist Standard, Deutsch umschaltbar.
//!
//! Gespeichert und verglichen werden Kennungen, übersetzt wird erst beim Zeichnen. Feste Texte
//! stehen als Schlüssel in [`keys`], Texte mit Werten als `…Msg`, je Sprache ein Ordner. Wie man
//! einen Text hinzufügt, steht in `docs/decisions/0102-englisch-und-deutsch.md`.

mod de;
mod en;
pub mod keys;

pub use keys::*;

use std::cell::Cell;
use std::sync::atomic::{AtomicU8, Ordering};

/// Eine Sprache der Oberfläche.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Lang {
    /// Englisch, der Standard. Die Sprache des Systems zählt nicht.
    #[default]
    En,
    /// Deutsch.
    De,
}

impl Lang {
    /// Alle Sprachen in der Reihenfolge der Auswahl.
    pub const ALL: [Lang; 2] = [Lang::En, Lang::De];

    /// Der Name in der Auswahl, in der eigenen Sprache und nie übersetzt.
    pub const fn name(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::De => "Deutsch",
        }
    }

    /// Die Schreibweise in `ui.conf`.
    pub const fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::De => "de",
        }
    }

    /// Die Sprache zu [`Lang::code`].
    pub fn from_code(code: &str) -> Option<Lang> {
        Lang::ALL.into_iter().find(|lang| lang.code() == code)
    }
}

/// Die Sprache des Programms, der Wert ist die Stelle in [`Lang::ALL`].
static CURRENT: AtomicU8 = AtomicU8::new(0);

thread_local! {
    /// Eigene Sprache dieses Threads, damit sich parallele Tests nicht stören.
    static LOCAL: Cell<Option<Lang>> = const { Cell::new(None) };
}

/// Die gewählte Sprache.
pub fn current() -> Lang {
    LOCAL.get().unwrap_or_else(|| {
        let index = usize::from(CURRENT.load(Ordering::Relaxed));
        Lang::ALL.get(index).copied().unwrap_or_default()
    })
}

/// Wechselt die Sprache. Die Fenster muss der Aufrufer neu zeichnen lassen. Innerhalb von
/// [`scoped`] und in den Tests dieser Crate gilt der Wechsel nur für den eigenen Thread.
pub fn set(lang: Lang) {
    if cfg!(test) || LOCAL.get().is_some() {
        LOCAL.set(Some(lang));
    } else {
        CURRENT.store(lang as u8, Ordering::Relaxed);
    }
}

/// Die Sprache dieses Threads, bis der Wert verworfen wird, siehe [`scoped`].
#[must_use]
pub struct Scoped(Option<Lang>);

impl Drop for Scoped {
    fn drop(&mut self) {
        LOCAL.set(self.0);
    }
}

/// Setzt die Sprache nur für diesen Thread, für Tests.
pub fn scoped(lang: Lang) -> Scoped {
    Scoped(LOCAL.replace(Some(lang)))
}

/// Eine schon formatierte Zahl mit Punkt in der Schreibweise der Sprache: Englisch mit Punkt,
/// Deutsch mit Komma. Nur für Anzeige, gespeichert wird immer mit Punkt.
pub fn localize(number: String) -> String {
    match current() {
        Lang::En => number,
        Lang::De => number.replace('.', ","),
    }
}

/// `value` mit `places` Nachkommastellen in der Schreibweise der Sprache.
pub fn decimal(value: f64, places: usize) -> String {
    localize(format!("{value:.places$}"))
}

/// Warum ein Ausgang nicht erlaubt ist, etwa für ein gesperrtes Ziel im Menü.
pub fn route_error(error: rustdaw_model::RouteError) -> String {
    use rustdaw_model::RouteError as E;
    match error {
        E::UnknownTrack => CoreMsg::RouteTrackMissing,
        E::UnknownTarget => CoreMsg::RouteTargetMissing,
        E::SelfRoute => CoreMsg::RouteOwnTrack,
        E::NotBus => CoreMsg::RouteNotBus,
        E::NoAudio => CoreMsg::RouteNoAudio,
        E::Cycle => CoreMsg::RouteCycle,
        E::SubTrack => CoreMsg::RouteSubTrack,
    }
    .text()
}

/// Einzahl bei genau 1, sonst Mehrzahl. Gilt für Englisch und Deutsch.
pub fn plural<'a>(count: usize, one: &'a str, many: &'a str) -> &'a str {
    if count == 1 { one } else { many }
}

#[cfg(test)]
mod frame_tests;
#[cfg(test)]
mod tests;
