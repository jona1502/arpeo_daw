//! Echozeiten auf Notenwerte im Tempo, ohne gpui (ADR 0066).
//!
//! Die Zeit wird einmal gesetzt, sie folgt dem Tempo danach nicht von selbst.

/// So weit darf die Zeit vom Notenwert abweichen und gilt noch als passend, in Millisekunden.
pub const TOLERANCE_MS: f32 = 0.5;

/// Ein Notenwert zur Wahl.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Note {
    /// Kurze Beschriftung.
    pub label: &'static str,
    /// Länge in Vierteln.
    pub quarters: f32,
}

/// Die Notenwerte von lang nach kurz.
pub const NOTES: [Note; 5] = [
    Note {
        label: "1/4",
        quarters: 1.0,
    },
    Note {
        label: "1/8.",
        quarters: 0.75,
    },
    Note {
        label: "1/8",
        quarters: 0.5,
    },
    Note {
        label: "1/8T",
        quarters: 1.0 / 3.0,
    },
    Note {
        label: "1/16",
        quarters: 0.25,
    },
];

/// Stand eines Knopfs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    /// Außerhalb des Reglers oder ohne sinnvolles Tempo.
    Outside,
    /// Ein Klick setzt die Zeit auf so viele Millisekunden.
    Free(f32),
    /// Die Zeit passt schon.
    On(f32),
}

/// Länge von `note` bei `bpm` in Millisekunden, `None` bei unsinnigem Tempo.
pub fn millis(note: Note, bpm: f32) -> Option<f32> {
    let ms = note.quarters * 60_000.0 / bpm;
    (bpm > 0.0 && ms.is_finite() && ms > 0.0).then_some(ms)
}

/// Stand des Knopfs für `note`, der Regler reicht von `min` bis `max` und steht auf `value`.
pub fn state(note: Note, bpm: f32, value: f32, min: f32, max: f32) -> State {
    match millis(note, bpm).filter(|ms| (min..=max).contains(ms)) {
        None => State::Outside,
        Some(ms) if (value - ms).abs() <= TOLERANCE_MS => State::On(ms),
        Some(ms) => State::Free(ms),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(bpm: f32) -> Vec<f32> {
        NOTES.iter().filter_map(|&n| millis(n, bpm)).collect()
    }

    fn near(got: &[f32], want: &[f32]) {
        assert_eq!(got.len(), want.len(), "{got:?}");
        for (g, w) in got.iter().zip(want) {
            assert!((g - w).abs() < 0.01, "{got:?} {want:?}");
        }
    }

    #[test]
    fn the_notes_at_120_and_93_bpm() {
        near(&all(120.0), &[500.0, 375.0, 250.0, 166.667, 125.0]);
        near(&all(93.0), &[645.161, 483.871, 322.581, 215.054, 161.290]);
    }

    #[test]
    fn a_nonsense_tempo_gives_nothing() {
        for bpm in [0.0, -120.0, f32::NAN, f32::INFINITY] {
            assert!(all(bpm).is_empty(), "{bpm}");
            assert_eq!(state(NOTES[0], bpm, 500.0, 1.0, 2000.0), State::Outside);
        }
    }

    #[test]
    fn a_note_matches_within_half_a_millisecond() {
        let quarter = NOTES[0];
        for value in [500.0, 500.4, 499.6] {
            assert_eq!(state(quarter, 120.0, value, 1.0, 2000.0), State::On(500.0));
        }
        for value in [500.6, 499.4, 250.0] {
            assert_eq!(
                state(quarter, 120.0, value, 1.0, 2000.0),
                State::Free(500.0)
            );
        }
    }

    #[test]
    fn a_note_outside_the_knob_is_dead() {
        assert_eq!(state(NOTES[0], 20.0, 2000.0, 1.0, 2000.0), State::Outside);
        assert_eq!(state(NOTES[4], 999.0, 20.0, 20.0, 2000.0), State::Outside);
        assert_eq!(
            state(NOTES[0], 30.0, 2000.0, 1.0, 2000.0),
            State::On(2000.0)
        );
    }
}
