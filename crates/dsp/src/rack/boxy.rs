//! Kistigen Klang einer Stimme zugeben oder wegnehmen.
//!
//! Noch ohne Wirkung, nur die Reglertabelle steht fest.

use super::{Param, RackEffect, Unit};
use crate::effect::Effect;
use crate::sanitize::sanitize;

/// Regler, die Reihenfolge ist Teil der Projektdatei.
pub const PARAMS: [Param; 8] = [
    // Unter 0 nimmt der Effekt Kistigkeit weg, darueber gibt er sie dazu.
    Param::linear("Boxig", (-1.0, 1.0), 0.5, Unit::Percent),
    Param::log("Frequenz", (200.0, 1_200.0), 450.0, Unit::Hz),
    Param::percent("Breite", 0.5),
    Param::percent("Wände", 0.3),
    Param::percent("Größe", 0.4),
    Param::percent("Dämpfung", 0.5),
    Param::linear("Ausgang", (-24.0, 12.0), 0.0, Unit::Db),
    Param::percent("Mix", 1.0),
];

/// Siehe Moduldoku.
pub struct Boxy;

impl Boxy {
    #[must_use]
    pub fn new(_sample_rate: f32) -> Self {
        Self
    }
}

impl Effect for Boxy {
    fn reset(&mut self) {}

    fn set_sample_rate(&mut self, _sample_rate: f32) {}

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for v in left.iter_mut().chain(right) {
            *v = sanitize(*v);
        }
    }
}

impl RackEffect for Boxy {
    fn params(&self) -> &'static [Param] {
        &PARAMS
    }

    fn set_param(&mut self, _index: usize, _value: f32) {}
}
