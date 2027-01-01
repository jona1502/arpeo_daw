use super::*;
use crate::{
    InputChannels, PluginCables, PluginRef, Project, ProjectDocument, ProjectError, Repair, Rgb,
    RouteError, Send, Slot, Track, TrackId, TrackKind,
};

const VOCAL: TrackId = TrackId(0);
const TAKE2: TrackId = TrackId(1);
const TAKE3: TrackId = TrackId(2);
const KEYS: TrackId = TrackId(3);
const HALL: TrackId = TrackId(4);
const GUITAR: TrackId = TrackId(5);
const GONE: TrackId = TrackId(99);

/// Vocal mit zwei Unterspuren, Keys (MIDI), Hall (Bus) und Gitarre.
fn project() -> Project {
    let mut p = Project::new("t");
    for (name, kind, parent) in [
        ("Vocal", TrackKind::Audio, None),
        ("Vocal 2", TrackKind::Audio, Some(VOCAL)),
        ("Vocal 3", TrackKind::Audio, Some(VOCAL)),
        ("Keys", TrackKind::Midi, None),
        ("Hall", TrackKind::Bus, None),
        ("Gitarre", TrackKind::Audio, None),
    ] {
        let id = p.next_track_id();
        let mut track = Track::new(id, name, Rgb(1, 2, 3), kind);
        track.parent = parent;
        p.tracks.push(track);
    }
    p
}

fn document() -> ProjectDocument {
    ProjectDocument {
        project: project(),
        ..ProjectDocument::default()
    }
}

fn set_parent(p: &mut Project, track: TrackId, parent: Option<TrackId>) {
    p.track_mut(track).expect("track").parent = parent;
}

fn parent_of(p: &Project, track: TrackId) -> Option<TrackId> {
    p.track(track).expect("track").parent
}

fn order(p: &Project) -> Vec<TrackId> {
    p.tracks.iter().map(|t| t.id).collect()
}

fn layer_ids(p: &Project, parent: TrackId) -> Vec<TrackId> {
    p.layers(parent).map(|t| t.id).collect()
}

fn send(target: TrackId) -> Send {
    Send {
        target: Some(target),
        ..Send::default()
    }
}

fn plugin(cables: PluginCables) -> Slot {
    Slot::Plugin {
        name: "P".into(),
        bypass: false,
        external: Some(PluginRef {
            id: "a.b".into(),
            path: "/x.clap".into(),
            instance: 1,
            instrument: false,
            cables: Box::new(cables),
        }),
        sidechain: None,
    }
}

#[test]
fn a_new_track_has_no_parent_and_the_field_is_left_out() {
    let mut track = Track::new(VOCAL, "a", Rgb(0, 0, 0), TrackKind::Audio);
    assert_eq!(track.parent, None);
    let text = serde_json::to_string(&track).expect("schreiben");
    assert!(!text.contains("parent"), "{text}");
    assert_eq!(serde_json::from_str::<Track>(&text).expect("lesen"), track);
    track.parent = Some(TrackId(7));
    let text = serde_json::to_string(&track).expect("schreiben");
    assert!(text.contains(r#""parent":7"#), "{text}");
    assert_eq!(serde_json::from_str::<Track>(&text).expect("lesen"), track);
}

#[test]
fn layers_and_family_root_name_the_family() {
    let p = project();
    assert_eq!(layer_ids(&p, VOCAL), [TAKE2, TAKE3]);
    assert!(layer_ids(&p, TAKE2).is_empty());
    assert!(layer_ids(&p, GUITAR).is_empty());
    assert!(layer_ids(&p, GONE).is_empty());
    for id in [VOCAL, TAKE2, TAKE3] {
        assert_eq!(p.family_root(id), VOCAL);
    }
    assert_eq!(p.family_root(GUITAR), GUITAR);
    assert_eq!(p.family_root(GONE), GONE);
}

#[test]
fn broken_links_do_not_hang_or_panic() {
    let mut p = project();
    set_parent(&mut p, TAKE2, Some(GONE));
    assert_eq!(p.family_root(TAKE2), TAKE2);
    set_parent(&mut p, VOCAL, Some(VOCAL));
    assert_eq!(p.family_root(VOCAL), VOCAL);
    assert_eq!(layer_ids(&p, VOCAL), [TAKE3], "nie die eigene Unterspur");
    set_parent(&mut p, VOCAL, Some(TAKE3));
    assert_eq!(p.family_root(VOCAL), TAKE3);
    assert_eq!(p.family_root(TAKE3), VOCAL);
    // Die Prüfungen über Ausgänge und Kabel enden trotz Kreis.
    assert!(p.feeds(VOCAL, TAKE3));
    assert!(!p.feeds(VOCAL, HALL));
}

#[test]
fn an_audio_track_without_own_chain_can_become_a_layer() {
    let p = project();
    assert_eq!(p.check_parent(GUITAR, Some(VOCAL)), Ok(()));
    assert_eq!(p.check_parent(TAKE2, Some(VOCAL)), Ok(()), "bleibt");
    assert_eq!(p.check_parent(TAKE2, Some(GUITAR)), Ok(()), "umhängen");
    for id in order(&p) {
        assert_eq!(p.check_parent(id, None), Ok(()));
    }
}

#[test]
fn only_one_level_of_audio_tracks_is_allowed() {
    let p = project();
    let check = |track, parent| p.check_parent(track, Some(parent));
    assert_eq!(check(GONE, VOCAL), Err(ParentError::UnknownTrack));
    assert_eq!(p.check_parent(GONE, None), Err(ParentError::UnknownTrack));
    assert_eq!(check(GUITAR, GONE), Err(ParentError::UnknownParent));
    assert_eq!(check(KEYS, VOCAL), Err(ParentError::NotAudio));
    assert_eq!(check(HALL, VOCAL), Err(ParentError::NotAudio));
    assert_eq!(check(GUITAR, KEYS), Err(ParentError::NotAudio));
    assert_eq!(check(GUITAR, HALL), Err(ParentError::NotAudio));
    assert_eq!(check(GUITAR, TAKE2), Err(ParentError::Nested));
    assert_eq!(check(VOCAL, GUITAR), Err(ParentError::Nested), "hat selbst");
    assert_eq!(check(GUITAR, GUITAR), Err(ParentError::Nested));
}

#[test]
fn a_track_with_inserts_sends_or_an_output_cannot_become_a_layer() {
    let chains: [fn(&mut Track); 3] = [
        |t| t.inserts[9] = Slot::built_in("Comp"),
        |t| t.sends[4] = send(HALL),
        |t| t.output = Some(HALL),
    ];
    for chain in chains {
        let mut p = project();
        chain(p.track_mut(GUITAR).expect("track"));
        assert_eq!(
            p.check_parent(GUITAR, Some(VOCAL)),
            Err(ParentError::HasOwnChain)
        );
    }
    // Ein freier Send Platz, Pegel, Pan und Eingang zählen nicht.
    let mut p = project();
    let guitar = p.track_mut(GUITAR).expect("track");
    guitar.sends[0].level_db = -6.0;
    guitar.volume_db = -3.0;
    guitar.pan = 0.5;
    guitar.input = Some(InputChannels::Mono(1));
    assert_eq!(p.check_parent(GUITAR, Some(VOCAL)), Ok(()));
}

#[test]
fn every_parent_error_has_a_short_german_reason() {
    for e in [
        ParentError::UnknownTrack,
        ParentError::UnknownParent,
        ParentError::NotAudio,
        ParentError::Nested,
        ParentError::HasOwnChain,
    ] {
        assert!(!e.to_string().is_empty(), "{e:?}");
    }
    assert_eq!(RouteError::SubTrack.to_string(), "sub-track");
}

#[test]
fn a_layer_has_no_output_of_its_own() {
    let p = project();
    assert_eq!(p.check_output(TAKE2, None), Ok(()));
    assert_eq!(p.check_output(TAKE2, Some(HALL)), Err(RouteError::SubTrack));
    assert_eq!(p.check_output(VOCAL, Some(HALL)), Ok(()));
}

#[test]
fn a_layer_feeds_its_parent_and_cables_respect_that() {
    let mut p = project();
    assert!(p.feeds(TAKE2, VOCAL));
    assert!(!p.feeds(VOCAL, TAKE2));
    p.track_mut(VOCAL).expect("track").output = Some(HALL);
    assert!(p.feeds(TAKE3, HALL), "über die Hauptspur");
    assert_eq!(p.check_plugin_output(VOCAL, TAKE2), Err(RouteError::Cycle));
    assert_eq!(p.check_sidechain(VOCAL, TAKE2), Ok(()), "mit dem Strom");
    let cables = PluginCables {
        sidechain: None,
        outputs: vec![Some(TAKE2)],
    };
    p.track_mut(VOCAL).expect("track").inserts[0] = plugin(cables);
    let vocal = p.track(VOCAL).expect("track");
    assert!(p.active_cables(vocal).is_empty(), "Kreis wirkt nicht");
}

#[test]
fn a_clean_family_needs_no_repair() {
    let mut doc = document();
    let before = doc.project.tracks.clone();
    assert_eq!(doc.repair(), []);
    assert_eq!(doc.project.tracks, before);
    assert_eq!(doc.check(), Ok(()));
}

#[test]
fn a_missing_or_unusable_parent_is_dropped_and_reported() {
    for (track, parent) in [
        (TAKE2, GONE),
        (TAKE2, TAKE2),
        (TAKE2, KEYS),
        (TAKE2, HALL),
        (KEYS, VOCAL),
        (HALL, VOCAL),
    ] {
        let mut doc = document();
        set_parent(&mut doc.project, track, Some(parent));
        let repairs = doc.repair();
        assert!(
            repairs.contains(&Repair::Parent(track)),
            "{track:?} unter {parent:?}: {repairs:?}"
        );
        assert_eq!(parent_of(&doc.project, track), None);
        assert_eq!(doc.project.tracks.len(), 6);
        assert_eq!(doc.check(), Ok(()));
        assert_eq!(doc.repair(), []);
    }
}

#[test]
fn a_layer_of_a_layer_and_loops_are_dropped() {
    let mut doc = document();
    set_parent(&mut doc.project, TAKE3, Some(TAKE2));
    assert_eq!(doc.repair(), [Repair::Parent(TAKE3)]);
    assert_eq!(parent_of(&doc.project, TAKE2), Some(VOCAL), "bleibt");
    assert_eq!(parent_of(&doc.project, TAKE3), None);

    let mut doc = document();
    set_parent(&mut doc.project, VOCAL, Some(TAKE2));
    doc.repair();
    assert!(doc.project.tracks.iter().all(|t| t.parent.is_none()));
    assert_eq!(doc.check(), Ok(()));
    assert_eq!(doc.repair(), []);
}

#[test]
fn a_layer_with_its_own_chain_becomes_a_normal_track_and_keeps_everything() {
    let chains: [fn(&mut Track); 3] = [
        |t| t.inserts[0] = Slot::built_in("EQ"),
        |t| t.sends[0] = send(HALL),
        |t| t.output = Some(HALL),
    ];
    for chain in chains {
        let mut doc = document();
        chain(doc.project.track_mut(TAKE2).expect("track"));
        let mut expected = doc.project.track(TAKE2).expect("track").clone();
        expected.parent = None;
        assert!(doc.repair().contains(&Repair::Parent(TAKE2)));
        assert_eq!(doc.project.track(TAKE2), Some(&expected));
        assert_eq!(doc.check(), Ok(()));
    }
}

#[test]
fn a_dangling_output_is_cleared_and_the_layer_stays() {
    let mut doc = document();
    doc.project.track_mut(TAKE2).expect("track").output = Some(GONE);
    assert_eq!(doc.repair(), [Repair::Output(TAKE2)]);
    assert_eq!(parent_of(&doc.project, TAKE2), Some(VOCAL));
}

#[test]
fn layers_are_sorted_behind_their_parent() {
    let mut doc = document();
    let tracks = &mut doc.project.tracks;
    // Vocal 2, Vocal, Keys, Hall, Gitarre, Vocal 3.
    tracks.swap(0, 1);
    let take3 = tracks.remove(2);
    tracks.push(take3);
    assert_eq!(
        doc.check(),
        Ok(()),
        "die Reihenfolge ist kein Fehler, nur unordentlich"
    );
    assert_eq!(doc.repair(), [Repair::Parent(TAKE2), Repair::Parent(TAKE3)]);
    assert_eq!(
        order(&doc.project),
        [VOCAL, TAKE2, TAKE3, KEYS, HALL, GUITAR]
    );
    assert_eq!(parent_of(&doc.project, TAKE3), Some(VOCAL));
    assert_eq!(doc.repair(), []);
}

#[test]
fn a_send_back_into_a_layer_unlinks_it_instead_of_blocking_the_file() {
    // Ein Send der Hauptspur auf ihre Unterspur, auch über einen Bus, wäre ein Kreis.
    for via_bus in [false, true] {
        let mut doc = document();
        if via_bus {
            doc.project.track_mut(VOCAL).expect("track").sends[0] = send(HALL);
            doc.project.track_mut(HALL).expect("track").sends[0] = send(TAKE2);
        } else {
            doc.project.track_mut(VOCAL).expect("track").sends[0] = send(TAKE2);
        }
        assert!(matches!(doc.check(), Err(ProjectError::RoutingCycle(_))));
        assert!(doc.repair().contains(&Repair::Parent(TAKE2)));
        assert_eq!(parent_of(&doc.project, TAKE2), None);
        assert_eq!(parent_of(&doc.project, TAKE3), Some(VOCAL), "bleibt");
        assert_eq!(doc.check(), Ok(()));
    }
}

#[test]
fn duplicate_ids_stay_an_error_and_no_track_is_lost() {
    let mut doc = document();
    let mut copy = doc.project.tracks[0].clone();
    copy.name = "Doppelt".into();
    doc.project.tracks.push(copy);
    let mut layer = doc.project.tracks[1].clone();
    layer.name = "Doppelte Lage".into();
    doc.project.tracks.insert(0, layer);
    doc.repair();
    assert_eq!(doc.project.tracks.len(), 8);
    assert!(matches!(doc.check(), Err(ProjectError::DuplicateTrack(_))));
}

#[test]
fn any_links_end_in_a_tidy_project() {
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    let mut below = move |n: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state % n
    };
    for seed in 0..500 {
        let mut doc = document();
        let count = doc.project.tracks.len() as u64;
        for i in 0..count as usize {
            let parent = below(count + 2);
            doc.project.tracks[i].parent = (parent <= count).then_some(TrackId(parent as u32));
            if below(6) == 0 {
                doc.project.tracks[i].sends[0] = send(TrackId(below(count) as u32));
                doc.project.tracks[i].output = None;
            }
            let j = below(count) as usize;
            doc.project.tracks.swap(i, j);
        }
        doc.repair();
        assert_eq!(doc.project.tracks.len(), count as usize, "Lauf {seed}");
        let p = &doc.project;
        let mut root = None;
        for t in &p.tracks {
            if let Some(parent) = t.parent {
                assert_eq!(root, Some(parent), "Lauf {seed}: Reihenfolge");
                assert_eq!(p.check_parent(t.id, Some(parent)), Ok(()), "Lauf {seed}");
            } else {
                root = Some(t.id);
            }
        }
        assert_eq!(doc.repair(), [], "Lauf {seed}");
    }
}
