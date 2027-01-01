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
    }
}
