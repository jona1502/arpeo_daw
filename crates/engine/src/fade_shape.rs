//! Kurvenformen der Clip Blenden. Referenz ist `rustdaw_model::FadeCurve::gain`.

/// Kurvenform einer Blende des Plans (spiegelt `rustdaw_model::FadeCurve`, damit der Plan kein
/// Modell Typ ist, anders als `PlanPoint::curve`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FadeShape {
    /// Gerade Linie von 0 nach 1.
    #[default]
    Linear,
    /// Viertelsinus, haelt die Leistung bei Ueberblendungen gleich.
    EqualPower,
    /// `(10^(2x) - 1) / 99`: lange leise, am Ende steil.
    Exponential,
    /// Smoothstep `3x^2 - 2x^3`.
    SCurve,
}

/// Abschnitte der Tabelle fuer [`FadeShape::Exponential`]. Zwischen den Stuetzstellen geht es
/// gerade, der Fehler bleibt unter `2e-5`.
const STEPS: usize = 512;

/// `10^(2 / STEPS)`, das Verhaeltnis zweier Stuetzstellen.
const RATIO: f64 = 1.009_035_044_841_447_4;

/// Die Stuetzstellen der exponentiellen Form, beim Uebersetzen gerechnet: im Audio Thread also
/// weder `powf` noch eine Initialisierung beim ersten Zugriff.
const EXPONENTIAL: [f32; STEPS + 1] = {
    let mut table = [0.0; STEPS + 1];
    let mut power = 1.0f64;
    let mut i = 0;
    while i <= STEPS {
        table[i] = ((power - 1.0) / 99.0) as f32;
        power *= RATIO;
        i += 1;
    }
    table
};

impl FadeShape {
    /// Kurve fuer `x` in 0 bis 1: 0 bleibt 0, 1 bleibt 1.
    pub(crate) fn apply(self, x: f32) -> f32 {
        match self {
            Self::Linear => x,
            Self::EqualPower => (x * std::f32::consts::FRAC_PI_2).sin(),
            Self::Exponential => exponential(x),
            Self::SCurve => x * x * (3.0 - 2.0 * x),
        }
    }
}

fn exponential(x: f32) -> f32 {
    let at = x.clamp(0.0, 1.0) * STEPS as f32;
    let i = (at as usize).min(STEPS - 1);
    // `i + 1` liegt immer in der Tabelle, `get` haelt den Weg ohne Panic.
    let lo = EXPONENTIAL.get(i).copied().unwrap_or(0.0);
    let hi = EXPONENTIAL.get(i + 1).copied().unwrap_or(1.0);
    lo + (hi - lo) * (at - i as f32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustdaw_model::FadeCurve;

    #[test]
    fn the_shapes_follow_the_model() {
        let pairs = [
            (FadeShape::Linear, FadeCurve::Linear),
            (FadeShape::EqualPower, FadeCurve::EqualPower),
            (FadeShape::Exponential, FadeCurve::Exponential),
            (FadeShape::SCurve, FadeCurve::SCurve),
        ];
        for (shape, curve) in pairs {
            for i in 0..=10_000 {
                let x = i as f32 / 10_000.0;
                let (got, want) = (shape.apply(x), curve.gain(x));
                assert!((got - want).abs() < 3e-5, "{shape:?} {x}: {got} vs {want}");
            }
            assert_eq!(shape.apply(0.0), 0.0);
            assert!((shape.apply(1.0) - 1.0).abs() < 1e-6, "{shape:?}");
        }
    }
}
