//! Neustart nach einem Update mit Aufpasser.
//!
//! Die alte Instanz schließt ihr Fenster wie beim Beenden. Danach ersetzt sie sich per `exec`
//! durch ihr eigenes (altes) Programm mit [`WATCH`]: ohne Audio, ohne Fenster und ohne den
//! Socket aus ADR 0099. Dieser Aufpasser startet die neue Version und wartet, bis sie meldet,
//! dass ihr Fenster steht. Endet sie vorher oder meldet sich nicht, schaltet er zurück und wird
//! selbst wieder zum alten Arpeo, das die Meldung zeigt.

use crate::i18n::CoreMsg;
use std::ffi::OsString;
use std::io;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use super::Version;
use super::install::{Layout, fall_back, spawn_written};

/// `--watch-restart`: nur Aufpasser sein.
pub const WATCH: &str = "--watch-restart";
/// `--restarted=<Datei>`: nach einem Update gestartet, die Datei anlegen, sobald das Fenster
/// steht. Ohne Datei nur neu gestartet.
pub const RESTARTED: &str = "--restarted";
/// `--update-failed=<Version>`: diese Version ließ sich nicht starten.
pub const FAILED: &str = "--update-failed";
/// So lange darf die neue Version bis zum Fenster brauchen, dann gilt sie als hängend.
pub const READY_TIMEOUT: Duration = Duration::from_secs(120);

/// Der Wunsch, nach dem Schließen neu zu starten.
#[derive(Clone, Debug, Default)]
pub struct Restart(Arc<Mutex<Option<Option<PathBuf>>>>);

impl Restart {
    fn slot(&self) -> MutexGuard<'_, Option<Option<PathBuf>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Nach dem Ende des Fensters neu starten und `project` wieder öffnen. Erst verlangen, wenn
    /// das Schließen feststeht.
    pub fn request(&self, project: Option<&Path>) {
        *self.slot() = Some(project.map(Path::to_path_buf));
    }

    /// Holt den Wunsch ab, `Some` mit dem Projekt.
    pub fn take(&self) -> Option<Option<PathBuf>> {
        self.slot().take()
    }
}

/// Die Argumente für ein Programm: Schalter, dann `--` und das Projekt.
fn args(switch: Option<OsString>, project: Option<&Path>) -> Vec<OsString> {
    let mut args: Vec<OsString> = switch.into_iter().collect();
    if let Some(project) = project {
        args.push("--".into());
        args.push(project.into());
    }
    args
}

fn switch(name: &str, value: impl AsRef<std::ffi::OsStr>) -> OsString {
    let mut arg = OsString::from(name);
    arg.push("=");
    arg.push(value);
    arg
}

/// Ersetzt diesen Prozess durch den Aufpasser aus `exe`. Kehrt nur bei einem Fehler zurück.
pub fn exec_watcher(exe: &Path, project: Option<&Path>) -> io::Error {
    Command::new(exe)
        .args(args(Some(WATCH.into()), project))
        .exec()
}

/// Ersetzt diesen Prozess durch ein normales Arpeo aus `exe`, mit `failed` samt der Meldung.
/// Kehrt nur bei einem Fehler zurück.
pub fn exec_arpeo(exe: &Path, project: Option<&Path>, failed: Option<&Version>) -> io::Error {
    // Beide Schalter verhindern, dass der Aufruf an eine andere Instanz geht (ADR 0099).
    let note = failed.map_or_else(|| RESTARTED.into(), |v| switch(FAILED, v.to_string()));
    Command::new(exe).args(args(Some(note), project)).exec()
}

/// Wie der Start der neuen Version ausging.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Es wurde nicht umgeschaltet, einfach neu starten.
    Unchanged,
    /// Die neue Version läuft, der Aufpasser ist fertig.
    Ready,
    /// Die neue Version ist nicht angekommen, die alte ist wieder aktiv.
    Failed(Version),
}

/// Startet die aktive Version, wenn sie nicht `own` ist, und wartet höchstens `timeout` auf ihr
/// "bereit". Scheitert sie, schaltet er auf `own` zurück.
pub fn watch(layout: &Layout, own: &Version, project: Option<&Path>, timeout: Duration) -> Outcome {
    let Some(new) = layout.current().filter(|v| v != own) else {
        return Outcome::Unchanged;
    };
    let ready = layout.root().join(format!("ready-{}", std::process::id()));
    let _ = std::fs::remove_file(&ready);
    if start_and_wait(&layout.exe_of(&new), &ready, project, timeout) {
        let _ = std::fs::remove_file(&ready);
        return Outcome::Ready;
    }
    if let Err(e) = fall_back(layout, &new, own) {
        eprintln!("arpeo: switching back to {own} failed: {e}");
    }
    Outcome::Failed(new)
}

fn start_and_wait(exe: &Path, ready: &Path, project: Option<&Path>, timeout: Duration) -> bool {
    let spawned =
        spawn_written(Command::new(exe).args(args(Some(switch(RESTARTED, ready)), project)));
    let mut child = match spawned {
        Ok(child) => child,
        Err(e) => {
            eprintln!("arpeo: the new version does not start: {e}");
            return false;
        }
    };
    let start = Instant::now();
    loop {
        let ended = !matches!(child.try_wait(), Ok(None));
        // Nach `try_wait` geschaut: eine Meldung kurz vor dem Ende zählt noch.
        if ready.exists() {
            return true;
        }
        if ended {
            return false;
        }
        if start.elapsed() > timeout {
            let _ = child.kill();
            let _ = child.wait();
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Meldet dem Aufpasser, dass das Fenster steht. Überschreibt nie eine vorhandene Datei.
pub fn signal_ready(file: &Path) {
    if let Err(e) = std::fs::File::create_new(file) {
        eprintln!("arpeo: start not reported: {e}");
    }
}

/// Die Meldung nach einem gescheiterten Start von `failed`.
pub fn failed_notice(failed: &str) -> String {
    CoreMsg::NewVersionDidNotStart {
        failed,
        current: &Version::current().to_string(),
    }
    .text()
}

#[cfg(test)]
mod tests;
