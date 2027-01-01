//! Der Updater der app hinter dem Port der Oberfläche (ADR 0100).
//!
//! Alles Eigene liegt unter `$XDG_CACHE_HOME/arpeo/update`: das gemerkte Angebot samt Signatur
//! (`offer.json`), geladene Archive (`downloads/`) und je Prozess ein Ordner zum Suchen
//! (`check/<pid>`) und Entpacken (`unpacked/<pid>`). Geschrieben und gelöscht wird nur dort,
//! und aufgeräumt wird nur, was diese Datei anlegt. Jeder Ordner bis hinauf zum Cache muss dem
//! Nutzer gehören und darf für andere nicht beschreibbar sein, keiner unter dem Cache darf ein
//! Link sein, sonst wird nichts davon benutzt.
//!
//! Adresse, Schlüssel und `curl` stehen fest, nichts davon kommt aus der Umgebung oder einer
//! Datei.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rustdaw_plugins::private_fs::{create_private_dir_all, write_atomic};
use rustdaw_ui::update::{Mode, Offer, Progress, Staged, UpdateError, Updater};
use serde::{Deserialize, Serialize};

use super::fetch::{Curl, FetchError, Fetcher, part_path};
use super::install::{self, InstallKind, Layout, VersionLock};
use super::manifest::{MAX_MANIFEST, Version, root_name};
use super::relaunch::Restart;
use super::releases::{self, CheckError};
use super::unpack::{UnpackError, unpack};
use super::verify::{MAX_SIGNATURE, VerifyError, verify_manifest};
use super::{enabled, public_keys};
use crate::running::process_alive;

const REMEMBERED: &str = "offer.json";
/// Manifest und Signatur, als JSON Text höchstens doppelt so groß, dazu die Adresse.
const MAX_REMEMBERED: u64 = 2 * (MAX_MANIFEST + MAX_SIGNATURE) + 4096;
/// So lange wartet ein Download, bis ein anderer Zugriff auf die Sperre vorbei ist.
const LOCK_TRIES: u32 = 20;
/// So lange ruht die Suche, wenn GitHub ablehnt und keine Zeit nennt.
const LIMITED_FOR: u64 = 60 * 60;
/// Abstand, in dem der Fortschritt gelesen wird.
const PROGRESS_EVERY: Duration = Duration::from_millis(100);

/// Was in dieser Installation geht. Ohne Schlüssel im Programm nichts.
fn mode_for(kind: &InstallKind, keys: bool) -> Mode {
    match kind {
        _ if !keys => Mode::Off,
        InstallKind::Managed { .. } => Mode::Active,
        InstallKind::Pacman => Mode::PackageManager,
        InstallKind::Flat { .. } | InstallKind::Developer | InstallKind::Unknown => Mode::Off,
    }
}

/// `$XDG_CACHE_HOME`, sonst `~/.cache`.
fn cache_base() -> Option<PathBuf> {
    let absolute =
        |value: Option<std::ffi::OsString>| value.map(PathBuf::from).filter(|p| p.is_absolute());
    absolute(std::env::var_os("XDG_CACHE_HOME"))
        .or_else(|| absolute(std::env::var_os("HOME")).map(|home| home.join(".cache")))
}

/// Woraus der Updater besteht. Von außen nur über [`AppUpdater::new`].
struct Parts {
    mode: Mode,
    layout: Option<Layout>,
    /// Der Cache Ordner des Nutzers.
    base: PathBuf,
    keys: Vec<String>,
    current: Version,
    fetcher: Box<dyn Fetcher + Send + Sync>,
    restart: Restart,
}

/// Das gemerkte Angebot auf der Platte, in einer Datei, damit nie zwei Stände gemischt werden.
#[derive(Serialize, Deserialize)]
struct Remembered {
    manifest: String,
    signature: String,
    url: String,
}

#[derive(Default)]
struct State {
    /// Das geprüfte Angebot der letzten Suche.
    offer: Option<releases::Offer>,
    /// Das Angebot, das geladen wurde. Eine spätere Suche ändert es nicht.
    chosen: Option<releases::Offer>,
    /// Hält die abgelegte Version fest, bis umgeschaltet ist.
    staged: Option<VersionLock>,
    /// Der entpackte Ordner des Angebots in diesem Lauf.
    unpacked: Option<PathBuf>,
    /// Bis dahin wird nicht gefragt, Sekunden seit 1970.
    limited_until: u64,
}

/// Siehe die Moduldoku.
pub struct AppUpdater {
    parts: Parts,
    state: Mutex<State>,
}

impl AppUpdater {
    /// Der Updater für die Installation `kind`. `restart` erfährt, wann neu zu starten ist.
    pub fn new(kind: &InstallKind, restart: Restart) -> Self {
        let base = cache_base();
        let mode = match base {
            Some(_) => mode_for(kind, enabled()),
            None => Mode::Off,
        };
        let layout = match kind {
            InstallKind::Managed { layout, .. } => Some(layout.clone()),
            _ => None,
        };
        Self::with(Parts {
            mode,
            layout,
            base: base.unwrap_or_default(),
            keys: public_keys().iter().map(|k| (*k).to_owned()).collect(),
            current: Version::current(),
            fetcher: Box::new(Curl::new()),
            restart,
        })
    }

    fn with(parts: Parts) -> Self {
        Self {
            parts,
            state: Mutex::default(),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn keys(&self) -> Vec<&str> {
        self.parts.keys.iter().map(String::as_str).collect()
    }

    fn active(&self) -> Result<(), UpdateError> {
        match self.parts.mode {
            Mode::Active => Ok(()),
            _ => Err(UpdateError::Other("Updates sind aus.".to_owned())),
        }
    }

    fn dir(&self) -> PathBuf {
        self.parts.base.join("arpeo/update")
    }

    fn downloads(&self) -> PathBuf {
        self.dir().join("downloads")
    }

    /// Ob `path` samt allen Ordnern bis zum Cache dem Nutzer gehört und niemand sonst dort
    /// schreiben darf.
    fn trusted(&self, path: &Path) -> Result<(), UpdateError> {
        // `/proc/self` gehört dem Nutzer, unter dem der Prozess läuft.
        let me = fs::metadata("/proc/self")
            .map_err(|e| file_error(&e))?
            .uid();
        let folders = path.ancestors();
        for folder in folders.take_while(|f| f.starts_with(&self.parts.base)) {
            // Der Cache selbst darf ein Link sein, was darunter liegt nicht.
            let found = if folder == self.parts.base {
                fs::metadata(folder)
            } else {
                fs::symlink_metadata(folder)
            }
            .map_err(|e| file_error(&e))?;
            let why = if !found.is_dir() {
                "er ist kein Ordner"
            } else if found.uid() != me {
                "er gehört einem anderen Nutzer"
            } else if found.mode() & 0o022 != 0 {
                "andere dürfen dort schreiben (abstellen mit chmod go-w)"
            } else {
                continue;
            };
            return Err(UpdateError::Other(format!(
                "Arpeo benutzt den Ordner {} nicht für Updates: {why}.",
                folder.display()
            )));
        }
        Ok(())
    }

    /// Der eigene Ordner `path`, angelegt und geprüft.
    fn prepared(&self, path: PathBuf) -> Result<PathBuf, UpdateError> {
        create_private_dir_all(&path).map_err(|e| file_error(&e))?;
        self.trusted(&path)?;
        Ok(path)
    }

    /// Der eigene Unterordner `name`.
    fn own(&self, name: &str) -> Result<PathBuf, UpdateError> {
        self.prepared(self.dir().join(name))
    }

    /// Entfernt den Ordner dieses Prozesses unter `name`.
    fn remove_own(&self, name: &str) {
        let folder = self.dir().join(name);
        if self.trusted(&folder).is_ok() {
            let _ = fs::remove_dir_all(folder.join(std::process::id().to_string()));
        }
    }

    fn layout(&self) -> Result<&Layout, UpdateError> {
        self.parts
            .layout
            .as_ref()
            .ok_or_else(|| UpdateError::Other("Updates sind aus.".to_owned()))
    }

    /// Das geladene oder gefundene Angebot zur Version `version`.
    fn known(&self, version: &str) -> Result<releases::Offer, UpdateError> {
        let state = self.state();
        [state.chosen.as_ref(), state.offer.as_ref()]
            .into_iter()
            .flatten()
            .find(|o| o.manifest.version.to_string() == version)
            .cloned()
            .ok_or_else(|| {
                UpdateError::Other("Das Angebot ist veraltet, bitte noch einmal suchen.".to_owned())
            })
    }

    /// Merkt sich das Angebot für den nächsten Start, mit allem, was es erneut prüfen lässt.
    fn store(&self, offer: &releases::Offer) -> io::Result<()> {
        let remembered = Remembered {
            manifest: String::from_utf8(offer.signed.clone()).map_err(io::Error::other)?,
            signature: offer.signature.clone(),
            url: offer.archive_url.clone(),
        };
        let bytes = serde_json::to_vec(&remembered).map_err(io::Error::other)?;
        let dir = self
            .prepared(self.dir())
            .map_err(|e| io::Error::other(e.detail()))?;
        write_atomic(&dir.join(REMEMBERED), &bytes)
    }

    /// Das Angebot vom letzten Mal, ungeprüft.
    fn stored(&self) -> Option<Remembered> {
        let mut bytes = Vec::new();
        self.trusted(&self.dir()).ok()?;
        let file = File::open(self.dir().join(REMEMBERED)).ok()?;
        file.take(MAX_REMEMBERED).read_to_end(&mut bytes).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    /// Das gefundene Angebot verwerfen. Ein schon geladenes bleibt.
    fn forget(&self) {
        if self.trusted(&self.dir()).is_ok() {
            let _ = fs::remove_file(self.dir().join(REMEMBERED));
        }
        self.state().offer = None;
        self.tidy();
    }

    /// Das geladene Angebot taugt nicht: auch das weg.
    fn reject(&self, error: CheckError) -> UpdateError {
        let error = self.failed(error);
        if error == UpdateError::Signature {
            self.state().chosen = None;
            self.tidy();
        }
        error
    }

    /// Räumt Downloads anderer Versionen und Ordner beendeter Prozesse weg.
    fn tidy(&self) {
        let keep: Vec<String> = {
            let state = self.state();
            [&state.offer, &state.chosen]
                .into_iter()
                .flatten()
                .map(|o| o.manifest.file.clone())
                .collect()
        };
        let downloads = self.downloads();
        // Lädt gerade jemand, bleibt alles liegen.
        if self.trusted(&downloads).is_ok()
            && let Some(_lock) = self.download_lock()
        {
            for (path, name) in entries(&downloads) {
                let ours = name.starts_with("arpeo-") && name.contains(".tar.zst");
                let kept = keep.iter().any(|k| {
                    name.strip_prefix(k.as_str())
                        .is_some_and(|rest| rest.is_empty() || rest == ".part")
                });
                if ours && !kept {
                    let _ = fs::remove_file(path);
                }
            }
        }
        let own = std::process::id();
        let in_use = self.state().unpacked.is_some();
        for folder in ["unpacked", "check"] {
            let folder = self.dir().join(folder);
            if self.trusted(&folder).is_err() {
                continue;
            }
            for (path, name) in entries(&folder) {
                let Ok(pid) = name.parse::<u32>() else {
                    continue;
                };
                let done = if pid == own {
                    !in_use
                } else {
                    !process_alive(pid)
                };
                if done {
                    let _ = fs::remove_dir_all(path);
                }
            }
        }
    }

    /// Nur ein Arpeo lädt zur selben Zeit. `None`, wenn gerade ein anderes lädt.
    fn download_lock(&self) -> Option<File> {
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.dir().join("download.lock"))
            .ok()?;
        file.try_lock().ok()?;
        Some(file)
    }

    /// Lädt das Archiv, ein schon geladenes wird geprüft und wiederverwendet.
    fn load(&self, offer: &releases::Offer, cancel: &AtomicBool) -> Result<PathBuf, UpdateError> {
        let downloads = self.own("downloads")?;
        let mut tries = 0;
        let lock = loop {
            // Auch das Aufräumen hält die Sperre kurz.
            match self.download_lock() {
                Some(lock) => break lock,
                None if tries < LOCK_TRIES => std::thread::sleep(PROGRESS_EVERY),
                None => {
                    return Err(UpdateError::Other(
                        "Ein anderes Arpeo lädt das Update gerade.".to_owned(),
                    ));
                }
            }
            tries += 1;
        };
        let fetcher: &(dyn Fetcher + Send + Sync) = &*self.parts.fetcher;
        let result = releases::download(fetcher, offer, &downloads, cancel);
        drop(lock);
        result.map_err(|e| self.reject(e))
    }

    /// Der entpackte, nach dem Manifest geprüfte Ordner des Angebots.
    fn unpacked(&self, offer: &releases::Offer) -> Result<PathBuf, UpdateError> {
        let into = self.own("unpacked")?.join(std::process::id().to_string());
        let root = into.join(root_name(&offer.manifest.version));
        if self.state().unpacked.as_ref() == Some(&root) && self.trusted(&root).is_ok() {
            return Ok(root);
        }
        // Prüft Größe und Prüfsumme erneut und lädt nach, wenn die Datei weg oder verändert ist.
        let archive = self.load(offer, &AtomicBool::new(false))?;
        match fs::remove_dir_all(&into) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(file_error(&e)),
            _ => {}
        }
        let root = unpack(&archive, &into, &offer.manifest).map_err(|e| self.unpack_failed(e))?;
        self.state().unpacked = Some(root.clone());
        Ok(root)
    }

    fn unpack_failed(&self, error: UnpackError) -> UpdateError {
        match error {
            UnpackError::Verify(e) => self.reject(CheckError::Verify(e)),
            UnpackError::MissingProgram(name) => UpdateError::MissingTool(name.to_owned()),
            UnpackError::Io(e) => file_error(&e),
            other => UpdateError::Other(other.to_string()),
        }
    }

    /// Der Fehler für die Oberfläche. Nach einer falschen Signatur oder Prüfsumme bleibt nichts.
    fn failed(&self, error: CheckError) -> UpdateError {
        match error {
            CheckError::Verify(
                VerifyError::BadSignature | VerifyError::HashMismatch | VerifyError::SizeMismatch,
            ) => {
                self.forget();
                UpdateError::Signature
            }
            CheckError::Verify(VerifyError::ManualInstall { version }) => {
                self.forget();
                UpdateError::ManualInstall(version.to_string())
            }
            CheckError::Fetch(FetchError::Cancelled) => UpdateError::Cancelled,
            CheckError::Fetch(FetchError::Network(_)) => UpdateError::Offline,
            CheckError::Fetch(FetchError::MissingProgram(name)) => {
                UpdateError::MissingTool(name.to_owned())
            }
            CheckError::Fetch(FetchError::RateLimited { reset }) => {
                self.state().limited_until = reset.unwrap_or_else(|| now() + LIMITED_FOR);
                UpdateError::RateLimited
            }
            CheckError::Fetch(FetchError::Io(e)) | CheckError::Io(e) => file_error(&e),
            other => UpdateError::Other(other.to_string()),
        }
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn file_error(error: &io::Error) -> UpdateError {
    // `curl` meldet eine volle Platte nur als Schreibfehler 23.
    if error.kind() == io::ErrorKind::StorageFull || error.to_string().contains("(23)") {
        UpdateError::DiskFull
    } else {
        UpdateError::Other(error.to_string())
    }
}

/// Fehler beim Umschalten im Programmordner.
fn install_error(error: &io::Error) -> UpdateError {
    match error.kind() {
        io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => {
            UpdateError::ReadOnly
        }
        _ => file_error(error),
    }
}

fn entries(dir: &Path) -> Vec<(PathBuf, String)> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|e| Some((e.path(), e.file_name().into_string().ok()?)))
        .collect()
}

fn shown(offer: &releases::Offer) -> Offer {
    Offer {
        version: offer.manifest.version.to_string(),
        size: offer.manifest.size,
        notes: offer.manifest.notes.clone(),
        project_format: offer.manifest.project_format,
    }
}

impl Updater for AppUpdater {
    fn mode(&self) -> Mode {
        self.parts.mode
    }

    fn current_version(&self) -> String {
        self.parts.current.to_string()
    }

    fn project_format(&self) -> u32 {
        crate::project_file::VERSION
    }

    fn remembered(&self) -> Result<Option<Offer>, UpdateError> {
        if self.parts.mode != Mode::Active {
            return Ok(None);
        }
        let Some(stored) = self.stored() else {
            // Nicht verwerfen: die Suche nebenan schreibt vielleicht gerade.
            self.tidy();
            return Ok(None);
        };
        let (signed, signature) = (stored.manifest.into_bytes(), stored.signature);
        let current = self.parts.current.clone();
        match verify_manifest(&signed, &signature, &self.keys(), current) {
            Ok(manifest) => {
                let offer = releases::Offer {
                    manifest,
                    archive_url: stored.url,
                    signed,
                    signature,
                };
                let found = shown(&offer);
                self.state().offer = Some(offer);
                self.tidy();
                Ok(Some(found))
            }
            Err(VerifyError::BadSignature) => {
                self.forget();
                Err(UpdateError::Signature)
            }
            // Inzwischen installiert oder nur noch von Hand: die nächste Suche sagt es.
            Err(_) => {
                self.forget();
                Ok(None)
            }
        }
    }

    fn check(&self) -> Result<Option<Offer>, UpdateError> {
        self.active()?;
        if now() < self.state().limited_until {
            return Err(UpdateError::RateLimited);
        }
        let scratch = self.own("check")?.join(std::process::id().to_string());
        let found = releases::check(
            &*self.parts.fetcher,
            &self.keys(),
            &self.parts.current,
            &scratch,
            &AtomicBool::new(false),
        );
        self.remove_own("check");
        match found {
            Ok(Some(offer)) => {
                // Ohne Merker fehlt nach einem Neustart nur die Marke.
                if let Err(e) = self.store(&offer) {
                    eprintln!("arpeo: Angebot nicht gemerkt: {e}");
                }
                let found = shown(&offer);
                self.state().offer = Some(offer);
                self.tidy();
                Ok(Some(found))
            }
            Ok(None) => {
                self.forget();
                Ok(None)
            }
            Err(e) => Err(self.failed(e)),
        }
    }

    fn download(&self, offer: &Offer, progress: &Progress) -> Result<Staged, UpdateError> {
        self.active()?;
        let known = self.known(&offer.version)?;
        self.state().chosen = Some(known.clone());
        let size = known.manifest.size;
        let dest = self.downloads().join(&known.manifest.file);
        let part = part_path(&dest);
        let length = |path: &Path| fs::metadata(path).map_or(0, |m| m.len());
        progress.set(0, size);
        let path = std::thread::scope(|scope| {
            let job = scope.spawn(|| self.load(&known, progress.cancel_flag()));
            while !job.is_finished() {
                progress.set(length(&part).max(length(&dest)), size);
                std::thread::sleep(PROGRESS_EVERY);
            }
            job.join()
                .unwrap_or_else(|_| Err(UpdateError::Other("Laden abgebrochen.".to_owned())))
        })?;
        progress.set(size, size);
        Ok(Staged {
            version: offer.version.clone(),
            path,
        })
    }

    /// Für den Hintergrund: entpackt, prüft und legt die Version ab, ohne umzuschalten.
    fn install(&self, staged: &Staged) -> Result<(), UpdateError> {
        self.active()?;
        let offer = self.known(&staged.version)?;
        let layout = self.layout()?;
        let version = offer.manifest.version.clone();
        // Ein anderes Arpeo kann inzwischen umgeschaltet haben.
        if layout.current().is_some_and(|current| current >= version) {
            return Ok(());
        }
        let root = self.unpacked(&offer)?;
        let held = install::stage(layout, &root, &version).map_err(|e| install_error(&e))?;
        {
            let mut state = self.state();
            state.staged = Some(held);
            state.unpacked = None;
        }
        self.remove_own("unpacked");
        Ok(())
    }

    /// Schaltet nur um, kopiert nichts: die Oberfläche ruft das direkt vor dem Schließen.
    fn restart(&self, project: Option<&Path>) -> Result<(), UpdateError> {
        self.active()?;
        let chosen = self.state().chosen.clone();
        let offer = chosen
            .ok_or_else(|| UpdateError::Other("Es ist kein Update vorbereitet.".to_owned()))?;
        install::activate(self.layout()?, &offer.manifest.version)
            .map_err(|e| install_error(&e))?;
        self.parts.restart.request(project);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
