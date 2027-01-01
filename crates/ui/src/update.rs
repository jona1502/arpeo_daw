//! Updates ohne gpui: der Port [`Updater`], seine Typen und der Ablauf [`UpdateFlow`].
//!
//! Netz, Signatur, Entpacken und Neustart erledigt die app; hier steht nur, was die Oberfläche
//! davon sieht. Alle Aufrufe außer [`Updater::mode`], [`Updater::current_version`] und
//! [`Updater::project_format`] dürfen blockieren, die Shell ruft sie im Hintergrund.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

/// Abstand, in dem höchstens von selbst gesucht wird.
pub const CHECK_EVERY: Duration = Duration::from_secs(24 * 60 * 60);
/// Höchste Länge der Neuerungen im Dialog in Zeichen.
pub const NOTES_MAX_CHARS: usize = 4000;
/// Höchste Zahl der Zeilen der Neuerungen.
pub const NOTES_MAX_LINES: usize = 80;

/// Was der Updater in dieser Installation darf.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// Aus (Entwickler Build, unbekannte Installation, keine Schlüssel): nichts davon erscheint.
    #[default]
    Off,
    /// Suchen, laden und installieren.
    Active,
    /// Der Paketmanager aktualisiert, die Einstellungen zeigen nur einen Hinweis.
    PackageManager,
}

/// Eine gefundene neuere Version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    /// Die Version, etwa `0.2.0`.
    pub version: String,
    /// Größe des Downloads in Byte.
    pub size: u64,
    /// Neuerungen als einfacher Text aus dem Manifest.
    pub notes: String,
    /// Projektformat, das diese Version schreibt.
    pub project_format: u32,
}

/// Eine geladene und geprüfte, noch nicht installierte Version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Staged {
    /// Die Version.
    pub version: String,
    /// Wo sie liegt.
    pub path: PathBuf,
}

/// Fortschritt und Abbruch eines Downloads, zwischen den Threads geteilt.
#[derive(Debug, Default)]
pub struct Progress {
    done: AtomicU64,
    total: AtomicU64,
    cancel: AtomicBool,
}

impl Progress {
    /// Meldet `done` von `total` Byte.
    pub fn set(&self, done: u64, total: u64) {
        self.total.store(total, Ordering::Relaxed);
        self.done.store(done, Ordering::Relaxed);
    }

    /// Anteil in Prozent, 0 solange die Größe unbekannt ist.
    pub fn percent(&self) -> u8 {
        let total = self.total.load(Ordering::Relaxed);
        if total == 0 {
            return 0;
        }
        let done = self.done.load(Ordering::Relaxed).min(total);
        (u128::from(done) * 100 / u128::from(total)) as u8
    }

    /// Bittet um Abbruch.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// Ob abgebrochen werden soll.
    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    /// Die Abbruchmarke für Schnittstellen, die ein `AtomicBool` nehmen.
    pub fn cancel_flag(&self) -> &AtomicBool {
        &self.cancel
    }
}

/// Was schiefgehen kann.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateError {
    /// Signatur oder Prüfsumme stimmen nicht. Die Dateien sind gelöscht.
    Signature,
    /// Kein Netz.
    Offline,
    /// GitHub nimmt gerade keine Anfragen an.
    RateLimited,
    /// Der Nutzer hat abgebrochen.
    Cancelled,
    /// Die Platte ist voll.
    DiskFull,
    /// Keine Schreibrechte für die Installation.
    ReadOnly,
    /// Ein benötigtes Programm fehlt.
    MissingTool(String),
    /// Diese Version muss einmal von Hand installiert werden.
    ManualInstall(String),
    /// Alles andere, als deutscher Satz.
    Other(String),
}

impl UpdateError {
    /// Überschrift der Meldung.
    pub fn title(&self) -> &'static str {
        match self {
            Self::Signature => "Update verworfen: Signatur ungültig",
            Self::ManualInstall(_) => "Bitte einmal von Hand installieren",
            _ => "Update nicht möglich",
        }
    }

    /// Erklärung der Meldung.
    pub fn detail(&self) -> String {
        match self {
            Self::Signature => "Die Datei stammt nicht nachweislich vom Arpeo Projekt oder wurde \
                                verändert. Sie wird nicht installiert, deine jetzige Version \
                                bleibt unverändert."
                .to_owned(),
            Self::Offline => "Keine Verbindung zu GitHub. Prüfe deine Internetverbindung und \
                              versuche es noch einmal."
                .to_owned(),
            Self::RateLimited => "GitHub nimmt gerade keine Anfragen von hier an. Versuche es \
                                  später noch einmal."
                .to_owned(),
            Self::Cancelled => "Abgebrochen.".to_owned(),
            Self::DiskFull => "Nicht genug freier Speicherplatz für das Update.".to_owned(),
            Self::ReadOnly => "Arpeo darf seinen Programmordner nicht beschreiben. Lade die neue \
                               Version von https://github.com/jona1502/arpeo_daw/releases und \
                               installiere sie selbst."
                .to_owned(),
            Self::MissingTool(name) => {
                format!("Das Programm „{name}“ fehlt. Installiere es und versuche es noch einmal.")
            }
            Self::ManualInstall(version) => format!(
                "Version {version} lässt sich nicht aus Arpeo heraus installieren. Lade sie von \
                 https://github.com/jona1502/arpeo_daw/releases, entpacke sie und führe \
                 install.sh aus. Projekte und Einstellungen bleiben erhalten."
            ),
            Self::Other(text) => text.clone(),
        }
    }
}

/// Der Port zum Updater. Die app setzt ihn um, ohne ihn gilt [`NoUpdater`].
pub trait Updater: Send + Sync {
    /// Was in dieser Installation geht.
    fn mode(&self) -> Mode;
    /// Die laufende Version.
    fn current_version(&self) -> String;
    /// Das Projektformat, das die laufende Version schreibt.
    fn project_format(&self) -> u32;
    /// Das Angebot aus einem früheren Lauf, ohne Anfrage ans Netz und frisch geprüft.
    fn remembered(&self) -> Result<Option<Offer>, UpdateError> {
        Ok(None)
    }
    /// Fragt nach einer neueren Version.
    fn check(&self) -> Result<Option<Offer>, UpdateError>;
    /// Lädt und prüft `offer`, meldet den Fortschritt und beachtet den Abbruch.
    fn download(&self, offer: &Offer, progress: &Progress) -> Result<Staged, UpdateError>;
    /// Entpackt und schaltet um. Die Shell ruft das erst, wenn nichts mehr läuft.
    fn install(&self, staged: &Staged) -> Result<(), UpdateError>;
    /// Bereitet den Neustart mit `project` vor; gestartet wird, wenn das Fenster zu ist.
    fn restart(&self, project: Option<&Path>) -> Result<(), UpdateError>;
}

/// Kein Updater: aus.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoUpdater;

impl Updater for NoUpdater {
    fn mode(&self) -> Mode {
        Mode::Off
    }
    fn current_version(&self) -> String {
        String::new()
    }
    fn project_format(&self) -> u32 {
        0
    }
    fn check(&self) -> Result<Option<Offer>, UpdateError> {
        Ok(None)
    }
    fn download(&self, _: &Offer, _: &Progress) -> Result<Staged, UpdateError> {
        Err(UpdateError::Other("Updates sind aus.".to_owned()))
    }
    fn install(&self, _: &Staged) -> Result<(), UpdateError> {
        Err(UpdateError::Other("Updates sind aus.".to_owned()))
    }
    fn restart(&self, _: Option<&Path>) -> Result<(), UpdateError> {
        Err(UpdateError::Other("Updates sind aus.".to_owned()))
    }
}

/// Ob wieder gesucht werden darf. `now` und `last` in Sekunden seit 1970. Liegt `last` in der
/// Zukunft, wurde die Uhr zurückgestellt und es darf gesucht werden.
pub fn check_due(now: u64, last: Option<u64>) -> bool {
    match last {
        Some(last) if last <= now => now - last >= CHECK_EVERY.as_secs(),
        _ => true,
    }
}

/// Was gerade läuft und einen Neustart sperrt.
#[derive(Clone, Copy, Debug, Default)]
pub struct Blockers {
    /// Wiedergabe, auch eine wartende.
    pub playing: bool,
    /// Aufnahme.
    pub recording: bool,
    /// Eine Aufnahme ist noch nicht im Projekt.
    pub pending_take: bool,
    /// Export.
    pub exporting: bool,
    /// Import, Dehnen oder Einfrieren.
    pub job: bool,
    /// Speichern oder ein anderer Dateivorgang.
    pub saving: bool,
}

/// Warum ein Neustart gerade nicht geht, `None` wenn er geht.
pub fn block_reason(blockers: &Blockers) -> Option<&'static str> {
    let reasons = [
        (blockers.recording, "Erst die Aufnahme stoppen"),
        (blockers.playing, "Erst die Wiedergabe stoppen"),
        (
            blockers.pending_take,
            "Erst wird noch die Aufnahme eingelesen",
        ),
        (
            blockers.exporting,
            "Erst den Export abschließen oder abbrechen",
        ),
        (
            blockers.job,
            "Erst läuft noch ein Import, Dehnen oder Einfrieren",
        ),
        (blockers.saving, "Erst wird noch gespeichert"),
    ];
    reasons.into_iter().find(|r| r.0).map(|r| r.1)
}

/// Größe in MB mit einer Stelle, aufgerundet.
pub fn size_text(bytes: u64) -> String {
    let tenths = bytes.div_ceil(100_000);
    format!("{},{} MB", tenths / 10, tenths % 10)
}

/// Eine Zeile Markdown als einfacher Text: ohne Überschrift Zeichen, Fettdruck und Code Zeichen,
/// Aufzählungen mit Punkt.
fn plain_line(line: &str) -> String {
    let text = line.trim_start_matches('#');
    let text = if text.len() < line.len() {
        text.trim_start()
    } else {
        text
    };
    let text = text.replace("**", "").replace('`', "");
    let body = text.trim_start();
    match body.strip_prefix("- ").or_else(|| body.strip_prefix("* ")) {
        Some(item) => format!("{}• {item}", &text[..text.len() - body.len()]),
        None => text,
    }
}

/// Die Neuerungen als Zeilen: ohne Steuerzeichen und in Länge und Zahl begrenzt. Wird gekürzt,
/// steht "…" am Ende.
pub fn notes_lines(notes: &str) -> Vec<String> {
    let mut left = NOTES_MAX_CHARS;
    let mut lines = Vec::new();
    let mut cut = false;
    for line in notes.trim_end().lines() {
        if lines.len() == NOTES_MAX_LINES || left == 0 {
            cut = true;
            break;
        }
        let mut clean = String::new();
        for c in line.chars() {
            if c.is_control() && c != '\t' {
                continue;
            }
            if left == 0 {
                cut = true;
                break;
            }
            left -= 1;
            match c {
                '\t' => clean.push_str("  "),
                c => clean.push(c),
            }
        }
        lines.push(plain_line(&clean));
    }
    if cut {
        lines.push("…".to_owned());
    }
    lines
}

/// Wo der Ablauf steht.
#[derive(Clone, Debug, Default)]
pub enum Phase {
    /// Nichts.
    #[default]
    Idle,
    /// Eine neuere Version ist bekannt.
    Available(Offer),
    /// Sie wird geladen.
    Downloading {
        /// Die Version.
        offer: Offer,
        /// Fortschritt und Abbruch.
        progress: Arc<Progress>,
    },
    /// Sie ist geladen; `installed`, wenn schon umgeschaltet ist.
    Ready {
        /// Die Version.
        offer: Offer,
        /// Die geladenen Dateien.
        staged: Staged,
        /// Ob nur noch der Neustart fehlt.
        installed: bool,
    },
}

impl PartialEq for Phase {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Idle, Self::Idle) => true,
            (Self::Available(a), Self::Available(b)) => a == b,
            (Self::Downloading { offer: a, .. }, Self::Downloading { offer: b, .. }) => a == b,
            (
                Self::Ready {
                    staged: a,
                    installed: x,
                    ..
                },
                Self::Ready {
                    staged: b,
                    installed: y,
                    ..
                },
            ) => a == b && x == y,
            _ => false,
        }
    }
}

/// Was die Oberfläche nach einem Ergebnis tun soll.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Nichts melden.
    Silent,
    /// Den Dialog öffnen.
    Show,
    /// Melden, dass Arpeo aktuell ist.
    UpToDate,
    /// Die Version ist geladen.
    Staged,
    /// Der Download ist abgebrochen.
    Cancelled,
    /// Den Fehler melden.
    Failed(UpdateError),
}

/// Zustand und Übergänge. Die Aufrufe im Hintergrund macht die Shell.
#[derive(Debug, Default)]
pub struct UpdateFlow {
    phase: Phase,
    /// Läuft eine Suche, und hat der Nutzer sie verlangt.
    check: Option<bool>,
}

impl UpdateFlow {
    /// Wo der Ablauf steht.
    pub fn phase(&self) -> &Phase {
        &self.phase
    }

    /// Ob die laufende Suche vom Nutzer verlangt ist.
    pub fn check_is_manual(&self) -> bool {
        self.check == Some(true)
    }

    /// Ob eine Suche läuft.
    pub fn checking(&self) -> bool {
        self.check.is_some()
    }

    /// Das gemerkte Angebot vom letzten Lauf. Gilt nur, solange noch nichts bekannt ist.
    pub fn remembered(&mut self, offer: Offer, skipped: Option<&str>) {
        if self.phase == Phase::Idle && skipped != Some(offer.version.as_str()) {
            self.phase = Phase::Available(offer);
        }
    }

    /// Beginnt eine Suche. `false`, wenn keine nötig ist: es läuft schon eine (ein Klick des
    /// Nutzers gilt dann für sie) oder eine Version wird geladen oder liegt bereit.
    pub fn start_check(&mut self, manual: bool) -> bool {
        if matches!(self.phase, Phase::Downloading { .. } | Phase::Ready { .. }) {
            return false;
        }
        if let Some(wanted) = &mut self.check {
            *wanted |= manual;
            return false;
        }
        self.check = Some(manual);
        true
    }

    /// Das Ergebnis der Suche. `skipped` ist die übersprungene Version.
    pub fn checked(
        &mut self,
        result: Result<Option<Offer>, UpdateError>,
        skipped: Option<&str>,
    ) -> Outcome {
        let Some(manual) = self.check.take() else {
            return Outcome::Silent;
        };
        // Inzwischen wird geladen oder liegt etwas bereit: das bleibt, nur Warnungen zählen.
        if matches!(self.phase, Phase::Downloading { .. } | Phase::Ready { .. }) {
            return match result {
                Ok(_) if manual && matches!(self.phase, Phase::Ready { .. }) => Outcome::Show,
                Ok(_) => Outcome::Silent,
                Err(error) => Self::check_failed(error, manual, skipped),
            };
        }
        match result {
            Ok(Some(offer)) => {
                if !manual && skipped == Some(offer.version.as_str()) {
                    self.phase = Phase::Idle;
                    return Outcome::Silent;
                }
                self.phase = Phase::Available(offer);
                if manual {
                    Outcome::Show
                } else {
                    Outcome::Silent
                }
            }
            Ok(None) => {
                self.phase = Phase::Idle;
                if manual {
                    Outcome::UpToDate
                } else {
                    Outcome::Silent
                }
            }
            Err(error) => Self::check_failed(error, manual, skipped),
        }
    }

    /// Von selbst gemeldet wird nur, was der Nutzer wissen muss.
    fn check_failed(error: UpdateError, manual: bool, skipped: Option<&str>) -> Outcome {
        match error {
            error if manual => Outcome::Failed(error),
            UpdateError::Signature => Outcome::Failed(UpdateError::Signature),
            UpdateError::ManualInstall(version) if skipped != Some(version.as_str()) => {
                Outcome::Failed(UpdateError::ManualInstall(version))
            }
            _ => Outcome::Silent,
        }
    }

    /// Überspringt die angebotene Version und gibt sie zum Merken zurück.
    pub fn skip(&mut self) -> Option<String> {
        let Phase::Available(offer) = &self.phase else {
            return None;
        };
        let version = offer.version.clone();
        self.phase = Phase::Idle;
        Some(version)
    }

    /// Beginnt den Download der angebotenen Version.
    pub fn start_download(&mut self) -> Option<(Offer, Arc<Progress>)> {
        let Phase::Available(offer) = &self.phase else {
            return None;
        };
        let offer = offer.clone();
        let progress = Arc::new(Progress::default());
        progress.set(0, offer.size);
        self.phase = Phase::Downloading {
            offer: offer.clone(),
            progress: progress.clone(),
        };
        Some((offer, progress))
    }

    /// Fortschritt des Downloads in Prozent.
    pub fn percent(&self) -> Option<u8> {
        match &self.phase {
            Phase::Downloading { progress, .. } => Some(progress.percent()),
            _ => None,
        }
    }

    /// Bricht den Download ab. Er endet erst mit seinem Ergebnis.
    pub fn cancel(&mut self) {
        if let Phase::Downloading { progress, .. } = &self.phase {
            progress.cancel();
        }
    }

    /// Ob auf das Ende eines abgebrochenen Downloads gewartet wird.
    pub fn cancelling(&self) -> bool {
        matches!(&self.phase, Phase::Downloading { progress, .. } if progress.cancelled())
    }

    /// Das Ergebnis des Downloads.
    pub fn downloaded(&mut self, result: Result<Staged, UpdateError>) -> Outcome {
        let Phase::Downloading { offer, progress } = &self.phase else {
            return Outcome::Silent;
        };
        let (offer, cancelled) = (offer.clone(), progress.cancelled());
        match result {
            Err(UpdateError::Signature) => {
                self.phase = Phase::Idle;
                Outcome::Failed(UpdateError::Signature)
            }
            _ if cancelled => {
                self.phase = Phase::Available(offer);
                Outcome::Cancelled
            }
            Ok(staged) => {
                self.phase = Phase::Ready {
                    offer,
                    staged,
                    installed: false,
                };
                Outcome::Staged
            }
            Err(error) => {
                self.phase = Phase::Available(offer);
                match error {
                    UpdateError::Cancelled => Outcome::Cancelled,
                    error => Outcome::Failed(error),
                }
            }
        }
    }

    /// Die Dateien, die vor dem Neustart noch zu installieren sind.
    pub fn to_install(&self) -> Option<Staged> {
        match &self.phase {
            Phase::Ready {
                staged,
                installed: false,
                ..
            } => Some(staged.clone()),
            _ => None,
        }
    }

    /// Der Neustart ist gescheitert: vorher wird noch einmal vorbereitet.
    pub fn restart_failed(&mut self) {
        if let Phase::Ready { installed, .. } = &mut self.phase {
            *installed = false;
        }
    }

    /// Das Ergebnis des Installierens.
    pub fn installed(&mut self, result: Result<(), UpdateError>) -> Outcome {
        let Phase::Ready { installed, .. } = &mut self.phase else {
            return Outcome::Silent;
        };
        match result {
            Ok(()) => {
                *installed = true;
                Outcome::Silent
            }
            Err(error) => {
                if error == UpdateError::Signature {
                    self.phase = Phase::Idle;
                }
                Outcome::Failed(error)
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod mock;
#[cfg(test)]
mod tests;
