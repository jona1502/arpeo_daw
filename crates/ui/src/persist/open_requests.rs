//! Projekte, die von außen geöffnet werden sollen: der Aufruf von der Kommandozeile und der
//! Doppelklick bei laufendem Programm (ADR 0099).

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// Der nächste Auftrag zum Öffnen. Die app legt ihn aus jedem Thread ab, die Shell holt ihn.
/// Kommt vorher ein neuer, gilt nur dieser.
#[derive(Clone, Debug, Default)]
pub struct OpenRequests(Arc<Mutex<Option<PathBuf>>>);

impl OpenRequests {
    fn slot(&self) -> MutexGuard<'_, Option<PathBuf>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Verlangt, die Projektdatei `path` zu öffnen.
    pub fn push(&self, path: PathBuf) {
        *self.slot() = Some(path);
    }

    /// Holt den Auftrag ab.
    pub fn take(&self) -> Option<PathBuf> {
        self.slot().take()
    }

    /// Ob ein Auftrag wartet.
    pub fn is_waiting(&self) -> bool {
        self.slot().is_some()
    }
}
