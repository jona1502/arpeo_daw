//! "Fehlende Dateien" in der Shell (ADR 0083): Fenster öffnen, im Hintergrund suchen und lesen,
//! und das Gefundene als einen Undo Schritt übernehmen.

use crate::i18n::{WindowsKey, WindowsMsg};
use crate::missing_files::Note;
use std::collections::HashSet;
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui::{PathPromptOptions, Subscription, WeakEntity};

use super::*;
use crate::missing_files::{MissingDialog, MissingEvent, Outcome};
use crate::persist::Moved;
use crate::relink::{FileSearch, NoFileSearch};
use crate::song::import::{Probed, probe_files};

/// Was die Shell über fehlende Dateien hält.
pub(super) struct RelinkHost {
    search: Arc<dyn FileSearch>,
    /// Pfade, die beim Öffnen fehlten. Was das Projekt davon noch nutzt, fehlt weiter.
    missing: HashSet<PathBuf>,
    /// Ein Befehl will das Fenster öffnen, geöffnet wird beim nächsten Zeichnen.
    pub(super) requested: bool,
    pub(super) dialog: Option<(Entity<MissingDialog>, Subscription)>,
    /// Bricht die laufende Suche ab.
    cancel: Arc<AtomicBool>,
}

impl Default for RelinkHost {
    fn default() -> Self {
        Self {
            search: Arc::new(NoFileSearch),
            missing: HashSet::new(),
            requested: false,
            dialog: None,
            cancel: Arc::default(),
        }
    }
}

impl Shell {
    /// Setzt die Dateisuche (siehe [`FileSearch`]).
    pub fn set_file_search(&mut self, search: Arc<dyn FileSearch>) {
        self.relink.search = search;
    }

    pub(super) fn set_missing(&mut self, paths: &[PathBuf]) {
        self.relink.missing = paths.iter().cloned().collect();
    }

    /// Ein anderes Projekt: Liste und Fenster gehören zum alten.
    pub(super) fn forget_missing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.relink.missing.clear();
        self.relink.requested = false;
        self.close_missing_dialog(window, cx);
    }

    /// Beim Speichern bekommen auch fehlende Dateien des Projekt Ordners neue Pfade.
    pub(super) fn relocate_missing(&mut self, moved: &[Moved]) {
        for m in moved {
            if self.relink.missing.remove(&m.from) {
                self.relink.missing.insert(m.to.clone());
            }
        }
    }

    /// Menü "Fehlende Dateien …".
    pub(super) fn request_missing_files(&mut self, cx: &mut Context<Self>) {
        let page = self.song_page.read(cx);
        if page.missing_files(&self.relink.missing).is_empty() {
            self.say(WindowsKey::NoFilesMissing.t(), cx);
            return;
        }
        self.relink.requested = true;
        cx.notify();
    }

    /// Das offene Fenster.
    pub(super) fn missing_dialog(&self) -> Option<Entity<MissingDialog>> {
        self.relink.dialog.as_ref().map(|(d, _)| d.clone())
    }

    pub(super) fn open_missing_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.relink.dialog.is_some() {
            return;
        }
        let files = self.song_page.read(cx).missing_files(&self.relink.missing);
        if files.is_empty() {
            return;
        }
        let theme = self.theme;
        let dialog = cx.new(|cx| MissingDialog::new(files, theme, cx));
        let sub = cx.subscribe_in(
            &dialog,
            window,
            |shell, _, event: &MissingEvent, window, cx| match event {
                MissingEvent::ChooseFile(row) => shell.ask_file(*row, cx),
                MissingEvent::PickCandidate(row, path) => {
                    shell.relink_choose(*row, path.clone(), cx)
                }
                MissingEvent::ChooseFolder => shell.ask_folder(cx),
                MissingEvent::CancelSearch => shell.cancel_search(cx),
                MissingEvent::Apply => shell.apply_relink(window, cx),
                MissingEvent::Close => shell.close_missing_dialog(window, cx),
            },
        );
        self.remember_focus(window, cx);
        let focus = dialog.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        self.relink.dialog = Some((dialog, sub));
        cx.notify();
    }

    fn close_missing_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.relink.cancel.store(true, Ordering::Relaxed);
        if self.relink.dialog.take().is_some() {
            self.restore_focus(window, cx);
            cx.notify();
        }
    }

    fn ask_file(&mut self, row: usize, cx: &mut Context<Self>) {
        let dialog = self.missing_dialog().map(|d| d.downgrade());
        ask_path(true, cx, move |shell, path, cx| {
            if shell.is_current(dialog.as_ref()) {
                shell.relink_choose(row, path, cx);
            }
        });
    }

    fn ask_folder(&mut self, cx: &mut Context<Self>) {
        let dialog = self.missing_dialog().map(|d| d.downgrade());
        ask_path(false, cx, move |shell, path, cx| {
            if shell.is_current(dialog.as_ref()) {
                shell.relink_search_in(path, cx);
            }
        });
    }

    /// Ob `dialog` noch das offene Fenster ist.
    fn is_current(&self, dialog: Option<&WeakEntity<MissingDialog>>) -> bool {
        let open = self.relink.dialog.as_ref().map(|(d, _)| d.entity_id());
        open.is_some() && open == dialog.map(|d| d.entity_id())
    }

    /// Die Datei `path` für die Zeile `row`, die übrigen werden relativ dazu gesucht.
    pub(super) fn relink_choose(&mut self, row: usize, path: PathBuf, cx: &mut Context<Self>) {
        let Some(dialog) = self.missing_dialog() else {
            return;
        };
        let Some((old, others)) = dialog.read(cx).choice(row) else {
            return;
        };
        let search = self.relink.search.clone();
        let probe = self.song_page.read(cx).audio_probe();
        let reading = cx.background_spawn(async move {
            let mut found = vec![(row, vec![path.clone()])];
            for (other, other_old) in others {
                let hits: Vec<PathBuf> = crate::relink::sibling_candidates(&old, &path, &other_old)
                    .into_iter()
                    .filter(|p| search.is_file(p))
                    .collect();
                // Die erste Stelle zählt, sie ist die genaueste.
                if let Some(hit) = hits.into_iter().next() {
                    found.push((other, vec![hit]));
                }
            }
            read(probe.as_ref(), found)
        });
        let dialog = dialog.downgrade();
        cx.spawn(async move |_, cx| {
            let outcomes = reading.await;
            dialog
                .update(cx, |d, cx| d.take_outcomes(outcomes, cx))
                .ok();
        })
        .detach();
    }

    /// Sucht alle offenen Dateien unter `root` nach ihrem Namen.
    pub(super) fn relink_search_in(&mut self, root: PathBuf, cx: &mut Context<Self>) {
        let Some(dialog) = self.missing_dialog() else {
            return;
        };
        let wanted = dialog.read(cx).open_rows();
        self.relink.cancel.store(true, Ordering::Relaxed);
        let cancel = Arc::new(AtomicBool::new(false));
        self.relink.cancel = cancel.clone();
        dialog.update(cx, |d, cx| d.set_searching(true, cx));
        let search = self.relink.search.clone();
        let probe = self.song_page.read(cx).audio_probe();
        let reading = cx.background_spawn(async move {
            let names: Vec<OsString> = wanted
                .iter()
                .filter_map(|(_, p)| p.file_name().map(OsString::from))
                .collect();
            let result = search.search(&root, &names, &cancel);
            let found = wanted
                .iter()
                .filter_map(|(row, old)| {
                    let hits = result.of(old.file_name()?);
                    (!hits.is_empty()).then(|| (*row, hits.to_vec()))
                })
                .collect();
            let outcomes = read(probe.as_ref(), found);
            (outcomes, result.truncated, cancel)
        });
        let dialog = dialog.downgrade();
        cx.spawn(async move |_, cx| {
            let (outcomes, truncated, cancel) = reading.await;
            // Eine abgebrochene oder überholte Suche ändert nichts.
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            dialog
                .update(cx, |d, cx| {
                    d.set_searching(false, cx);
                    d.take_search(outcomes, truncated, cx);
                })
                .ok();
        })
        .detach();
    }

    fn cancel_search(&mut self, cx: &mut Context<Self>) {
        self.relink.cancel.store(true, Ordering::Relaxed);
        if let Some(dialog) = self.missing_dialog() {
            dialog.update(cx, |d, cx| d.set_searching(false, cx));
        }
    }

    /// Übernimmt das Gefundene als einen Undo Schritt und schließt das Fenster.
    fn apply_relink(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = self.missing_dialog() else {
            return;
        };
        if self.capturing || self.is_file_command_running() {
            dialog.update(cx, |d, cx| d.set_note(Note::Busy, cx));
            return;
        }
        let found = dialog.read(cx).chosen();
        let count = found.len();
        self.close_missing_dialog(window, cx);
        let edit = self.song_page.update(cx, |page, cx| page.relink(found, cx));
        if let Some(edit) = edit {
            self.state.record(edit);
            self.say(WindowsMsg::Relinked { count }.text(), cx);
        }
    }
}

/// Liest die Fundorte: ein einzelner wird geprüft, mehrere gehen zur Wahl zurück.
fn read(
    probe: &dyn crate::song::import::AudioProbe,
    found: Vec<(usize, Vec<PathBuf>)>,
) -> Vec<(usize, Outcome)> {
    found
        .into_iter()
        .map(|(row, mut hits)| {
            if hits.len() > 1 {
                return (row, Outcome::Several(hits));
            }
            let outcome = match probe_files(probe, &hits).pop() {
                Some(Probed { path, result }) => Outcome::One(path, result),
                None => Outcome::Several(std::mem::take(&mut hits)),
            };
            (row, outcome)
        })
        .collect()
}

/// Fragt nach einer Datei oder einem Ordner und gibt die Wahl an `then`.
fn ask_path(
    files: bool,
    cx: &mut Context<Shell>,
    then: impl FnOnce(&mut Shell, PathBuf, &mut Context<Shell>) + 'static,
) {
    let paths = cx.prompt_for_paths(PathPromptOptions {
        files,
        directories: !files,
        multiple: false,
        prompt: Some(
            if files {
                WindowsKey::Use.t()
            } else {
                WindowsKey::Browse.t()
            }
            .into(),
        ),
    });
    cx.spawn(async move |this, cx| {
        let Ok(Ok(Some(paths))) = paths.await else {
            return;
        };
        if let Some(path) = paths.into_iter().next() {
            this.update(cx, |shell, cx| then(shell, path, cx)).ok();
        }
    })
    .detach();
}
