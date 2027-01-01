//! Reiter, Ausgangsfilter und Bus Wahl des Vollbild Mixers ohne gpui.
//!
//! Der Filter "Output" zeigt für einen Bus die Spuren, deren Ausgang (`Track::output`) auf ihn
//! zeigt, und den Bus selbst. Die Wahl "Bus" bestimmt, welcher Bus im Reiter Sends hervorgehoben wird.

use crate::i18n::SongKey;
use rustdaw_model::{Project, SEND_SLOTS, Track, TrackId, TrackKind};

use crate::mixer::full::layout::INSERT_SLOTS;
use crate::mixer::strip::strip_order;

/// Ein Reiter der oberen Leiste.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MixerTab {
    /// Alles kompakt, wie im Entwurf.
    #[default]
    Channels,
    /// Alle zehn Insert Plätze, keine Sends.
    Inserts,
    /// Alle Sends, keine Inserts, der gewählte Bus hervorgehoben.
    Sends,
    /// Ausgang und Send Ziele als Pfeile, keine Inserts.
    Routing,
}

impl MixerTab {
    /// Alle Reiter in der Reihenfolge der Leiste.
    pub const ALL: [MixerTab; 4] = [
        MixerTab::Channels,
        MixerTab::Inserts,
        MixerTab::Sends,
        MixerTab::Routing,
    ];

    /// Beschriftung, wie im Entwurf englisch.
    pub fn label(self) -> &'static str {
        match self {
            MixerTab::Channels => SongKey::TabChannels.t(),
            MixerTab::Inserts => SongKey::Inserts.t(),
            MixerTab::Sends => SongKey::Sends.t(),
            MixerTab::Routing => SongKey::Routing.t(),
        }
    }
}

/// Wie viele Zeilen ein Abschnitt des Kanalzugs zeigt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rows {
    /// Abschnitt fehlt.
    Hidden,
    /// Höchstens so viele Zeilen, der Rest als "+n".
    Compact(usize),
    /// Alle Plätze (zehn) und die Zeile "+".
    All,
}

/// Welche Abschnitte ein Kanalzug im Reiter zeigt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sections {
    /// Insert Liste.
    pub inserts: Rows,
    /// Send Liste.
    pub sends: Rows,
    /// Sends als Pfeile zu ihrem Ziel (Reiter Routing).
    pub arrows: bool,
    /// Sends auf den gewählten Bus hervorheben (Reiter Sends).
    pub highlight_bus: bool,
}

/// Die Abschnitte des Kanalzugs für den Reiter.
pub fn sections(tab: MixerTab) -> Sections {
    let (inserts, sends) = match tab {
        // Höchstzahlen, wie viele Zeilen wirklich passen, rechnet `layout::fit`.
        MixerTab::Channels => (Rows::Compact(INSERT_SLOTS), Rows::Compact(SEND_SLOTS)),
        MixerTab::Inserts => (Rows::All, Rows::Hidden),
        MixerTab::Sends | MixerTab::Routing => (Rows::Hidden, Rows::All),
    };
    Sections {
        inserts,
        sends,
        arrows: tab == MixerTab::Routing,
        highlight_bus: tab == MixerTab::Sends,
    }
}

/// Der Filter "Output" der oberen Leiste.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum OutputFilter {
    /// Alle Kanalzüge.
    #[default]
    All,
    /// Nur der Bus und die Spuren, die in ihn ausgeben.
    Bus(TrackId),
}

/// Beschriftung für alle Kanalzüge, wie im Entwurf.
pub const ALL_CHANNELS: SongKey = SongKey::AllChannels;

/// Die Bus Spuren in der Reihenfolge des Mixers.
pub fn buses(project: &Project) -> Vec<TrackId> {
    strip_order(project)
        .into_iter()
        .filter(|id| project.track(*id).is_some_and(is_bus))
        .collect()
}

/// Die Einträge des Filters: alle Kanalzüge, dann jeder Bus.
pub fn filter_options(project: &Project) -> Vec<OutputFilter> {
    std::iter::once(OutputFilter::All)
        .chain(buses(project).into_iter().map(OutputFilter::Bus))
        .collect()
}

/// Der Filter, der noch gilt: ein Bus, den es nicht mehr gibt, wird zu "alle".
pub fn resolve_filter(project: &Project, filter: OutputFilter) -> OutputFilter {
    match filter {
        OutputFilter::Bus(id) if project.track(id).is_some_and(is_bus) => filter,
        _ => OutputFilter::All,
    }
}

/// Beschriftung eines Filters: [`ALL_CHANNELS`] oder der Name des Busses.
pub fn filter_label(project: &Project, filter: OutputFilter) -> String {
    match resolve_filter(project, filter) {
        OutputFilter::Bus(id) => project
            .track(id)
            .map_or_else(|| ALL_CHANNELS.t().to_string(), |t| t.name.clone()),
        OutputFilter::All => ALL_CHANNELS.t().to_string(),
    }
}

/// Ob die Spur einen Send auf `bus` hat (auch stumm).
pub fn sends_to(track: &Track, bus: TrackId) -> bool {
    track.sends.iter().any(|s| s.target == Some(bus))
}

/// Die sichtbaren Kanalzüge von links nach rechts (ohne Master).
pub fn visible_strips(project: &Project, filter: OutputFilter) -> Vec<TrackId> {
    let order = strip_order(project);
    match resolve_filter(project, filter) {
        OutputFilter::All => order,
        OutputFilter::Bus(bus) => order
            .into_iter()
            .filter(|id| {
                // Eine Unterspur klingt durch ihre Hauptspur und folgt deren Ausgang.
                let root = project.family_root(*id);
                *id == bus || project.track(root).is_some_and(|t| t.output == Some(bus))
            })
            .collect(),
    }
}

/// Der gewählte Bus: `chosen`, solange es ihn als Bus gibt, sonst der erste Bus.
pub fn resolve_bus(project: &Project, chosen: Option<TrackId>) -> Option<TrackId> {
    chosen
        .filter(|id| project.track(*id).is_some_and(is_bus))
        .or_else(|| buses(project).first().copied())
}

/// Beschriftung der Bus Wahl: Name des Busses oder "—" ohne Bus.
pub fn bus_label(project: &Project, bus: Option<TrackId>) -> String {
    bus.and_then(|id| project.track(id))
        .map_or_else(|| "—".to_string(), |t| t.name.clone())
}

/// Ob ein Bus Kanalzug (für die Farbe der Kopfzeile und den Ausgang).
pub fn is_bus(track: &Track) -> bool {
    track.kind == TrackKind::Bus
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustdaw_model::Rgb;

    fn add(p: &mut Project, name: &str, kind: TrackKind) -> TrackId {
        let id = p.next_track_id();
        p.tracks.push(Track::new(id, name, Rgb(1, 2, 3), kind));
        id
    }

    fn send(p: &mut Project, from: TrackId, slot: usize, to: TrackId) {
        if let Some(t) = p.track_mut(from) {
            t.sends[slot].target = Some(to);
        }
    }

    /// Drums, Bass, Room (Bus), Delay (Bus); Drums sendet auf Room.
    fn project() -> (Project, [TrackId; 4]) {
        let mut p = Project::new("T");
        let drums = add(&mut p, "Drums", TrackKind::Audio);
        let room = add(&mut p, "Room", TrackKind::Bus);
        let bass = add(&mut p, "Bass", TrackKind::Midi);
        let delay = add(&mut p, "Delay", TrackKind::Bus);
        send(&mut p, drums, 3, room);
        (p, [drums, bass, room, delay])
    }

    #[test]
    fn tabs_have_the_design_labels_in_order() {
        let labels: Vec<_> = MixerTab::ALL.iter().map(|t| t.label()).collect();
        assert_eq!(labels, ["Channels", "Inserts", "Sends", "Routing"]);
        assert_eq!(MixerTab::default(), MixerTab::Channels);
    }

    #[test]
    fn channels_is_compact_and_the_other_tabs_focus_one_section() {
        let c = sections(MixerTab::Channels);
        assert_eq!(c.inserts, Rows::Compact(INSERT_SLOTS));
        assert_eq!(c.sends, Rows::Compact(SEND_SLOTS));
        assert!(!c.arrows && !c.highlight_bus);
        let i = sections(MixerTab::Inserts);
        assert_eq!((i.inserts, i.sends), (Rows::All, Rows::Hidden));
        let s = sections(MixerTab::Sends);
        assert_eq!((s.inserts, s.sends), (Rows::Hidden, Rows::All));
        assert!(s.highlight_bus && !s.arrows);
        let r = sections(MixerTab::Routing);
        assert_eq!((r.inserts, r.sends), (Rows::Hidden, Rows::All));
        assert!(r.arrows && !r.highlight_bus);
    }

    #[test]
    fn buses_follow_the_mixer_order() {
        let (p, [_, _, room, delay]) = project();
        assert_eq!(buses(&p), vec![room, delay]);
        assert!(buses(&Project::new("Leer")).is_empty());
    }

    #[test]
    fn filter_offers_all_then_every_bus_with_labels() {
        let (p, [_, _, room, delay]) = project();
        assert_eq!(
            filter_options(&p),
            vec![
                OutputFilter::All,
                OutputFilter::Bus(room),
                OutputFilter::Bus(delay)
            ]
        );
        assert_eq!(filter_label(&p, OutputFilter::All), ALL_CHANNELS.t());
        assert_eq!(filter_label(&p, OutputFilter::Bus(room)), "Room");
        assert_eq!(
            filter_options(&Project::new("Leer")),
            vec![OutputFilter::All]
        );
    }

    #[test]
    fn vanished_or_non_bus_filter_falls_back_to_all() {
        let (p, [drums, _, room, _]) = project();
        assert_eq!(
            resolve_filter(&p, OutputFilter::Bus(room)),
            OutputFilter::Bus(room)
        );
        assert_eq!(
            resolve_filter(&p, OutputFilter::Bus(drums)),
            OutputFilter::All
        );
        assert_eq!(
            resolve_filter(&p, OutputFilter::Bus(TrackId(99))),
            OutputFilter::All
        );
        assert_eq!(
            filter_label(&p, OutputFilter::Bus(TrackId(99))),
            ALL_CHANNELS.t()
        );
    }

    #[test]
    fn all_shows_every_strip_buses_last() {
        let (p, [drums, bass, room, delay]) = project();
        assert_eq!(
            visible_strips(&p, OutputFilter::All),
            vec![drums, bass, room, delay]
        );
    }

    #[test]
    fn bus_filter_shows_the_tracks_routed_to_it_and_itself() {
        let (mut p, [drums, bass, room, delay]) = project();
        // Drums hat nur einen Send auf Room, das ist kein Ausgang.
        assert_eq!(visible_strips(&p, OutputFilter::Bus(room)), vec![room]);
        for (from, to) in [(drums, room), (delay, room), (bass, delay)] {
            if let Some(t) = p.track_mut(from) {
                t.output = Some(to);
            }
        }
        assert_eq!(
            visible_strips(&p, OutputFilter::Bus(room)),
            vec![drums, room, delay]
        );
        assert_eq!(
            visible_strips(&p, OutputFilter::Bus(delay)),
            vec![bass, delay]
        );
        // Ein verschwundener Bus zeigt alles.
        assert_eq!(visible_strips(&p, OutputFilter::Bus(TrackId(99))).len(), 4);
    }

    #[test]
    fn bus_choice_keeps_a_valid_bus_or_takes_the_first() {
        let (p, [drums, _, room, delay]) = project();
        assert_eq!(resolve_bus(&p, Some(delay)), Some(delay));
        assert_eq!(resolve_bus(&p, None), Some(room));
        assert_eq!(resolve_bus(&p, Some(drums)), Some(room));
        assert_eq!(resolve_bus(&p, Some(TrackId(99))), Some(room));
        assert_eq!(resolve_bus(&Project::new("Leer"), None), None);
        assert_eq!(bus_label(&p, Some(delay)), "Delay");
        assert_eq!(bus_label(&p, None), "—");
    }

    #[test]
    fn bus_kind_is_detected() {
        let (p, [drums, _, room, _]) = project();
        assert!(is_bus(p.track(room).expect("room")));
        assert!(!is_bus(p.track(drums).expect("drums")));
    }
}
