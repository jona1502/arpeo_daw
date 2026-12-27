//! Werkspresets: Startpunkte für die Effekte, bei denen sie am meisten helfen.
//!
//! Genannt sind nur Regler, die von der Vorgabe abweichen. Die Namen beschreiben den Zweck.

use super::resolve;
use crate::fx_params::FxKind;

/// Ein Werkspreset.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FactoryPreset {
    /// Name in der Liste.
    pub name: &'static str,
    /// Reglername und Wert, alle übrigen Regler stehen auf ihrer Vorgabe.
    pub values: &'static [(&'static str, f32)],
}

/// Regler, die zum Song gehören (Tonart, Stimmlage): ein Werkspreset lässt sie stehen.
pub(super) const OF_THE_SONG: [&str; 9] = [
    "Tonart",
    "Grundton",
    "Tonleiter",
    "Feinstimmung",
    "Stimmlage",
    // Eine Frage des Auftritts, nicht des Klangs.
    "Live",
    // Welche Spur die Melodie vorgibt.
    "Ziel",
    "Oktave",
    "Quelle",
];

impl FactoryPreset {
    /// Alle Werte der Art `kind` nach dem Laden, wenn vorher `current` galt.
    pub fn resolve(&self, kind: FxKind, current: &[f32]) -> Vec<f32> {
        let named: Vec<_> = self
            .values
            .iter()
            .map(|(name, value)| ((*name).to_owned(), *value))
            .collect();
        resolve(kind, &named, Some(current))
    }
}

const fn preset(name: &'static str, values: &'static [(&'static str, f32)]) -> FactoryPreset {
    FactoryPreset { name, values }
}

/// Die Werkspresets der Art, leer bei den meisten.
pub fn factory(kind: FxKind) -> &'static [FactoryPreset] {
    match kind {
        FxKind::Compressor => &COMPRESSOR,
        FxKind::Eq => &EQ,
        FxKind::Rack(i) => match crate::rack_fx::name(i) {
            Some("Pre 73") => &PRE_73,
            Some("Vintage") => &VINTAGE,
            Some("Tune") => &TUNE,
            Some("Soft Clip") => &SOFT_CLIP,
            Some("Pitch") => &PITCH,
            Some("Telefon") => &PHONE,
            Some("Boxig") => &BOXY,
            Some("Bandecho") => &TAPE_ECHO,
            _ => &[],
        },
        _ => &[],
    }
}

const COMPRESSOR: [FactoryPreset; 6] = [
    preset(
        "Stimme gleichmäßig",
        &[
            ("Schwelle", -22.0),
            ("Ratio", 3.0),
            ("Knie", 8.0),
            ("Attack", 8.0),
            ("Release", 90.0),
            ("Makeup", 3.0),
            ("Detektor", 1.0),
            ("Hochpass", 90.0),
        ],
    ),
    preset(
        "Drums mit Druck",
        &[
            ("Schwelle", -20.0),
            ("Ratio", 4.0),
            ("Knie", 4.0),
            ("Attack", 25.0),
            ("Release", 80.0),
            ("Makeup", 3.0),
        ],
    ),
    preset(
        "Drums parallel",
        &[
            ("Schwelle", -36.0),
            ("Ratio", 10.0),
            ("Knie", 2.0),
            ("Attack", 1.0),
            ("Release", 120.0),
            ("Makeup", 8.0),
            ("Mix", 0.35),
        ],
    ),
    preset(
        "Bass stabil",
        &[
            ("Schwelle", -24.0),
            ("Ratio", 4.0),
            ("Attack", 20.0),
            ("Release", 160.0),
            ("Makeup", 3.0),
            ("Detektor", 1.0),
        ],
    ),
    preset(
        "Summe sanft",
        &[
            ("Schwelle", -14.0),
            ("Ratio", 1.5),
            ("Knie", 12.0),
            ("Attack", 30.0),
            ("Release", 200.0),
            ("Makeup", 1.0),
            ("Auto Release", 1.0),
            ("Detektor", 1.0),
            ("Hochpass", 100.0),
        ],
    ),
    // Dazu im Fenster unter "Sidechain" die Spur mit der Kick wählen.
    preset(
        "Pumpen zur Kick",
        &[
            ("Schwelle", -32.0),
            ("Ratio", 8.0),
            ("Knie", 6.0),
            ("Attack", 2.0),
            ("Release", 180.0),
        ],
    ),
];

const EQ: [FactoryPreset; 5] = [
    preset(
        "Stimme klar",
        &[
            ("Low Shelf Freq", 90.0),
            ("Low Shelf Gain", -6.0),
            ("Peak 1 Gain", -3.0),
            ("Peak 1 Q", 1.2),
            ("Peak 3 Freq", 4000.0),
            ("Peak 3 Q", 0.8),
            ("Peak 3 Gain", 2.5),
            ("High Shelf Freq", 10_000.0),
            ("High Shelf Gain", 2.0),
        ],
    ),
    preset(
        "Kick fest",
        &[
            ("Low Shelf Freq", 60.0),
            ("Low Shelf Gain", 3.0),
            ("Peak 1 Freq", 350.0),
            ("Peak 1 Gain", -4.0),
            ("Peak 3 Freq", 4000.0),
            ("Peak 3 Gain", 3.0),
        ],
    ),
    preset(
        "Bass aufgeräumt",
        &[
            ("Low Shelf Freq", 70.0),
            ("Low Shelf Gain", 2.0),
            ("Peak 1 Freq", 250.0),
            ("Peak 1 Gain", -3.0),
            ("Peak 2 Freq", 900.0),
            ("Peak 2 Gain", 1.5),
        ],
    ),
    preset(
        "Tiefen weg",
        &[("Low Shelf Freq", 120.0), ("Low Shelf Gain", -18.0)],
    ),
    preset(
        "Summe offen",
        &[
            ("Low Shelf Freq", 80.0),
            ("Low Shelf Gain", 1.0),
            ("High Shelf Freq", 12_000.0),
            ("High Shelf Gain", 1.5),
        ],
    ),
];

const PRE_73: [FactoryPreset; 4] = [
    preset(
        "Stimme warm",
        &[
            ("Hochpass", 2.0),
            ("Tiefen Freq", 2.0),
            ("Tiefen", 2.0),
            ("Mitten Freq", 3.0),
            ("Mitten", 2.5),
            ("Höhen", 2.0),
        ],
    ),
    preset(
        "Bass rund",
        &[
            ("Tiefen", 4.0),
            ("Mitten Freq", 1.0),
            ("Mitten", 2.0),
            ("Höhen", -2.0),
            ("Drive", 0.5),
            ("Ausgang", -2.0),
        ],
    ),
    preset(
        "Gitarre mit Biss",
        &[
            ("Hochpass", 2.0),
            ("Mitten Freq", 3.0),
            ("Mitten", 4.0),
            ("Höhen", 1.5),
            ("Drive", 0.55),
            ("Ausgang", -2.0),
        ],
    ),
    preset("Nur Färbung", &[("Drive", 0.65), ("Ausgang", -3.0)]),
];

const VINTAGE: [FactoryPreset; 5] = [
    preset(
        "Stimme weich",
        &[
            ("Bauart", 0.0),
            ("Schwelle", -24.0),
            ("Attack", 0.5),
            ("Release", 0.4),
            ("Ausgleich", 4.0),
        ],
    ),
    preset(
        "Drums hart",
        &[
            ("Bauart", 1.0),
            ("Schwelle", -26.0),
            ("Ratio", 3.0),
            ("Attack", 0.5),
            ("Release", 0.1),
            ("Farbe", 0.5),
            ("Ausgleich", 5.0),
        ],
    ),
    preset(
        "Drums parallel",
        &[
            ("Bauart", 1.0),
            ("Schwelle", -36.0),
            ("Ratio", 5.0),
            ("Attack", 0.1),
            ("Release", 0.1),
            ("Farbe", 0.6),
            ("Ausgleich", 8.0),
            ("Mix", 0.3),
        ],
    ),
    preset(
        "Bass dicht",
        &[
            ("Bauart", 3.0),
            ("Schwelle", -24.0),
            ("Attack", 0.5),
            ("Release", 0.4),
            ("Farbe", 0.4),
            ("Ausgleich", 3.0),
        ],
    ),
    preset(
        "Summe verbunden",
        &[
            ("Schwelle", -16.0),
            ("Ratio", 0.0),
            ("Attack", 0.7),
            ("Farbe", 0.2),
            ("Ausgleich", 1.5),
        ],
    ),
];

const TUNE: [FactoryPreset; 3] = [
    preset("Unauffällig", &[("Tempo", 90.0), ("Natürlich", 0.5)]),
    preset("Straff", &[("Tempo", 10.0), ("Natürlich", 0.1)]),
    preset("Harter Effekt", &[("Tempo", 0.0), ("Natürlich", 0.0)]),
];

// Lauter machen sie über den Eingang. Der Ausgang bleibt auf 0 dB, sonst gingen sie über 0 dBFS.
const SOFT_CLIP: [FactoryPreset; 4] = [
    preset("Beat Master", &[("Eingang", 2.5), ("Schwelle", -4.0)]),
    preset("Drums", &[("Eingang", 3.5), ("Schwelle", -6.0)]),
    preset("808", &[("Eingang", 2.0), ("Schwelle", -2.0)]),
    preset("Sehr laut", &[("Eingang", 6.5), ("Schwelle", -6.0)]),
];

const PITCH: [FactoryPreset; 10] = [
    preset("Stimme tiefer", &[("Halbtöne", -3.0), ("Formant", -2.0)]),
    preset("Riese", &[("Halbtöne", -7.0), ("Formant", -6.0)]),
    preset("Dämon", &[("Halbtöne", -12.0), ("Formant", -8.0)]),
    preset("Stimme heller", &[("Halbtöne", 2.0), ("Formant", 2.0)]),
    preset("Kleine Stimme", &[("Halbtöne", 7.0), ("Formant", 6.0)]),
    preset("Chipmunk", &[("Halbtöne", 12.0), ("Formant", 9.0)]),
    preset("Nur Klangfarbe dunkel", &[("Formant", -4.0)]),
    preset("Nur Klangfarbe hell", &[("Formant", 4.0)]),
    preset("Oktave darunter", &[("Halbtöne", -12.0), ("Mix", 0.35)]),
    preset("Quinte darüber", &[("Halbtöne", 7.0), ("Mix", 0.3)]),
];

const PHONE: [FactoryPreset; 6] = [
    preset(
        "Festnetz",
        &[("Körnung", 0.05), ("Rauschen", 0.08), ("Zerre", 0.15)],
    ),
    preset(
        "Handy schlechter Empfang",
        &[
            ("Gerät", 1.0),
            ("Hochpass", 400.0),
            ("Tiefpass", 2800.0),
            ("Zerre", 0.4),
            ("Körnung", 0.8),
            ("Rauschen", 0.15),
        ],
    ),
    preset(
        "Funkgerät",
        &[
            ("Gerät", 2.0),
            ("Hochpass", 500.0),
            ("Tiefpass", 3000.0),
            ("Nasal", 0.5),
            ("Zerre", 0.6),
            ("Rauschen", 0.3),
            ("Ausgang", -3.0),
        ],
    ),
    preset(
        "Megafon",
        &[
            ("Gerät", 3.0),
            ("Hochpass", 500.0),
            ("Tiefpass", 4500.0),
            ("Nasal", 0.8),
            ("Zerre", 0.7),
            ("Körnung", 0.0),
            ("Ausgang", -3.0),
        ],
    ),
    preset(
        "Altes Radio",
        &[
            ("Hochpass", 200.0),
            ("Tiefpass", 4500.0),
            ("Nasal", 0.2),
            ("Zerre", 0.35),
            ("Körnung", 0.0),
            ("Rauschen", 0.25),
        ],
    ),
    preset(
        "Adlib im Hintergrund",
        &[
            ("Hochpass", 450.0),
            ("Tiefpass", 3000.0),
            ("Zerre", 0.3),
            ("Ausgang", -3.0),
            ("Mix", 0.6),
        ],
    ),
];

const BOXY: [FactoryPreset; 5] = [
    preset(
        "Karton",
        &[
            ("Boxig", 0.8),
            ("Frequenz", 500.0),
            ("Breite", 0.3),
            ("Wände", 0.4),
            ("Größe", 0.2),
            ("Dämpfung", 0.7),
        ],
    ),
    preset(
        "Kleiner Schrank",
        &[
            ("Boxig", 0.6),
            ("Frequenz", 350.0),
            ("Wände", 0.55),
            ("Größe", 0.15),
            ("Dämpfung", 0.8),
        ],
    ),
    preset(
        "Badezimmer eng",
        &[
            ("Boxig", 0.3),
            ("Frequenz", 600.0),
            ("Wände", 0.8),
            ("Größe", 0.3),
            ("Dämpfung", 0.1),
            ("Mix", 0.7),
        ],
    ),
    preset("Boxig entfernen", &[("Boxig", -0.7), ("Wände", 0.0)]),
    preset(
        "Nasal dämpfen",
        &[
            ("Boxig", -0.5),
            ("Frequenz", 1000.0),
            ("Breite", 0.25),
            ("Wände", 0.0),
        ],
    ),
];

const TAPE_ECHO: [FactoryPreset; 3] = [
    preset(
        "Adlib Wurf",
        &[
            ("Feedback", 0.45),
            ("Ping Pong", 1.0),
            ("Hochpass", 300.0),
            ("Tiefpass", 4000.0),
            ("Mix", 0.35),
        ],
    ),
    preset("Slapback", &[("Zeit", 110.0), ("Feedback", 0.1)]),
    preset(
        "Dub Fahne",
        &[
            ("Zeit", 500.0),
            ("Feedback", 0.7),
            ("Hochpass", 250.0),
            ("Tiefpass", 2500.0),
            ("Sättigung", 0.6),
            ("Mix", 0.3),
        ],
    ),
];
