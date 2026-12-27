//! Breite und Beschriftung der fünf Insert Plätze in der Spurliste, ohne gpui.
//!
//! Passen die ganzen Namen, bleibt es beim gewohnten Bild: Chips so breit wie ihr Name, die
//! "+" Felder schrumpfen. Sonst bekommen alle fünf Plätze dieselbe Breite, und ein Name, der
//! nicht hineinpasst, weicht einem festen Kürzel. Der volle Name steht im Tooltip.

use crate::design::{FONT_CHIP, INSERTS_PAD_L};
use crate::song::track_list::VISIBLE_SLOTS;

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
pub fn fit(_names: &[Option<&str>], _column: f32) -> Option<Fit> {
    None
}

/// Text und Schriftgröße eines Chips im Platz `fit`.
pub fn label(name: &str, _fit: Fit) -> (String, f32) {
    (name.to_string(), FONT_CHIP)
}

/// Die festen Kürzel eines Namens: bis vier Zeichen und, für die schmale Spalte, zwei.
pub fn codes(name: &str) -> (String, String) {
    let _ = (VISIBLE_SLOTS, INSERTS_PAD_L);
    (name.to_string(), name.to_string())
}

/// Geschätzte Breite eines Textes in der Schriftgröße `size`.
pub fn text_w(_text: &str, _size: f32) -> f32 {
    0.0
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
        let few = [Some("EQ"), Some("Comp"), None, None, None];
        assert_eq!(fit(&few, INSERTS_W), None);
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
