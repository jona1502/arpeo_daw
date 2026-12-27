//! Frequenzgang der Effekte `Telefon` und `Boxig` für die Anzeige im Fenster.
//!
//! Reine Rechnung ohne gpui bei [`CURVE_RATE`]. `Telefon` ist ein Hochpass und ein Tiefpass
//! vierter Ordnung (Butterworth) mit einem Peak für das Näseln, `Boxig` ein Peak. Ausgang, Mix
//! und alles, was verzerrt, zählen nicht. Regler werden nach ihrem Namen gesucht.

use crate::eq_curve::{BandKind, BandSetting, CURVE_MAX_HZ, CURVE_MIN_HZ, band_response_db};
use crate::fx_params::FxKind;

/// Frequenzgang von `kind` mit den Reglern `values` bei `hz` in dB, `None` für andere Effekte.
pub fn response_db(_kind: FxKind, _values: &[f32], _hz: f32) -> Option<f32> {
    None
}

/// `count` Punkte (Frequenz, Pegel), leer für andere Effekte.
pub fn curve(_kind: FxKind, _values: &[f32], _count: usize) -> Vec<(f32, f32)> {
    Vec::new()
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
}
