//! Ziel der Live Noten (ADR 0045, ADR 0081): welche Spuren sie spielen und wann deren Stimmen
//! enden.
//!
//! Reine Logik ohne gpui. Sind MIDI Spuren scharf, spielen sie alle. Sonst ist das Ziel die Spur
//! der geöffneten Piano Roll, sonst die gewählte MIDI Spur. Fällt eine Spur aus den Zielen, klingen
//! ihre Stimmen aus, bevor die Note auf den neuen beginnt. Der Router merkt sich die Spuren als
//! [`TrackId`], der Index in `Project::tracks` wird bei jeder Note neu bestimmt, ein Einfügen oder
//! Löschen verschiebt ihn.

use rustdaw_model::{Project, TrackId, TrackKind};

use crate::link::LiveMsg;
use crate::song::midi_take::armed_midi_tracks;

/// Merkt sich, auf welchen Spuren zuletzt live gespielt wurde.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LiveRouter {
    sent: Vec<TrackId>,
}

/// Die Ziele der live gespielten Noten: die scharfen MIDI Spuren, ohne solche [`target_of`].
pub fn live_targets(
    project: &Project,
    open: Option<TrackId>,
    selected: Option<TrackId>,
) -> Vec<TrackId> {
    let armed = armed_midi_tracks(project);
    if armed.is_empty() {
        target_of(project, open, selected).into_iter().collect()
    } else {
        armed
    }
}

/// Das Ziel: die Spur der geöffneten Piano Roll, sonst die gewählte Spur, wenn sie eine MIDI Spur
/// ist.
pub fn target_of(
    project: &Project,
    open: Option<TrackId>,
    selected: Option<TrackId>,
) -> Option<TrackId> {
    let is_track = |id: &TrackId| project.tracks.iter().any(|t| t.id == *id);
    match open {
        Some(id) => Some(id).filter(is_track),
        None => selected.filter(|id| {
            project
                .track(*id)
                .is_some_and(|t| matches!(t.kind, TrackKind::Midi))
        }),
    }
}

/// Index der Spur in `Project::tracks`.
fn index_of(project: &Project, id: TrackId) -> Option<usize> {
    project.tracks.iter().position(|t| t.id == id)
}

impl LiveRouter {
    /// Neuer Router ohne Ziel.
    pub fn new() -> Self {
        Self::default()
    }

    /// Eine Taste oder ein Eingang spielt (`velocity` > 0) oder lässt los (0) auf `targets`.
    /// Liefert, was die Engine bekommt: zuerst das Ausklingen der Spuren, die keine Ziele mehr
    /// sind, dann die Note für jedes Ziel. Spuren, die es nicht mehr gibt, zählen nicht.
    pub fn note(
        &mut self,
        project: &Project,
        targets: &[TrackId],
        pitch: u8,
        velocity: u8,
    ) -> Vec<LiveMsg> {
        let mut out: Vec<LiveMsg> = self
            .sent
            .iter()
            .filter(|id| !targets.contains(id))
            .filter_map(|id| index_of(project, *id))
            .map(|track| LiveMsg::AllOff { track })
            .collect();
        self.sent = targets.to_vec();
        out.extend(
            targets
                .iter()
                .filter_map(|id| index_of(project, *id))
                .map(|track| {
                    if velocity > 0 {
                        LiveMsg::On {
                            track,
                            pitch,
                            velocity,
                        }
                    } else {
                        LiveMsg::Off { track, pitch }
                    }
                }),
        );
        out
    }

    /// Alle Stimmen der zuletzt gespielten Spuren klingen aus (Tastaturklavier aus, Fokus weg).
    pub fn stop(&mut self, project: &Project) -> Vec<LiveMsg> {
        std::mem::take(&mut self.sent)
            .into_iter()
            .filter_map(|id| index_of(project, id))
            .map(|track| LiveMsg::AllOff { track })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustdaw_model::{Rgb, Track};

    fn project() -> Project {
        let mut p = Project::new("t");
        for (i, kind) in [TrackKind::Audio, TrackKind::Midi, TrackKind::Midi]
            .into_iter()
            .enumerate()
        {
            let id = p.next_track_id();
            p.tracks
                .push(Track::new(id, format!("t{i}"), Rgb(1, 2, 3), kind));
        }
        p
    }

    fn id(p: &Project, i: usize) -> TrackId {
        p.tracks[i].id
    }

    #[test]
    fn the_open_piano_roll_wins_over_the_selection() {
        let p = project();
        assert_eq!(
            target_of(&p, Some(id(&p, 1)), Some(id(&p, 2))),
            Some(id(&p, 1))
        );
        assert_eq!(target_of(&p, None, Some(id(&p, 2))), Some(id(&p, 2)));
    }

    #[test]
    fn an_audio_selection_or_a_missing_track_is_no_target() {
        let p = project();
        assert_eq!(target_of(&p, None, Some(id(&p, 0))), None);
        assert_eq!(target_of(&p, None, Some(TrackId(99))), None);
        assert_eq!(target_of(&p, Some(TrackId(99)), None), None);
        assert_eq!(target_of(&p, None, None), None);
    }

    #[test]
    fn notes_go_to_the_index_of_the_target_track() {
        let p = project();
        let mut r = LiveRouter::new();
        let t = [id(&p, 2)];
        assert_eq!(
            r.note(&p, &t, 60, 100),
            [LiveMsg::On {
                track: 2,
                pitch: 60,
                velocity: 100
            }]
        );
        assert_eq!(
            r.note(&p, &t, 60, 0),
            [LiveMsg::Off {
                track: 2,
                pitch: 60
            }]
        );
    }

    #[test]
    fn a_new_target_releases_the_old_track_first() {
        let p = project();
        let mut r = LiveRouter::new();
        r.note(&p, &[id(&p, 1)], 60, 100);
        assert_eq!(
            r.note(&p, &[id(&p, 2)], 62, 90),
            [
                LiveMsg::AllOff { track: 1 },
                LiveMsg::On {
                    track: 2,
                    pitch: 62,
                    velocity: 90
                }
            ]
        );
        // Dasselbe Ziel noch einmal: kein erneutes Ausklingen.
        assert_eq!(r.note(&p, &[id(&p, 2)], 64, 90).len(), 1);
    }

    #[test]
    fn losing_the_target_releases_and_plays_nothing() {
        let p = project();
        let mut r = LiveRouter::new();
        r.note(&p, &[id(&p, 1)], 60, 100);
        assert_eq!(r.note(&p, &[], 60, 0), [LiveMsg::AllOff { track: 1 }]);
        assert!(r.note(&p, &[], 62, 100).is_empty());
    }

    #[test]
    fn stop_releases_the_last_track_once() {
        let p = project();
        let mut r = LiveRouter::new();
        assert!(r.stop(&p).is_empty(), "noch nichts gespielt");
        r.note(&p, &[id(&p, 1)], 60, 100);
        assert_eq!(r.stop(&p), [LiveMsg::AllOff { track: 1 }]);
        assert!(r.stop(&p).is_empty());
    }

    #[test]
    fn a_deleted_old_track_needs_no_release() {
        let mut p = project();
        let mut r = LiveRouter::new();
        r.note(&p, &[id(&p, 1)], 60, 100);
        let gone = p.tracks.remove(1).id;
        assert_ne!(gone, id(&p, 1));
        assert!(r.stop(&p).is_empty());
    }

    #[test]
    fn armed_midi_tracks_take_the_notes_from_piano_roll_and_selection() {
        let mut p = project();
        let (open, selected) = (Some(id(&p, 1)), Some(id(&p, 2)));
        // Ohne scharfe MIDI Spur bleibt es beim Ziel wie bisher, auch mit scharfer Audio Spur.
        p.tracks[0].rec_arm = true;
        assert_eq!(live_targets(&p, open, selected), [id(&p, 1)]);
        assert_eq!(live_targets(&p, None, None), []);
        p.tracks[2].rec_arm = true;
        assert_eq!(live_targets(&p, open, selected), [id(&p, 2)]);
        p.tracks[1].rec_arm = true;
        assert_eq!(live_targets(&p, None, None), [id(&p, 1), id(&p, 2)]);
    }

    #[test]
    fn every_target_plays_and_only_a_dropped_one_is_released() {
        let p = project();
        let mut r = LiveRouter::new();
        let (a, b) = (id(&p, 1), id(&p, 2));
        let on = |track| LiveMsg::On {
            track,
            pitch: 60,
            velocity: 90,
        };
        assert_eq!(r.note(&p, &[a], 60, 90), [on(1)]);
        // Dazugeschaltet, während die Taste hält: die alte Spur bleibt stehen.
        assert_eq!(r.note(&p, &[a, b], 60, 90), [on(1), on(2)]);
        // Die erste fällt weg: sie klingt aus, das Loslassen geht an die andere.
        assert_eq!(
            r.note(&p, &[b], 60, 0),
            [
                LiveMsg::AllOff { track: 1 },
                LiveMsg::Off {
                    track: 2,
                    pitch: 60
                }
            ]
        );
        assert_eq!(r.stop(&p), [LiveMsg::AllOff { track: 2 }]);
    }
}
