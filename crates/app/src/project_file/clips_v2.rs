//! Version 2 zu 3: Clips bekamen Stumm, Schleife, Automation, Rückwärts, Transpose, Warp Marker
//! und je Blende eine Form (ADR 0080).
//!
//! Alle neuen Felder haben Standardwerte, und ein altes `curve` liest das Modell selbst für beide
//! Blenden. Es gibt nichts umzuschreiben, die neue Nummer hält nur ältere Programme davon ab, die
//! Felder beim Speichern zu verlieren.

use rustdaw_model::Repair;
use serde_json::Value;

pub(super) fn migrate(_value: &mut Value) -> Result<Vec<Repair>, String> {
    Ok(Vec::new())
}
