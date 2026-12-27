//! Frequenzgang der Effekte `Telefon` und `Boxig` für die Anzeige im Fenster.
//!
//! Reine Rechnung ohne gpui bei [`CURVE_RATE`]. `Telefon` ist ein Hochpass und ein Tiefpass
//! vierter Ordnung (Butterworth) mit einem Peak für das Näseln, `Boxig` ein Peak. Ausgang, Mix
//! und alles, was verzerrt, zählen nicht. Regler werden nach ihrem Namen gesucht.

use crate::eq_curve::{
    BandKind, BandSetting, CURVE_MAX_HZ, CURVE_MIN_HZ, CURVE_RATE, band_response_db,
};
use crate::fx_params::{Control, FxKind};

/// Eckfrequenzen und Peaks bleiben wie in `dsp::biquad` unter diesem Anteil der Abtastrate.
const MAX_CORNER: f32 = 0.45;
/// Tiefer fällt die Kurve nicht, so bleibt sie endlich.
const FLOOR_DB: f32 = -120.0;
/// Größter Hub der Peaks in dB.
const PEAK_DB: f32 = 12.0;
/// Mitte und Güte des Näselns je Gerät: Telefon, Handy, Funk, Megafon.
const DEVICES: [(f32, f32); 4] = [(1700.0, 1.2), (2400.0, 1.5), (1400.0, 2.0), (1100.0, 2.5)];

/// Welche Kurve ein Effekt hat.
#[derive(Clone, Copy)]
enum Tone {
    Phone,
    Boxy,
}

fn tone(kind: FxKind) -> Option<Tone> {
    let is = |name| FxKind::from_name(name) == Some(kind);
    if is("Telefon") {
        Some(Tone::Phone)
    } else {
        is("Boxig").then_some(Tone::Boxy)
    }
}

/// Der Wert des Reglers `name`, in seinem Bereich. Fehlt er oder ist er nicht endlich, gilt die
/// Vorgabe. Bei einer Wahl ist es die Nummer des Eintrags.
fn value(kind: FxKind, values: &[f32], name: &str) -> f32 {
    let mut params = (0..kind.param_count()).filter_map(|i| Some((i, kind.param(i)?)));
    let Some((index, param)) = params.find(|(_, p)| p.name == name) else {
        return 0.0;
    };
    let given = values.get(index).copied().filter(|v| v.is_finite());
    let given = given.unwrap_or_else(|| param.default_value());
    match param.control {
        Control::Knob(spec) => given.clamp(spec.min, spec.max),
        _ => param.control.choice_index(given) as f32,
    }
}

fn peak_db(freq: f32, q: f32, gain_db: f32, hz: f32) -> f32 {
    let band = BandSetting {
        kind: BandKind::Peak,
        freq,
        q,
        gain_db,
        enabled: true,
    };
    band_response_db(&band, hz)
}

/// Hochpass oder Tiefpass vierter Ordnung. Zwei RBJ Biquads mit Q 0,5412 und 1,3066 sind genau
/// ein Butterworth nach bilinearer Transformation, dessen Betrag sich direkt rechnen lässt.
fn butterworth_db(corner: f32, hz: f32, high_pass: bool) -> f32 {
    let warp = |f: f32| (std::f64::consts::PI * f64::from(f / CURVE_RATE)).tan();
    let ratio = warp(hz) / warp(corner.min(CURVE_RATE * MAX_CORNER));
    let ratio = if high_pass { ratio.recip() } else { ratio };
    (-10.0 * ratio.powi(8).ln_1p() / std::f64::consts::LN_10) as f32
}

/// Frequenzgang von `kind` mit den Reglern `values` bei `hz` in dB, `None` für andere Effekte.
/// Eine nicht endliche oder nicht positive Frequenz ergibt 0 dB.
pub fn response_db(kind: FxKind, values: &[f32], hz: f32) -> Option<f32> {
    let tone = tone(kind)?;
    if !hz.is_finite() || hz <= 0.0 {
        return Some(0.0);
    }
    // Knapp unter Nyquist, darüber gibt es keinen Frequenzgang.
    let hz = hz.min(CURVE_RATE * 0.499);
    let get = |name| value(kind, values, name);
    let db = match tone {
        Tone::Phone => {
            let device = DEVICES.get(get("Gerät") as usize);
            let (freq, q) = device.copied().unwrap_or(DEVICES[0]);
            butterworth_db(get("Hochpass"), hz, true)
                + butterworth_db(get("Tiefpass"), hz, false)
                + peak_db(freq, q, PEAK_DB * get("Nasal"), hz)
        }
        Tone::Boxy => {
            let q = 2.5 * 0.2f32.powf(get("Breite"));
            peak_db(get("Frequenz"), q, PEAK_DB * get("Boxig"), hz)
        }
    };
    Some(db.max(FLOOR_DB))
}

/// `count` Punkte (Frequenz in Hz, Pegel in dB), logarithmisch von [`CURVE_MIN_HZ`] bis
/// [`CURVE_MAX_HZ`], mindestens 2. Leer für andere Effekte.
pub fn curve(kind: FxKind, values: &[f32], count: usize) -> Vec<(f32, f32)> {
    let last = count.max(2) - 1;
    let ratio = (CURVE_MAX_HZ / CURVE_MIN_HZ).ln();
    (0..=last)
        .filter_map(|i| {
            let hz = CURVE_MIN_HZ * (ratio * i as f32 / last as f32).exp();
            Some((hz, response_db(kind, values, hz)?))
        })
        .collect()
}

/// Ob die Kurve nur eine Obergrenze ist: `Boxig` senkt unter 0 nur, was heraussticht.
pub fn only_tames(kind: FxKind, values: &[f32]) -> bool {
    matches!(tone(kind), Some(Tone::Boxy)) && value(kind, values, "Boxig") < 0.0
}

/// Unterer und oberer Rand der Anzeige in dB.
pub fn view_range(kind: FxKind) -> (f32, f32) {
    match tone(kind) {
        Some(Tone::Phone) => (-36.0, 15.0),
        _ => (-15.0, 15.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(name: &str) -> FxKind {
        FxKind::from_name(name).unwrap()
    }

    /// Die Vorgaben von `name` mit den Änderungen `edits` nach Reglernamen.
    fn values(name: &str, edits: &[(&str, f32)]) -> Vec<f32> {
        let kind = kind(name);
        let param = |i| kind.param(i).unwrap();
        let mut values: Vec<f32> = (0..kind.param_count())
            .map(|i| param(i).default_value())
            .collect();
        for (name, value) in edits {
            let at = (0..kind.param_count()).find(|&i| param(i).name == *name);
            values[at.unwrap()] = *value;
        }
        values
    }

    fn db(name: &str, edits: &[(&str, f32)], hz: f32) -> f32 {
        response_db(kind(name), &values(name, edits), hz).unwrap()
    }

    #[test]
    fn telephone_passes_the_middle_and_falls_24_db_per_octave() {
        let edits = [("Nasal", 0.0), ("Hochpass", 200.0), ("Tiefpass", 3000.0)];
        let at = |hz| db("Telefon", &edits, hz);
        assert!(at(800.0).abs() < 0.1);
        for corner in [200.0, 3000.0] {
            assert!((at(corner) + 3.01).abs() < 0.05, "{corner}");
        }
        assert!((at(25.0) - at(50.0) + 24.0).abs() < 0.2);
        assert!(at(12_000.0) - at(6000.0) < -24.0);
    }

    #[test]
    fn every_device_has_its_own_nasal_peak() {
        let devices = [(1700.0, 1.2), (2400.0, 1.5), (1400.0, 2.0), (1100.0, 2.5)];
        let edits = |device: usize, nasal| {
            [
                ("Gerät", device as f32),
                ("Nasal", nasal),
                ("Hochpass", 80.0),
                ("Tiefpass", 10_000.0),
            ]
        };
        for (device, (hz, q)) in devices.into_iter().enumerate() {
            let lift = |hz| {
                db("Telefon", &edits(device, 0.5), hz) - db("Telefon", &edits(device, 0.0), hz)
            };
            assert!((lift(hz) - 6.0).abs() < 0.01, "{device}");
            let band = BandSetting {
                kind: BandKind::Peak,
                freq: hz,
                q,
                gain_db: 6.0,
                enabled: true,
            };
            let off = hz * 1.5;
            assert!((lift(off) - band_response_db(&band, off)).abs() < 0.01);
        }
    }

    #[test]
    fn boxy_peaks_or_cuts_at_its_frequency_and_width_widens() {
        for boxy in [1.0, 0.5, -0.5, -1.0] {
            let got = db("Boxig", &[("Boxig", boxy), ("Frequenz", 600.0)], 600.0);
            assert!((got - 12.0 * boxy).abs() < 0.01, "{boxy} {got}");
        }
        let off = |width| db("Boxig", &[("Breite", width)], 900.0);
        assert!(off(1.0) > off(0.0) + 1.0);
        assert_eq!(db("Boxig", &[("Boxig", 0.0)], 450.0), 0.0);
    }

    #[test]
    fn output_and_mix_do_not_count() {
        for name in ["Telefon", "Boxig"] {
            let edits = [("Ausgang", -12.0), ("Mix", 0.0)];
            assert_eq!(db(name, &edits, 700.0), db(name, &[], 700.0));
        }
    }

    #[test]
    fn broken_input_is_harmless_and_other_effects_have_no_curve() {
        for name in ["Telefon", "Boxig"] {
            let count = kind(name).param_count();
            for bad in [vec![f32::NAN; count], vec![f32::INFINITY; count], vec![]] {
                for hz in [f32::NAN, -1.0, 0.0, 20.0, 1000.0, 20_000.0, 1e9] {
                    let got = response_db(kind(name), &bad, hz).unwrap();
                    assert!(got.is_finite(), "{name} {hz} {got}");
                }
            }
            // Fehlende Werte sind die Vorgaben.
            assert_eq!(
                response_db(kind(name), &[], 1000.0),
                Some(db(name, &[], 1000.0))
            );
        }
        assert_eq!(response_db(FxKind::Delay, &[], 1000.0), None);
    }

    #[test]
    fn the_curve_runs_from_20_hz_to_20_khz() {
        let points = curve(kind("Boxig"), &[], 101);
        assert_eq!(points.len(), 101);
        assert!((points[0].0 - CURVE_MIN_HZ).abs() < 1e-3);
        assert!((points[100].0 - CURVE_MAX_HZ).abs() < 1.0);
        assert!(curve(FxKind::Delay, &[], 101).is_empty());
    }

    #[test]
    fn only_boxy_below_zero_tames_and_the_view_fits() {
        for (name, amount, tames) in [("Boxig", -0.5, true), ("Boxig", 0.5, false)] {
            assert_eq!(
                only_tames(kind(name), &values(name, &[("Boxig", amount)])),
                tames
            );
        }
        assert!(!only_tames(kind("Telefon"), &[]));
        assert_eq!(view_range(kind("Telefon")), (-36.0, 15.0));
        assert_eq!(view_range(kind("Boxig")), (-15.0, 15.0));
    }
}
