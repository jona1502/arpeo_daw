//! Deutsch: Wörter, die an mehreren Stellen stehen.

use crate::i18n::CommonKey;

pub(crate) fn text(key: CommonKey) -> &'static str {
    use CommonKey as K;
    match key {
        K::Ok => "OK",
        K::Cancel => "Abbrechen",
        K::Remove => "Entfernen",
        K::Close => "Schließen",
        K::Untitled => "Unbenannt",
        K::NoMatch => "Kein Treffer",
        K::Mono => "Mono",
        K::Dim => "Dim",
        K::Browser => "Browser",
        K::Editor => "Editor",
        K::Mixer => "Mixer",
        K::Punch => "Punch",
        K::KeyCtrl => "Strg",
        K::KeyShift => "Umschalt",
        K::KeyAlt => "Alt",
        K::KeySpace => "Leertaste",
        K::KeyEnter => "Eingabe",
        K::KeyEsc => "Esc",
        K::KeyDelete => "Entf",
        K::KeyBackspace => "Rücktaste",
        K::KeyUp => "Pfeil hoch",
        K::KeyDown => "Pfeil runter",
        K::KeyLeft => "Pfeil links",
        K::KeyRight => "Pfeil rechts",
        K::KeyTab => "Tab",
        K::Off => "Aus",
        K::Semitones => "HT",
    }
}
