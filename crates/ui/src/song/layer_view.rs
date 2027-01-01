//! Unterspuren sichtbar (ADR 0096), ohne gpui: was Spurliste, Zeitleiste und Mixer über eine
//! Familie zeigen.

use crate::i18n::{SongKey, SongMsg};
use rustdaw_model::{Project, TrackId};

use crate::song::lane_rows::LanesShown;
use crate::song::track_ops::display_order;

/// So weit rückt eine Unterspur ein.
pub const LAYER_INDENT: f32 = 16.0;

/// Zahl der Unterspuren der Hauptspur.
#[must_use]
pub fn layer_count(project: &Project, root: TrackId) -> usize {
    project.layers(root).count()
}

/// Name der Hauptspur einer Unterspur, `None` für jede andere Spur.
#[must_use]
pub fn main_name(project: &Project, track: TrackId) -> Option<&str> {
    let root = project.track(track)?.parent?;
    project.track(root).map(|t| t.name.as_str())
}

/// Der ruhige Hinweis statt der Plätze: "über Vocal".
#[must_use]
pub fn over_hint(project: &Project, track: TrackId) -> Option<String> {
    main_name(project, track).map(|name| {
        SongMsg::Via {
            name: &name.to_string(),
        }
        .text()
    })
}

/// Ob die Unterspur die letzte ihrer Familie ist: dort endet die Verbindungslinie.
#[must_use]
pub fn is_last_layer(project: &Project, track: TrackId) -> bool {
    let root = project.track(track).and_then(|t| t.parent);
    root.is_some_and(|root| project.layers(root).last().is_some_and(|t| t.id == track))
}

/// Die Zahl neben dem Pfeil der Hauptspur, leer, solange die Unterspuren offen liegen.
#[must_use]
pub fn fold_label(count: usize, folded: bool) -> String {
    if folded {
        format!("+{count}")
    } else {
        String::new()
    }
}

/// Teilt "Lead Vocal 2" in "Lead Vocal" und " 2": wird der Platz knapp, kürzt nur der erste
/// Teil, sonst sähen Haupt- und Unterspur gleich aus. Ohne Nummer am Ende ist der zweite leer.
#[must_use]
pub fn split_number(name: &str) -> (&str, &str) {
    let base = name.trim_end_matches(|c: char| c.is_ascii_digit());
    let stem = base.trim_end();
    if base.len() == name.len() || stem.len() == base.len() || stem.is_empty() {
        return (name, "");
    }
    name.split_at(stem.len())
}

/// Aufzählung wie "a, b und c".
fn list(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [first @ .., last] => format!("{} {} {last}", first.join(", "), SongKey::And.t()),
    }
}

/// Die Statuszeile beim Start einer Aufnahme auf Unterspuren, `None` ohne Unterspur unter
/// `targets`.
#[must_use]
pub fn recording_status(project: &Project, targets: &[TrackId]) -> Option<String> {
    let mut names = Vec::new();
    let mut mains: Vec<&str> = Vec::new();
    for &id in targets {
        let (Some(track), Some(main)) = (project.track(id), main_name(project, id)) else {
            continue;
        };
        names.push(track.name.as_str());
        if !mains.contains(&main) {
            mains.push(main);
        }
    }
    let kind = match names.len() {
        0 => return None,
        1 => SongKey::SubTrack.t(),
        _ => SongKey::SubTracks.t(),
    };
    Some(
        SongMsg::RecordsOn {
            names: &list(&names),
            kind,
            mains: &list(&mains),
        }
        .text(),
    )
}

/// Die Spuren der Spurliste von oben nach unten, ohne eingeklappte Unterspuren.
#[must_use]
pub fn visible_order(project: &Project, shown: &LanesShown) -> Vec<TrackId> {
    let mut order = display_order(project);
    order.retain(|id| project.track(*id).is_some_and(|t| !shown.hides(t)));
    order
}

#[cfg(test)]
#[path = "layer_view_tests.rs"]
mod tests;
