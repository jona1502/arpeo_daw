//! Hängt die gerechneten Fassungen an den Plan: ein Clip mit Rückwärts oder Tonhöhe bekommt
//! eine eigene Quelle, die auf die Fassung zeigt, und danach keine der beiden Angaben mehr. Der
//! Plan Bauer und die Engine sehen einen gewöhnlichen Clip.
//!
//! * [`materialize`] für Offline Render: rechnet Fehlendes sofort.
//! * [`LiveVariants`] für die Wiedergabe: rechnet im Hintergrund, bis dahin spielt der Clip wie
//!   bisher.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};

use rustdaw_model::{AssetId, Clip, ClipContent, ClipId, Project, TrackId};
use rustdaw_ui::song::pitch::{FileLength, Variant, mirrored};
use rustdaw_ui::song::publish::AssetSource;

use super::{ensure, path_in};
use crate::stretch_file;

/// Die Kennungen der Fassungen zählen von oben herab, die echten von unten herauf.
#[derive(Debug, Default)]
struct Ids(HashMap<(AssetId, Variant), AssetId>);

impl Ids {
    fn of(&mut self, asset: AssetId, variant: Variant) -> AssetId {
        let next = AssetId(u32::MAX - self.0.len() as u32);
        *self.0.entry((asset, variant)).or_insert(next)
    }
}

/// Die Quelle und Fassung eines Audio Clips.
fn wanted(clip: &Clip) -> Option<(AssetId, Option<Variant>)> {
    match clip.content {
        ClipContent::Audio { asset, .. } => Some((asset, Variant::of(&clip.content))),
        ClipContent::Midi { .. } => None,
    }
}

/// Macht aus `clip` einen gewöhnlichen Clip, der `source` spielt.
fn point_at(clip: &mut Clip, source: AssetId) {
    if let ClipContent::Audio {
        asset,
        reversed,
        transpose_cents,
        ..
    } = &mut clip.content
    {
        *asset = source;
        *reversed = false;
        *transpose_cents = 0;
    }
}

/// Dauer und Ticks der Datei wie die Quelle, nur Kennung und Pfad der Fassung.
fn copy_of(source: &AssetSource, id: AssetId, path: PathBuf) -> AssetSource {
    AssetSource {
        id,
        path,
        ..source.clone()
    }
}

/// `dir` oder der Ordner des laufenden Projekts.
fn target(dir: Option<&Path>) -> Result<PathBuf, String> {
    dir.map(Path::to_path_buf)
        .or_else(stretch_file::default_dir)
        .ok_or_else(|| "kein Ordner für gerechnete Dateien".to_owned())
}

/// Rechnet alle Fassungen der Clips auf den Spuren, für die `track` wahr ist, und gibt Projekt
/// und Quellen zurück, wie der Plan sie spielt. Ohne solche Clips bleibt beides, wie es ist.
///
/// # Errors
///
/// Wenn eine Fassung nicht entsteht, oder mit "Abgebrochen", sobald `cancelled` wahr ist.
pub fn materialize(
    project: &Arc<Project>,
    assets: &[AssetSource],
    dir: Option<&Path>,
    rate: u32,
    track: impl Fn(TrackId) -> bool,
    cancelled: &dyn Fn() -> bool,
) -> Result<(Arc<Project>, Vec<AssetSource>), String> {
    let mut out = assets.to_vec();
    let mut changed: Option<Project> = None;
    let mut ids = Ids::default();
    for (t, source_track) in project.tracks.iter().enumerate() {
        if !track(source_track.id) {
            continue;
        }
        for (c, clip) in source_track.clips.iter().enumerate() {
            let Some((asset, Some(variant))) = wanted(clip) else {
                continue;
            };
            // Ohne Datei bleibt der Clip still, wie ohne Fassung.
            let Some(source) = assets.iter().find(|a| a.id == asset) else {
                continue;
            };
            if !source.path.is_file() {
                continue;
            }
            let id = ids.of(asset, variant);
            if !out.iter().any(|a| a.id == id) {
                if cancelled() {
                    return Err("Abgebrochen".to_owned());
                }
                let path = ensure(&target(dir)?, &source.path, variant, rate)
                    .map_err(|e| format!("Clip „{}“ lässt sich nicht berechnen: {e}", clip.name))?;
                out.push(copy_of(source, id, path));
            }
            let sub = changed.get_or_insert_with(|| Project::clone(project));
            if let Some(clip) = sub.tracks.get_mut(t).and_then(|t| t.clips.get_mut(c)) {
                point_at(clip, id);
            }
        }
    }
    out.sort_by_key(|a| a.id);
    Ok((changed.map_or_else(|| Arc::clone(project), Arc::new), out))
}

/// Quelle, Fassung und Rate.
type Key = (PathBuf, Variant, u32);
type Finished = (Key, Result<PathBuf, String>);

/// Aufträge an den rechnenden Thread und was er fertig hat.
type Worker = (Sender<(Key, PathBuf)>, Receiver<Finished>);

/// Die Fassungen der laufenden Wiedergabe, besessen vom Thread des Songs.
#[derive(Debug, Default)]
pub struct LiveVariants {
    /// Fester Ordner, `None` folgt dem laufenden Projekt.
    dir: Option<PathBuf>,
    ids: Ids,
    ready: HashMap<Key, PathBuf>,
    pending: HashSet<Key>,
    failed: HashSet<Key>,
    worker: Option<Worker>,
    /// Was jeder Clip zuletzt gespielt hat: Datei und Fassung. Die Datei, weil sich Kennungen
    /// nach einem Wechsel des Projekts wiederholen.
    last: HashMap<ClipId, (PathBuf, Variant)>,
    /// Die Quellen der fertigen Fassungen aus dem letzten [`LiveVariants::sources`].
    current: Vec<AssetSource>,
}

impl LiveVariants {
    /// Legt alle Fassungen nach `dir`, für Tests.
    pub fn use_dir(&mut self, dir: PathBuf) {
        self.dir = Some(dir);
    }

    /// Ob noch gerechnet wird.
    pub fn busy(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Bestellt, was den Clips von `project` fehlt, und gibt die fertigen Fassungen zurück, die
    /// der Lader halten soll: die gewünschten und die zuletzt gespielten.
    pub fn sources(
        &mut self,
        project: &Project,
        assets: &[AssetSource],
        rate: u32,
    ) -> &[AssetSource] {
        self.current.clear();
        let mut needed = Vec::new();
        for clip in project.tracks.iter().flat_map(|t| &t.clips) {
            let Some((asset, variant)) = wanted(clip) else {
                continue;
            };
            let Some(source) = assets.iter().find(|a| a.id == asset) else {
                continue;
            };
            let last = self.last_of(clip.id, &source.path);
            for variant in variant.into_iter().chain(last) {
                let id = self.ids.of(asset, variant);
                if self.current.iter().any(|a| a.id == id) {
                    continue;
                }
                if let Some(path) = self.path_of(&source.path, variant, rate) {
                    needed.push(path.clone());
                    self.current.push(copy_of(source, id, path));
                }
            }
        }
        super::tidy(needed);
        &self.current
    }

    /// Die zuletzt gespielte Fassung des Clips, wenn er noch dieselbe Datei hat.
    fn last_of(&self, clip: ClipId, source: &Path) -> Option<Variant> {
        let (path, variant) = self.last.get(&clip)?;
        (path == source).then_some(*variant)
    }

    /// Die fertige Fassung, sonst `None` und ein Auftrag.
    fn path_of(&mut self, source: &Path, variant: Variant, rate: u32) -> Option<PathBuf> {
        let key = (source.to_path_buf(), variant, rate);
        if let Some(path) = self.ready.get(&key) {
            if path.is_file() {
                return Some(path.clone());
            }
            self.ready.remove(&key);
        }
        if self.pending.contains(&key) || self.failed.contains(&key) {
            return None;
        }
        let dir = target(self.dir.as_deref()).ok()?;
        // Schon früher gerechnet, etwa vor dem Öffnen des Projekts.
        if let Ok(path) = path_in(&dir, source, variant, rate)
            && path.is_file()
        {
            self.ready.insert(key, path.clone());
            return Some(path);
        }
        let worker = match &self.worker {
            Some(worker) => worker,
            None => self.worker.insert(spawn()?),
        };
        if worker.0.send((key.clone(), dir)).is_ok() {
            self.pending.insert(key);
        }
        None
    }

    /// Holt fertige Aufträge ab. `true`, wenn eine Fassung dazu gekommen ist.
    pub fn poll(&mut self) -> bool {
        let Some((_, done)) = &self.worker else {
            return false;
        };
        let mut new = false;
        while let Ok((key, result)) = done.try_recv() {
            self.pending.remove(&key);
            match result {
                Ok(path) => {
                    self.ready.insert(key, path);
                    new = true;
                }
                Err(e) => {
                    eprintln!("arpeo: {} nicht berechnet: {e}", key.0.display());
                    self.failed.insert(key);
                }
            }
        }
        new
    }

    /// Das Projekt und die zusätzlichen Quellen, wie der Plan sie jetzt spielt. `loaded` sagt,
    /// ob eine Quelle beim Lader bereit ist. Fehlt die gewünschte Fassung noch, spielt der Clip
    /// die zuletzt gespielte, sonst seine Datei, in beiden Fällen an derselben Stelle wie vorher.
    pub fn resolve<'a>(
        &mut self,
        project: &'a Project,
        assets: &[AssetSource],
        loaded: impl Fn(AssetId) -> bool,
    ) -> (Cow<'a, Project>, &[AssetSource]) {
        let mut out = Cow::Borrowed(project);
        for (t, track) in project.tracks.iter().enumerate() {
            for (c, clip) in track.clips.iter().enumerate() {
                let Some((asset, variant)) = wanted(clip) else {
                    continue;
                };
                if variant.is_none() {
                    self.last.remove(&clip.id);
                    continue;
                }
                let Some(source) = assets.iter().find(|a| a.id == asset) else {
                    continue;
                };
                let last = self.last_of(clip.id, &source.path);
                let mut ready = |v: Variant| {
                    let id = self.ids.of(asset, v);
                    (self.current.iter().any(|a| a.id == id) && loaded(id)).then_some(id)
                };
                // Die gewünschte Fassung, sonst die von eben, sonst die Datei selbst.
                let found = variant
                    .into_iter()
                    .chain(last)
                    .find_map(|v| ready(v).map(|id| (v, id)));
                let (play, id) = match found {
                    Some((v, id)) => (Some(v), Some(id)),
                    None => (None, None),
                };
                let mut clip_out = clip.clone();
                // Rückwärts erst umgeschaltet, die Fassung fehlt noch: zurückrechnen.
                if variant.is_some_and(|v| v.reversed) != play.is_some_and(|v| v.reversed) {
                    let file = FileLength::new(
                        source.nominal_ticks,
                        source.duration_seconds,
                        &project.tempo_map,
                    );
                    clip_out = mirrored(&clip_out, file, &project.tempo_map);
                }
                point_at(&mut clip_out, id.unwrap_or(asset));
                if let Some(play) = play {
                    self.last.insert(clip.id, (source.path.clone(), play));
                }
                if let Some(slot) = out
                    .to_mut()
                    .tracks
                    .get_mut(t)
                    .and_then(|t| t.clips.get_mut(c))
                {
                    *slot = clip_out;
                }
            }
        }
        (out, &self.current)
    }
}

/// Ein Thread, der nacheinander rechnet. Er endet mit seinem Auftraggeber.
fn spawn() -> Option<Worker> {
    let (jobs, inbox) = mpsc::channel::<(Key, PathBuf)>();
    let (outbox, done) = mpsc::channel();
    std::thread::Builder::new()
        .name("arpeo-variants".to_owned())
        .spawn(move || {
            while let Ok((key, dir)) = inbox.recv() {
                let result = ensure(&dir, &key.0, key.1, key.2);
                if outbox.send((key, result)).is_err() {
                    break;
                }
            }
        })
        .ok()?;
    Some((jobs, done))
}
