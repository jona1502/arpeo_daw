//! Spurzeilen, die statt ihrer Clips eine Automationskurve zeigen (ADR 0086), ohne gpui.
//!
//! Die Zeitleiste arbeitet dort mit einer Kopie der Spur ohne Clips und Takes (nichts lässt
//! sich unsichtbar greifen, wählen oder hineinziehen) mit genau dieser Lane. Songlänge und
//! Übersicht lesen weiter das volle Projekt.

use std::collections::HashMap;
use std::sync::Arc;

use rustdaw_model::{AutoLane, Project, TrackId, TrackKind};

/// Das Projekt, mit dem die Zeitleiste arbeitet. Ohne Kurven in Zeilen ist es `full` selbst.
pub fn blank_rows(full: &Arc<Project>, lanes: &HashMap<TrackId, AutoLane>) -> Arc<Project> {
    if !full.tracks.iter().any(|t| lanes.contains_key(&t.id)) {
        return full.clone();
    }
    let mut project = (**full).clone();
    for track in &mut project.tracks {
        if let Some(lane) = lanes.get(&track.id) {
            track.clips.clear();
            track.take_groups.clear();
            // Send Spuren nehmen keine Clips auf, so landet dort auch kein gezogener.
            track.kind = TrackKind::Bus;
            track.lanes = vec![lane.clone()];
        }
    }
    Arc::new(project)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustdaw_model::{AutoTarget, LaneId, Rgb, Track};

    #[test]
    fn rows_with_a_curve_lose_their_clips_others_stay() {
        let mut p = Project::new("t");
        for name in ["A", "B"] {
            let id = p.next_track_id();
            p.tracks
                .push(Track::new(id, name, Rgb(0, 0, 0), TrackKind::Audio));
        }
        let full = Arc::new(p);
        assert!(Arc::ptr_eq(&blank_rows(&full, &HashMap::new()), &full));
        let a = full.tracks[0].id;
        let lane = AutoLane::new(LaneId(1), AutoTarget::TrackVolume(a));
        let out = blank_rows(&full, &HashMap::from([(a, lane.clone())]));
        assert_eq!(out.tracks[0].kind, TrackKind::Bus);
        assert_eq!(out.tracks[0].lanes, vec![lane]);
        assert_eq!(out.tracks[1], full.tracks[1]);
    }
}
