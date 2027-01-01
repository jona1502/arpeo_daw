//! Familien aus Hauptspur und Unterspuren (ADR 0096), ohne gpui: was jede Bearbeitung beachten
//! muss, damit die Unterspuren direkt hinter ihrer Hauptspur bleiben und ohne eigene Kette.

use rustdaw_model::{Project, Rgb, Track, TrackId};

use crate::fxdrop::FxOwner;
use crate::history::insert_track_in_order;
use crate::mixer::view::MixerEvent;

/// Warum ein Effekt nicht auf eine Unterspur geht.
pub const LAYER_NO_EFFECT: &str = "Unterspur: Effekte liegen auf der Hauptspur";

/// Warum eine Unterspur keinen Send bekommt.
pub const LAYER_NO_SEND: &str = "Unterspur: Sends liegen auf der Hauptspur";

/// Ob die Spur eine Unterspur ist.
#[must_use]
pub fn is_layer(project: &Project, track: TrackId) -> bool {
    project.track(track).is_some_and(|t| t.parent.is_some())
}

/// Warum `event` an einer Unterspur nichts ändert, `None`, wenn es geht.
#[must_use]
pub fn refusal(project: &Project, event: &MixerEvent) -> Option<&'static str> {
    let layer = |id| is_layer(project, id);
    let owner = |owner| matches!(owner, FxOwner::Track(id) if layer(id));
    match *event {
        MixerEvent::Insert { track, .. } if layer(track) => Some(LAYER_NO_EFFECT),
        MixerEvent::MoveEffect { to, .. } | MixerEvent::CopyOver { to, .. } if owner(to.0) => {
            Some(LAYER_NO_EFFECT)
        }
        MixerEvent::AddSend { track, .. } if layer(track) => Some(LAYER_NO_SEND),
        _ => None,
    }
}

/// Der Platz in `Project::tracks` hinter der ganzen Familie von `track`, `None` ohne die Spur.
#[must_use]
pub fn family_end(project: &Project, track: TrackId) -> Option<usize> {
    project.track(track)?;
    let root = project.family_root(track);
    project
        .tracks
        .iter()
        .rposition(|t| t.id == root || t.parent == Some(root))
        .map(|last| last + 1)
}

/// Stellt `new` hinter die Familie von `after`, ohne `after` nach der Regel der Spurliste.
pub fn insert_behind_family(project: &mut Project, after: Option<TrackId>, new: Track) {
    match after.and_then(|id| family_end(project, id)) {
        Some(at) => project.tracks.insert(at, new),
        None => insert_track_in_order(project, new),
    }
}

/// Stellt nach Undo oder Redo jede Unterspur, die nicht bei ihrer Hauptspur steht, hinter sie,
/// ohne Hauptspur wird sie eine normale Spur. Gültige Projekte bleiben, wie sie sind. Nötig ist
/// das nur, wenn ein Schritt Plätze zählt, die sich durch eine später ergänzte Aufnahme
/// verschoben haben.
pub fn reseat(project: &mut Project) {
    let mut main = None;
    let mut lost = Vec::new();
    for track in &project.tracks {
        match track.parent {
            None => main = Some(track.id),
            Some(parent) if main != Some(parent) => lost.push(track.id),
            Some(_) => {}
        }
    }
    // Erst alle heraus: sonst zählte eine noch falsch stehende Schwester als Ende der Familie.
    let mut taken = Vec::new();
    for id in lost {
        if let Some(at) = project.tracks.iter().position(|t| t.id == id) {
            taken.push(project.tracks.remove(at));
        }
    }
    for mut track in taken {
        let root = track.parent.filter(|&root| project.track(root).is_some());
        if root.is_none() {
            track.parent = None;
        }
        insert_behind_family(project, root, track);
    }
}

/// Die Farbe einer Unterspur: etwas heller als die der Hauptspur.
#[must_use]
pub fn lighter(Rgb(r, g, b): Rgb) -> Rgb {
    let up = |c: u8| c + (u8::MAX - c) / 4;
    Rgb(up(r), up(g), up(b))
}

#[cfg(test)]
#[path = "families_tests.rs"]
mod tests;
