//! Unterspuren bei der Aufnahme (ADR 0096), ohne gpui: welche Lage einer Familie aufnimmt, was
//! dafür vor dem Start geschieht, wohin ein Clip beim Stopp ausweicht und wie alles zusammen ein
//! Undo Schritt wird.
//!
//! Vor dem Start legt [`LayerTake::prepare`] die Lagen an und lässt Scharfschaltung und Eingang
//! wandern, noch ohne Schritt in der Historie. Liegt die Aufnahme, macht [`LayerTake::finish`]
//! daraus mit den Clips einen [`LayerTakeEdit`], sonst räumt [`LayerTake::abort`] auf.

use crate::i18n::SongKey;
use std::collections::BTreeSet;
use std::iter::once;

use rustdaw_model::{AssetId, InputChannels, Project, Tick, Track, TrackId, TrackKind};

use crate::history::{Commands, Edit};
use crate::history_size::track_heap;
use crate::song::comp_edit::CompEdit;
use crate::song::families::{family_end, insert_behind_family, lighter};
use crate::song::import::{ImportAudioEdit, armed_audio_tracks, track_assets};
use crate::song::wiring::is_placeholder;

/// So weit darf ein Clip in anderes Material ragen, ohne auszuweichen.
const OVERLAP_SECONDS: f64 = 0.05;

/// Wo die Aufnahme beginnt und was sie dabei beschreibt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spot {
    /// Stelle des Abspielkopfs beim Start.
    pub start: Tick,
    /// Punch Bereich, wenn Punch an ist.
    pub punch: Option<(Tick, Tick)>,
    /// Schleifenbereich, wenn die Schleife an ist.
    pub looped: Option<(Tick, Tick)>,
}

impl Spot {
    /// Ob die Aufnahme auf `track` auf vorhandenes Material träfe, auch stummes: mit Punch oder
    /// Schleife im Bereich, sonst am Startpunkt.
    fn occupies(&self, track: &Track) -> bool {
        let (range, point) = match (self.punch, self.looped) {
            (Some(range), _) => (Some(range), false),
            // Vor der Schleife läuft die Datei schon mit, hinter ihr greift sie nicht.
            (None, Some(range)) if self.start < range.1 => (Some(range), self.start < range.0),
            _ => (None, true),
        };
        spans(track).any(|(from, to)| {
            range.is_some_and(|(a, b)| from < b && a < to)
                || (point && from <= self.start && self.start < to)
        })
    }
}

/// Die belegten Bereiche der Spur: ihre Clips und Take Gruppen.
fn spans(track: &Track) -> impl Iterator<Item = (Tick, Tick)> + '_ {
    let clips = track.clips.iter().map(|c| (c.start, c.length));
    let groups = track.take_groups.iter().map(|g| (g.start, g.length));
    clips
        .chain(groups)
        .map(|(start, length)| (start, Tick(start.0.saturating_add(length.0))))
}

/// Ob `from..to` mehr als [`OVERLAP_SECONDS`] in den Bereich `other` ragt.
fn runs_into(project: &Project, (from, to): (Tick, Tick), other: (Tick, Tick)) -> bool {
    let map = &project.tempo_map;
    let lo = map.tick_to_seconds(from.max(other.0));
    let hi = map.tick_to_seconds(to.min(other.1));
    hi - lo > OVERLAP_SECONDS
}

/// Ob `root` Unterspuren haben darf. Eingefrorene Familien gibt es nicht.
fn can_have_layers(project: &Project, root: TrackId) -> bool {
    !is_placeholder(root)
        && project
            .track(root)
            .is_some_and(|t| t.kind == TrackKind::Audio && t.parent.is_none() && t.frozen.is_none())
}

fn is_empty(track: &Track) -> bool {
    track.clips.is_empty() && track.take_groups.is_empty() && track.lanes.is_empty()
}

/// So heißt eine neu angelegte Unterspur: Name der Hauptspur und Nummer.
pub(crate) fn layer_name(main: &str, number: u32) -> String {
    format!("{main} {number}")
}

/// Die Nummer in `name`, wenn [`layer_name`] ihn für die Hauptspur `main` so gebildet hat,
/// `None` für jeden selbst vergebenen Namen.
pub(crate) fn layer_number(name: &str, main: &str) -> Option<u32> {
    let number = name.strip_prefix(main)?.strip_prefix(' ')?.parse().ok()?;
    (number >= 2 && layer_name(main, number) == name).then_some(number)
}

/// Der Name mit der ersten Nummer ab 2, die `used` nicht kennt.
pub(crate) fn free_layer_name(main: &str, used: impl Fn(&str) -> bool) -> String {
    let mut number = 2u32;
    let mut name = layer_name(main, number);
    while used(&name) {
        number += 1;
        name = layer_name(main, number);
    }
    name
}

/// Eine neue, noch nicht eingefügte Unterspur von `root`: "Vocal 2", mit der ersten freien
/// Nummer. `taken` sind Namen, die gleich dazukommen.
fn new_layer(project: &mut Project, root: TrackId, taken: &[String]) -> Track {
    let id = project.next_track_id();
    let (main, color) = project
        .track(root)
        .map_or_else(Default::default, |t| (t.name.clone(), t.color));
    let name = free_layer_name(&main, |name| {
        taken.iter().any(|t| t == name) || project.tracks.iter().any(|t| t.name == name)
    });
    let mut track = Track::new(id, name, lighter(color), TrackKind::Audio);
    track.parent = Some(root);
    track
}

/// Stellt die Unterspur ans Ende ihrer Familie. Gibt es die Hauptspur nicht mehr, ist sie eine
/// normale Spur.
fn insert_layer(project: &mut Project, mut track: Track) {
    let root = track.parent.filter(|&root| project.track(root).is_some());
    if root.is_none() {
        track.parent = None;
    }
    insert_behind_family(project, root, track);
}

/// Scharfschaltung und Eingang einer Spur.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArmState {
    /// Scharf.
    pub rec_arm: bool,
    /// Eigener Eingang.
    pub input: Option<InputChannels>,
}

impl ArmState {
    fn of(track: &Track) -> Self {
        Self {
            rec_arm: track.rec_arm,
            input: track.input,
        }
    }

    fn set(self, project: &mut Project, track: TrackId) {
        if let Some(track) = project.track_mut(track) {
            track.rec_arm = self.rec_arm;
            track.input = self.input;
        }
    }
}

/// Was vor dem Start einer Aufnahme geschah. Leer, wenn alle scharfen Spuren selbst aufnehmen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LayerTake {
    /// Neu angelegte Unterspuren, so wie sie angelegt wurden.
    added: Vec<Track>,
    /// Je geänderter Spur Scharfschaltung und Eingang vorher und nachher.
    arms: Vec<(TrackId, ArmState, ArmState)>,
    /// Von welcher scharfen Spur auf welche Lage gewechselt wurde.
    moves: Vec<(TrackId, TrackId)>,
    /// Die Spuren, die aufnehmen.
    targets: Vec<TrackId>,
}

impl LayerTake {
    /// Wählt für jede scharfe Audio Spur die Lage, die aufnimmt: sie selbst, wenn `spot` dort frei
    /// ist, sonst die erste freie der Familie (Hauptspur, dann Unterspuren), sonst eine neue
    /// Unterspur. Ohne scharfe Audio Spur wird `selected` scharf, wenn es eine Audio Spur ist.
    pub fn prepare(project: &mut Project, selected: Option<TrackId>, spot: &Spot) -> Self {
        let mut take = Self::default();
        let mut before: Vec<(TrackId, ArmState)> = Vec::new();
        let mut armed = armed_audio_tracks(project);
        if armed.is_empty()
            && let Some(id) = selected.filter(|&id| !is_placeholder(id))
            && project
                .track(id)
                .is_some_and(|t| t.kind == TrackKind::Audio)
        {
            remember(&mut before, project, id);
            if let Some(track) = project.track_mut(id) {
                track.rec_arm = true;
            }
            armed.push(id);
        }
        let (moving, kept): (Vec<TrackId>, Vec<TrackId>) = armed.into_iter().partition(|&id| {
            project.track(id).is_some_and(|t| spot.occupies(t))
                && can_have_layers(project, project.family_root(id))
        });
        let mut claimed: BTreeSet<TrackId> = kept.iter().copied().collect();
        take.targets = kept;
        for from in moving {
            let root = project.family_root(from);
            let free = once(root)
                .chain(project.layers(root).map(|t| t.id))
                .find(|&id| {
                    !claimed.contains(&id)
                        && project
                            .track(id)
                            .is_some_and(|t| t.frozen.is_none() && !spot.occupies(t))
                });
            let to = free.unwrap_or_else(|| {
                let layer = new_layer(project, root, &[]);
                let id = layer.id;
                insert_layer(project, layer.clone());
                take.added.push(layer);
                id
            });
            claimed.insert(to);
            take.targets.push(to);
            remember(&mut before, project, from);
            remember(&mut before, project, to);
            take.wander(project, from, to);
        }
        take.arms = before
            .into_iter()
            .filter_map(|(id, before)| {
                let after = ArmState::of(project.track(id)?);
                (after != before).then_some((id, before, after))
            })
            .collect();
        // Die Unterspuren so, wie sie jetzt sind: scharf und mit Eingang.
        for layer in &mut take.added {
            if let Some(now) = project.track(layer.id) {
                layer.clone_from(now);
            }
        }
        take
    }

    /// Scharfschaltung und Eingang gehen von `from` nach `to`.
    fn wander(&mut self, project: &mut Project, from: TrackId, to: TrackId) {
        let Some(source) = project.track_mut(from) else {
            return;
        };
        source.rec_arm = false;
        let input = source.input;
        ArmState {
            rec_arm: true,
            input,
        }
        .set(project, to);
        self.moves.push((from, to));
    }

    /// Eine Aufnahme auf die scharfen Spuren, wie sie sind: für sie geschieht vorher nichts.
    pub fn unchanged(project: &Project) -> Self {
        Self {
            targets: armed_audio_tracks(project),
            ..Self::default()
        }
    }

    /// Ob die Aufnahme auf eine der Spuren aus `lanes` geht.
    pub fn records_on(&self, lanes: &BTreeSet<TrackId>) -> bool {
        self.targets.iter().any(|id| lanes.contains(id))
    }

    /// Die Spuren, an denen diese Aufnahme hängt: die angelegten, die umgeschalteten und die
    /// aufnehmenden. Solange sie aussteht, räumt keine andere dort etwas weg.
    pub fn involved(&self) -> BTreeSet<TrackId> {
        let added = self.added.iter().map(|layer| layer.id);
        let arms = self.arms.iter().map(|(id, ..)| *id);
        added
            .chain(arms)
            .chain(self.targets.iter().copied())
            .collect()
    }

    /// Legt die neuen Unterspuren wieder an, die es nicht mehr gibt (Undo oder Löschen, während
    /// die Datei noch gelesen wurde), damit die Aufnahme ihr Ziel hat. Sie kommen nicht scharf
    /// wieder: die Scharfschaltung bleibt, wie der Nutzer sie zuletzt hatte.
    pub fn restore(&self, project: &mut Project) -> Vec<TrackId> {
        let mut restored = Vec::new();
        for layer in &self.added {
            if project.track(layer.id).is_none() {
                let mut layer = layer.clone();
                layer.rec_arm = false;
                restored.push(layer.id);
                insert_layer(project, layer);
            }
        }
        restored
    }

    /// Ob sich vor dem Start nichts geändert hat.
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.arms.is_empty()
    }

    /// Von welcher Spur auf welche Lage gewechselt wurde, für "I".
    pub fn moves(&self) -> &[(TrackId, TrackId)] {
        &self.moves
    }

    /// Die Spuren, die aufnehmen, in der Reihenfolge des Projekts.
    pub fn targets(&self, project: &Project) -> Vec<TrackId> {
        let tracks = project.tracks.iter().map(|t| t.id);
        tracks.filter(|id| self.targets.contains(id)).collect()
    }

    /// Der Schritt, der das Anlegen für sich allein beschreibt. Er wird beim Start aufgezeichnet
    /// und beim Landen um die Clips ergänzt: was dazwischen geschieht, liegt darüber und rechnet
    /// mit den Unterspuren.
    pub fn step(&self) -> LayerTakeEdit {
        LayerTakeEdit {
            layers: self.added.clone(),
            arms: self.arms.clone(),
            take: None,
        }
    }

    /// Es wurde nichts aufgenommen: leere neue Unterspuren verschwinden, Scharfschaltung und
    /// Eingang sind wie vorher. Hat der Nutzer inzwischen etwas auf eine neue Unterspur gelegt,
    /// bleibt sie, und der zurückgegebene Schritt ersetzt den vom Start.
    pub fn abort(&self, project: &mut Project) -> Option<LayerTakeEdit> {
        let added = |id| self.added.iter().any(|layer| layer.id == id);
        project.tracks.retain(|t| !(added(t.id) && is_empty(t)));
        self.disarm(project, |_| true);
        let layers: Vec<Track> = self
            .added
            .iter()
            .filter_map(|layer| as_armed_in(project, layer))
            .collect();
        (!layers.is_empty()).then(|| LayerTakeEdit {
            layers,
            arms: Vec::new(),
            take: None,
        })
    }

    /// Scharfschaltung und Eingang zurück, wo `unused` gilt und der Nutzer seither nichts anderes
    /// eingestellt hat.
    fn disarm(&self, project: &mut Project, unused: impl Fn(TrackId) -> bool) {
        for &(id, before, after) in &self.arms {
            let untouched = project.track(id).is_some_and(|t| ArmState::of(t) == after);
            if untouched && unused(id) {
                before.set(project, id);
            }
        }
    }

    /// Die Aufnahme liegt als `take` vor, noch nicht angewendet: Clips, die in späteres Material
    /// ragen, weichen aus (siehe [`dodge`]), Lagen ohne Clip werden zurückgenommen, und alles
    /// zusammen wird ein Schritt. `keep` sind die Spuren anderer ausstehender Aufnahmen (siehe
    /// [`LayerTake::involved`]), an ihnen bleibt alles.
    pub fn finish(
        &self,
        project: &mut Project,
        mut take: TakeEdit,
        keep: &BTreeSet<TrackId>,
    ) -> Finished {
        let recorded = take.tracks();
        let dodged = match &mut take {
            TakeEdit::Clips(edit) => dodge(project, edit),
            TakeEdit::Takes(_) => Vec::new(),
        };
        let dropped: Vec<(TrackId, TrackId)> = self
            .moves
            .iter()
            .filter(|(_, to)| !recorded.contains(to))
            .copied()
            .collect();
        // Nach dem Ausweichen: es kann eine neue Lage gewählt haben, die selbst leer blieb.
        let placed = take.tracks();
        let unused_layer = |t: &Track| {
            self.added.iter().any(|layer| layer.id == t.id)
                && !recorded.contains(&t.id)
                && !placed.contains(&t.id)
                && !keep.contains(&t.id)
                && is_empty(t)
        };
        let removed: BTreeSet<TrackId> = project
            .tracks
            .iter()
            .filter(|t| unused_layer(t))
            .map(|t| t.id)
            .collect();
        project.tracks.retain(|t| !removed.contains(&t.id));
        let used = |id: TrackId| {
            recorded.contains(&id)
                || self
                    .moves
                    .iter()
                    .any(|&(from, to)| from == id && recorded.contains(&to))
        };
        self.disarm(project, |id| !used(id) && !keep.contains(&id));
        let step = LayerTakeEdit {
            layers: self
                .added
                .iter()
                .filter(|layer| !removed.contains(&layer.id))
                .map(|layer| match as_armed_in(project, layer) {
                    // Ohne Aufnahme gilt, was jetzt eingestellt ist.
                    Some(now) if !used(layer.id) => now,
                    _ => layer.clone(),
                })
                .collect(),
            arms: self
                .arms
                .iter()
                .filter(|(id, ..)| used(*id) && !removed.contains(id))
                .copied()
                .collect(),
            take: Some(take),
        };
        Finished {
            step,
            dodged,
            dropped,
        }
    }
}

/// Die angelegte Unterspur mit der Scharfschaltung und dem Eingang, die sie in `project` hat,
/// `None`, wenn es sie nicht gibt. Sonst schaltete Wiederholen sie wieder scharf.
fn as_armed_in(project: &Project, layer: &Track) -> Option<Track> {
    let now = ArmState::of(project.track(layer.id)?);
    let mut layer = layer.clone();
    layer.rec_arm = now.rec_arm;
    layer.input = now.input;
    Some(layer)
}

/// Merkt sich den Stand der Spur vor der ersten Änderung.
fn remember(before: &mut Vec<(TrackId, ArmState)>, project: &Project, id: TrackId) {
    if before.iter().all(|(known, _)| *known != id)
        && let Some(track) = project.track(id)
    {
        before.push((id, ArmState::of(track)));
    }
}

/// Weicht jeder Clip aus, der mehr als 50 ms in späteres Material seiner Spur ragt: auf eine
/// freie Unterspur der Familie, sonst auf eine neue. Gibt je Ausweichen die alte und die neue
/// Spur zurück. Ändert nur `edit` und die Kennungs Zähler, nicht die Spuren.
pub fn dodge(project: &mut Project, edit: &mut ImportAudioEdit) -> Vec<(TrackId, TrackId)> {
    let mut claimed: BTreeSet<TrackId> = edit.entries.iter().map(|e| e.track).collect();
    let mut moved = Vec::new();
    // Neue Unterspuren dieses Edits: ihre Namen und je Familie die letzte.
    let mut names: Vec<String> = Vec::new();
    let mut last: Vec<(TrackId, TrackId)> = Vec::new();
    for entry in &mut edit.entries {
        let from = entry.track;
        let end = Tick(entry.clip.start.0.saturating_add(entry.clip.length.0));
        let range = (entry.clip.start, end);
        let collides = project.track(from).is_some_and(|t| {
            spans(t).any(|span| span.0 >= range.0 && runs_into(project, range, span))
        });
        let root = project.family_root(from);
        if !collides || !can_have_layers(project, root) {
            continue;
        }
        let free = project
            .layers(root)
            .find(|t| {
                !claimed.contains(&t.id)
                    && t.frozen.is_none()
                    && !spans(t).any(|span| runs_into(project, range, span))
            })
            .map(|t| t.id);
        let to = free.unwrap_or_else(|| {
            let layer = new_layer(project, root, &names);
            let id = layer.id;
            names.push(layer.name.clone());
            let after = match last.iter_mut().find(|(main, _)| *main == root) {
                Some((_, previous)) => std::mem::replace(previous, id),
                None => {
                    last.push((root, id));
                    let end = family_end(project, root);
                    let tail = end.and_then(|end| project.tracks.get(end - 1));
                    tail.map_or(root, |t| t.id)
                }
            };
            entry.new_track = Some(layer);
            entry.insert_after = Some(after);
            id
        });
        entry.track = to;
        claimed.insert(to);
        moved.push((from, to));
    }
    moved
}

/// Was aus der Datei einer Aufnahme entsteht.
#[derive(Clone, Debug, PartialEq)]
pub enum TakeEdit {
    /// Clips.
    Clips(ImportAudioEdit),
    /// Takes einer Loop Aufnahme.
    Takes(Box<CompEdit>),
}

impl TakeEdit {
    fn edit(&self) -> &dyn Edit {
        match self {
            Self::Clips(edit) => edit,
            Self::Takes(edit) => edit.as_ref(),
        }
    }

    /// Die Audio Dateien, die er auf die Zeitleiste legt.
    pub fn assets(&self) -> BTreeSet<AssetId> {
        let mut out = BTreeSet::new();
        self.edit().assets(&mut out);
        out
    }

    /// Die Spuren, die etwas bekommen.
    pub fn tracks(&self) -> BTreeSet<TrackId> {
        match self {
            Self::Clips(edit) => edit.entries.iter().map(|e| e.track).collect(),
            Self::Takes(edit) => edit.changes.iter().map(|c| c.track).collect(),
        }
    }
}

/// Ergebnis von [`LayerTake::finish`].
#[derive(Clone, Debug)]
pub struct Finished {
    /// Der Schritt, noch nicht angewendet.
    pub step: LayerTakeEdit,
    /// Ausgewichene Clips: alte und neue Spur.
    pub dodged: Vec<(TrackId, TrackId)>,
    /// Wechsel ohne Aufnahme, sie sind zurückgenommen.
    pub dropped: Vec<(TrackId, TrackId)>,
}

/// Eine Aufnahme mit allem, was für sie geschah, als ein Undo Schritt: neue Unterspuren,
/// gewanderte Scharfschaltung und Eingänge, Clips oder Takes.
#[derive(Clone, Debug, PartialEq)]
pub struct LayerTakeEdit {
    /// Neue Unterspuren, ohne die Clips der Aufnahme.
    pub layers: Vec<Track>,
    /// Je Spur Scharfschaltung und Eingang vorher und nachher.
    pub arms: Vec<(TrackId, ArmState, ArmState)>,
    /// Clips oder Takes, `None`, wenn nur die Unterspur bleibt.
    pub take: Option<TakeEdit>,
}

impl Edit for LayerTakeEdit {
    fn apply(&self, _out: &mut Commands) {}

    fn revert(&self, _out: &mut Commands) {}

    fn apply_project(&self, project: &mut Project) {
        for layer in &self.layers {
            if project.track(layer.id).is_none() {
                insert_layer(project, layer.clone());
            }
        }
        for &(id, _, after) in &self.arms {
            after.set(project, id);
        }
        if let Some(take) = &self.take {
            take.edit().apply_project(project);
        }
    }

    fn revert_project(&self, project: &mut Project) {
        if let Some(take) = &self.take {
            take.edit().revert_project(project);
        }
        project
            .tracks
            .retain(|t| self.layers.iter().all(|layer| layer.id != t.id));
        for &(id, before, _) in &self.arms {
            before.set(project, id);
        }
    }

    fn assets(&self, out: &mut BTreeSet<AssetId>) {
        for layer in &self.layers {
            track_assets(layer, out);
        }
        if let Some(take) = &self.take {
            take.edit().assets(out);
        }
    }

    fn approx_bytes(&self) -> usize {
        std::mem::size_of_val(self)
            + self.layers.iter().map(track_heap).sum::<usize>()
            + self.take.as_ref().map_or(0, |t| t.edit().approx_bytes())
    }

    fn label(&self) -> String {
        SongKey::Recording2.t().to_owned()
    }
}

#[cfg(test)]
#[path = "record_layers_tests.rs"]
mod tests;
