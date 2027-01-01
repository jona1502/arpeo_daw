//! Rechnung des XY Felds im Fenster von "Pitch", ohne gpui: Tonhöhe waagerecht, Formant
//! senkrecht. Stellen sind Anteile der Fläche von links oben, 0 bis 1.
//!
//! Oben ist der Formant +12, die Stimme klingt heller, wie aus einem kleineren Kopf.

use crate::i18n::FxMsg;
use crate::i18n::localize;
use crate::widgets::knob::{FINE_FACTOR, KnobSpec, Mapping, Unit};

/// Beide Achsen reichen von `-SPAN` bis `SPAN` Halbtöne, wie ihre Regler.
pub const SPAN: f32 = 12.0;
/// Name des Reglers der waagerechten Achse in der Tabelle.
pub const PITCH: &str = "Halbtöne";
/// Name des Reglers der senkrechten Achse in der Tabelle.
pub const FORMANT: &str = "Formant";

/// Beschriftung einer Ecke des Felds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Corner {
    /// Rechts statt links.
    pub right: bool,
    /// Oben statt unten.
    pub top: bool,
    /// Wie die Stimme dort klingt.
    pub text: &'static str,
    /// Die beiden Ecken, in denen Tonhöhe und Formant gleich laufen, sind weniger blass.
    pub main: bool,
}

const fn corner(right: bool, top: bool, text: &'static str, main: bool) -> Corner {
    Corner {
        right,
        top,
        text,
        main,
    }
}

/// Die vier Ecken.
pub const CORNERS: [Corner; 4] = [
    corner(false, false, "Tief und groß", true),
    corner(true, true, "Hoch und klein", true),
    corner(false, true, "Tief und klein", false),
    corner(true, false, "Hoch und groß", false),
];

/// Art einer Rasterlinie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    /// Die Null, betont.
    Center,
    /// Quinte oder Oktave, dezent.
    Marked,
    /// Alle übrigen, kaum zu sehen.
    Faint,
}

/// Tonhöhe und Formant in Halbtönen.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    /// Tonhöhe.
    pub semitones: f32,
    /// Formant.
    pub formant: f32,
}

/// Ein laufendes Ziehen. Ohne Umschalt liegt der Punkt unter der Maus, mit Umschalt bewegt er sich
/// wie ein Drehregler nur um [`FINE_FACTOR`] des Wegs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drag {
    /// Stelle der Maus und Wert, von denen aus der Weg zählt.
    anchor: (f32, f32),
    from: Point,
    /// Letzte Stelle der Maus.
    last: (f32, f32),
    fine: bool,
}

/// Klemmt auf die Achse, NaN ist die Vorgabe 0.
fn limit(value: f32) -> f32 {
    if value.is_nan() {
        0.0
    } else {
        value.clamp(-SPAN, SPAN)
    }
}

impl Point {
    /// Stelle des Punkts im Feld.
    pub fn place(self) -> (f32, f32) {
        let x = (limit(self.semitones) + SPAN) / (2.0 * SPAN);
        let y = (SPAN - limit(self.formant)) / (2.0 * SPAN);
        (x, y)
    }

    /// Der Wert an der Stelle `place`, noch ohne Grenzen und Raster.
    pub fn at((x, y): (f32, f32)) -> Self {
        Self {
            semitones: x * 2.0 * SPAN - SPAN,
            formant: SPAN - y * 2.0 * SPAN,
        }
    }

    /// In den Grenzen und im Raster: der Formant in 0,1 Schritten, die Tonhöhe auf ganzen
    /// Halbtönen, außer `fine`.
    pub fn snapped(self, fine: bool) -> Self {
        let semitones = limit(self.semitones);
        let semitones = if fine { semitones } else { semitones.round() };
        let formant = (limit(self.formant) * 10.0).round() / 10.0;
        // Die Addition macht aus -0 eine 0.
        Self {
            semitones: semitones + 0.0,
            formant: formant + 0.0,
        }
    }

    /// Beide Werte als Text, etwa "+5 HT, Formant +3,0 HT".
    pub fn readout(self) -> String {
        let spec = KnobSpec::new(-SPAN, SPAN, 0.0, Mapping::Linear, Unit::Semitones);
        let semitones = spec.format(self.semitones);
        // Der Formant zeigt immer eine Stelle, so springt die Breite beim Ziehen weniger.
        let formant = (limit(self.formant) * 10.0).round() / 10.0 + 0.0;
        let sign = if formant > 0.0 { "+" } else { "" };
        let formant = localize(format!("{sign}{formant:.1}"));
        FxMsg::VoiceValues { semitones, formant }.text()
    }
}

impl Drag {
    /// Beginn an der Stelle `pointer`, der Punkt steht auf `current`.
    pub fn begin(pointer: (f32, f32), current: Point, fine: bool) -> Self {
        Self {
            anchor: pointer,
            from: if fine { current } else { Point::at(pointer) },
            last: pointer,
            fine,
        }
    }

    /// Der Wert, wenn die Maus bei `pointer` ist und der Punkt auf `current` steht. Außerhalb des
    /// Felds klemmt er. Wechselt `fine` mitten im Ziehen, wird neu angesetzt, damit er nicht
    /// springt.
    pub fn to(&mut self, pointer: (f32, f32), current: Point, fine: bool) -> Point {
        if !pointer.0.is_finite() || !pointer.1.is_finite() {
            return current;
        }
        if fine != self.fine {
            (self.anchor, self.from, self.fine) = (self.last, current, fine);
        }
        self.last = pointer;
        let factor = if fine { FINE_FACTOR } else { 1.0 };
        let moved = |now: f32, was: f32| (now - was) * 2.0 * SPAN * factor;
        Point {
            semitones: self.from.semitones + moved(pointer.0, self.anchor.0),
            formant: self.from.formant - moved(pointer.1, self.anchor.1),
        }
        .snapped(fine)
    }
}

/// Senkrechte Linien, eine je Halbton, mit ihrer Stelle von links.
pub fn pitch_rules() -> impl Iterator<Item = (f32, Rule)> {
    (-12_i16..=12).map(|step| {
        let rule = match step.abs() {
            0 => Rule::Center,
            7 | 12 => Rule::Marked,
            _ => Rule::Faint,
        };
        let point = Point {
            semitones: f32::from(step),
            formant: 0.0,
        };
        (point.place().0, rule)
    })
}

/// Waagerechte Linien, alle drei Halbtöne Formant, mit ihrer Stelle von oben.
pub fn formant_rules() -> impl Iterator<Item = (f32, Rule)> {
    (-4_i16..=4).map(|step| {
        let rule = match step.abs() {
            0 => Rule::Center,
            4 => Rule::Marked,
            _ => Rule::Faint,
        };
        let formant = f32::from(step) * 3.0;
        let point = Point {
            semitones: 0.0,
            formant,
        };
        (point.place().1, rule)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fx_params::{Control, FxKind};

    fn at(semitones: f32, formant: f32) -> Point {
        Point { semitones, formant }
    }

    #[test]
    fn the_axes_are_the_knobs_of_pitch() {
        let kind = FxKind::from_name("Pitch").unwrap();
        let mut params = (0..kind.param_count()).filter_map(|i| kind.param(i));
        for name in [PITCH, FORMANT] {
            let param = params.clone().find(|p| p.name == name).expect(name);
            let Control::Knob(spec) = param.control else {
                panic!("{name} ist kein Drehregler");
            };
            assert_eq!((spec.min, spec.max, spec.default), (-SPAN, SPAN, 0.0));
        }
        assert!(params.any(|p| p.name == "Cent"));
    }

    #[test]
    fn a_value_and_its_place_agree() {
        assert_eq!(at(0.0, 0.0).place(), (0.5, 0.5));
        assert_eq!(at(-12.0, -12.0).place(), (0.0, 1.0));
        assert_eq!(at(12.0, 12.0).place(), (1.0, 0.0), "oben ist +12");
        for point in [at(5.0, 3.0), at(-7.0, -2.5), at(0.0, 11.9)] {
            let back = Point::at(point.place()).snapped(false);
            assert_eq!(back, point, "{point:?}");
        }
    }

    #[test]
    fn places_outside_clamp_and_nan_is_the_default() {
        assert_eq!(at(40.0, -40.0).place(), (1.0, 1.0));
        assert_eq!(Point::at((-3.0, 9.0)).snapped(false), at(-12.0, -12.0));
        assert_eq!(Point::at((2.0, -1.0)).snapped(true), at(12.0, 12.0));
        assert_eq!(at(f32::NAN, f32::NAN).place(), (0.5, 0.5));
        assert_eq!(at(f32::NAN, f32::NAN).snapped(false), at(0.0, 0.0));
    }

    #[test]
    fn the_pitch_snaps_to_semitones_unless_fine() {
        assert_eq!(at(4.6, 3.04).snapped(false), at(5.0, 3.0));
        assert_eq!(at(4.6, 3.06).snapped(true), at(4.6, 3.1));
        assert_eq!(at(-0.3, -0.04).snapped(false), at(0.0, 0.0));
        assert!(at(-0.3, -0.04).snapped(false).semitones.is_sign_positive());
    }

    #[test]
    fn a_drag_puts_the_point_under_the_mouse() {
        let start = at(1.0, 1.0);
        let mut drag = Drag::begin(at(5.0, 3.0).place(), start, false);
        let pressed = drag.to(at(5.0, 3.0).place(), start, false);
        assert_eq!(pressed, at(5.0, 3.0));
        // Über den Rand hinaus bleibt es gefasst und kommt ohne Versatz zurück.
        assert_eq!(drag.to((7.0, -3.0), pressed, false), at(12.0, 12.0));
        let back = drag.to(at(-2.0, 0.5).place(), pressed, false);
        assert_eq!(back, at(-2.0, 0.5));
        assert_eq!(drag.to((f32::NAN, 0.0), back, false), back);
    }

    #[test]
    fn with_shift_the_point_does_not_jump_and_moves_a_tenth() {
        let start = at(5.0, 3.0);
        let mut drag = Drag::begin((0.1, 0.9), start, true);
        assert_eq!(drag.to((0.1, 0.9), start, true), start, "kein Sprung");
        // Ein Zehntel der Breite sind 2,4 Halbtöne, davon ein Zehntel.
        let moved = drag.to((0.2, 0.9), start, true);
        assert!((moved.semitones - 5.24).abs() < 1e-4, "{moved:?}");
        assert_eq!(moved.formant, 3.0);
        // Nach oben wird der Formant größer.
        let up = drag.to((0.2, 0.65), moved, true);
        assert_eq!(up.formant, 3.6);
        // Umschalt loslassen: der Wert springt nicht zur Maus, er rastet nur ein.
        assert_eq!(drag.to((0.2, 0.65), up, false), at(5.0, 3.6));
    }

    #[test]
    fn pressing_shift_while_dragging_does_not_jump() {
        let mut drag = Drag::begin((0.5, 0.5), Point::default(), false);
        let far = drag.to((1.0, 0.0), Point::default(), false);
        assert_eq!(drag.to((1.0, 0.0), far, true), far);
    }

    #[test]
    fn the_readout_names_both_values() {
        let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
        assert_eq!(at(5.0, 3.0).readout(), "+5 HT, Formant +3,0 HT");
        assert_eq!(at(-2.5, -0.5).readout(), "-2,5 HT, Formant -0,5 HT");
        assert_eq!(at(0.0, -0.0).readout(), "0 HT, Formant 0,0 HT");
    }

    #[test]
    fn the_grid_marks_the_middle_fifths_and_octaves() {
        let marked = |rules: Vec<(f32, Rule)>, want: Rule| {
            let hits = rules.into_iter().filter(|(_, rule)| *rule == want);
            hits.map(|(place, _)| place).collect::<Vec<_>>()
        };
        let x = |semitones| at(semitones, 0.0).place().0;
        let pitch: Vec<_> = pitch_rules().collect();
        assert_eq!(pitch.len(), 25);
        assert_eq!(marked(pitch.clone(), Rule::Center), [0.5]);
        assert_eq!(marked(pitch, Rule::Marked), [-12.0, -7.0, 7.0, 12.0].map(x));
        let formant: Vec<_> = formant_rules().collect();
        assert_eq!(marked(formant.clone(), Rule::Center), [0.5]);
        assert_eq!(marked(formant, Rule::Marked), [1.0, 0.0]);
    }

    #[test]
    fn the_corners_say_how_the_voice_sounds_there() {
        let text = |semitones, formant| {
            let (x, y) = at(semitones, formant).place();
            let hit = CORNERS
                .iter()
                .find(|c| (c.right, c.top) == (x > 0.5, y < 0.5));
            hit.map(|c| c.text)
        };
        assert_eq!(text(-12.0, -12.0), Some("Tief und groß"));
        assert_eq!(text(12.0, 12.0), Some("Hoch und klein"));
        assert_eq!(text(-12.0, 12.0), Some("Tief und klein"));
        assert_eq!(text(12.0, -12.0), Some("Hoch und groß"));
    }
}
