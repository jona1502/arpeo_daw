//! Fehlende Dateien wieder verbinden (ADR 0083), ohne gpui und ohne Dateizugriff.
//!
//! Gesucht wird hinter dem Port [`FileSearch`], den die app umsetzt. Verbunden wird, indem die
//! gefundene Datei eine neue [`AssetId`] bekommt und alles, was die alte nutzte, auf sie zeigt:
//! [`RelinkEdit`] ist damit ein gewöhnlicher Edit am Projekt, ein Undo Schritt.

use crate::i18n::{WindowsKey, WindowsMsg, decimal};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use rustdaw_model::{AssetId, ClipContent, ClipId, Project, TakeId, Tick, TrackId};

use crate::history::{Commands, Edit};
use crate::song::import::AssetTable;

/// So viel darf eine Datei in der Länge abweichen, in Sekunden.
const TOLERANCE: f64 = 0.05;

/// Was eine Suche gefunden hat.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchResult {
    /// Fundorte je gesuchtem Dateinamen.
    pub hits: HashMap<OsString, Vec<PathBuf>>,
    /// Eine Grenze (Tiefe oder Anzahl) wurde erreicht, es kann mehr geben.
    pub truncated: bool,
}

impl SearchResult {
    /// Die Fundorte zu `name`.
    pub fn of(&self, name: &OsStr) -> &[PathBuf] {
        self.hits.get(name).map_or(&[], Vec::as_slice)
    }
}

/// Sucht Dateien. Die app setzt ihn um, die Aufrufe laufen in einem Hintergrund Task.
pub trait FileSearch: Send + Sync {
    /// Alle Dateien unter `root`, die genau einen der `names` tragen. Endet früh, sobald
    /// `cancel` gesetzt ist.
    fn search(&self, root: &Path, names: &[OsString], cancel: &AtomicBool) -> SearchResult;

    /// Ob es die Datei gibt.
    fn is_file(&self, path: &Path) -> bool;
}

/// Ohne app: nichts wird gefunden.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoFileSearch;

impl FileSearch for NoFileSearch {
    fn search(&self, _root: &Path, _names: &[OsString], _cancel: &AtomicBool) -> SearchResult {
        SearchResult::default()
    }

    fn is_file(&self, _path: &Path) -> bool {
        false
    }
}

/// Wer eine Datei nutzt.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    /// Audio Clips.
    pub clips: usize,
    /// Takes.
    pub takes: usize,
    /// Sampler.
    pub samplers: usize,
}

impl Usage {
    /// Lesbar, etwa "2 Clips, 1 Sampler".
    pub fn label(self) -> String {
        let parts: Vec<String> = [
            (self.clips > 0).then(|| WindowsMsg::Clips { count: self.clips }.text()),
            (self.takes > 0).then(|| WindowsMsg::Takes { count: self.takes }.text()),
            (self.samplers > 0).then(|| {
                WindowsMsg::Samplers {
                    count: self.samplers,
                }
                .text()
            }),
        ]
        .into_iter()
        .flatten()
        .collect();
        parts.join(", ")
    }
}

/// Eine fehlende Datei und was das Projekt über sie weiß.
#[derive(Clone, Debug, PartialEq)]
pub struct MissingFile {
    /// Die Kennungen, die auf den Pfad zeigen.
    pub assets: Vec<AssetId>,
    /// Der alte Ort.
    pub path: PathBuf,
    /// Wer sie nutzt.
    pub usage: Usage,
    /// So lang muss sie mindestens sein, damit alle Clips und Takes Material haben.
    pub needed_seconds: f64,
    /// Ihre Länge, falls sie in dieser Sitzung schon gelesen war.
    pub known_seconds: Option<f64>,
}

impl MissingFile {
    /// Der Dateiname.
    pub fn name(&self) -> String {
        self.path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
    }
}

/// Die Dateien aus `missing`, die das Projekt gerade nutzt, in der Reihenfolge der Spuren.
pub fn missing_files(
    project: &Project,
    assets: &AssetTable,
    missing: &HashSet<PathBuf>,
) -> Vec<MissingFile> {
    let map = &project.tempo_map;
    let seconds = |tick| map.tick_to_seconds(tick);
    let mut list: Vec<MissingFile> = Vec::new();
    let mut note = |id: AssetId, needed: f64, count: fn(&mut Usage)| {
        let Some(info) = assets.get(id).filter(|i| missing.contains(&i.path)) else {
            return;
        };
        let at = list.iter().position(|f| f.path == info.path);
        let at = at.unwrap_or_else(|| {
            list.push(MissingFile {
                assets: Vec::new(),
                path: info.path.clone(),
                usage: Usage::default(),
                needed_seconds: 0.0,
                known_seconds: None,
            });
            list.len() - 1
        });
        let file = &mut list[at];
        if !file.assets.contains(&id) {
            file.assets.push(id);
        }
        if info.duration_seconds > 0.0 {
            file.known_seconds = Some(info.duration_seconds);
        }
        file.needed_seconds = file.needed_seconds.max(needed);
        count(&mut file.usage);
    };
    for track in &project.tracks {
        for clip in &track.clips {
            if let ClipContent::Audio { asset, .. } = clip.content {
                let length = seconds(clip.end()) - seconds(clip.start);
                note(asset, seconds(clip.offset) + length, |u| u.clips += 1);
            }
        }
        for group in &track.take_groups {
            for take in &group.takes {
                let length = take.length.saturating_sub(take.lead);
                let end = group.start.saturating_add(length);
                let length = seconds(end) - seconds(group.start);
                note(take.asset, seconds(take.offset) + length, |u| u.takes += 1);
            }
        }
        if let Some(sample) = track.sample() {
            note(sample, 0.0, |u| u.samplers += 1);
        }
    }
    list
}

/// Warum eine Datei nicht passt, der Text entsteht beim Zeichnen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mismatch {
    /// Die Länge war bekannt und ist eine andere.
    Differs {
        /// Länge der gefundenen Datei.
        seconds: f64,
        /// Länge der alten.
        known: f64,
    },
    /// Kürzer, als die Clips brauchen.
    Short {
        /// Länge der gefundenen Datei.
        seconds: f64,
        /// Was die Clips brauchen.
        needed: f64,
    },
}

impl Mismatch {
    /// Der Text in der gewählten Sprache.
    pub fn text(self) -> String {
        match self {
            Mismatch::Differs { seconds, known } => WindowsMsg::LengthDiffers {
                seconds: &decimal(seconds, 2),
                known: &decimal(known, 2),
            }
            .text(),
            Mismatch::Short { seconds, needed } => WindowsMsg::TooShort {
                seconds: &decimal(seconds, 2),
                needed: &decimal(needed, 2),
            }
            .text(),
        }
    }
}

/// Warum eine Datei von `seconds` Länge nicht zu `file` passt, `None` wenn nichts dagegen
/// spricht. Die Abtastrate kennt das Projekt nicht.
pub fn mismatch(file: &MissingFile, seconds: f64) -> Option<Mismatch> {
    if let Some(known) = file.known_seconds
        && (known - seconds).abs() > TOLERANCE
    {
        return Some(Mismatch::Differs { seconds, known });
    }
    (seconds + TOLERANCE < file.needed_seconds).then_some(Mismatch::Short {
        seconds,
        needed: file.needed_seconds,
    })
}

/// Wo `other` liegen könnte, nachdem `old` als `new` wiedergefunden wurde: an derselben Stelle
/// relativ zum neuen Ort, sonst im Ordner von `new`.
pub fn sibling_candidates(old: &Path, new: &Path, other: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let (mut from, mut to) = (old.parent(), new.parent());
    // Gleiche Ordnernamen am Ende gehören zu dem, was umgezogen ist, die Wurzel liegt darüber.
    while let (Some(a), Some(b)) = (from, to) {
        if a.file_name().is_none() || a.file_name() != b.file_name() {
            break;
        }
        (from, to) = (a.parent(), b.parent());
    }
    let pairs = [(from, to), (old.parent(), new.parent())];
    for (from, to) in pairs {
        if let (Some(from), Some(to)) = (from, to)
            && let Ok(rest) = other.strip_prefix(from)
        {
            found.push(to.join(rest));
        }
    }
    if let (Some(dir), Some(name)) = (new.parent(), other.file_name()) {
        found.push(dir.join(name));
    }
    let mut seen = HashSet::new();
    found.retain(|p| seen.insert(p.clone()));
    found
}

/// Eine Stelle, die auf eine Datei zeigt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Clip(ClipId),
    Take(TakeId),
    Sampler(TrackId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Swap {
    place: Place,
    old: AssetId,
    new: AssetId,
}

/// Stellt Clips, Takes und Sampler auf neu verbundene Dateien um.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RelinkEdit {
    swaps: Vec<Swap>,
}

impl RelinkEdit {
    /// Der Edit für die Paare aus alter und neuer Kennung, `None` wenn nichts die alten nutzt.
    pub fn plan(project: &Project, pairs: &[(AssetId, AssetId)]) -> Option<Self> {
        let pairs: HashMap<AssetId, AssetId> = pairs.iter().copied().collect();
        let mut swaps = Vec::new();
        let mut note = |place, old: AssetId| {
            if let Some(&new) = pairs.get(&old) {
                swaps.push(Swap { place, old, new });
            }
        };
        for track in &project.tracks {
            for clip in &track.clips {
                if let ClipContent::Audio { asset, .. } = clip.content {
                    note(Place::Clip(clip.id), asset);
                }
            }
            for take in track.take_groups.iter().flat_map(|g| &g.takes) {
                note(Place::Take(take.id), take.asset);
            }
            if let Some(sample) = track.sample() {
                note(Place::Sampler(track.id), sample);
            }
        }
        (!swaps.is_empty()).then_some(Self { swaps })
    }

    fn set(&self, project: &mut Project, forward: bool) {
        let target: HashMap<PlaceKey, AssetId> = self
            .swaps
            .iter()
            .map(|s| (key(s.place), if forward { s.new } else { s.old }))
            .collect();
        for track in &mut project.tracks {
            for clip in &mut track.clips {
                if let ClipContent::Audio { asset, .. } = &mut clip.content
                    && let Some(&to) = target.get(&key(Place::Clip(clip.id)))
                {
                    *asset = to;
                }
            }
            for take in track.take_groups.iter_mut().flat_map(|g| &mut g.takes) {
                if let Some(&to) = target.get(&key(Place::Take(take.id))) {
                    take.asset = to;
                }
            }
            if let Some(&to) = target.get(&key(Place::Sampler(track.id)))
                && let Some(instrument) = &mut track.instrument
            {
                instrument.sample = Some(to);
            }
        }
    }
}

/// [`Place`] als Schlüssel, die Kennungen haben je Art eigene Zahlen.
type PlaceKey = (u8, u64);

fn key(place: Place) -> PlaceKey {
    match place {
        Place::Clip(id) => (0, u64::from(id.0)),
        Place::Take(id) => (1, u64::from(id.0)),
        Place::Sampler(id) => (2, u64::from(id.0)),
    }
}

impl Edit for RelinkEdit {
    fn apply(&self, _out: &mut Commands) {}

    fn revert(&self, _out: &mut Commands) {}

    fn apply_project(&self, project: &mut Project) {
        self.set(project, true);
    }

    fn revert_project(&self, project: &mut Project) {
        self.set(project, false);
    }

    fn assets(&self, out: &mut BTreeSet<AssetId>) {
        out.extend(self.swaps.iter().flat_map(|s| [s.old, s.new]));
    }

    fn approx_bytes(&self) -> usize {
        std::mem::size_of_val(self) + self.swaps.capacity() * std::mem::size_of::<Swap>()
    }

    fn label(&self) -> String {
        WindowsKey::RelinkStep.t().to_owned()
    }
}

/// Die Länge in Ticks ab Tick 0, wie beim Öffnen.
pub(crate) fn nominal(project: &Project, seconds: f64) -> Tick {
    crate::song::import::length_in_ticks(project, Tick::ZERO, seconds)
}

#[cfg(test)]
mod tests;
