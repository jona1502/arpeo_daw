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
pub(super) const OF_THE_SONG: [&str; 12] = [
    // Stellen in der Datei des Samplers.
    "Anfang",
    "Ende",
    "Loop Anfang",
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
        FxKind::Synth => &SYNTH,
        FxKind::Sampler => &SAMPLER,
        FxKind::Rack(i) => match crate::rack_fx::name(i) {
            Some("Pre 73") => &PRE_73,
            Some("Vintage") => &VINTAGE,
            Some("Tune") => &TUNE,
            Some("Soft Clip") => &SOFT_CLIP,
            Some("Pitch") => &PITCH,
            Some("Telefon") => &PHONE,
            Some("Boxig") => &BOXY,
            Some("Bandecho") => &TAPE_ECHO,
            Some("Multi 6") => &MULTI_6,
            _ => &[],
        },
        _ => &[],
    }
}

/// Sechs Baender: die freien arbeiten als gezielte Dynamik neben den vier der Weichen.
const MULTI_6: [FactoryPreset; 4] = [
    preset(
        "Summe sanft zusammenhalten",
        &[
            ("Ratio", 1.6),
            ("1 Schwelle", -24.0),
            ("2 Schwelle", -24.0),
            ("3 Schwelle", -26.0),
            ("4 Schwelle", -30.0),
            ("1 Knie", 12.0),
            ("2 Knie", 12.0),
            ("3 Knie", 12.0),
            ("4 Knie", 12.0),
            ("Tempo", 0.7),
        ],
    ),
    preset(
        "Stimme ohne Wummern und Zischen",
        &[
            ("1 Gain", 0.0),
            ("2 Gain", 0.0),
            ("3 Gain", 0.0),
            ("4 Gain", 0.0),
            ("Ratio", 1.5),
            ("5 Freq", 220.0),
            ("5 Schwelle", -30.0),
            ("5 Bereich", -6.0),
            ("6 Freq", 7_000.0),
            ("6 Q", 2.0),
            ("6 Schwelle", -34.0),
            ("6 Bereich", -9.0),
            ("6 Attack", 1.0),
            ("6 Release", 60.0),
            ("6 Ratio", 4.0),
        ],
    ),
    preset(
        "Bass straffen",
        &[
            ("1 Schwelle", -28.0),
            ("1 Ratio", 4.0),
            ("1 Attack", 40.0),
            ("1 Release", 150.0),
            ("5 Freq", 60.0),
            ("5 Q", 1.2),
            ("5 Gain", 2.0),
            ("5 Bereich", -4.0),
        ],
    ),
    preset(
        "Härte weg, Luft dazu",
        &[
            ("1 Gain", 0.0),
            ("2 Gain", 0.0),
            ("3 Gain", 0.0),
            ("4 Gain", 0.0),
            ("Ratio", 1.3),
            ("5 Freq", 3_200.0),
            ("5 Q", 1.6),
            ("5 Schwelle", -32.0),
            ("5 Bereich", -7.0),
            ("6 Freq", 12_000.0),
            ("6 Q", 0.7),
            ("6 Gain", 3.0),
        ],
    ),
];

/// Spielweisen des Samplers. Datei, Grundton und Bereich bleiben stehen.
const SAMPLER: [FactoryPreset; 6] = [
    preset(
        "808 mit Slides",
        &[
            ("Abspielen", 1.0),
            ("Stimmen", 2.0),
            ("Gleiten", 70.0),
            ("Release", 120.0),
            ("Dynamik", 0.3),
        ],
    ),
    preset(
        "808 verzerrt",
        &[
            ("Abspielen", 1.0),
            ("Stimmen", 1.0),
            ("Gleiten", 60.0),
            ("Release", 90.0),
            ("Cutoff", 6_000.0),
            ("Drive", 0.6),
            ("Dynamik", 0.3),
            ("Lautstärke", -3.0),
        ],
    ),
    preset(
        "Trommel",
        &[("Stimmen", 1.0), ("Release", 30.0), ("Dynamik", 0.8)],
    ),
    preset(
        "Kurz gezupft",
        &[
            ("Abspielen", 1.0),
            ("Decay", 280.0),
            ("Sustain", 0.0),
            ("Release", 120.0),
        ],
    ),
    preset(
        "Fläche",
        &[
            ("Abspielen", 2.0),
            ("Loop Blende", 250.0),
            ("Attack", 350.0),
            ("Release", 1_200.0),
            ("Cutoff", 5_000.0),
        ],
    ),
    preset(
        "Dumpf und warm",
        &[
            ("Abspielen", 1.0),
            ("Release", 180.0),
            ("Cutoff", 900.0),
            ("Resonanz", 0.15),
            ("Drive", 0.15),
            ("Lautstärke", 2.0),
        ],
    ),
];

/// Klänge des eingebauten Synths. Alle liegen bei gleichem Anschlag ungefähr gleich laut, ein Test
/// in `app` prüft das.
const SYNTH: [FactoryPreset; 14] = [
    preset(
        "808 Sub",
        &[
            ("Osz 1", 0.0),
            ("Mischung", 0.0),
            ("Halbtöne", 0.0),
            ("Cutoff", 4_000.0),
            ("Attack", 1.0),
            ("Decay", 3_000.0),
            ("Sustain", 0.0),
            ("Release", 250.0),
            ("Stimmen", 1.0),
            ("Gleiten", 70.0),
            ("Punch", 24.0),
            ("Punch Zeit", 45.0),
            ("Drive", 0.2),
            ("Lautstärke", 2.0),
        ],
    ),
    preset(
        "808 verzerrt",
        &[
            ("Osz 1", 0.0),
            ("Mischung", 0.0),
            ("Halbtöne", 0.0),
            ("Cutoff", 2_500.0),
            ("Attack", 1.0),
            ("Decay", 4_000.0),
            ("Sustain", 0.0),
            ("Release", 250.0),
            ("Stimmen", 1.0),
            ("Gleiten", 70.0),
            ("Punch", 30.0),
            ("Punch Zeit", 60.0),
            ("Drive", 0.9),
        ],
    ),
    preset(
        "Sub Bass",
        &[
            ("Osz 1", 0.0),
            ("Mischung", 0.1),
            ("Cutoff", 800.0),
            ("Attack", 6.0),
            ("Sustain", 1.0),
            ("Release", 90.0),
            ("Stimmen", 2.0),
            ("Gleiten", 45.0),
            ("Lautstärke", 4.0),
        ],
    ),
    preset(
        "Schwebender Bass",
        &[
            ("Osz 1", 2.0),
            ("Osz 2", 2.0),
            ("Mischung", 0.5),
            ("Halbtöne", 0.0),
            ("Verstimmung", 22.0),
            ("Cutoff", 520.0),
            ("Resonanz", 0.2),
            ("LFO Tempo", 0.25),
            ("LFO Filter", 0.6),
            ("Sustain", 1.0),
            ("Release", 180.0),
            ("Stimmen", 1.0),
            ("Gleiten", 60.0),
            ("Breite", 0.3),
            ("Lautstärke", 4.0),
        ],
    ),
    preset(
        "Zupf Bass",
        &[
            ("Osz 1", 2.0),
            ("Osz 2", 3.0),
            ("Mischung", 0.4),
            ("Halbtöne", 0.0),
            ("Verstimmung", 6.0),
            ("Cutoff", 300.0),
            ("Resonanz", 0.35),
            ("Hüllkurve", 3.5),
            ("F Attack", 1.0),
            ("F Decay", 220.0),
            ("F Sustain", 0.0),
            ("Attack", 1.0),
            ("Decay", 500.0),
            ("Sustain", 0.3),
            ("Release", 120.0),
            ("Stimmen", 1.0),
            ("Lautstärke", 10.0),
        ],
    ),
    preset(
        "Pluck",
        &[
            ("Osz 1", 2.0),
            ("Osz 2", 2.0),
            ("Mischung", 0.4),
            ("Verstimmung", 7.0),
            ("Cutoff", 450.0),
            ("Resonanz", 0.25),
            ("Hüllkurve", 4.0),
            ("F Attack", 1.0),
            ("F Decay", 260.0),
            ("F Sustain", 0.0),
            ("Attack", 1.0),
            ("Decay", 550.0),
            ("Sustain", 0.0),
            ("Release", 300.0),
            ("Breite", 0.45),
            ("Lautstärke", 3.0),
        ],
    ),
    preset(
        "Glocke",
        &[
            ("Osz 1", 0.0),
            ("Halbtöne", 19.0),
            ("Mischung", 0.3),
            ("Cutoff", 14_000.0),
            ("Attack", 1.0),
            ("Decay", 1_800.0),
            ("Sustain", 0.0),
            ("Release", 1_200.0),
            ("Breite", 0.3),
            ("Drive", 0.15),
            ("Dynamik", 0.9),
        ],
    ),
    preset(
        "Warmes Pad",
        &[
            ("Osz 1", 2.0),
            ("Osz 2", 2.0),
            ("Mischung", 0.5),
            ("Halbtöne", 0.0),
            ("Verstimmung", 9.0),
            ("Cutoff", 900.0),
            ("LFO Tempo", 0.2),
            ("LFO Filter", 0.5),
            ("Attack", 700.0),
            ("Decay", 1_500.0),
            ("Sustain", 0.85),
            ("Release", 1_800.0),
            ("Breite", 0.8),
            ("Dynamik", 0.4),
        ],
    ),
    preset(
        "Helles Pad",
        &[
            ("Osz 1", 3.0),
            ("Osz 2", 2.0),
            ("Mischung", 0.6),
            ("Verstimmung", -8.0),
            ("Pulsbreite", 0.3),
            ("Cutoff", 3_200.0),
            ("Hüllkurve", 1.5),
            ("F Attack", 1_200.0),
            ("F Decay", 2_000.0),
            ("F Sustain", 0.5),
            ("Attack", 500.0),
            ("Sustain", 0.8),
            ("Release", 2_200.0),
            ("Breite", 1.0),
            ("Dynamik", 0.4),
            ("Lautstärke", -3.0),
        ],
    ),
    preset(
        "Lead",
        &[
            ("Osz 1", 2.0),
            ("Osz 2", 3.0),
            ("Mischung", 0.35),
            ("Verstimmung", 5.0),
            ("Cutoff", 3_500.0),
            ("Resonanz", 0.2),
            ("Hüllkurve", 1.0),
            ("Sustain", 0.85),
            ("Release", 160.0),
            ("LFO Tonhöhe", 8.0),
            ("Stimmen", 2.0),
            ("Gleiten", 55.0),
            ("Breite", 0.25),
            ("Lautstärke", 4.0),
        ],
    ),
    preset(
        "Weiches Lead",
        &[
            ("Osz 1", 1.0),
            ("Mischung", 0.15),
            ("Cutoff", 2_600.0),
            ("Attack", 25.0),
            ("Sustain", 0.9),
            ("Release", 220.0),
            ("LFO Tempo", 5.2),
            ("LFO Tonhöhe", 14.0),
            ("Stimmen", 2.0),
            ("Gleiten", 90.0),
            ("Lautstärke", 5.0),
        ],
    ),
    preset(
        "E Piano",
        &[
            ("Osz 1", 0.0),
            ("Mischung", 0.2),
            ("Halbtöne", 24.0),
            ("Cutoff", 5_000.0),
            ("Attack", 1.0),
            ("Decay", 1_600.0),
            ("Sustain", 0.15),
            ("Release", 280.0),
            ("Drive", 0.35),
            ("Breite", 0.2),
            ("Dynamik", 0.95),
            ("Lautstärke", -3.0),
        ],
    ),
    preset(
        "Orgel",
        &[
            ("Osz 1", 0.0),
            ("Mischung", 0.45),
            ("Cutoff", 9_000.0),
            ("Attack", 4.0),
            ("Sustain", 1.0),
            ("Release", 60.0),
            ("LFO Tempo", 6.0),
            ("LFO Tonhöhe", 5.0),
            ("Drive", 0.25),
            ("Dynamik", 0.2),
            ("Lautstärke", -2.0),
        ],
    ),
    preset(
        "Synth Bläser",
        &[
            ("Osz 1", 2.0),
            ("Osz 2", 2.0),
            ("Mischung", 0.5),
            ("Halbtöne", 0.0),
            ("Verstimmung", 11.0),
            ("Cutoff", 700.0),
            ("Hüllkurve", 2.4),
            ("F Attack", 60.0),
            ("F Decay", 500.0),
            ("F Sustain", 0.55),
            ("Attack", 18.0),
            ("Sustain", 0.85),
            ("Release", 200.0),
            ("Breite", 0.5),
        ],
    ),
];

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
