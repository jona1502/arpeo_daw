//! Hängt die gerechneten Fassungen an den Plan: ein Clip mit Rückwärts, Tonhöhe oder Warp
//! Markern bekommt eine eigene Quelle, die auf die Fassung zeigt, und danach keine dieser Angaben
//! mehr. Der Plan Bauer und die Engine sehen einen gewöhnlichen Clip.
//!
//! * [`materialize`] für Offline Render: rechnet Fehlendes sofort.
//! * [`LiveVariants`] für die Wiedergabe: rechnet im Hintergrund, bis dahin spielt der Clip wie
//!   bisher.

use crate::i18n::CoreMsg;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};

use rustdaw_model::{AssetId, Clip, ClipContent, ClipId, Project, TempoMap, Tick, TrackId};
use rustdaw_ui::song::pitch::{FileLength, Variant, mirrored};
use rustdaw_ui::song::publish::AssetSource;
use rustdaw_ui::song::warp_curve::{markers_of, source_of};

use super::{ensure, path_in};
use crate::stretch_file;

/// Die Kennungen der Fassungen zählen von oben herab, die echten von unten herauf.
#[derive(Debug, Default)]
struct Ids(HashMap<(AssetId, Variant), AssetId>);

impl Ids {
    fn of(&mut self, asset: AssetId, variant: &Variant) -> AssetId {
        let next = AssetId(u32::MAX - self.0.len() as u32);
        *self.0.entry((asset, variant.clone())).or_insert(next)
    }
}

/// Die Quelle eines Audio Clips.
fn asset_of(clip: &Clip) -> Option<AssetId> {
    match clip.content {
        ClipContent::Audio { asset, .. } => Some(asset),
        ClipContent::Midi { .. } => None,
    }
}

fn file_of(source: &AssetSource, map: &TempoMap) -> FileLength {
    FileLength::new(source.nominal_ticks, source.duration_seconds, map)
}

/// Der `offset`, mit dem `clip` (in der Laufrichtung der Fassung) die Fassung `play` spielt,
/// ohne Fassung die Datei selbst.
fn offset_in(clip: &Clip, source: &AssetSource, map: &TempoMap, play: Option<&Variant>) -> Tick {
    let file = file_of(source, map);
    if let Some(curve) = play.and_then(|v| v.warp.as_ref()) {
        return curve.offset_for(source_of(clip, file, map, 0.0));
    }
    if markers_of(clip).is_none() || file.seconds <= 0.0 {
        return clip.offset;
    }
    // Die Fassung fehlt noch: ungedehnt ab der richtigen Stelle der Datei. `as` sättigt.
    let start = source_of(clip, file, map, 0.0).max(0.0);
    Tick((start / file.seconds * file.ticks.0 as f64).round() as u64)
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
    if let ClipContent::Audio { markers, .. } = &mut clip.content {
        markers.clear();
    }
}

/// Dauer und Ticks der Datei wie die Quelle, nur Kennung und Pfad der Fassung.
fn copy_of(source: &AssetSource, id: AssetId, variant: &Variant, path: PathBuf) -> AssetSource {
    let mut copy = AssetSource {
        id,
        path,
        ..source.clone()
    };
    if let Some(curve) = &variant.warp {
        copy.duration_seconds = curve.duration_seconds();
        copy.nominal_ticks = curve.ticks();
    }
    copy
}

/// `dir` oder der Ordner des laufenden Projekts.
fn target(dir: Option<&Path>) -> Result<PathBuf, String> {
    dir.map(Path::to_path_buf)
        .or_else(stretch_file::default_dir)
        .ok_or_else(|| CoreMsg::NoComputedFolder.text())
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
            let Some(asset) = asset_of(clip) else {
                continue;
            };
            // Ohne Datei bleibt der Clip still, wie ohne Fassung.
            let Some(source) = assets.iter().find(|a| a.id == asset) else {
                continue;
            };
            let map = &project.tempo_map;
            let Some(variant) = Variant::for_clip(clip, file_of(source, map), map) else {
                continue;
            };
            if !source.path.is_file() {
                continue;
            }
            let id = ids.of(asset, &variant);
            if !out.iter().any(|a| a.id == id) {
                if cancelled() {
                    return Err(CoreMsg::Cancelled.text());
                }
                let path =
                    ensure(&target(dir)?, &source.path, variant.clone(), rate).map_err(|e| {
                        CoreMsg::ClipNotComputed {
                            name: &clip.name,
                            why: &e,
                        }
                        .text()
                    })?;
                out.push(copy_of(source, id, &variant, path));
            }
            let sub = changed.get_or_insert_with(|| Project::clone(project));
            if let Some(clip) = sub.tracks.get_mut(t).and_then(|t| t.clips.get_mut(c)) {
                clip.offset = offset_in(clip, source, map, Some(&variant));
                point_at(clip, id);
            }
        }
    }
    out.sort_by_key(|a| a.id);
    Ok((changed.map_or_else(|| Arc::clone(project), Arc::new), out))
}

/// Quelle, Fassung und Rate.
type Key = (PathBuf, Variant, u32);
/// Der Fehler `None` heißt: nicht gerechnet, weil überholt.
type Finished = (Key, Result<PathBuf, Option<String>>);
/// Die Aufträge, die noch jemand braucht.
type Wanted = Arc<Mutex<HashSet<Key>>>;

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
    /// Was der letzte Stand braucht: überholte Aufträge rechnet der Thread nicht.
    wanted: Wanted,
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
        let mut asked = Vec::new();
        let map = &project.tempo_map;
        for clip in project.tracks.iter().flat_map(|t| &t.clips) {
            let Some(asset) = asset_of(clip) else {
                continue;
            };
            let Some(source) = assets.iter().find(|a| a.id == asset) else {
                continue;
            };
            let variant = Variant::for_clip(clip, file_of(source, map), map);
            let last = self.last_of(clip.id, &source.path);
            asked.extend(
                variant
                    .iter()
                    .map(|v| (source.path.clone(), v.clone(), rate)),
            );
            for variant in variant.into_iter().chain(last) {
                let id = self.ids.of(asset, &variant);
                if self.current.iter().any(|a| a.id == id) {
                    continue;
                }
                if let Some(path) = self.path_of(&source.path, &variant, rate) {
                    needed.push(path.clone());
                    self.current.push(copy_of(source, id, &variant, path));
                }
            }
        }
        let mut wanted = self.wanted.lock().unwrap_or_else(PoisonError::into_inner);
        wanted.clear();
        wanted.extend(asked);
        drop(wanted);
        super::tidy(needed);
        &self.current
    }

    /// Die zuletzt gespielte Fassung des Clips, wenn er noch dieselbe Datei hat.
    fn last_of(&self, clip: ClipId, source: &Path) -> Option<Variant> {
        let (path, variant) = self.last.get(&clip)?;
        (path == source).then(|| variant.clone())
    }

    /// Die fertige Fassung, sonst `None` und ein Auftrag.
    fn path_of(&mut self, source: &Path, variant: &Variant, rate: u32) -> Option<PathBuf> {
        let key = (source.to_path_buf(), variant.clone(), rate);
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
        if let Ok(path) = path_in(&dir, source, variant.clone(), rate)
            && path.is_file()
        {
            self.ready.insert(key, path.clone());
            return Some(path);
        }
        // Vor dem Senden als gebraucht melden, sonst gälte der Auftrag als überholt.
        self.wanted
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(key.clone());
        let worker = match &self.worker {
            Some(worker) => worker,
            None => self.worker.insert(spawn(Arc::clone(&self.wanted))?),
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
                Err(Some(e)) => {
                    eprintln!("arpeo: {} not computed: {e}", key.0.display());
                    self.failed.insert(key);
                }
                // Überholt: wird neu bestellt, falls doch wieder gebraucht.
                Err(None) => new = true,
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
        let map = &project.tempo_map;
        for (t, track) in project.tracks.iter().enumerate() {
            for (c, clip) in track.clips.iter().enumerate() {
                let Some(asset) = asset_of(clip) else {
                    continue;
                };
                let Some(source) = assets.iter().find(|a| a.id == asset) else {
                    continue;
                };
                let file = file_of(source, map);
                let Some(variant) = Variant::for_clip(clip, file, map) else {
                    self.last.remove(&clip.id);
                    continue;
                };
                let last = self.last_of(clip.id, &source.path);
                let mut ready = |v: &Variant| {
                    let id = self.ids.of(asset, v);
                    (self.current.iter().any(|a| a.id == id) && loaded(id)).then_some(id)
                };
                // Die gewünschte Fassung, sonst die von eben, sonst die Datei selbst.
                let found = std::iter::once(&variant)
                    .chain(last.as_ref())
                    .find_map(|v| ready(v).map(|id| (v.clone(), id)));
                let (play, id) = match found {
                    Some((v, id)) => (Some(v), Some(id)),
                    None => (None, None),
                };
                let mut clip_out = clip.clone();
                // Rückwärts erst umgeschaltet, die Fassung fehlt noch: zurückrechnen.
                if variant.reversed != play.as_ref().is_some_and(|v| v.reversed) {
                    clip_out = mirrored(&clip_out, file, map);
                }
                clip_out.offset = offset_in(&clip_out, source, map, play.as_ref());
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
fn spawn(wanted: Wanted) -> Option<Worker> {
    let (jobs, inbox) = mpsc::channel::<(Key, PathBuf)>();
    let (outbox, done) = mpsc::channel();
    std::thread::Builder::new()
        .name("arpeo-variants".to_owned())
        .spawn(move || {
            while let Ok((key, dir)) = inbox.recv() {
                let needed = wanted
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .contains(&key);
                let result = if needed {
                    ensure(&dir, &key.0, key.1.clone(), key.2).map_err(Some)
                } else {
                    Err(None)
                };
                if outbox.send((key, result)).is_err() {
                    break;
                }
            }
        })
        .ok()?;
    Some((jobs, done))
}
