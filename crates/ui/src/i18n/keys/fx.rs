//! Schlüssel: Effekte und Instrumente, füllt P2 (ADR 0102).

use super::*;

keys! {
    /// Feste Texte: Effekte und Instrumente, füllt P2.
    FxKey => fx, &'static str;
}

/// Anzeige des Kurznamens eines Effekts. `id` steht im Projekt und bleibt, wie er ist.
pub fn effect_label(id: &str) -> &str {
    id
}

/// Anzeige eines Reglernamens. `id` ist der Schlüssel in Presets und Ketten.
pub fn knob_label(id: &str) -> &str {
    id
}

/// Anzeige eines Wahlwerts. Verglichen wird weiter auf `id`.
pub fn choice_label(id: &str) -> &str {
    id
}
