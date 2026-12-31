//! Der Updater der app hinter dem Port der Oberfläche (ADR 0100).
//!
//! Alles Eigene liegt unter `$XDG_CACHE_HOME/arpeo/update`: das gemerkte Angebot samt Signatur
//! (`offer/`), geladene Archive (`downloads/`) und je Prozess ein Ordner zum Entpacken
//! (`unpacked/<pid>`). Aufgeräumt wird nur dort, und nur, was diese Datei selbst anlegt.
//!
//! Adresse, Schlüssel und `curl` stehen fest, nichts davon kommt aus der Umgebung oder einer
//! Datei.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rustdaw_plugins::private_fs::{create_private_dir_all, write_atomic};
use rustdaw_ui::update::{Mode, Offer, Progress, Staged, UpdateError, Updater};

use super::fetch::{Curl, FetchError, Fetcher, part_path};
use super::install::{self, InstallKind, Layout};
use super::manifest::{MAX_MANIFEST, Version, root_name};
use super::relaunch::Restart;
use super::releases::{self, CheckError};
use super::unpack::{UnpackError, unpack};
use super::verify::{MAX_SIGNATURE, VerifyError, verify_manifest};
use super::{enabled, public_keys};
use crate::running::process_alive;

const MANIFEST: &str = "manifest.json";
const SIGNATURE: &str = "manifest.minisig";
const ADDRESS: &str = "url";
const MAX_ADDRESS: u64 = 4096;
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

/// `$XDG_CACHE_HOME/arpeo/update`, sonst `~/.cache/arpeo/update`.
fn cache_dir() -> Option<PathBuf> {
    let absolute =
        |value: Option<std::ffi::OsString>| value.map(PathBuf::from).filter(|p| p.is_absolute());
    let base = absolute(std::env::var_os("XDG_CACHE_HOME"))
        .or_else(|| absolute(std::env::var_os("HOME")).map(|home| home.join(".cache")))?;
    Some(base.join("arpeo/update"))
}

/// Woraus der Updater besteht. Von außen nur über [`AppUpdater::new`].
struct Parts {
    mode: Mode,
    layout: Option<Layout>,
    dir: PathBuf,
    keys: Vec<String>,
    current: Version,
    fetcher: Box<dyn Fetcher + Send + Sync>,
    restart: Restart,
}

#[derive(Default)]
struct State {
    /// Das geprüfte Angebot.
    offer: Option<releases::Offer>,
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
        let dir = cache_dir();
        let mode = match dir {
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
            dir: dir.unwrap_or_default(),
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

    fn offer_dir(&self) -> PathBuf {
        self.parts.dir.join("offer")
    }

    fn downloads(&self) -> PathBuf {
        self.parts.dir.join("downloads")
    }

    fn own_unpack_dir(&self) -> PathBuf {
        let pid = std::process::id().to_string();
        self.parts.dir.join("unpacked").join(pid)
    }

    /// Das bekannte Angebot zur Version `version`.
    fn known(&self, version: &str) -> Result<releases::Offer, UpdateError> {
        self.state()
            .offer
            .clone()
            .filter(|o| o.manifest.version.to_string() == version)
            .ok_or_else(|| {
                UpdateError::Other("Das Angebot ist veraltet, bitte noch einmal suchen.".to_owned())
            })
    }

    /// Merkt sich das Angebot für den nächsten Start, mit allem, was es erneut prüfen lässt.
    fn store(&self, offer: &releases::Offer) -> io::Result<()> {
        let dir = self.offer_dir();
        create_private_dir_all(&dir)?;
        write_atomic(&dir.join(MANIFEST), &offer.signed)?;
        write_atomic(&dir.join(SIGNATURE), offer.signature.as_bytes())?;
        write_atomic(&dir.join(ADDRESS), offer.archive_url.as_bytes())
    }

    /// Manifest, Signatur und Adresse vom letzten Mal, ungeprüft.
    fn stored(&self) -> Option<(Vec<u8>, String, String)> {
        let dir = self.offer_dir();
        let read = |name: &str, max: u64| {
            let mut bytes = Vec::new();
            let file = File::open(dir.join(name)).ok()?;
            file.take(max + 1).read_to_end(&mut bytes).ok()?;
            (bytes.len() as u64 <= max).then_some(bytes)
        };
        let manifest = read(MANIFEST, MAX_MANIFEST)?;
        let signature = String::from_utf8(read(SIGNATURE, MAX_SIGNATURE)?).ok()?;
        let address = String::from_utf8(read(ADDRESS, MAX_ADDRESS)?).ok()?;
        Some((manifest, signature, address))
    }

    /// Angebot und Downloads verwerfen.
    fn forget(&self) {
        for name in [MANIFEST, SIGNATURE, ADDRESS] {
            let _ = fs::remove_file(self.offer_dir().join(name));
        }
        {
            let mut state = self.state();
            state.offer = None;
            state.unpacked = None;
        }
        self.tidy(None);
    }

    /// Räumt Downloads anderer Versionen und Ordner beendeter Prozesse weg.
    fn tidy(&self, keep: Option<&str>) {
        let downloads = self.downloads();
        // Lädt gerade jemand, bleibt alles liegen.
        if is_real_dir(&downloads)
            && let Some(_lock) = self.download_lock()
        {
            for (path, name) in entries(&downloads) {
                let ours = name.starts_with("arpeo-") && name.contains(".tar.zst");
                let kept = keep.is_some_and(|k| {
                    name.strip_prefix(k)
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
            let folder = self.parts.dir.join(folder);
            if !is_real_dir(&folder) {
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
            .open(self.parts.dir.join("download.lock"))
            .ok()?;
        file.try_lock().ok()?;
        Some(file)
    }

    /// Lädt das Archiv, ein schon geladenes wird geprüft und wiederverwendet.
    fn load(&self, offer: &releases::Offer, cancel: &AtomicBool) -> Result<PathBuf, UpdateError> {
        create_private_dir_all(&self.parts.dir).map_err(|e| file_error(&e))?;
        let downloads = self.downloads();
        let lock = self.download_lock().ok_or_else(|| {
            UpdateError::Other("Ein anderes Arpeo lädt das Update gerade.".to_owned())
        })?;
        let fetcher: &(dyn Fetcher + Send + Sync) = &*self.parts.fetcher;
        let result = releases::download(fetcher, offer, &downloads, cancel);
        drop(lock);
        result.map_err(|e| self.failed(e))
    }

    /// Der entpackte, nach dem Manifest geprüfte Ordner des Angebots.
    fn unpacked(&self, offer: &releases::Offer) -> Result<PathBuf, UpdateError> {
        let into = self.own_unpack_dir();
        let root = into.join(root_name(&offer.manifest.version));
        if self.state().unpacked.as_ref() == Some(&root) && root.is_dir() {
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
            UnpackError::Verify(e) => self.failed(CheckError::Verify(e)),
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

/// Ein echter Ordner, kein Link anderswohin.
fn is_real_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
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
        let Some((signed, signature, archive_url)) = self.stored() else {
            self.tidy(None);
            return Ok(None);
        };
        let current = self.parts.current.clone();
        match verify_manifest(&signed, &signature, &self.keys(), current) {
            Ok(manifest) => {
                let offer = releases::Offer {
                    manifest,
                    archive_url,
                    signed,
                    signature,
                };
                let found = shown(&offer);
                self.tidy(Some(&offer.manifest.file));
                self.state().offer = Some(offer);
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
        let own = std::process::id().to_string();
        let scratch = self.parts.dir.join("check").join(own);
        let found = releases::check(
            &*self.parts.fetcher,
            &self.keys(),
            &self.parts.current,
            &scratch,
            &AtomicBool::new(false),
        );
        let _ = fs::remove_dir_all(&scratch);
        match found {
            Ok(Some(offer)) => {
                // Ohne Merker fehlt nach einem Neustart nur die Marke.
                if let Err(e) = self.store(&offer) {
                    eprintln!("arpeo: Angebot nicht gemerkt: {e}");
                }
                let found = shown(&offer);
                self.tidy(Some(&offer.manifest.file));
                self.state().offer = Some(offer);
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

    /// Entpackt und prüft nur. Umgeschaltet wird erst in [`Updater::restart`], wenn das
    /// Schließen feststeht.
    fn install(&self, staged: &Staged) -> Result<(), UpdateError> {
        self.active()?;
        let offer = self.known(&staged.version)?;
        self.unpacked(&offer).map(|_| ())
    }

    fn restart(&self, project: Option<&Path>) -> Result<(), UpdateError> {
        self.active()?;
        let gone = || UpdateError::Other("Es ist kein Update vorbereitet.".to_owned());
        let layout = self.parts.layout.as_ref().ok_or_else(gone)?;
        let offer = self.state().offer.clone().ok_or_else(gone)?;
        let version = offer.manifest.version.clone();
        // Ein anderes Arpeo kann inzwischen umgeschaltet haben.
        if layout.current().is_none_or(|current| current < version) {
            let root = self.unpacked(&offer)?;
            install::upgrade(layout, &root, &version).map_err(|e| install_error(&e))?;
        }
        self.parts.restart.request(project);
        self.state().unpacked = None;
        let _ = fs::remove_dir_all(self.own_unpack_dir());
        Ok(())
    }
}

#[cfg(test)]
mod tests;
