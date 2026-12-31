//! Texte und Rechnungen der großen Spurzeile ohne gpui (ADR 0086): Eingang, Werte Vol und Pan
//! (anzeigen, ziehen, eintippen), der kleine Pegel eines Sends und welche Zeilen sichtbar sind.

use crate::link::InputPorts;
use crate::song::track_input::input_label;
use rustdaw_model::{Send, Track, TrackKind};

use crate::mixer::{clamp_db, clamp_pan, db_to_position, format_db, format_pan, position_to_db};

/// Ein Wert der I/O Zelle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueField {
    /// Lautstärke in dB.
    Volume,
    /// Panorama, -1 bis 1.
    Pan,
}

/// So viele Pixel Zug führen über den ganzen Weg des Faders.
const VOLUME_DRAG_PX: f32 = 160.0;
/// So viele Pixel Zug führen von der Mitte bis ganz nach rechts.
const PAN_DRAG_PX: f32 = 100.0;
/// Umschalt: so viel feiner.
const FINE: f32 = 0.2;

/// Was im Feld Eingang steht: bei Send Spuren ihr Name, bei MIDI Spuren "MIDI" (sie nehmen
/// keinen Audio Eingang), sonst die Wahl der Spur mit den Namen des Geräts (ADR 0082).
pub fn input_text(track: &Track, ports: Option<&InputPorts>) -> String {
    match track.kind {
        TrackKind::Bus => track.name.clone(),
        TrackKind::Midi => "MIDI".to_owned(),
        TrackKind::Audio => input_label(track.input, ports),
    }
}

/// Text des Werts.
pub fn value_text(field: ValueField, value: f32) -> String {
    match field {
        ValueField::Volume => format_db(value),
        ValueField::Pan => format_pan(value),
    }
}

/// Der Wert nach einem Zug von `up` Pixeln nach oben, vom Wert `start` aus. Lautstärke folgt
/// der Kennlinie des Faders, beide rasten auf der angezeigten Stelle ein.
pub fn drag_value(field: ValueField, start: f32, up: f32, fine: bool) -> f32 {
    let up = if fine { up * FINE } else { up };
    if up == 0.0 || !up.is_finite() {
        return start;
    }
    match field {
        ValueField::Volume => {
            let position = (db_to_position(start) + up / VOLUME_DRAG_PX).clamp(0.0, 1.0);
            let db = position_to_db(position);
            if db.is_finite() {
                clamp_db((db * 10.0).round() / 10.0 + 0.0)
            } else {
                db
            }
        }
        ValueField::Pan => clamp_pan(((start + up / PAN_DRAG_PX) * 100.0).round() / 100.0 + 0.0),
    }
}

/// Liest einen eingetippten Wert, `None` bei Unbrauchbarem. Lautstärke: "-3", "-3,5", "+2 dB",
/// "-inf". Pan: "C", "L 20", "R35", "-20".
pub fn parse_value(field: ValueField, text: &str) -> Option<f32> {
    let text = text.trim().to_lowercase().replace(',', ".");
    match field {
        ValueField::Volume => {
            let text = text.strip_suffix("db").unwrap_or(&text).trim_end();
            if text == "-inf" || text == "-∞" {
                return Some(f32::NEG_INFINITY);
            }
            let db: f32 = text.parse().ok()?;
            db.is_finite().then(|| clamp_db(db))
        }
        ValueField::Pan => {
            if text == "c" {
                return Some(0.0);
            }
            let (sign, number) = if let Some(n) = text.strip_prefix('l') {
                (-1.0, n)
            } else if let Some(n) = text.strip_prefix('r') {
                (1.0, n)
            } else {
                (1.0, text.as_str())
            };
            let percent: f32 = number.trim().parse().ok()?;
            percent
                .is_finite()
                .then(|| clamp_pan(sign * percent / 100.0) + 0.0)
        }
    }
}

/// Der Pegel, der in einen Send geht: der Spurpegel `track_db` (hinter dem Regler gemessen)
/// plus der Send Pegel, vor dem Regler ohne dessen Anteil. Die Engine misst Sends nicht
/// einzeln, deshalb ist es gerechnet; ohne Rechengrundlage ist es still.
pub fn send_meter_db(track_db: f32, volume_db: f32, send: &Send) -> f32 {
    if send.mute {
        return f32::NEG_INFINITY;
    }
    let source = if send.pre_fader {
        if !volume_db.is_finite() {
            return f32::NEG_INFINITY;
        }
        track_db - volume_db
    } else {
        track_db
    };
    let db = source + send.level_db;
    if db.is_nan() { f32::NEG_INFINITY } else { db }
}

/// Ob eine Zeile von `top` bis `top + height` in den sichtbaren Bereich `window` reicht. Ohne
/// bekannten Bereich ist alles sichtbar.
pub fn in_window(top: f32, height: f32, window: Option<(f32, f32)>) -> bool {
    window.is_none_or(|(from, to)| top < to && top + height > from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_drag_goes_up_and_down_and_snaps() {
        let up = drag_value(ValueField::Volume, 0.0, 20.0, false);
        let down = drag_value(ValueField::Volume, 0.0, -20.0, false);
        assert!(up > 0.0 && down < 0.0);
        assert_eq!(up, (up * 10.0).round() / 10.0);
        assert_eq!(drag_value(ValueField::Volume, -3.0, 0.0, false), -3.0);
        assert!(drag_value(ValueField::Volume, 0.0, 20.0, true) < up);
        assert_eq!(
            drag_value(ValueField::Volume, 0.0, -1000.0, false),
            f32::NEG_INFINITY
        );
        assert_eq!(drag_value(ValueField::Volume, 0.0, 1000.0, false), 6.0);
    }

    #[test]
    fn pan_drag_is_clamped() {
        assert_eq!(drag_value(ValueField::Pan, 0.0, 30.0, false), 0.3);
        assert_eq!(drag_value(ValueField::Pan, 0.0, -500.0, false), -1.0);
    }

    #[test]
    fn typed_values_are_read() {
        let db = |t| parse_value(ValueField::Volume, t);
        assert_eq!(db("-3,5"), Some(-3.5));
        assert_eq!(db(" +2 dB "), Some(2.0));
        assert_eq!(db("99"), Some(6.0));
        assert_eq!(db("-inf"), Some(f32::NEG_INFINITY));
        assert_eq!(db("laut"), None);
        assert_eq!(db(""), None);
        let pan = |t| parse_value(ValueField::Pan, t);
        assert_eq!(pan("C"), Some(0.0));
        assert_eq!(pan("L 20"), Some(-0.2));
        assert_eq!(pan("r35"), Some(0.35));
        assert_eq!(pan("-200"), Some(-1.0));
        assert_eq!(pan("x"), None);
        assert_eq!(pan("nan"), None);
    }

    #[test]
    fn a_send_meter_follows_level_fader_and_mute() {
        let send = Send {
            level_db: -12.0,
            ..Send::default()
        };
        assert_eq!(send_meter_db(-6.0, -3.0, &send), -18.0);
        let pre = Send {
            pre_fader: true,
            ..send
        };
        assert_eq!(send_meter_db(-6.0, -3.0, &pre), -15.0);
        assert_eq!(
            send_meter_db(-6.0, f32::NEG_INFINITY, &pre),
            f32::NEG_INFINITY
        );
        let muted = Send { mute: true, ..send };
        assert_eq!(send_meter_db(-6.0, 0.0, &muted), f32::NEG_INFINITY);
    }

    #[test]
    fn only_rows_touching_the_window_are_visible() {
        assert!(in_window(0.0, 10.0, None));
        let window = Some((100.0, 200.0));
        assert!(in_window(90.0, 20.0, window));
        assert!(in_window(199.0, 20.0, window));
        assert!(!in_window(0.0, 100.0, window));
        assert!(!in_window(200.0, 20.0, window));
    }
}
