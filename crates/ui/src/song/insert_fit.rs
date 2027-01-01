//! Breite und Beschriftung der fünf Insert Plätze in der Spurliste, ohne gpui.
//!
//! Passen die ganzen Namen, bleibt es beim gewohnten Bild: Chips so breit wie ihr Name, die
//! "+" Felder schrumpfen. Sonst bekommen alle fünf Plätze dieselbe Breite, und ein Name, der
//! nicht hineinpasst, weicht einem festen Kürzel. Der volle Name steht im Tooltip.

use crate::design::{CHIP_GAP, CHIP_PAD_X, FONT_CHIP, INSERTS_PAD_L, PLUS_MIN_W};
use crate::i18n::{Lang, current, effect_label};
use crate::song::track_list::VISIBLE_SLOTS;

/// Rand eines Chips, beide Seiten zusammen.
const BORDERS: f32 = 2.0;
/// Freiraum am rechten Rand der Spalte, damit kein Platz die Linie berührt.
const PAD_R: f32 = 2.0;
/// Ab dieser Platzbreite bleibt der linke Abstand der Kopfzeile.
const ROOMY_CELL: f32 = 24.0;
/// Schriftgröße der zweistelligen Kürzel in der schmalsten Spalte.
const FONT_NARROW: f32 = 10.0;

/// Kürzel der eingebauten Effekte: Name, bis vier Zeichen, zwei Zeichen.
const CODES: [(&str, &str, &str); 52] = [
    ("EQ", "EQ", "EQ"),
    ("Comp", "Comp", "Co"),
    ("Sat", "Sat", "Sa"),
    ("DeEss", "DeEs", "DE"),
    ("Reverb", "Verb", "Rv"),
    ("Delay", "Dly", "Dl"),
    ("Gate", "Gate", "Gt"),
    ("Limiter", "Lim", "Li"),
    ("Chorus", "Chor", "Ch"),
    ("Flanger", "Flg", "Fl"),
    ("Phaser", "Phsr", "Ph"),
    ("Bitcrusher", "Crsh", "Bc"),
    ("Denoise", "DeNs", "Dn"),
    ("Pre 73", "P73", "73"),
    ("Kanal E", "KanE", "KE"),
    ("P1 EQ", "P1EQ", "P1"),
    ("Dyn EQ", "DyEQ", "DQ"),
    ("Vintage", "Vint", "Vi"),
    ("V Comp", "VCmp", "VC"),
    ("Rider", "Ride", "Ri"),
    ("Multi 4", "Mul4", "M4"),
    ("Multi 6", "Mul6", "M6"),
    ("MV Lift", "Lift", "Lf"),
    ("Maxi", "Maxi", "Mx"),
    ("Soft Clip", "Clip", "SC"),
    ("Trans", "Trns", "Tr"),
    ("NS Eins", "NS1", "NS"),
    ("X Brumm", "Brum", "XB"),
    ("X Klick", "Klik", "XK"),
    ("Tune", "Tune", "Tu"),
    ("Pitch", "Ptch", "Pt"),
    ("Doubler", "Dblr", "Db"),
    ("Vocoder", "Voc", "Vo"),
    ("Band", "Band", "Bd"),
    ("Konsole", "Kons", "Ko"),
    ("Amp", "Amp", "Am"),
    ("Exciter", "Exc", "Ex"),
    ("R Bass", "Bass", "RB"),
    ("S Breite", "Brei", "SB"),
    ("Tremolo", "Trem", "Tm"),
    ("Filter", "Filt", "Fi"),
    ("Bandecho", "BEch", "BE"),
    ("Plate", "Plt", "Pl"),
    ("Lin EQ", "LnEQ", "LQ"),
    ("Raum", "Raum", "Ra"),
    ("Stereo M", "StM", "SM"),
    ("Pedal", "Pdl", "Pd"),
    ("Frische", "Fri", "Fr"),
    ("Atem", "Atem", "At"),
    ("Telefon", "Tel", "Te"),
    ("Boxig", "Box", "Bx"),
    ("Loudness", "LUFS", "LU"),
];

/// Englische Kürzel der Effekte, deren Anzeige dort anders heißt.
const CODES_EN: [(&str, &str, &str); 13] = [
    ("Kanal E", "ChaE", "CE"),
    ("NS Eins", "NS1", "NS"),
    ("X Brumm", "Hum", "XH"),
    ("X Klick", "Clik", "XC"),
    ("S Breite", "Wdth", "SW"),
    ("Band", "Tape", "Tp"),
    ("Konsole", "Cons", "Cn"),
    ("Bandecho", "TEch", "TE"),
    ("Raum", "Room", "Rm"),
    ("Frische", "Frsh", "Fr"),
    ("Atem", "Brth", "Br"),
    ("Telefon", "Phon", "Pn"),
    ("Boxig", "Boxy", "Bx"),
];

/// Gleich breite Plätze: Maße der Insert Zelle, wenn die ganzen Namen nicht passen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    /// Breite jedes Platzes, belegt oder frei.
    pub cell: f32,
    /// Abstand zwischen den Plätzen.
    pub gap: f32,
    /// Abstand zum linken Rand der Spalte.
    pub pad_l: f32,
    /// Seitlicher Innenabstand eines Chips.
    pub chip_pad: f32,
}

/// Die Maße für eine Spalte der Breite `column`, `None` solange die ganzen Namen passen.
pub fn fit(names: &[Option<&str>], column: f32) -> Option<Fit> {
    let natural: f32 = names
        .iter()
        .map(|name| match name {
            Some(name) => text_w(effect_label(name), FONT_CHIP) + 2.0 * CHIP_PAD_X + BORDERS,
            None => PLUS_MIN_W,
        })
        .sum();
    let slots = VISIBLE_SLOTS as f32;
    if INSERTS_PAD_L + natural + (slots - 1.0) * CHIP_GAP + PAD_R <= column {
        return None;
    }
    let cell = |pad_l: f32, gap: f32| (column - pad_l - PAD_R - (slots - 1.0) * gap) / slots;
    let (pad_l, gap, chip_pad) = if cell(INSERTS_PAD_L, 3.0) >= ROOMY_CELL {
        (INSERTS_PAD_L, 3.0, 2.0)
    } else {
        (4.0, 2.0, 0.0)
    };
    Some(Fit {
        cell: cell(pad_l, gap),
        gap,
        pad_l,
        chip_pad,
    })
}

/// Text und Schriftgröße eines Chips im Platz `fit`.
pub fn label(name: &str, fit: Fit) -> (String, f32) {
    let inner = fit.cell - BORDERS - 2.0 * fit.chip_pad;
    let (code, narrow) = codes(name);
    let full = effect_label(name);
    if text_w(full, FONT_CHIP) <= inner {
        (full.to_string(), FONT_CHIP)
    } else if text_w(&code, FONT_CHIP) <= inner {
        (code, FONT_CHIP)
    } else {
        (narrow, FONT_NARROW)
    }
}

/// Die festen Kürzel eines Namens: bis vier Zeichen und, für die schmale Spalte, zwei.
///
/// Die eingebauten Effekte stehen in `CODES`. Ein Plugin mit mehreren Wörtern bekommt deren
/// Anfangsbuchstaben, damit Namen eines Herstellers unterscheidbar bleiben.
pub fn codes(name: &str) -> (String, String) {
    let english = match current() {
        Lang::En => CODES_EN.iter().find(|c| c.0 == name),
        Lang::De => None,
    };
    if let Some((_, code, narrow)) = english.or_else(|| CODES.iter().find(|c| c.0 == name)) {
        return (code.to_string(), narrow.to_string());
    }
    let words: Vec<&str> = name
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let code: String = match words.as_slice() {
        [word] => word.chars().take(4).collect(),
        _ => words
            .iter()
            .filter_map(|w| w.chars().next())
            .take(4)
            .collect(),
    };
    let narrow = code.chars().take(2).collect();
    (code, narrow)
}

/// Geschätzte Breite eines Textes in der Schriftgröße `size`, eher zu groß als zu klein.
pub fn text_w(text: &str, size: f32) -> f32 {
    let at_chip_size: f32 = text
        .chars()
        .map(|c| match c {
            'i' | 'l' | 'j' | 'I' | '1' | ' ' | '.' | '-' | '\'' => 4.0,
            'f' | 'r' | 't' => 5.0,
            'M' | 'W' | 'm' | 'w' => 11.0,
            c if c.is_uppercase() || c.is_numeric() => 8.5,
            _ => 7.0,
        })
        .sum();
    at_chip_size * size / FONT_CHIP
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::INSERTS_W;
    use crate::song::inserts::EFFECTS;
    use crate::song::track_layout::MIN_INSERTS_W;

    const CHAIN: [Option<&str>; 5] = [
        Some("Tune"),
        Some("V Comp"),
        Some("Telefon"),
        Some("Bandecho"),
        Some("Reverb"),
    ];

    #[test]
    fn five_slots_fit_every_allowed_column_width() {
        let mut column = MIN_INSERTS_W;
        while column <= 600.0 {
            if let Some(f) = fit(&CHAIN, column) {
                let used = f.pad_l + 5.0 * f.cell + 4.0 * f.gap;
                assert!(used <= column, "Spalte {column}: {used}");
                for name in EFFECTS.iter().map(|e| e.short) {
                    let (text, size) = label(name, f);
                    let w = text_w(&text, size) + 2.0 * f.chip_pad + 2.0;
                    assert!(
                        w <= f.cell + 0.5,
                        "Spalte {column}: {text} {w} > {}",
                        f.cell
                    );
                }
            }
            column += 1.0;
        }
        assert!(fit(&CHAIN, INSERTS_W).is_some());
        assert!(fit(&CHAIN, MIN_INSERTS_W).is_some());
    }

    #[test]
    fn short_names_keep_the_usual_layout() {
        // Eine breit gezogene Spalte, der Standard ist seit der großen Zeile schmal.
        let few = [Some("EQ"), Some("Comp"), None, None, None];
        assert_eq!(fit(&few, 234.0), None);
        assert_eq!(fit(&[None; 5], MIN_INSERTS_W), None);
    }

    #[test]
    fn the_codes_of_the_effects_are_unique() {
        let mut long = std::collections::HashSet::new();
        let mut narrow = std::collections::HashSet::new();
        for effect in &EFFECTS {
            let (a, b) = codes(effect.short);
            assert!(a.chars().count() <= 4, "{a}");
            assert_eq!(b.chars().count(), 2, "{b}");
            assert!(long.insert(a.to_lowercase()), "{a} doppelt");
            assert!(narrow.insert(b.to_lowercase()), "{b} doppelt");
        }
    }

    #[test]
    fn plugins_of_one_maker_stay_apart() {
        assert_eq!(codes("FabFilter Pro-Q 3").0, "FPQ3");
        assert_eq!(codes("FabFilter Pro-C 2").0, "FPC2");
        assert_eq!(codes("Kontakt").0, "Kont");
    }
}
