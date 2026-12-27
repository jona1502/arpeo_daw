//! Stimme wie aus dem Telefon, dem Handy, dem Funkgeraet oder dem Megafon.
//!
//! Noch ohne Wirkung, nur die Reglertabelle steht fest.

use super::{Param, RackEffect, Unit};
use crate::effect::Effect;
use crate::sanitize::sanitize;

/// Regler, die Reihenfolge ist Teil der Projektdatei.
pub const PARAMS: [Param; 9] = [
    Param::choice("Gerät", &["Telefon", "Handy", "Funk", "Megafon"], 0),
    Param::log("Hochpass", (80.0, 1_200.0), 300.0, Unit::Hz),
    Param::log("Tiefpass", (1_500.0, 10_000.0), 3_400.0, Unit::Hz),
    Param::percent("Nasal", 0.4),
    Param::percent("Zerre", 0.25),
    Param::percent("Körnung", 0.2),
    Param::percent("Rauschen", 0.0),
    Param::linear("Ausgang", (-24.0, 12.0), 0.0, Unit::Db),
    Param::percent("Mix", 1.0),
];

/// Siehe Moduldoku.
pub struct Phone;

impl Phone {
    #[must_use]
    pub fn new(_sample_rate: f32) -> Self {
        Self
    }
}

impl Effect for Phone {
    fn reset(&mut self) {}

    fn set_sample_rate(&mut self, _sample_rate: f32) {}

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for v in left.iter_mut().chain(right) {
            *v = sanitize(*v);
        }
    }
}

impl RackEffect for Phone {
    fn params(&self) -> &'static [Param] {
        &PARAMS
    }

    fn set_param(&mut self, _index: usize, _value: f32) {}
}
