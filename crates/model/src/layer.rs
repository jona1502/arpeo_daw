//! Unterspuren (ADR 0096): eine Audio Spur, die durch die Kette ihrer Hauptspur läuft.
//!
//! [`Track::parent`] nennt die Hauptspur. Eine Unterspur hat eigenen Pegel, Pan, Stumm, Solo und
//! Eingang, aber weder Inserts noch Sends noch einen Ausgang: ihr Signal geht in die Hauptspur.
//! Es gibt genau eine Ebene, beide sind Audio Spuren, und in [`Project::tracks`] stehen die
//! Unterspuren direkt hinter ihrer Hauptspur.
//!
//! [`Project::check_parent`] prüft das vor einer Änderung, [`repair`] stellt es nach dem Laden
//! wieder her.

use std::collections::{HashMap, HashSet};
use std::fmt;

use crate::check::Repair;
use crate::id::TrackId;
use crate::project::Project;
use crate::track::{Slot, Track, TrackKind};

/// Warum eine Spur keine Unterspur der anderen sein darf.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParentError {
    /// Die Spur gibt es nicht.
    UnknownTrack,
    /// Die Hauptspur gibt es nicht.
    UnknownParent,
    /// Eine der beiden ist keine Audio Spur.
    NotAudio,
    /// Es wären zwei Ebenen, oder die Spur wäre ihre eigene Hauptspur.
    Nested,
    /// Die Spur hat eigene Inserts, Sends oder einen eigenen Ausgang.
    HasOwnChain,
}

impl fmt::Display for ParentError {
    /// Kurzer Grund auf Deutsch, etwa für einen gesperrten Menü Eintrag.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::UnknownTrack => "Spur fehlt",
            Self::UnknownParent => "Hauptspur fehlt",
            Self::NotAudio => "keine Audio Spur",
            Self::Nested => "nur eine Ebene",
            Self::HasOwnChain => "eigene Inserts, Sends oder Ausgang",
        })
    }
}

impl std::error::Error for ParentError {}

/// Ob die Spur etwas hat, das eine Unterspur nicht haben darf.
fn has_own_chain(track: &Track) -> bool {
    track.inserts.iter().any(|s| *s != Slot::Empty)
        || track.sends.iter().any(|s| s.target.is_some())
        || track.output.is_some()
}

impl Project {
    /// Prüft, ob `track` eine Unterspur von `parent` sein darf. `None` (keine Hauptspur) ist für
    /// jede vorhandene Spur erlaubt.
    ///
    /// # Errors
    ///
    /// Siehe [`ParentError`].
    pub fn check_parent(&self, track: TrackId, parent: Option<TrackId>) -> Result<(), ParentError> {
        let child = self.track(track).ok_or(ParentError::UnknownTrack)?;
        let Some(parent) = parent else {
            return Ok(());
        };
        if parent == track {
            return Err(ParentError::Nested);
        }
        let main = self.track(parent).ok_or(ParentError::UnknownParent)?;
        if child.kind != TrackKind::Audio || main.kind != TrackKind::Audio {
            return Err(ParentError::NotAudio);
        }
        if main.parent.is_some() || self.layers(track).next().is_some() {
            return Err(ParentError::Nested);
        }
        if has_own_chain(child) {
            return Err(ParentError::HasOwnChain);
        }
        Ok(())
    }

    /// Die Unterspuren von `parent`, in der Reihenfolge des Projekts.
    pub fn layers(&self, parent: TrackId) -> impl Iterator<Item = &Track> {
        self.tracks
            .iter()
            .filter(move |t| t.parent == Some(parent) && t.id != parent)
    }

    /// Die Hauptspur der Familie von `track`: seine Hauptspur, wenn es sie gibt, sonst er selbst.
    #[must_use]
    pub fn family_root(&self, track: TrackId) -> TrackId {
        self.track(track)
            .and_then(|t| t.parent)
            .filter(|&p| self.track(p).is_some())
            .unwrap_or(track)
    }
}

/// Löst jede Verknüpfung, die nicht gelten kann, und stellt die Unterspuren hinter ihre
/// Hauptspur. Es geht nichts verloren: eine gelöste Unterspur ist eine normale Spur. Nach dem
/// Aufräumen der Ausgänge und Sends aufrufen, damit verwaiste nicht als eigene Kette zählen.
pub(crate) fn repair(project: &mut Project, repairs: &mut Vec<Repair>) {
    unlink_unusable(project, repairs);
    unlink_nested(project, repairs);
    unlink_cycles(project, repairs);
    sort_layers(project, repairs);
}

/// Löst jede Unterspur, für die `broken` gilt, und meldet sie.
fn unlink(
    project: &mut Project,
    repairs: &mut Vec<Repair>,
    broken: impl Fn(&Track, TrackId) -> bool,
) {
    for track in &mut project.tracks {
        if track.parent.is_some_and(|p| broken(track, p)) {
            track.parent = None;
            repairs.push(Repair::Parent(track.id));
        }
    }
}

/// Unterspuren, die für sich allein nicht gelten: keine brauchbare Hauptspur oder eigene Kette.
fn unlink_unusable(project: &mut Project, repairs: &mut Vec<Repair>) {
    let kinds: HashMap<TrackId, TrackKind> =
        project.tracks.iter().map(|t| (t.id, t.kind)).collect();
    unlink(project, repairs, |track, parent| {
        parent == track.id
            || track.kind != TrackKind::Audio
            || kinds.get(&parent) != Some(&TrackKind::Audio)
            || has_own_chain(track)
    });
}

/// Eine Hauptspur ist selbst keine Unterspur. Gemessen am Stand davor, damit die Reihenfolge der
/// Spuren nicht zählt und Kreise ganz aufgehen.
fn unlink_nested(project: &mut Project, repairs: &mut Vec<Repair>) {
    let layers: HashSet<TrackId> = project
        .tracks
        .iter()
        .filter(|t| t.parent.is_some())
        .map(|t| t.id)
        .collect();
    unlink(project, repairs, |_, parent| layers.contains(&parent));
}

/// Eine Unterspur, in die ihre Hauptspur über Ausgänge oder Sends zurückführt, wäre ein Kreis. Das
/// Projekt ließe sich sonst weder laden noch speichern.
fn unlink_cycles(project: &mut Project, repairs: &mut Vec<Repair>) {
    for index in 0..project.tracks.len() {
        let Some((id, Some(parent))) = project.tracks.get(index).map(|t| (t.id, t.parent)) else {
            continue;
        };
        // Ohne die Kabel: ein Kabel im Kreis wirkt nur nicht.
        if project.routes_to(parent, id)
            && let Some(track) = project.tracks.get_mut(index)
        {
            track.parent = None;
            repairs.push(Repair::Parent(id));
        }
    }
}

/// Stellt jede Unterspur, die nicht direkt bei ihrer Hauptspur steht, hinter sie. Die Reihenfolge
/// der Hauptspuren und die der Unterspuren untereinander bleibt.
fn sort_layers(project: &mut Project, repairs: &mut Vec<Repair>) {
    let mut root = None;
    let mut moved = false;
    for track in &project.tracks {
        match track.parent {
            None => root = Some(track.id),
            Some(parent) if root != Some(parent) => {
                repairs.push(Repair::Parent(track.id));
                moved = true;
            }
            Some(_) => {}
        }
    }
    if !moved {
        return;
    }
    let mut layers: HashMap<TrackId, Vec<Track>> = HashMap::new();
    let mut roots = Vec::new();
    for track in std::mem::take(&mut project.tracks) {
        match track.parent {
            Some(parent) => layers.entry(parent).or_default().push(track),
            None => roots.push(track),
        }
    }
    for track in roots {
        let own = layers.remove(&track.id).unwrap_or_default();
        project.tracks.push(track);
        project.tracks.extend(own);
    }
    // Nach den Schritten davor hat jede Unterspur eine Hauptspur, ein Rest ginge sonst verloren.
    project.tracks.extend(layers.into_values().flatten());
}

#[cfg(test)]
mod tests;
