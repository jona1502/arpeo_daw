//! Die Attrappe des Updaters für Tests.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use super::{Mode, Offer, Progress, Staged, UpdateError, Updater};

/// Ein Angebot zur Version `version`.
pub fn offer(version: &str) -> Offer {
    Offer {
        version: version.to_owned(),
        size: 42_000_000,
        notes: "Neu:\n- Updates".to_owned(),
        project_format: 4,
    }
}

/// Antwortet, was der Test vorgibt, und merkt sich die Aufrufe.
pub struct MockUpdater {
    pub mode: Mode,
    pub check: Mutex<Result<Option<Offer>, UpdateError>>,
    pub remembered: Mutex<Result<Option<Offer>, UpdateError>>,
    pub download_error: Mutex<Option<UpdateError>>,
    pub install_error: Mutex<Option<UpdateError>>,
    pub restart_error: Mutex<Option<UpdateError>>,
    pub calls: Mutex<Vec<String>>,
}

impl Default for MockUpdater {
    fn default() -> Self {
        Self {
            mode: Mode::Active,
            check: Mutex::new(Ok(None)),
            remembered: Mutex::new(Ok(None)),
            download_error: Mutex::default(),
            install_error: Mutex::default(),
            restart_error: Mutex::default(),
            calls: Mutex::default(),
        }
    }
}

impl MockUpdater {
    /// Bietet `version` an.
    pub fn offering(version: &str) -> Self {
        Self {
            check: Mutex::new(Ok(Some(offer(version)))),
            ..Self::default()
        }
    }

    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }

    fn note(&self, call: impl Into<String>) {
        self.calls.lock().unwrap().push(call.into());
    }
}

impl Updater for MockUpdater {
    fn mode(&self) -> Mode {
        self.mode
    }
    fn current_version(&self) -> String {
        "0.1.2".to_owned()
    }
    fn project_format(&self) -> u32 {
        4
    }
    // Nicht in `calls`: das ist keine Anfrage.
    fn remembered(&self) -> Result<Option<Offer>, UpdateError> {
        self.remembered.lock().unwrap().clone()
    }
    fn check(&self) -> Result<Option<Offer>, UpdateError> {
        self.note("check");
        self.check.lock().unwrap().clone()
    }
    fn download(&self, offer: &Offer, progress: &Progress) -> Result<Staged, UpdateError> {
        self.note("download");
        if let Some(error) = self.download_error.lock().unwrap().clone() {
            return Err(error);
        }
        progress.set(offer.size, offer.size);
        Ok(Staged {
            version: offer.version.clone(),
            path: PathBuf::from("/staging"),
        })
    }
    fn install(&self, _: &Staged) -> Result<(), UpdateError> {
        self.note("install");
        self.install_error
            .lock()
            .unwrap()
            .clone()
            .map_or(Ok(()), Err)
    }
    fn restart(&self, project: Option<&Path>) -> Result<(), UpdateError> {
        self.note(format!(
            "restart {}",
            project.map_or_else(String::new, |p| p.display().to_string())
        ));
        self.restart_error
            .lock()
            .unwrap()
            .clone()
            .map_or(Ok(()), Err)
    }
}
