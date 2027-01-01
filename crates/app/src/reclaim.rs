//! Der Zustand eines Audio Callbacks, freigegeben nie im Audio Thread.
//!
//! cpal verschiebt den Callback in den Thread des Streams und lässt ihn dort fallen, wenn der
//! Stream endet: beim Beenden, beim Neustart, beim gescheiterten Start und wenn das Gerät
//! abgezogen wird. Dieser Thread läuft mit Echtzeit Priorität und Zeitgrenze (`RLIMIT_RTTIME`).
//! Die ganze Engine dort freizugeben überschreitet sie, der Kernel beendet dann mit `SIGXCPU`
//! den ganzen Prozess.
//!
//! [`hold`] gibt dem Callback deshalb nur eine [`Parked`] Hülle. Fällt sie, legt sie den Zustand
//! in einen vorab angelegten Platz zurück (ein `rtrb` Ring mit einem Eintrag: wartefrei, ohne
//! Sperre und ohne Allokation). Die Gegenseite gehört [`Held`] beim Stream und gibt den Zustand
//! erst frei, wenn der Audio Thread beendet ist, in einem gewöhnlichen Thread.

use rtrb::{Producer, RingBuffer};
use std::any::Any;

/// Der Zustand auf der Seite des Callbacks.
pub struct Parked<T> {
    state: Option<T>,
    back: Producer<T>,
}

impl<T> Parked<T> {
    /// Der Zustand, ohne Sperre und ohne Allokation.
    pub fn get(&mut self) -> Option<&mut T> {
        self.state.as_mut()
    }
}

impl<T> Drop for Parked<T> {
    /// Läuft im Audio Thread: nur den Zustand zurücklegen.
    fn drop(&mut self) {
        if let Some(state) = self.state.take() {
            // Ein Platz, ein Eintrag: er ist nie voll.
            let _ = self.back.push(state);
        }
    }
}

/// Ein Stream zusammen mit dem Zustand seines Callbacks.
///
/// Die Reihenfolge der Felder ist wesentlich: erst fällt der Stream, sein Drop wartet auf den
/// Audio Thread, danach der Zustand in dem Thread, der `Held` fallen lässt.
pub struct Held {
    _stream: Box<dyn Any>,
    _state: Box<dyn Any>,
}

/// Baut mit `build` einen Stream, dessen Callback den Zustand `state` über [`Parked`] bekommt.
/// `build` liefert den Stream und einen beliebigen Wert, der mit dem Ergebnis zurückkommt.
///
/// Scheitert `build`, ist der Zustand beim Zurückkehren im Thread des Aufrufers freigegeben.
///
/// # Errors
/// Der Fehler von `build`.
pub fn hold<T: 'static, S: 'static, X, E>(
    state: T,
    build: impl FnOnce(Parked<T>) -> Result<(S, X), E>,
) -> Result<(Held, X), E> {
    // Die Rückgabe steht vor allem Gebauten und fällt deshalb als Letztes, auch bei einem
    // Fehler. Fiele sie vor der Hülle, gäbe wieder der Audio Thread den Zustand frei.
    let (back, returned) = RingBuffer::new(1);
    let (stream, extra) = build(Parked {
        state: Some(state),
        back,
    })?;
    let held = Held {
        _stream: Box::new(stream),
        _state: Box::new(returned),
    };
    Ok((held, extra))
}

#[cfg(test)]
pub(crate) mod fake;

#[cfg(test)]
mod tests;
