//! Familien aus Hauptspur und Unterspuren in der Zeitleiste (ADR 0096), ohne gpui.
//!
//! Eingeklappte Unterspuren gehören zu ihrer Hauptspur: Bereichs Werkzeuge und Shuffle wirken
//! auf sie mit, sonst liefen Lagen und Hauptspur unbemerkt auseinander. Ausgeklappt sind sie
//! Spuren wie jede andere.
//!
//! Die Zeitleiste zeigt eingeklappte Unterspuren nicht, ihre Werkzeuge rechnen deshalb auf
//! [`edit_project`]. **Dort, und nur dort, trägt `Track::parent` genau die verdeckten
//! Unterspuren.** [`Project::layers`] heißt für die Werkzeuge also: was mit der Spur mitgeht.

use std::sync::Arc;

use rustdaw_model::{ClipId, Project, Rgb, Track, TrackId};

use super::geometry::Rect;
use super::timerange::TimeRange;
use super::viewport::Viewport;

/// Dicke eines Strichs je verdeckter Lage, mit dem Abstand zum nächsten.
const MARK_H: f32 = 2.0;
const MARK_PITCH: f32 = 4.0;
/// So viele Striche passen untereinander, weitere Lagen teilen sich den letzten.
const MARK_ROWS: usize = 4;

/// Stellt die Unterspuren `hidden` hinter ihre Hauptspuren.
fn insert_hidden(project: &mut Project, hidden: &[Track]) {
    for layer in hidden {
        let Some(main) = layer.parent else {
            continue;
        };
        let after = project
            .tracks
            .iter()
            .rposition(|t| t.id == main || t.parent == Some(main));
        if let Some(at) = after {
            project.tracks.insert(at + 1, layer.clone());
        }
    }
}

/// Das Projekt, auf dem die Werkzeuge rechnen: die Kopie `view` der Zeitleiste samt den
/// verdeckten Unterspuren `hidden`. Sichtbare Unterspuren verlieren `parent`.
pub fn edit_project(view: &Arc<Project>, hidden: &[Track]) -> Arc<Project> {
    if hidden.is_empty() && view.tracks.iter().all(|t| t.parent.is_none()) {
        return view.clone();
    }
    let mut project = (**view).clone();
    for track in &mut project.tracks {
        track.parent = None;
    }
    insert_hidden(&mut project, hidden);
    Arc::new(project)
}

/// Alle Familien, sichtbare und verdeckte Lagen: welche Unterspuren ein Ziel beim Verschieben
/// und Einfügen hat.
pub fn family_project(full: &Project, hidden: &[Track]) -> Project {
    let mut project = full.clone();
    insert_hidden(&mut project, hidden);
    project
}

/// Der Bereich samt den verdeckten Unterspuren seiner Spuren. `project` ist von
/// [`edit_project`].
pub fn with_layers(project: &Project, range: &TimeRange) -> TimeRange {
    let tracks = range
        .tracks
        .iter()
        .flat_map(|&id| std::iter::once(id).chain(project.layers(id).map(|t| t.id)))
        .collect();
    TimeRange {
        tracks,
        ..range.clone()
    }
}

/// Der Bereich ohne verdeckte Unterspuren, wie die Zeitleiste ihn zeigt.
pub fn visible(project: &Project, mut range: TimeRange) -> TimeRange {
    range
        .tracks
        .retain(|&id| project.track(id).is_none_or(|t| t.parent.is_none()));
    range
}

/// Die Striche in der Zeile der Hauptspur `main` (Oberkante `top`, Höhe `height`): je verdeckter
/// Lage eine dünne Linie am unteren Rand über die Länge ihrer Clips und Takes, in ihrer Farbe.
/// Gewählte Clips (`selected`) tragen die Farbe `lit` der Auswahl.
pub fn layer_marks(
    hidden: &[Track],
    main: TrackId,
    viewport: &Viewport,
    top: f32,
    height: f32,
    (selected, lit): (&[ClipId], Rgb),
) -> Vec<(Rect, Rgb)> {
    let layers: Vec<&Track> = hidden.iter().filter(|t| t.parent == Some(main)).collect();
    let rows = layers.len().min(MARK_ROWS);
    let mut marks = Vec::new();
    for (i, layer) in layers.iter().enumerate() {
        let row = i.min(MARK_ROWS - 1);
        let y = top + height - 1.0 - (rows - row) as f32 * MARK_PITCH + (MARK_PITCH - MARK_H);
        let clips = layer.clips.iter().map(|c| {
            let color = if selected.contains(&c.id) {
                lit
            } else {
                layer.color
            };
            (c.start, c.end(), color)
        });
        let groups = layer
            .take_groups
            .iter()
            .map(|g| (g.start, g.end(), layer.color));
        for (start, end, color) in clips.chain(groups) {
            let x = viewport.tick_to_x(start) as f32;
            let w = (viewport.tick_to_x(end) as f32 - x).max(1.0);
            marks.push((Rect::new(x, y, w, MARK_H), color));
        }
    }
    marks
}

#[cfg(test)]
#[path = "family_tests.rs"]
mod tests;
