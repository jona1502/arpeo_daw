//! Effekte der gewählten Spur ohne gpui: die belegten Plätze, ihre wichtigsten Regler und die
//! Reglerwerte, wie die Shell sie dem Vollbild Mixer gibt.

use rustdaw_model::{Slot, Track, TrackId};

use crate::fx_params::{Control, EQ_BANDS, FxKind};
use crate::fx_values::FxValues;
use crate::popup::effect_logic::{InsertOwner, Key};

/// Höchstens so viele Regler zeigt ein Effekt Reiter (sie passen nebeneinander in die Spalte).
pub const MAIN_CONTROLS: usize = 5;

/// Die Effekte einer Spur: die belegten Plätze von A nach J mit dem Namen des Plugins.
pub fn effect_tabs(track: &Track) -> impl Iterator<Item = (usize, &str)> {
    track
        .inserts
        .iter()
        .enumerate()
        .filter_map(|(slot, s)| match s {
            Slot::Plugin { name, .. } => Some((slot, name.as_str())),
            Slot::Empty => None,
        })
}

/// Die Engine Indizes der Regler, die ein Effekt Reiter zeigt: beim EQ die Gains der fünf
/// Bänder, sonst die ersten Drehregler der Tabelle, höchstens [`MAIN_CONTROLS`].
pub fn main_params(kind: FxKind) -> impl Iterator<Item = usize> {
    (0..kind.param_count())
        .filter(move |&i| {
            if kind == FxKind::Eq {
                i < EQ_BANDS * 3 && i % 3 == 2
            } else {
                kind.param(i)
                    .is_some_and(|p| matches!(p.control, Control::Knob(_)))
            }
        })
        .take(MAIN_CONTROLS)
}

/// Reglerwerte der eingebauten Effekte einer Spur, wie die Shell sie dem Mixer gibt. Die Werte
/// selbst leben in den Effektfenstern ([`FxValues`]), der Mixer zeigt eine Kopie.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FxSnapshot {
    /// Die Spur.
    pub track: Option<TrackId>,
    /// Je belegtem Platz mit eingebautem Effekt: Platz, Art und Werte.
    pub slots: Vec<(usize, FxKind, Vec<f32>)>,
}

impl FxSnapshot {
    /// Die Werte des Platzes `slot`, wenn dort ein Effekt der Art `kind` liegt.
    pub fn values(&self, slot: usize, kind: FxKind) -> Option<&[f32]> {
        self.slots
            .iter()
            .find(|(s, k, _)| *s == slot && *k == kind)
            .map(|(_, _, v)| v.as_slice())
    }

    /// Die Kopie für `track` aus den Werten der Effektfenster.
    pub fn of_track(track: Option<&Track>, values: &FxValues) -> Self {
        let Some(track) = track else {
            return Self::default();
        };
        let slots = effect_tabs(track)
            .filter_map(|(slot, name)| {
                let kind = FxKind::from_name(name)?;
                Some((
                    slot,
                    kind,
                    values.values((InsertOwner::Track(track.id), slot), kind),
                ))
            })
            .collect();
        Self {
            track: Some(track.id),
            slots,
        }
    }

    /// Setzt einen Wert in der Kopie, damit der Regler nicht auf die Antwort der Shell wartet.
    pub fn set(&mut self, key: Key, index: usize, value: f32) {
        if self.track != key.0.track() {
            return;
        }
        if let Some(v) = self
            .slots
            .iter_mut()
            .find(|(s, _, _)| *s == key.1)
            .and_then(|(_, _, v)| v.get_mut(index))
        {
            *v = value;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustdaw_model::{Rgb, TrackKind};

    fn plugin(name: &str) -> Slot {
        Slot::Plugin {
            name: name.into(),
            bypass: false,
            external: None,
            sidechain: None,
        }
    }

    fn track(id: u32, slots: &[(usize, &str)]) -> Track {
        let mut t = Track::new(TrackId(id), "T", Rgb(1, 2, 3), TrackKind::Audio);
        for &(slot, name) in slots {
            t.inserts[slot] = plugin(name);
        }
        t
    }

    #[test]
    fn main_controls_are_eq_gains_or_the_first_knobs() {
        assert_eq!(
            main_params(FxKind::Eq).collect::<Vec<_>>(),
            [2, 5, 8, 11, 14]
        );
        let delay: Vec<usize> = main_params(FxKind::Delay).collect();
        assert!(!delay.is_empty() && delay.len() <= MAIN_CONTROLS);
        for kind in [
            FxKind::Delay,
            FxKind::Compressor,
            FxKind::Limiter,
            FxKind::Gate,
        ] {
            for i in main_params(kind) {
                let param = kind.param(i).expect("param");
                assert!(matches!(param.control, Control::Knob(_)), "{kind:?} {i}");
            }
        }
    }

    #[test]
    fn snapshot_holds_the_builtin_effects_of_the_track() {
        let lead = track(0, &[(0, "EQ"), (2, "Fremd"), (3, "Delay")]);
        let mut values = FxValues::default();
        values.set((InsertOwner::Track(TrackId(0)), 0), FxKind::Eq, 8, 6.0);
        values.set((InsertOwner::Track(TrackId(1)), 0), FxKind::Eq, 8, -6.0);
        let mut snap = FxSnapshot::of_track(Some(&lead), &values);
        assert_eq!(snap.track, Some(TrackId(0)));
        let slots: Vec<usize> = snap.slots.iter().map(|s| s.0).collect();
        assert_eq!(slots, [0, 3], "unbekannte Effekte haben keine Regler");
        assert_eq!(snap.values(0, FxKind::Eq).map(|v| v[8]), Some(6.0));
        assert_eq!(snap.values(0, FxKind::Delay), None, "andere Art");
        snap.set((InsertOwner::Track(TrackId(0)), 0), 8, 3.0);
        assert_eq!(snap.values(0, FxKind::Eq).map(|v| v[8]), Some(3.0));
        snap.set((InsertOwner::Track(TrackId(1)), 0), 8, 9.0);
        assert_eq!(
            snap.values(0, FxKind::Eq).map(|v| v[8]),
            Some(3.0),
            "andere Spur"
        );
        assert_eq!(FxSnapshot::of_track(None, &values), FxSnapshot::default());
    }
}
