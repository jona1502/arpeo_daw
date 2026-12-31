//! Was rund um den offenen Eingabestream gebraucht wird (ADR 0082): die Spitzenpegel je Kanal,
//! die Spuren, deren Eingang läuft, und die Zahl der Eingänge des Geräts.

use std::sync::atomic::{AtomicU32, Ordering};

use rustdaw_model::TrackId;

use crate::input_channels::InputChannels;
use crate::multi_take::resolve_input;

/// So viele Kanäle messen die Pegel.
pub const PEAK_CHANNELS: usize = 64;

/// Spitzenpegel je Kanal des Geräts seit dem letzten Abruf. Der Eingabe Callback schreibt nur
/// Atomics.
#[derive(Debug)]
pub struct ChannelPeaks([AtomicU32; PEAK_CHANNELS]);

impl Default for ChannelPeaks {
    fn default() -> Self {
        Self(std::array::from_fn(|_| AtomicU32::new(0)))
    }
}

impl ChannelPeaks {
    /// Merkt sich die Spitzen eines Blocks mit `channels` Kanälen, interleaved. Audio Thread:
    /// ohne Allokation, Sperre oder Panic.
    pub fn note(&self, data: &[f32], channels: usize) {
        if channels == 0 {
            return;
        }
        let mut peaks = [0.0f32; PEAK_CHANNELS];
        for frame in data.chunks_exact(channels) {
            for (peak, sample) in peaks.iter_mut().zip(frame) {
                // `max` übergeht NaN.
                *peak = peak.max(sample.abs());
            }
        }
        for (slot, peak) in self.0.iter().zip(peaks) {
            // Die Bits nicht negativer Zahlen sind geordnet wie die Zahlen.
            slot.fetch_max(peak.to_bits(), Ordering::Relaxed);
        }
    }

    /// Die Spitzen je Kanal, danach beginnt die Messung neu.
    pub fn take(&self) -> [f32; PEAK_CHANNELS] {
        std::array::from_fn(|c| f32::from_bits(self.0[c].swap(0, Ordering::Relaxed)))
    }
}

/// Die Kanäle des Geräts links und rechts zu einem Eingang, Mono zweimal derselbe.
#[must_use]
pub fn sides(input: InputChannels) -> (u16, u16) {
    match input {
        InputChannels::Mono(c) => (c, c),
        InputChannels::Stereo(c) => (c, c.saturating_add(1)),
    }
}

/// Die globale Wahl, wie sie auf dem Gerät gilt, vor seiner ersten Abfrage die gewählte.
#[must_use]
pub fn global_input(wanted: Option<InputChannels>, known: Option<&KnownPorts>) -> InputChannels {
    match known {
        Some(known) => InputChannels::resolve(wanted, known.max),
        None => wanted.unwrap_or(InputChannels::Stereo(0)),
    }
}

/// Der Eingang, von dem eine Spur mit der Wahl `choice` wirklich kommt.
#[must_use]
pub fn route_input(
    choice: Option<InputChannels>,
    wanted: Option<InputChannels>,
    known: Option<&KnownPorts>,
) -> InputChannels {
    let count = known.map_or(u16::MAX, |k| k.count);
    resolve_input(choice, global_input(wanted, known), count)
}

/// Eine Spur, deren Eingang gebraucht wird: scharf oder mitgehört.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Route {
    /// Index der Plan Spur.
    pub index: usize,
    /// Die Spur.
    pub track: TrackId,
    /// Ihr Eingang, `None` nimmt die globale Wahl.
    pub input: Option<InputChannels>,
}

/// Was über die Eingänge eines Geräts bekannt ist.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KnownPorts {
    /// Die Auswahl des Geräts, `None` ist der Systemstandard.
    pub device: Option<String>,
    /// Zahl der Eingänge, wie PipeWire oder ALSA sie nennt.
    pub count: u16,
    /// So viele Kanäle lässt der Stream öffnen. Über PipeWire sind das oft mehr, als das Gerät
    /// hat; daran hängt wie bisher die Voreinstellung der globalen Wahl.
    pub max: u16,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peaks_are_per_channel_and_start_over_after_taking() {
        let peaks = ChannelPeaks::default();
        peaks.note(&[0.1, -0.5, f32::NAN, 0.2, 0.3, 0.0], 3);
        peaks.note(&[0.05, 0.05, 0.05], 3);
        let got = peaks.take();
        assert_eq!(got[..4], [0.2, 0.5, 0.05, 0.0]);
        assert!(peaks.take().iter().all(|&p| p == 0.0));
        peaks.note(&[1.0], 0);
    }

    #[test]
    fn a_track_keeps_its_choice_while_the_device_has_it() {
        let known = KnownPorts {
            device: None,
            count: 4,
            max: 32,
        };
        let mono3 = Some(InputChannels::Mono(2));
        let lost = Some(InputChannels::Mono(5));
        let global = Some(InputChannels::Mono(1));
        let of = |choice, known| route_input(choice, global, known);
        assert_eq!(of(mono3, Some(&known)), InputChannels::Mono(2));
        assert_eq!(of(lost, Some(&known)), InputChannels::Mono(1));
        assert_eq!(of(None, Some(&known)), InputChannels::Mono(1));
        assert_eq!(of(lost, None), InputChannels::Mono(5), "noch unbekannt");
        assert_eq!(global_input(None, Some(&known)), InputChannels::Stereo(0));
    }

    #[test]
    fn mono_is_heard_on_both_sides() {
        assert_eq!(sides(InputChannels::Mono(3)), (3, 3));
        assert_eq!(sides(InputChannels::Stereo(2)), (2, 3));
    }
}
