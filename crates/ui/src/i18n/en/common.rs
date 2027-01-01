//! English: Wörter, die an mehreren Stellen stehen.

use crate::i18n::CommonKey;

pub(crate) fn text(key: CommonKey) -> &'static str {
    use CommonKey as K;
    match key {
        K::Ok => "OK",
        K::Cancel => "Cancel",
        K::Remove => "Remove",
        K::Close => "Close",
        K::Untitled => "Untitled",
        K::NoMatch => "No match",
        K::Mono => "Mono",
        K::Dim => "Dim",
        K::Browser => "Browser",
        K::Editor => "Editor",
        K::Mixer => "Mixer",
        K::Punch => "Punch",
        K::KeyCtrl => "Ctrl",
        K::KeyShift => "Shift",
        K::KeyAlt => "Alt",
        K::KeySpace => "Space",
        K::KeyEnter => "Enter",
        K::KeyEsc => "Esc",
        K::KeyDelete => "Del",
        K::KeyBackspace => "Backspace",
        K::KeyUp => "Arrow up",
        K::KeyDown => "Arrow down",
        K::KeyLeft => "Arrow left",
        K::KeyRight => "Arrow right",
        K::KeyTab => "Tab",
        K::Off => "Off",
        K::Semitones => "st",
    }
}
