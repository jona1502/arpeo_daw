//! Haelt eine Marke bei der Wellenform der vorigen.
//!
//! Die Stuecke passen nur zueinander, wenn ihre Marken um ganze Perioden auseinanderliegen. Die
//! Phase des Grundtons sagt das nicht mehr, wenn sein Pegel klein ist: an einer rauen Stimme, beim
//! Knarren oder wenn die Erkennung die doppelte Periode haelt. Man sieht es daran, dass die
//! Schaetzung von Marke zu Marke springt oder jeder zweite Impuls anders ist. Nur dann wird um sie
//! herum gesucht, wo sich die Wellenform am besten wiederholt. An klaren Stimmen gilt die
//! Schaetzung unveraendert: eine Suche fuehrt dort in die Irre, weil sie Vergangenes vergleicht und
//! ein Vibrato dort eine andere Periode hat.

use super::track::{Line, Tracker, vertex};

/// Springt die Schaetzung von Marke zu Marke um mehr als so viele Perioden, ist sie unsicher.
/// Auch ein weites Vibrato bleibt darunter.
const JUMP: f64 = 0.15;
/// Passt die doppelte Periode um so viel besser, knarrt die Stimme.
const ALTERNATE: f32 = 0.2;
/// So viele Marken lang wird danach noch neu ausgerichtet.
const HOLD: u32 = 16;
/// So viel weniger aehnlich als beim besten Abstand darf eine Marke sein, ehe sie verschoben wird.
const ROUGHLY: f32 = 0.4;
/// So genau muss die Schaetzung wieder passen, damit eine verschobene Marke zu ihr zurueckkehrt.
const SURE: f32 = 0.05;
/// So viel Aehnlichkeit kostet ein Abstand von einer Periode zur Schaetzung.
const NEAR: f32 = 0.05;
/// Bis zu diesem Abstand in Samples der Leitung gilt die Schaetzung ohnehin.
const CLOSE: f64 = 1.0;
/// Platz fuer die Abstaende: eine laengste Periode und am Rand ein paar mehr.
const SPREAD: usize = 320;

/// Die Reihe der Marken eines Tons.
#[derive(Default)]
pub struct Marks {
    /// Die letzte benutzte Marke und ihr Abstand zur Schaetzung.
    anchor: Option<f64>,
    offset: f64,
    /// Die vorige Schaetzung.
    guessed: Option<f64>,
    /// So viele Marken wird noch neu ausgerichtet.
    unsure: u32,
}

impl Marks {
    /// Die Marke zur Schaetzung `guess` bei der Periode `period`, beides in Samples des Eingangs.
    /// Solange die Schaetzung sicher ist, gilt sie. Sonst richtet sich die Marke an der vorigen
    /// aus und bleibt in dieser Reihe, bis die Schaetzung wieder nahtlos passt oder der Ton endet.
    pub fn follow(&mut self, tracker: &Tracker, guess: f64, period: f64) -> f64 {
        let jumped = self.guessed.replace(guess).is_some_and(|before| {
            let moved = (guess - before) / period;
            (moved - moved.round()).abs() > JUMP
        });
        self.unsure = if jumped || tracker.alternation() > ALTERNATE {
            HOLD
        } else {
            self.unsure.saturating_sub(1)
        };
        let Some(anchor) = self.anchor else {
            self.offset = 0.0;
            return guess;
        };
        if self.offset != 0.0 && tracker.align(guess, anchor, SURE).is_none() {
            self.offset = 0.0;
            return guess;
        }
        // Der Versatz bleibt auch danach: ihn auf einmal loszulassen waere ein Phasensprung.
        let mut mark = guess + self.offset;
        if self.unsure > 0 {
            mark = tracker.align(mark, anchor, ROUGHLY).unwrap_or(mark);
        }
        // Ganze Perioden zaehlen nicht.
        let offset = mark - guess;
        self.offset = offset - (offset / period).round() * period;
        mark
    }

    /// An `mark` liegt jetzt ein Stueck.
    pub fn used(&mut self, mark: f64) {
        self.anchor = Some(mark);
    }
}

/// Sucht um die Schaetzung `guess` den Abstand zu `anchor`, bei dem sich die Wellenform am besten
/// wiederholt, alles in Samples der Leitung mit `count` geschriebenen Werten. Liefert den Abstand
/// mit Bruchteil. `None`, wenn die Schaetzung hoechstens um `slack` schlechter passt oder das
/// Signal nicht reicht.
pub fn best_lag(
    line: &Line,
    count: u64,
    anchor: u64,
    guess: f64,
    period: usize,
    slack: f32,
) -> Option<f64> {
    let base = guess.round() as i64;
    let half = (period / 2).max(1) as i64;
    let newest = count.checked_sub(1)? as i64;
    let anchor = anchor as i64;
    // Ein Wert mehr an jedem Rand fuer die Parabel.
    let (first, last) = (base - half - 1, base + half + 1);
    let lags = usize::try_from(last - first + 1).ok()?.min(SPREAD);
    // Fenster von zwei Perioden um die vorige Marke. Reicht das Signal noch nicht so weit, ruecken
    // beide in die Vergangenheit.
    let width = 2 * period as i64;
    let start = (anchor - period as i64).min(newest - last.max(0) - width);
    let len = usize::try_from(width + 1).ok()?;
    if newest - (start + first.min(0)) >= line.len() as i64 {
        return None;
    }
    let part = |at: i64| line.window(at as u64, len);
    let still = part(start);
    let own = dot(still, still);
    let alike = |sum: f32, energy: f32| {
        let both = (own * energy).sqrt();
        if both > 0.0 { sum / both } else { 0.0 }
    };
    // Passt die Schaetzung so gut, dass kein Abstand um `slack` besser sein kann, entfaellt die
    // Suche. Das ist an klaren Stimmen der Normalfall.
    let at = |lag: i64| {
        let other = part(start + lag);
        alike(dot(still, other), dot(other, other))
    };
    let x = (guess - base as f64) as f32;
    let (low, mid, high) = (at(base - 1), at(base), at(base + 1));
    let there = mid + 0.5 * x * (high - low) + 0.5 * x * x * (high - 2.0 * mid + low);
    if there >= 1.0 - slack {
        return None;
    }
    let mut fit = [0.0f32; SPREAD];
    let mut energy = dot(part(start + first), part(start + first));
    for (i, fit) in fit.iter_mut().take(lags).enumerate() {
        let at = start + first + i as i64;
        if i > 0 {
            let gone = line.get((at - 1) as u64);
            let come = line.get((at - 1 + len as i64) as u64);
            energy = (energy - gone * gone + come * come).max(0.0);
        }
        *fit = alike(dot(still, line.window(at as u64, len)), energy);
    }
    let score = |i: usize| {
        let away = (first + i as i64 - base) as f32 / period as f32;
        fit[i] - NEAR * away * away
    };
    let best = (1..lags.saturating_sub(1)).max_by(|&a, &b| score(a).total_cmp(&score(b)))?;
    // Scheitel nach unten gekehrt.
    let off = vertex(-fit[best - 1], -fit[best], -fit[best + 1]);
    let lag = (first + best as i64) as f64 + f64::from(off);
    // Eine Suche je Marke verschoebe sie jedes Mal ein wenig und verstimmte den Ton.
    ((lag - guess).abs() > CLOSE && there < fit[best] - slack).then_some(lag)
}

/// Skalarprodukt in Bahnen, damit der Uebersetzer mehrere Werte zugleich rechnet. Die Suche
/// braucht an rauen, tiefen Stimmen Zehntausende Produkte je Marke.
fn dot(a: &[f32], b: &[f32]) -> f32 {
    let ((a, a_rest), (b, b_rest)) = (a.as_chunks::<16>(), b.as_chunks::<16>());
    let rest: f32 = a_rest.iter().zip(b_rest).map(|(a, b)| a * b).sum();
    let mut lanes = [0.0f32; 16];
    for (a, b) in a.iter().zip(b) {
        for ((sum, a), b) in lanes.iter_mut().zip(a).zip(b) {
            *sum += a * b;
        }
    }
    lanes.iter().sum::<f32>() + rest
}
