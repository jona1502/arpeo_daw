//! Schlüssel: Wörter, die an mehreren Stellen stehen (ADR 0102).

use super::*;

keys! {
    /// Feste Texte: Wörter, die an mehreren Stellen stehen.
    CommonKey => common, &'static str;
        Ok,
        Cancel,
        Remove,
        Close,
        Untitled,
        NoMatch,
        Mono,
        Dim,
        Browser,
        Editor,
        Mixer,
        Punch,
        KeyCtrl,
        KeyShift,
        KeyAlt,
        KeySpace,
        KeyEnter,
        KeyEsc,
        KeyDelete,
        KeyBackspace,
        KeyUp,
        KeyDown,
        KeyLeft,
        KeyRight,
        KeyTab,
        Off,
        Semitones,
}
