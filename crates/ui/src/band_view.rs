//! Rechnung zum Fenster der Kompressoren mit mehreren Bändern, ohne gpui (ADR 0095).
//!
//! Welche Bänder ein Effekt hat, sagt eine [`BandSpec`]: so viele mit Übergang an den
//! Trennfrequenzen und so viele frei bewegliche mit Güte. [`BandLayout`] sucht dazu die Regler
//! nach ihrem Namen. Waagerecht liegt die Frequenz wie beim EQ ([`crate::eq_view`]), senkrecht
//! der Gain für Kurve und Bereich und der Pegel von [`LEVEL_MIN_DB`] bis [`LEVEL_MAX_DB`] für
//! die Schwellen. [`Scene`] sagt, wo die Griffe liegen und was das Ziehen an ihnen bedeutet.
//! [`crate::popup::band_window`] zeichnet nur.

use crate::comp_curve::{CompShape, gain_reduction_db};
use crate::eq_view::{NODE_HIT_RADIUS, freq_of_x, gain_of_y, x_of_freq, y_of_gain};
use crate::fx_params::{Control, FxKind, FxParam};
use crate::widgets::knob::{FINE_FACTOR, KnobSpec};

/// Mindestabstand zweier Trennfrequenzen als Faktor, wie in der Engine.
pub const MIN_SPACING: f32 = 1.5;
/// Unterer und oberer Rand der Pegelachse der Schwellen in dB.
pub const LEVEL_MIN_DB: f32 = -60.0;
/// Siehe [`LEVEL_MIN_DB`].
pub const LEVEL_MAX_DB: f32 = 0.0;
/// Mit diesem Bereich deckelt nichts, die Engine liest ihn als offen.
pub const OPEN_RANGE_DB: f32 = -60.0;
/// Breite und Höhe des Griffs am Bereich in Pixeln.
pub const GRIP_W: f32 = 26.0;
/// Siehe [`GRIP_W`].
pub const GRIP_H: f32 = 8.0;
/// So nah muss die Maus an einer Trennlinie und an einer Schwelle sein.
const SPLIT_HIT: f32 = 6.0;
const LINE_HIT: f32 = 5.0;
/// So weit rechts vom Knoten eines freien Bandes sitzt der Griff seines Bereichs.
const FREE_GRIP_DX: f32 = 18.0;
/// Regler für alle Bänder, so weit der Effekt sie hat.
const COMMON: [&str; 4] = ["Ratio", "Tempo", "Mix", "Output"];

/// Die Bänder eines Effekts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BandSpec {
    /// Bänder mit Übergang an den Trennfrequenzen, sie stehen zuerst.
    pub split: usize,
    /// Frei bewegliche Bänder mit Güte dahinter.
    pub free: usize,
}

/// Die Effekte mit diesem Fenster.
const SPECS: &[(&str, BandSpec)] = &[
    ("Multi 4", BandSpec { split: 4, free: 0 }),
    ("Multi 6", BandSpec { split: 4, free: 2 }),
];

/// Die Regler eines Bandes als Indizes der Engine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Band {
    /// "1" bis "4", freie Bänder "F1" und folgende.
    pub name: String,
    /// Frequenz und Güte eines freien Bandes, `None` bei einem mit Übergang.
    pub free: Option<(usize, usize)>,
    /// Schwelle.
    pub threshold: usize,
    /// Bereich.
    pub range: usize,
    /// Gain.
    pub gain: usize,
    /// Attack.
    pub attack: usize,
    /// Release.
    pub release: usize,
    /// Ratio.
    pub ratio: usize,
    /// Knie.
    pub knee: usize,
    /// Solo.
    pub solo: usize,
    /// Bypass.
    pub bypass: usize,
    /// Detektor auf dem Sidechain, falls der Effekt das kann.
    pub external: Option<usize>,
}

impl Band {
    /// Schwelle bis Knie mit ihrem Namen, in der Reihenfolge des Fensters.
    pub fn knobs(&self) -> [(usize, &'static str); 7] {
        [
            (self.threshold, "Schwelle"),
            (self.range, "Bereich"),
            (self.gain, "Gain"),
            (self.attack, "Attack"),
            (self.release, "Release"),
            (self.ratio, "Ratio"),
            (self.knee, "Knie"),
        ]
    }
}

/// Wo im Effekt welche Regler eines Fensters stehen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BandLayout {
    /// Die Trennfrequenzen von unten nach oben.
    pub splits: Vec<usize>,
    /// Die Bänder in der Reihenfolge des Effekts.
    pub bands: Vec<Band>,
    /// Gemeinsame Ratio.
    pub ratio: Option<usize>,
    /// Gemeinsames Tempo.
    pub tempo: Option<usize>,
    /// Die Regler für alle Bänder.
    pub common: Vec<usize>,
}

impl BandLayout {
    /// Sucht die Regler zu `spec` in den Namen der Reglertabelle, `None`, wenn einer fehlt.
    pub fn new(spec: BandSpec, names: &[&str]) -> Option<Self> {
        let find = |name: &str| names.iter().position(|n| *n == name);
        let splits = (1..spec.split)
            .map(|i| find(&format!("Trenn {i}")))
            .collect::<Option<Vec<_>>>()?;
        let bands = (1..=spec.split + spec.free)
            .map(|n| {
                let of = |knob: &str| find(&format!("{n} {knob}"));
                let free = n.checked_sub(spec.split).filter(|&f| f > 0);
                Some(Band {
                    name: free.map_or_else(|| n.to_string(), |f| format!("F{f}")),
                    free: match free {
                        Some(_) => Some((of("Freq")?, of("Q")?)),
                        None => None,
                    },
                    threshold: of("Schwelle")?,
                    range: of("Bereich")?,
                    gain: of("Gain")?,
                    attack: of("Attack")?,
                    release: of("Release")?,
                    ratio: of("Ratio")?,
                    knee: of("Knie")?,
                    solo: of("Solo")?,
                    bypass: of("Bypass")?,
                    external: of("Extern"),
                })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            splits,
            bands,
            ratio: find("Ratio"),
            tempo: find("Tempo"),
            common: COMMON.iter().filter_map(|n| find(n)).collect(),
        })
    }

    /// Die Beschreibung der Art, `None` bei Effekten ohne dieses Fenster.
    pub fn of(kind: FxKind) -> Option<Self> {
        let (_, spec) = SPECS
            .iter()
            .find(|(name, _)| FxKind::from_name(name) == Some(kind))?;
        let names: Vec<&str> = (0..kind.param_count())
            .filter_map(|i| Some(kind.param(i)?.name))
            .collect();
        Self::new(*spec, &names)
    }
}

/// Lage des Pegels `db` von oben in Pixeln bei der Höhe `h`, geklemmt.
pub fn y_of_level(db: f32, h: f32) -> f32 {
    let db = db.clamp(LEVEL_MIN_DB, LEVEL_MAX_DB);
    h * (LEVEL_MAX_DB - db) / (LEVEL_MAX_DB - LEVEL_MIN_DB)
}

/// Der Pegel an der Stelle `y`, geklemmt.
pub fn level_of_y(y: f32, h: f32) -> f32 {
    if h <= 0.0 {
        return LEVEL_MIN_DB;
    }
    let db = LEVEL_MAX_DB - (y / h) * (LEVEL_MAX_DB - LEVEL_MIN_DB);
    db.clamp(LEVEL_MIN_DB, LEVEL_MAX_DB)
}

/// Die Ratio eines Bandes gilt mal der gemeinsamen durch 2, begrenzt auf 1 bis 20.
pub fn effective_ratio(band: f32, common: f32) -> f32 {
    (band * 0.5 * common).clamp(1.0, 20.0)
}

/// Änderung in dB beim Eingangspegel `level_db`, wie die Engine: der Betrag folgt der Kennlinie,
/// der Bereich gibt Richtung und Grenze vor.
pub fn transfer_db(level_db: f32, threshold_db: f32, ratio: f32, knee_db: f32, range: f32) -> f32 {
    let shape = CompShape {
        threshold_db,
        ratio,
        knee_db,
    };
    let down = gain_reduction_db(shape, level_db);
    if range <= OPEN_RANGE_DB {
        down
    } else if range < 0.0 {
        down.max(range)
    } else {
        (-down).min(range)
    }
}

/// Anteil jedes Bandes mit Übergang am Signal bei `hz`, die Summe ist 1. Die Weichen sind wie
/// in der Engine als Baum angeordnet, ein Band hat die Flanke 4. Ordnung.
fn split_weights(splits: &[f32], hz: f32) -> Vec<f32> {
    let mid = splits.len() / 2;
    let Some(&at) = splits.get(mid) else {
        return vec![1.0];
    };
    let low = 1.0 / (1.0 + (hz / at.max(1.0)).powi(4));
    let below = split_weights(splits.get(..mid).unwrap_or_default(), hz);
    let above = split_weights(splits.get(mid + 1..).unwrap_or_default(), hz);
    below
        .into_iter()
        .map(|w| w * low)
        .chain(above.into_iter().map(|w| w * (1.0 - low)))
        .collect()
}

/// Pegel eines freien Bandes bei `hz` in dB. Die Engine addiert den Bandpass mit `gain - 1`
/// auf das Signal (`x + bp * (g - 1)`), hier mit seinem analogen Vorbild gerechnet.
fn bell_db(hz: f32, freq: f32, q: f32, gain_db: f32) -> f32 {
    let x = hz / freq.max(1.0);
    let gain = (gain_db / 20.0 * std::f32::consts::LN_10).exp();
    let real = (1.0 - x * x).powi(2);
    let side = (x / q.max(0.1)).powi(2);
    10.0 * ((real + side * gain * gain) / (real + side))
        .max(1e-6)
        .log10()
}

/// Ein Griff in der großen Anzeige.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    /// Trennlinie mit der Nummer ab 0.
    Split(usize),
    /// Griff am Bereich eines Bandes.
    Range(usize),
    /// Linie der Schwelle eines Bandes.
    Threshold(usize),
    /// Knoten eines freien Bandes.
    Node(usize),
    /// Die Fläche eines Bandes, sie lässt sich nur wählen.
    Band(usize),
}

impl Handle {
    /// Das Band, zu dem der Griff gehört.
    pub fn band(self) -> Option<usize> {
        match self {
            Self::Split(_) => None,
            Self::Range(b) | Self::Threshold(b) | Self::Node(b) | Self::Band(b) => Some(b),
        }
    }
}

/// Welche Gesamtkurve gemeint ist.
#[derive(Clone, Copy, Debug)]
pub enum Curve<'a> {
    /// Nur der eingestellte Gain.
    Set,
    /// Gain samt Bereich: so weit kann es gehen.
    Range,
    /// Gain samt der gemessenen Änderung je Band.
    Live(&'a [f32]),
}

/// Ein Fenster mit seinen Werten.
#[derive(Clone, Copy, Debug)]
pub struct Scene<'a> {
    layout: &'a BandLayout,
    values: &'a [f32],
}

impl<'a> Scene<'a> {
    /// Die Werte in der Reihenfolge der Engine.
    pub fn new(layout: &'a BandLayout, values: &'a [f32]) -> Self {
        Self { layout, values }
    }

    fn value(&self, index: usize) -> f32 {
        let value = self.values.get(index).copied();
        value.filter(|v| v.is_finite()).unwrap_or(0.0)
    }

    fn band(&self, band: usize) -> Option<&'a Band> {
        self.layout.bands.get(band)
    }

    /// Trennfrequenz mit der Nummer ab 0.
    pub fn split_hz(&self, split: usize) -> Option<f32> {
        self.layout.splits.get(split).map(|&i| self.value(i))
    }

    /// Unterer und oberer Rand des Bandes in Pixeln.
    pub fn span_x(&self, band: usize, w: f32) -> (f32, f32) {
        if let Some((freq, q)) = self.band(band).and_then(|b| b.free) {
            // Halbe Breite der Glocke in Oktaven.
            let half = (0.5 / self.value(q).max(0.1)).clamp(0.25, 1.5).exp2();
            let hz = self.value(freq);
            return (x_of_freq(hz / half, w), x_of_freq(hz * half, w));
        }
        let split = |i: usize| self.split_hz(i).map(|hz| x_of_freq(hz, w));
        let low = band.checked_sub(1).and_then(split).unwrap_or(0.0);
        let high = split(band).unwrap_or(w);
        (low, high.max(low))
    }

    /// Ob der Bereich des Bandes offen ist.
    pub fn open(&self, band: usize) -> bool {
        self.band(band)
            .is_none_or(|b| self.value(b.range) <= OPEN_RANGE_DB)
    }

    /// Ob das Band zu hören ist: ohne Solo alle, sonst nur die gewählten.
    pub fn heard(&self, band: usize) -> bool {
        let solo = |b: &Band| self.value(b.solo) >= 0.5;
        !self.layout.bands.iter().any(solo) || self.band(band).is_some_and(solo)
    }

    /// Ob das Band umgangen wird.
    pub fn bypassed(&self, band: usize) -> bool {
        self.band(band).is_some_and(|b| self.value(b.bypass) >= 0.5)
    }

    /// Änderung je Band in dB für die Kurve `curve`.
    pub fn gains(&self, curve: Curve<'_>) -> Vec<f32> {
        let bands = self.layout.bands.iter().enumerate();
        bands
            .map(|(i, b)| {
                if self.bypassed(i) {
                    return 0.0;
                }
                let moving = match curve {
                    Curve::Set => 0.0,
                    Curve::Range if self.open(i) => 0.0,
                    Curve::Range => self.value(b.range),
                    Curve::Live(changes) => changes.get(i).copied().unwrap_or(0.0),
                };
                self.value(b.gain) + moving
            })
            .collect()
    }

    /// Gesamtpegel bei `hz` in dB, `gains` je Band.
    pub fn response_db(&self, gains: &[f32], hz: f32) -> f32 {
        let splits: Vec<f32> = self.layout.splits.iter().map(|&i| self.value(i)).collect();
        let weights = split_weights(&splits, hz);
        let split: f32 = weights
            .iter()
            .zip(gains)
            .map(|(w, db)| w * (db / 20.0 * std::f32::consts::LN_10).exp())
            .sum();
        let free = self.layout.bands.iter().zip(gains);
        let free = free.filter_map(|(b, &gain_db)| {
            let (freq, q) = b.free?;
            Some(bell_db(hz, self.value(freq), self.value(q), gain_db))
        });
        20.0 * split.max(1e-6).log10() + free.sum::<f32>()
    }

    /// Mitte des Griffs in Pixeln einer Fläche der Größe `w` mal `h`.
    pub fn handle_pos(&self, handle: Handle, w: f32, h: f32) -> Option<(f32, f32)> {
        match handle {
            Handle::Split(i) => Some((x_of_freq(self.split_hz(i)?, w), h / 2.0)),
            Handle::Node(band) => {
                let b = self.band(band)?;
                let (freq, _) = b.free?;
                Some((
                    x_of_freq(self.value(freq), w),
                    y_of_gain(self.value(b.gain), h),
                ))
            }
            Handle::Threshold(band) => {
                let b = self.band(band)?;
                let (low, high) = self.span_x(band, w);
                let x = low + ((high - low) / 4.0).min(16.0);
                Some((x, y_of_level(self.value(b.threshold), h)))
            }
            Handle::Range(band) => {
                let b = self.band(band)?;
                let x = match self.handle_pos(Handle::Node(band), w, h) {
                    Some((x, _)) => (x + FREE_GRIP_DX).min(w - GRIP_W / 2.0),
                    None => {
                        let (low, high) = self.span_x(band, w);
                        (low + high) / 2.0
                    }
                };
                let y = if self.open(band) {
                    h
                } else {
                    y_of_gain(self.value(b.gain) + self.value(b.range), h)
                };
                Some((x, y.clamp(GRIP_H / 2.0, h - GRIP_H / 2.0)))
            }
            Handle::Band(band) => {
                let (low, high) = self.span_x(band, w);
                self.band(band).map(|_| ((low + high) / 2.0, h / 2.0))
            }
        }
    }

    /// Der Griff an der Stelle `pos`: Knoten, Bereich, Trennlinie, Schwelle, sonst die Fläche.
    pub fn hit(&self, pos: (f32, f32), w: f32, h: f32) -> Option<Handle> {
        let bands = 0..self.layout.bands.len();
        let at = |handle| self.handle_pos(handle, w, h);
        let node = bands
            .clone()
            .map(Handle::Node)
            .find(|&n| at(n).is_some_and(|(x, y)| (x - pos.0).hypot(y - pos.1) <= NODE_HIT_RADIUS));
        let range = || {
            bands.clone().map(Handle::Range).find(|&r| {
                at(r).is_some_and(|(x, y)| {
                    (x - pos.0).abs() <= GRIP_W / 2.0 && (y - pos.1).abs() <= GRIP_H / 2.0 + 3.0
                })
            })
        };
        let split = || {
            (0..self.layout.splits.len())
                .map(Handle::Split)
                .find(|&s| at(s).is_some_and(|(x, _)| (x - pos.0).abs() <= SPLIT_HIT))
        };
        let threshold = || {
            bands.clone().map(Handle::Threshold).find(|&t| {
                let (low, high) = t.band().map_or((0.0, 0.0), |b| self.span_x(b, w));
                at(t).is_some_and(|(_, y)| (y - pos.1).abs() <= LINE_HIT)
                    && (low..=high).contains(&pos.0)
            })
        };
        let area = || {
            (0..=self.layout.splits.len())
                .find(|&b| {
                    let (low, high) = self.span_x(b, w);
                    (low..=high).contains(&pos.0)
                })
                .map(Handle::Band)
        };
        node.or_else(range)
            .or_else(split)
            .or_else(threshold)
            .or_else(area)
    }

    /// Begrenzt die neue Trennfrequenz auf ihren Regler und den Abstand zu den Nachbarn. Ist
    /// dafür kein Platz, bleibt der alte Wert.
    pub fn clamp_split(&self, split: usize, hz: f32, params: &[FxParam]) -> f32 {
        let Some(&index) = self.layout.splits.get(split) else {
            return hz;
        };
        let now = self.value(index);
        let Some(spec) = knob_spec(params, index) else {
            return now;
        };
        let below = split.checked_sub(1).and_then(|i| self.split_hz(i));
        let low = below.map_or(spec.min, |f| spec.min.max(f * MIN_SPACING));
        let above = self.split_hz(split + 1);
        let high = above.map_or(spec.max, |f| spec.max.min(f / MIN_SPACING));
        if low > high { now } else { hz.clamp(low, high) }
    }

    /// Welche Regler sich ändern, wenn der Griff von `start` nach `to` gezogen wird. Eine
    /// Richtung ohne Weg ändert nichts.
    pub fn drag(
        &self,
        handle: Handle,
        start: (f32, f32),
        to: (f32, f32),
        (w, h): (f32, f32),
        params: &[FxParam],
    ) -> Vec<(usize, f32)> {
        let across = to.0 != start.0;
        let down = to.1 != start.1;
        let band = handle.band().and_then(|b| self.band(b));
        let mut out = Vec::new();
        let mut set = |index: usize, value: f32| {
            let value = knob_spec(params, index).map_or(value, |s| s.clamp(value));
            if value != self.value(index) {
                out.push((index, value));
            }
        };
        match handle {
            Handle::Split(i) => {
                if let (true, Some(&index)) = (across, self.layout.splits.get(i)) {
                    set(index, self.clamp_split(i, freq_of_x(to.0, w), params));
                }
            }
            Handle::Threshold(_) => {
                if let (true, Some(b)) = (down, band) {
                    set(b.threshold, level_of_y(to.1, h));
                }
            }
            Handle::Range(_) => {
                if let (true, Some(b)) = (down, band) {
                    let value = if to.1 >= h - GRIP_H / 2.0 {
                        OPEN_RANGE_DB
                    } else {
                        gain_of_y(to.1, h) - self.value(b.gain)
                    };
                    set(b.range, value);
                }
            }
            Handle::Node(_) => {
                if let Some(b) = band
                    && let Some((freq, _)) = b.free
                {
                    if across {
                        set(freq, freq_of_x(to.0, w));
                    }
                    if down {
                        set(b.gain, gain_of_y(to.1, h));
                    }
                }
            }
            Handle::Band(_) => {}
        }
        out
    }

    /// Der Regler, für den der Griff vor allem steht, für Vorgabe, MIDI und Hinweis.
    pub fn main_param(&self, handle: Handle) -> Option<usize> {
        let band = handle.band().and_then(|b| self.band(b));
        match handle {
            Handle::Split(i) => self.layout.splits.get(i).copied(),
            Handle::Range(_) => band.map(|b| b.range),
            Handle::Threshold(_) => band.map(|b| b.threshold),
            Handle::Node(_) => band.map(|b| b.gain),
            Handle::Band(_) => None,
        }
    }
}

/// Die Spezifikation des Drehreglers `index`.
pub(crate) fn knob_spec(params: &[FxParam], index: usize) -> Option<KnobSpec> {
    match params.get(index)?.control {
        Control::Knob(spec) => Some(spec),
        _ => None,
    }
}

/// Ein laufender Zug: wo der Griff begann und wo er jetzt sein soll. Mit Umschalt bewegt er sich
/// feiner, der Wechsel mitten im Zug springt nicht.
#[derive(Clone, Copy, Debug)]
pub struct Grab {
    /// Der gezogene Griff.
    pub handle: Handle,
    start: (f32, f32),
    target: (f32, f32),
    mouse: (f32, f32),
}

impl Grab {
    /// Der Griff liegt bei `start`, die Maus bei `mouse`.
    pub fn new(handle: Handle, start: (f32, f32), mouse: (f32, f32)) -> Self {
        Self {
            handle,
            start,
            target: start,
            mouse,
        }
    }

    /// Die Maus steht bei `mouse`: liefert, wo der Griff jetzt sein soll.
    pub fn to(&mut self, mouse: (f32, f32), fine: bool) -> (f32, f32) {
        let factor = if fine { FINE_FACTOR } else { 1.0 };
        self.target.0 += (mouse.0 - self.mouse.0) * factor;
        self.target.1 += (mouse.1 - self.mouse.1) * factor;
        self.mouse = mouse;
        // Eine Richtung, die sich einmal bewegt hat, gilt auch zurück am Anfang.
        if self.target.0 != self.start.0 {
            self.start.0 = f32::NAN;
        }
        if self.target.1 != self.start.1 {
            self.start.1 = f32::NAN;
        }
        self.target
    }

    /// Der Anfang für [`Scene::drag`].
    pub fn origin(&self) -> (f32, f32) {
        self.start
    }
}

#[cfg(test)]
pub(crate) mod tests;
