//! Clips auf einer Spur: Audio Ausschnitte und MIDI Noten (nur zur Anzeige).
//!
//! Die Regeln für Schleife, Teilen, Trimmen und Kopieren stehen auch in `clip_edit` (ADR 0080).

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::automation::AutoLane;

use crate::id::{AssetId, ClipId, TakeGroupId};
use crate::serde_util::db;
use crate::time::Tick;
use crate::track::Rgb;
use crate::warp::{Warp, WarpMarker};

/// Größte Verschiebung der Tonhöhe eines Clips in Cent, nach oben wie nach unten (ADR 0080).
pub const MAX_TRANSPOSE_CENTS: i32 = 2400;

/// Eine Note in einem MIDI Clip. Nur zur Anzeige, die Piano Roll gehört nicht zu v1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Note {
    /// Beginn relativ zum Anfang des Clips.
    pub start: Tick,
    /// Länge der Note.
    pub length: Tick,
    /// MIDI Tonhöhe, 0 bis 127 (60 ist c').
    pub pitch: u8,
    /// Anschlagstärke, 0 bis 127.
    pub velocity: u8,
}

/// Form einer Ein oder Ausblendung. Beide Kurven laufen von 0 nach 1 (Einblendung) und
/// gespiegelt von 1 nach 0 (Ausblendung).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FadeCurve {
    /// Gerade Linie. Standard: Zwei gleiche Quellen (ein Schnitt im selben Material) ergeben
    /// bei einer Überblendung genau Gain 1, und eine einzelne Ein oder Ausblendung ist die
    /// vorhersagbare, übliche Form.
    #[default]
    Linear,
    /// Viertelsinus (`sin` für die Einblendung, `cos` für die Ausblendung). Hält die Leistung
    /// bei Überblendungen unkorrelierten Materials gleich (`a² + b² = 1`).
    EqualPower,
    /// Exponentiell: lange leise, am Ende steil.
    Exponential,
    /// S Form (Smoothstep): weicher Anfang und weiches Ende, in der Mitte halbe Verstärkung.
    SCurve,
}

impl FadeCurve {
    /// Referenz: die Verstärkung der Einblendung beim Fortschritt `t` in 0 bis 1, die
    /// Ausblendung ist `gain(1 - t)`. `t` wird begrenzt, `NaN` zählt als 0.
    ///
    /// * `Linear`: `t`
    /// * `EqualPower`: `sin(t·π/2)`
    /// * `Exponential`: `(10^(2t) - 1) / 99`
    /// * `SCurve`: `3t² - 2t³`
    #[must_use]
    pub fn gain(self, t: f32) -> f32 {
        let t = if t.is_nan() { 0.0 } else { t.clamp(0.0, 1.0) };
        match self {
            Self::Linear => t,
            Self::EqualPower => (t * std::f32::consts::FRAC_PI_2).sin(),
            Self::Exponential => (10.0_f32.powf(2.0 * t) - 1.0) / 99.0,
            Self::SCurve => t * t * (3.0 - 2.0 * t),
        }
    }
}

/// Ein und Ausblendung eines Audio Clips, in Ticks der Zeitleiste.
///
/// Die Einblendung beginnt am Anfang des Clips, die Ausblendung endet an seinem Ende. Beide
/// zusammen sind nie länger als der Clip ([`Fades::clamped`]). Das Modell erzwingt das nicht
/// selbst, wer Felder schreibt, ruft [`Clip::clamp_fades`] auf.
#[derive(Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(from = "FadesFile")]
pub struct Fades {
    /// Länge der Einblendung am Clip Anfang, 0 heißt keine.
    pub fade_in: Tick,
    /// Länge der Ausblendung am Clip Ende, 0 heißt keine.
    pub fade_out: Tick,
    /// Kurvenform der Einblendung.
    pub curve_in: FadeCurve,
    /// Kurvenform der Ausblendung.
    pub curve_out: FadeCurve,
}

/// [`Fades`] in der Datei. Vor ADR 0080 stand dort ein `curve` für beide Blenden.
#[derive(Default, Deserialize)]
#[serde(default)]
struct FadesFile {
    fade_in: Tick,
    fade_out: Tick,
    curve: FadeCurve,
    curve_in: Option<FadeCurve>,
    curve_out: Option<FadeCurve>,
}

impl From<FadesFile> for Fades {
    fn from(f: FadesFile) -> Self {
        Self {
            fade_in: f.fade_in,
            fade_out: f.fade_out,
            curve_in: f.curve_in.unwrap_or(f.curve),
            curve_out: f.curve_out.unwrap_or(f.curve),
        }
    }
}

/// Von Hand, weil der Hash eingefrorener Spuren über diese Ausgabe geht: bei gleichen Formen
/// sieht sie aus wie vor ADR 0080.
impl fmt::Debug for Fades {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = f.debug_struct("Fades");
        out.field("fade_in", &self.fade_in)
            .field("fade_out", &self.fade_out);
        if self.curve_in == self.curve_out {
            out.field("curve", &self.curve_in);
        } else {
            out.field("curve_in", &self.curve_in)
                .field("curve_out", &self.curve_out);
        }
        out.finish()
    }
}

impl Fades {
    /// Keine Blenden (Standard).
    pub const NONE: Self = Self {
        fade_in: Tick::ZERO,
        fade_out: Tick::ZERO,
        curve_in: FadeCurve::Linear,
        curve_out: FadeCurve::Linear,
    };

    /// Passt die Blenden an einen Clip der Länge `length` an: die Einblendung wird auf die Länge
    /// begrenzt, die Ausblendung auf den Rest dahinter, damit `fade_in + fade_out <= length`.
    #[must_use]
    pub fn clamped(self, length: Tick) -> Self {
        let fade_in = self.fade_in.min(length);
        let fade_out = self.fade_out.min(Tick(length.0 - fade_in.0));
        Self {
            fade_in,
            fade_out,
            ..self
        }
    }

    /// Setzt die Einblendung auf `fade_in`, begrenzt auf den Platz, den die Ausblendung lässt.
    #[must_use]
    pub fn with_fade_in(self, length: Tick, fade_in: Tick) -> Self {
        let room = Tick(length.0.saturating_sub(self.fade_out.0));
        Self {
            fade_in: fade_in.min(room),
            ..self.clamped(length)
        }
    }

    /// Setzt die Ausblendung auf `fade_out`, begrenzt auf den Platz, den die Einblendung lässt.
    #[must_use]
    pub fn with_fade_out(self, length: Tick, fade_out: Tick) -> Self {
        let room = Tick(length.0.saturating_sub(self.fade_in.0));
        Self {
            fade_out: fade_out.min(room),
            ..self.clamped(length)
        }
    }
}

/// Was ein Clip enthält.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipContent {
    /// Ein Ausschnitt einer Audio Datei.
    Audio {
        /// Die Datei.
        asset: AssetId,
        /// Verstärkung des Clips in Dezibel.
        #[serde(default, with = "db")]
        gain_db: f32,
        /// Ein und Ausblendung am Rand des Clips.
        #[serde(default)]
        fades: Fades,
        /// Original Tempo (ADR 0041), `None` ohne Tempo Bezug.
        #[serde(default)]
        warp: Option<Warp>,
        /// Das Material läuft rückwärts. `offset`, Schleife und Marker zählen dann im
        /// umgedrehten Material, also vom Ende der Datei her.
        #[serde(default)]
        reversed: bool,
        /// Tonhöhe in Cent bei unveränderter Länge, höchstens [`MAX_TRANSPOSE_CENTS`] in jede
        /// Richtung.
        #[serde(default)]
        transpose_cents: i32,
        /// Warp Marker: mindestens zwei oder keine, in beiden Werten streng steigend. Mit
        /// Markern bestimmen sie die Stelle im Material statt `offset`, siehe
        /// [`crate::source_at`].
        #[serde(default)]
        markers: Vec<WarpMarker>,
    },
    /// Noten, nur zur Anzeige.
    Midi {
        /// Die Noten, Beginn relativ zum Clip.
        #[serde(default)]
        notes: Vec<Note>,
    },
}

/// Von Hand, weil der Hash eingefrorener Spuren über diese Ausgabe geht: neue Werte stehen nur
/// da, wenn sie vom Standard abweichen.
impl fmt::Debug for ClipContent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Audio {
                asset,
                gain_db,
                fades,
                warp,
                reversed,
                transpose_cents,
                markers,
            } => {
                let mut out = f.debug_struct("Audio");
                out.field("asset", asset)
                    .field("gain_db", gain_db)
                    .field("fades", fades)
                    .field("warp", warp);
                if *reversed {
                    out.field("reversed", reversed);
                }
                if *transpose_cents != 0 {
                    out.field("transpose_cents", transpose_cents);
                }
                if !markers.is_empty() {
                    out.field("markers", markers);
                }
                out.finish()
            }
            Self::Midi { notes } => f.debug_struct("Midi").field("notes", notes).finish(),
        }
    }
}

/// Ein Clip auf der Zeitleiste einer Spur.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    /// Kennung, im ganzen Projekt eindeutig.
    pub id: ClipId,
    /// Beginn auf der Zeitleiste.
    #[serde(default)]
    pub start: Tick,
    /// Länge auf der Zeitleiste.
    #[serde(default)]
    pub length: Tick,
    /// Wie weit der Clip in sein Material hineinreicht, zum Beispiel nach einem Schnitt
    /// am Anfang. Mit Schleife ist es ihr Beginn im Material. Bei MIDI ohne Wirkung.
    #[serde(default)]
    pub offset: Tick,
    /// Anzeigename.
    #[serde(default)]
    pub name: String,
    /// Eigene Farbe, sonst gilt die der Spur.
    #[serde(default)]
    pub color: Option<Rgb>,
    /// Audio oder Noten.
    pub content: ClipContent,
    /// Die Take Gruppe, aus deren Comp der Clip abgeleitet ist (ADR 0038), `None` für einen
    /// normalen Clip.
    #[serde(default)]
    pub comp_of: Option<TakeGroupId>,
    /// Der Clip klingt nicht.
    #[serde(default)]
    pub muted: bool,
    /// Länge einer Wiederholung des Inhalts, `None` ohne Schleife. Der Inhalt ab `offset`
    /// wiederholt sich bis zum Ende des Clips. 0 ist ungültig und wird beim Lesen entfernt.
    #[serde(default)]
    pub loop_len: Option<Tick>,
    /// Wie weit im Durchgang der Schleife der Clip beginnt, unter `loop_len`, ohne Schleife 0.
    /// So klingt eine geteilte oder vorne gekürzte Schleife weiter wie vorher.
    #[serde(default)]
    pub loop_phase: Tick,
    /// Automation, die mit dem Clip wandert. Punkte relativ zum Clip Beginn, sie wiederholen
    /// sich nicht mit der Schleife. Die Spur im Ziel zählt nicht, es gilt die des Clips
    /// ([`crate::AutoTarget::on_track`]). Kennungen sind nur innerhalb des Clips eindeutig.
    #[serde(default)]
    pub lanes: Vec<AutoLane>,
}

/// Teilt Noten bei `at` (relativ zum Clip): links bleibt, was vor dem Schnitt beginnt (eine
/// kreuzende Note gekürzt), rechts kommt, was ab dem Schnitt klingt, zurückgesetzt um `at`.
fn split_notes(notes: &[Note], at: u64) -> (Vec<Note>, Vec<Note>) {
    let mut left = Vec::new();
    let mut right = Vec::new();
    for n in notes {
        let end = n.start.0.saturating_add(n.length.0);
        if n.start.0 >= at {
            right.push(Note {
                start: Tick(n.start.0 - at),
                ..*n
            });
        } else if end <= at {
            left.push(*n);
        } else {
            left.push(Note {
                length: Tick(at - n.start.0),
                ..*n
            });
            right.push(Note {
                start: Tick::ZERO,
                length: Tick(end - at),
                ..*n
            });
        }
    }
    (left, right)
}

impl Clip {
    /// Teilt bei `at` (strikt im Inneren, sonst `None`): der linke Teil behält Beginn und
    /// Kennung, der rechte heißt `right_id` und beginnt am Schnitt. Bei Audio rückt sein
    /// `offset` vor, bei MIDI werden die Noten aufgeteilt. Mit Schleife bleiben `offset` und
    /// Noten, beim rechten Teil wandert `loop_phase`. Warp Marker und Clip Automation rücken
    /// mit dem Inhalt. Der Schnitt ist keine Blende, die äußeren Blenden bleiben, begrenzt auf
    /// die neue Länge.
    #[must_use]
    pub fn split_at(&self, at: Tick, right_id: ClipId) -> Option<(Clip, Clip)> {
        if !(self.start < at && at < self.end()) {
            return None;
        }
        let cut = at.0 - self.start.0;
        let mut left = self.clone();
        let mut right = self.clone();
        left.length = Tick(cut);
        right.id = right_id;
        right.start = at;
        right.length = Tick(self.length.0 - cut);
        let looped = self.looped().is_some();
        match (&mut left.content, &mut right.content) {
            (ClipContent::Midi { notes: l }, ClipContent::Midi { notes: r }) if !looped => {
                (*l, *r) = split_notes(l, cut);
            }
            (ClipContent::Audio { fades: l, .. }, ClipContent::Audio { fades: r, .. }) => {
                l.fade_out = Tick::ZERO;
                r.fade_in = Tick::ZERO;
                if !looped {
                    right.offset = Tick(self.offset.0.saturating_add(cut));
                }
            }
            // Beide sind Kopien desselben Inhalts.
            _ => {}
        }
        right.advance_content(i64::try_from(cut).unwrap_or(i64::MAX));
        Some((left.clamp_fades(), right.clamp_fades()))
    }

    /// Die Blenden eines Audio Clips, `None` bei MIDI.
    #[must_use]
    pub fn fades(&self) -> Option<Fades> {
        match &self.content {
            ClipContent::Audio { fades, .. } => Some(*fades),
            ClipContent::Midi { .. } => None,
        }
    }

    /// Begrenzt die Blenden eines Audio Clips auf seine Länge (`fade_in + fade_out <= length`),
    /// etwa nach dem Kürzen. MIDI Clips bleiben unverändert.
    #[must_use]
    pub fn clamp_fades(mut self) -> Self {
        let length = self.length;
        if let ClipContent::Audio { fades, .. } = &mut self.content {
            *fades = fades.clamped(length);
        }
        self
    }

    /// Das Ende auf der Zeitleiste (exklusiv), sättigt bei `u64::MAX`.
    #[must_use]
    pub fn end(&self) -> Tick {
        self.start.saturating_add(self.length)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn audio_clip(start: u64, length: u64) -> Clip {
        Clip {
            comp_of: None,
            id: ClipId(1),
            start: Tick(start),
            length: Tick(length),
            offset: Tick::ZERO,
            name: "Take".to_string(),
            color: None,
            content: ClipContent::Audio {
                warp: None,
                asset: AssetId(1),
                gain_db: 0.0,
                fades: Fades::NONE,
                reversed: false,
                transpose_cents: 0,
                markers: Vec::new(),
            },
            muted: false,
            loop_len: None,
            loop_phase: Tick::ZERO,
            lanes: Vec::new(),
        }
    }

    #[test]
    fn clip_end_is_start_plus_length() {
        assert_eq!(audio_clip(3840, 7680).end(), Tick(11_520));
        assert_eq!(audio_clip(0, 0).end(), Tick::ZERO);
    }

    fn faded(fade_in: u64, fade_out: u64) -> Fades {
        Fades {
            fade_in: Tick(fade_in),
            fade_out: Tick(fade_out),
            curve_in: FadeCurve::EqualPower,
            curve_out: FadeCurve::EqualPower,
        }
    }

    #[test]
    fn default_fades_are_none_and_linear() {
        assert_eq!(Fades::default(), Fades::NONE);
        assert_eq!(FadeCurve::default(), FadeCurve::Linear);
    }

    #[test]
    fn clamped_keeps_sum_within_length() {
        assert_eq!(faded(100, 100).clamped(Tick(1000)), faded(100, 100));
        assert_eq!(faded(600, 600).clamped(Tick(1000)), faded(600, 400));
        assert_eq!(faded(2000, 50).clamped(Tick(1000)), faded(1000, 0));
        assert_eq!(faded(10, 10).clamped(Tick::ZERO), faded(0, 0));
        assert_eq!(faded(u64::MAX, u64::MAX).clamped(Tick(7)), faded(7, 0));
    }

    #[test]
    fn setters_respect_the_other_fade() {
        let f = faded(0, 300);
        assert_eq!(f.with_fade_in(Tick(1000), Tick(900)), faded(700, 300));
        assert_eq!(f.with_fade_in(Tick(1000), Tick(200)), faded(200, 300));
        let g = faded(300, 0);
        assert_eq!(g.with_fade_out(Tick(1000), Tick(5000)), faded(300, 700));
        assert_eq!(
            g.with_fade_out(Tick(1000), Tick(5000)).curve_out,
            FadeCurve::EqualPower
        );
    }

    #[test]
    fn clip_clamp_fades_follows_a_shorter_length() {
        let mut c = audio_clip(0, 1000);
        c.content = ClipContent::Audio {
            warp: None,
            asset: AssetId(1),
            gain_db: 0.0,
            fades: faded(400, 400),
            reversed: false,
            transpose_cents: 0,
            markers: Vec::new(),
        };
        c.length = Tick(500);
        assert_eq!(c.clone().clamp_fades().fades(), Some(faded(400, 100)));
        let midi = Clip {
            content: ClipContent::Midi { notes: Vec::new() },
            ..c
        };
        assert_eq!(midi.clone().clamp_fades(), midi);
        assert_eq!(midi.fades(), None);
    }

    #[test]
    fn clip_end_saturates() {
        assert_eq!(audio_clip(u64::MAX - 1, 10).end(), Tick(u64::MAX));
    }
}
