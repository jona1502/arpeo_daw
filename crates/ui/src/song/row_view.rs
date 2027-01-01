//! Die "Ansicht" einer großen Spurzeile ohne gpui (ADR 0086): Wellenform oder Noten, oder die
//! Kurve eines Automationsziels in der Zeile selbst.
//!
//! Die Wahl ist Zustand der Ansicht ([`LanesShown`]). Ein Ziel ohne Lane zeigt eine gedachte,
//! leere Lane ([`virtual_lane`]): erst der erste Punkt oder ein anderer Modus legt die Lane im
//! Projekt an, als ein Undo Schritt.

use crate::i18n::SongKey;
use std::collections::HashMap;

use rustdaw_model::{AutoLane, AutoMode, AutoTarget, LaneId, Project, Track, TrackId, TrackKind};

use crate::song::lane_rows::{LanesShown, visible_lanes};
use crate::timeline::lane_target::{LaneOwner, describe, head_label, lanes_of};
use crate::timeline::plugin_params::PluginParams;

/// Ab hier liegen die Kennungen der gedachten Lanes, echte zählen von 0 hoch.
pub const VIRTUAL_LANE_BASE: u32 = 0x8000_0000;

/// Die gedachte, leere Lane für das Ziel in der Zeile der Spur `track`.
pub fn virtual_lane(track: TrackId, target: AutoTarget) -> AutoLane {
    AutoLane::new(LaneId(VIRTUAL_LANE_BASE.wrapping_add(track.0)), target)
}

/// Ob die Lane nur gedacht ist.
pub fn is_virtual(lane: LaneId) -> bool {
    lane.0 >= VIRTUAL_LANE_BASE
}

/// Die Kurven, die in Spurzeilen stehen: je Spur die vorhandene Lane des Ziels oder eine
/// gedachte.
pub fn inline_lanes(project: &Project, shown: &LanesShown) -> HashMap<TrackId, AutoLane> {
    project
        .tracks
        .iter()
        .filter_map(|track| {
            let target = shown.inline_target(track)?;
            let lane = track
                .lanes
                .iter()
                .find(|l| l.target == target)
                .cloned()
                .unwrap_or_else(|| virtual_lane(track.id, target));
            Some((track.id, lane))
        })
        .collect()
}

/// Ein Eintrag der Auswahl "Ansicht".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ViewOption {
    /// `None` ist Wellenform oder Noten.
    pub target: Option<AutoTarget>,
    /// Beschriftung.
    pub label: String,
}

/// Name der Ansicht mit dem Ziel `target`.
pub fn view_label(
    project: &Project,
    params: &PluginParams,
    track: &Track,
    target: Option<AutoTarget>,
) -> String {
    match target {
        Some(target) => head_label(&describe(project, params, target)),
        None if track.kind == TrackKind::Midi => SongKey::Notes.t().to_owned(),
        None => SongKey::Waveform.t().to_owned(),
    }
}

/// Die Auswahl der Spur: Wellenform oder Noten (nicht bei Send Spuren, sie haben keine Clips),
/// Lautstärke, Pan und die Ziele ihrer weiteren Lanes.
pub fn view_options(project: &Project, params: &PluginParams, track: &Track) -> Vec<ViewOption> {
    let base = [
        AutoTarget::TrackVolume(track.id),
        AutoTarget::TrackPan(track.id),
    ];
    let more = visible_lanes(track)
        .map(|l| l.target)
        .filter(|t| !base.contains(t));
    (track.kind != TrackKind::Bus)
        .then_some(None)
        .into_iter()
        .chain(base.into_iter().map(Some))
        .chain(more.map(Some))
        .map(|target| ViewOption {
            target,
            label: view_label(project, params, track, target),
        })
        .collect()
}

/// Der Modus der Lane des Ziels, ohne Lane `Read` (so entsteht eine neue Lane).
pub fn mode_of(project: &Project, owner: LaneOwner, target: AutoTarget) -> AutoMode {
    lanes_of(project, owner)
        .iter()
        .find(|l| l.target == target)
        .map_or(AutoMode::Read, |l| l.mode)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustdaw_model::Rgb;

    fn project() -> (Project, TrackId, TrackId) {
        let mut p = Project::new("t");
        let audio = p.next_track_id();
        p.tracks
            .push(Track::new(audio, "A", Rgb(0, 0, 0), TrackKind::Audio));
        let bus = p.next_track_id();
        p.tracks
            .push(Track::new(bus, "B", Rgb(0, 0, 0), TrackKind::Bus));
        (p, audio, bus)
    }

    fn shown() -> LanesShown {
        let (p, ..) = project();
        let mut shown = LanesShown::default();
        shown.follow_rows(&Default::default(), &p);
        shown
    }

    #[test]
    fn a_send_track_shows_its_volume_and_has_no_waveform() {
        let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
        let (p, audio, bus) = project();
        let lanes = inline_lanes(&p, &shown());
        assert_eq!(lanes.get(&audio), None);
        assert_eq!(
            lanes.get(&bus).map(|l| l.target),
            Some(AutoTarget::TrackVolume(bus))
        );
        let params = PluginParams::default();
        let labels: Vec<String> = view_options(&p, &params, &p.tracks[1])
            .into_iter()
            .map(|o| o.label)
            .collect();
        assert_eq!(labels, ["Lautstärke", "Pan"]);
        let first = &view_options(&p, &params, &p.tracks[0])[0];
        assert_eq!((first.target, first.label.as_str()), (None, "Wellenform"));
    }

    #[test]
    fn a_view_uses_the_existing_lane_else_an_imagined_one() {
        let (mut p, audio, _) = project();
        let mut shown = shown();
        shown.set_view(audio, Some(AutoTarget::TrackPan(audio)));
        let lane = inline_lanes(&p, &shown)
            .remove(&audio)
            .expect("gedachte Lane");
        assert!(is_virtual(lane.id));
        let id = p.next_lane_id();
        p.tracks[0]
            .lanes
            .push(AutoLane::new(id, AutoTarget::TrackPan(audio)));
        let lane = inline_lanes(&p, &shown).remove(&audio).expect("echte Lane");
        assert_eq!(lane.id, id);
        assert!(!is_virtual(id));
    }

    #[test]
    fn low_rows_show_no_curve() {
        let (p, ..) = project();
        let mut rows = crate::song::track_layout::Collapsed::default();
        rows.set_low(true);
        let mut shown = LanesShown::default();
        shown.follow_rows(&rows, &p);
        assert!(inline_lanes(&p, &shown).is_empty());
    }
}
