//! Der Puffer des Eingabestreams und was bei ihm verloren geht (ADR 0074), ohne Gerät.
//!
//! **Größe.** Ohne Mithören behält der Strom den Standard des Geräts: eine Aufnahme soll keine
//! Frames verlieren, und niemand wartet auf sie. Mit Mithören bekommt er den Block des
//! Ausgangs, mindestens [`MIN_MONITOR_BUFFER`], nach einem Aussetzer das Doppelte ([`InputSize`]).
//!
//! **Lücken.** Nach einem Xrun fehlen Frames. Die Zeitstempel des Treibers sagen wie viele
//! ([`Gaps`]), die Aufnahme füllt sie mit Stille, sonst rückte alles danach nach vorn.
//!
//! **Rückfall.** Nimmt das Gerät die Größe nicht, öffnet der Strom mit dem Standard
//! ([`open_with_fallback`]).

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;

/// Kleinster Puffer eines Stroms, der mitgehört wird.
pub const MIN_MONITOR_BUFFER: u32 = 128;

/// Weiter verdoppelt ein Aussetzer den Puffer nicht.
pub const MAX_INPUT_BUFFER: u32 = 2_048;

/// Die Frames, die ein Eingabestream verlangen soll, 0 für den Standard. `output` ist der Block
/// des Ausgabestreams (0 unbekannt).
pub fn monitor_buffer(output: u32, monitored: bool) -> u32 {
    if monitored && output > 0 {
        output.max(MIN_MONITOR_BUFFER)
    } else {
        0
    }
}

/// Die Größe über die Ströme hinweg: nach einem Aussetzer nimmt der nächste die doppelte.
#[derive(Debug, Default)]
pub struct InputSize {
    xrun: AtomicBool,
    /// Größe des zuletzt geöffneten Stroms.
    opened: AtomicU32,
    /// Kleiner wird kein fester Puffer mehr.
    floor: AtomicU32,
}

impl InputSize {
    /// Die Größe des nächsten Stroms zu `base` Frames (0 Standard).
    pub fn next(&self, base: u32) -> u32 {
        let opened = self.opened.load(Ordering::Relaxed);
        if self.xrun.swap(false, Ordering::Relaxed) && opened > 0 {
            let twice = opened.saturating_mul(2).min(MAX_INPUT_BUFFER);
            self.floor.fetch_max(twice, Ordering::Relaxed);
        }
        if base == 0 {
            0
        } else {
            base.max(self.floor.load(Ordering::Relaxed))
        }
    }

    /// Merkt, mit welcher Größe der Strom wirklich lief (0 Standard).
    pub fn opened(&self, frames: u32) {
        self.opened.store(frames, Ordering::Relaxed);
    }

    /// Ein Aussetzer. Nur ein Atomic, darf im Fehler Callback laufen.
    pub fn xrun(&self) {
        self.xrun.store(true, Ordering::Relaxed);
    }
}

/// Länger ist keine Lücke, die gefüllt wird, in Sekunden.
const MAX_GAP_SECS: usize = 5;

/// Zählt verlorene Frames aus den Zeitstempeln eines Stroms.
///
/// Verglichen wird die Erfassungszeit eines Blocks mit den bis dahin gelieferten Frames. Der
/// Abstand beider folgt langsam der Uhr des Geräts und dem Wackeln der Stempel. Gefüllt wird nur
/// nach einem gemeldeten Aussetzer: aus den Stempeln allein zu raten, schriebe Stille in eine
/// heile Aufnahme.
#[derive(Debug)]
pub struct Gaps {
    rate: f64,
    delivered: u64,
    /// Erfassungszeit minus Dauer der gelieferten Frames in Sekunden.
    offset: Option<f64>,
}

impl Gaps {
    pub fn new(rate: u32) -> Self {
        Self {
            rate: f64::from(rate.max(1)),
            delivered: 0,
            offset: None,
        }
    }

    /// `at` ist die Zeit, zu der das erste Frame des Blocks erfasst wurde, seit einem beliebigen
    /// festen Ursprung, `xrun`, ob seit dem letzten Block ein Aussetzer gemeldet wurde. Liefert,
    /// wie viele Frames vor dem Block fehlen.
    pub fn block(&mut self, at: Option<Duration>, frames: usize, xrun: bool) -> usize {
        let mut lost = 0;
        if let Some(at) = at {
            let measured = at.as_secs_f64() - self.delivered as f64 / self.rate;
            match &mut self.offset {
                None => self.offset = Some(measured),
                Some(offset) if xrun => {
                    let missing = ((measured - *offset) * self.rate).round().max(0.0) as usize;
                    // Ein Aussetzer kostet mindestens einen Block, weniger ist Wackeln.
                    if missing >= frames / 2 {
                        lost = missing.min(MAX_GAP_SECS * self.rate as usize);
                        self.delivered += lost as u64;
                        // Was über die Grenze hinausgeht, gilt ab jetzt als neuer Stand.
                        *offset += (missing - lost) as f64 / self.rate;
                    }
                }
                Some(offset) => *offset += (measured - *offset) / 16.0,
            }
        }
        self.delivered += frames as u64;
        lost
    }
}

/// Öffnet einen Strom mit dem Callback `callback` und `wished` Frames (0 Standard), und wenn
/// das Gerät die Größe ablehnt, einmal mit dem Standard. `build` bekommt die Größe und den
/// Callback in einer [`Relay`], die ihn zurückgibt, falls der Strom nicht entsteht. Liefert den
/// Strom und die Größe, mit der er lief.
pub fn open_with_fallback<T, S, E>(
    callback: T,
    wished: u32,
    mut build: impl FnMut(u32, Relay<T>) -> Result<S, E>,
) -> Result<(S, u32), E> {
    let (relay, returned) = Relay::new(callback);
    let refused = match build(wished, relay) {
        Ok(stream) => return Ok((stream, wished)),
        Err(why) => why,
    };
    match returned.try_recv() {
        Ok(callback) if wished > 0 => {
            // Der Empfänger fällt am Ende: der Callback fällt dann mit dem Strom.
            let (relay, _) = Relay::new(callback);
            build(0, relay).map(|s| (s, 0))
        }
        _ => Err(refused),
    }
}

/// Der Callback auf dem Weg in einen Strom.
pub struct Relay<T> {
    inner: Option<T>,
    back: std::sync::mpsc::Sender<T>,
}

impl<T> Relay<T> {
    fn new(callback: T) -> (Self, std::sync::mpsc::Receiver<T>) {
        let (back, returned) = std::sync::mpsc::channel();
        let relay = Self {
            inner: Some(callback),
            back,
        };
        (relay, returned)
    }

    /// Der Callback, ohne Sperre.
    pub fn get(&mut self) -> Option<&mut T> {
        self.inner.as_mut()
    }
}

impl<T> Drop for Relay<T> {
    /// Läuft, wenn der Strom oder sein gescheiterter Aufbau den Callback fallen lässt, nie in
    /// einem Audio Block. Wartet niemand mehr, fällt der Callback hier.
    fn drop(&mut self) {
        if let Some(callback) = self.inner.take() {
            let _ = self.back.send(callback);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_monitored_stream_asks_for_a_small_buffer() {
        // Ohne Mithören bleibt der Standard, auch beim Aufnehmen.
        assert_eq!(monitor_buffer(64, false), 0);
        assert_eq!(monitor_buffer(1024, false), 0);
        // Mit Mithören so klein wie der Ausgang, nie unter 128.
        assert_eq!(monitor_buffer(16, true), 128);
        assert_eq!(monitor_buffer(64, true), 128);
        assert_eq!(monitor_buffer(128, true), 128);
        assert_eq!(monitor_buffer(1024, true), 1024);
        // Ein Ausgang mit dem Standard sagt nichts über die Größe.
        assert_eq!(monitor_buffer(0, true), 0);
    }

    #[test]
    fn after_an_xrun_the_next_stream_takes_twice_the_size() {
        let size = InputSize::default();
        assert_eq!(size.next(128), 128);
        size.opened(128);
        size.xrun();
        size.xrun();
        assert_eq!(size.next(128), 256);
        size.opened(256);
        // Ohne neuen Aussetzer bleibt es dabei, ein größerer Ausgang gilt trotzdem.
        assert_eq!(size.next(128), 256);
        assert_eq!(size.next(1024), 1024);
        // Der Standard bleibt der Standard.
        assert_eq!(size.next(0), 0);
        // Und irgendwann ist Schluss.
        for _ in 0..10 {
            let n = size.next(128);
            size.opened(n);
            size.xrun();
        }
        assert_eq!(size.next(128), MAX_INPUT_BUFFER);
        // Mit dem Standard gibt es nichts zu verdoppeln.
        let default = InputSize::default();
        default.opened(0);
        default.xrun();
        assert_eq!(default.next(128), 128);
    }

    const RATE: u32 = 48_000;

    fn at(frames: usize, jitter_micros: i64) -> Option<Duration> {
        let micros = frames as i64 * 1_000_000 / i64::from(RATE) + jitter_micros + 1_000_000;
        Some(Duration::from_micros(u64::try_from(micros).unwrap()))
    }

    /// Spielt 2000 Blöcke mit wackelnden Zeitstempeln und einer Uhr, die 100 ppm daneben geht,
    /// und meldet nach `lost` fehlenden Frames einen Aussetzer.
    fn record(lost: usize, block: usize) -> (usize, usize) {
        let mut gaps = Gaps::new(RATE);
        let (mut counted, mut filled) = (0, 0);
        for i in 0..2_000 {
            let missing = if i >= 1_000 { lost } else { 0 };
            let captured = i * block + missing;
            let drift = captured / 10_000;
            let jitter = [0, 120, -90, 40, -150][i % 5];
            let gap = gaps.block(at(captured + drift, jitter), block, i == 1_000 && lost > 0);
            counted += usize::from(gap > 0);
            filled += gap;
        }
        (counted, filled)
    }

    #[test]
    fn a_reported_xrun_is_filled_with_what_is_missing() {
        for block in [64, 128, 512] {
            for lost in [2 * block, 5_000, 48_000] {
                let (times, filled) = record(lost, block);
                assert_eq!(times, 1, "Block {block}, {lost}");
                assert!(
                    filled.abs_diff(lost) <= 12,
                    "Block {block}: {filled} statt {lost}"
                );
            }
        }
    }

    #[test]
    fn without_an_xrun_nothing_is_filled() {
        for block in [64, 512] {
            assert_eq!(record(0, block), (0, 0), "Block {block}");
        }
    }

    #[test]
    fn a_spurious_xrun_or_a_missing_stamp_fills_nothing() {
        let mut gaps = Gaps::new(RATE);
        assert_eq!(gaps.block(at(0, 0), 128, true), 0, "vor dem ersten Block");
        assert_eq!(gaps.block(at(128, 200), 128, true), 0, "nichts fehlt");
        assert_eq!(gaps.block(None, 128, true), 0);
        // Ein Block ohne Stempel zählt trotzdem als geliefert.
        assert_eq!(gaps.block(at(384, 0), 128, true), 0);
        // Ein unsinniger Sprung füllt höchstens ein paar Sekunden.
        let far = gaps.block(at(RATE as usize * 3_600, 0), 128, true);
        assert!(far <= RATE as usize * 5, "{far}");
    }

    #[test]
    fn a_refused_size_is_retried_with_the_default() {
        let mut tried = Vec::new();
        let mut streams = Vec::new();
        let opened = open_with_fallback(7_u8, 128, |frames, mut relay| {
            tried.push(frames);
            assert_eq!(relay.get(), Some(&mut 7), "jeder Versuch hat den Callback");
            if frames > 0 {
                return Err("abgelehnt");
            }
            streams.push(relay);
            Ok(())
        });
        assert_eq!(opened, Ok(((), 0)));
        assert_eq!(tried, [128, 0]);
    }

    #[test]
    fn a_device_that_cannot_open_at_all_gives_the_error() {
        let mut tried = 0;
        let opened: Result<((), u32), _> = open_with_fallback((), 128, |_, _| {
            tried += 1;
            Err(tried)
        });
        assert_eq!(opened, Err(2));
        // Mit dem Standard gibt es keinen zweiten Versuch.
        tried = 0;
        let opened: Result<((), u32), _> = open_with_fallback((), 0, |_, _| {
            tried += 1;
            Err(tried)
        });
        assert_eq!((opened, tried), (Err(1), 1));
    }
}
