use std::collections::BTreeSet;

use rustdaw_model::{
    AssetId, Clip, ClipContent, ClipId, Fades, FrozenTrack, InputChannels, Project,
    ProjectDocument, Rgb, Take, TakeGroup, TakeGroupId, TakeId, Tick, Track, TrackId, TrackKind,
};

use super::*;
use crate::history::Edit;
use crate::monitor::MonitorState;
use crate::song::import::{ImportAudioEdit, ImportEntry};

/// 120 BPM: eine Sekunde sind 1920 Ticks.
const SEC: u64 = 1920;
const VOCAL: TrackId = TrackId(0);
const KEYS: TrackId = TrackId(1);
const HALL: TrackId = TrackId(2);

fn clip(id: u32, from_s: u64, to_s: u64) -> Clip {
    Clip {
        id: ClipId(id),
        start: Tick(from_s * SEC),
        length: Tick((to_s - from_s) * SEC),
        offset: Tick::ZERO,
        name: format!("c{id}"),
        color: None,
        content: ClipContent::Audio {
            asset: AssetId(0),
            gain_db: 0.0,
            fades: Fades::NONE,
            warp: None,
            reversed: false,
            transpose_cents: 0,
            markers: Vec::new(),
        },
        comp_of: None,
        muted: false,
        loop_len: None,
        loop_phase: Tick::ZERO,
        lanes: Vec::new(),
    }
}

/// Vocal (scharf, Eingang Mono 2), Keys (MIDI) und Hall (Bus).
fn project() -> Project {
    let mut p = Project::new("t");
    for (name, kind) in [
        ("Vocal", TrackKind::Audio),
        ("Keys", TrackKind::Midi),
        ("Hall", TrackKind::Bus),
    ] {
        let id = p.next_track_id();
        p.tracks.push(Track::new(id, name, Rgb(100, 0, 200), kind));
    }
    p.tracks[0].rec_arm = true;
    p.tracks[0].input = Some(InputChannels::Mono(1));
    p
}

fn add_clip(p: &mut Project, track: TrackId, from_s: u64, to_s: u64) -> ClipId {
    let id = p.next_clip_id();
    let c = clip(id.0, from_s, to_s);
    p.track_mut(track).unwrap().clips.push(c);
    id
}

fn add_layer(p: &mut Project, main: TrackId, name: &str) -> TrackId {
    let id = p.next_track_id();
    let mut t = Track::new(id, name, Rgb(1, 2, 3), TrackKind::Audio);
    t.parent = Some(main);
    let at = p
        .tracks
        .iter()
        .rposition(|t| t.id == main || t.parent == Some(main))
        .unwrap();
    p.tracks.insert(at + 1, t);
    id
}

fn at(second: u64) -> Spot {
    Spot {
        start: Tick(second * SEC),
        punch: None,
        looped: None,
    }
}

fn get(p: &Project, id: TrackId) -> &Track {
    p.track(id).expect("Spur")
}

fn names(p: &Project) -> Vec<&str> {
    p.tracks.iter().map(|t| t.name.as_str()).collect()
}

fn armed(p: &Project) -> Vec<&str> {
    let armed = p.tracks.iter().filter(|t| t.rec_arm);
    armed.map(|t| t.name.as_str()).collect()
}

fn valid(p: &Project) {
    let mut doc = ProjectDocument {
        project: p.clone(),
        ..ProjectDocument::default()
    };
    doc.check().expect("gültig");
    assert_eq!(doc.repair(), []);
}

#[test]
fn a_free_track_records_itself() {
    let mut p = project();
    add_clip(&mut p, VOCAL, 4, 8);
    let before = p.tracks.clone();
    let take = LayerTake::prepare(&mut p, None, &at(2));
    assert_eq!(p.tracks, before);
    assert!(take.moves().is_empty());
}

#[test]
fn an_occupied_start_makes_a_layer_that_takes_over_arm_and_input() {
    let mut p = project();
    p.tracks[0].volume_db = -6.0;
    p.tracks[0].pan = 0.5;
    add_clip(&mut p, VOCAL, 0, 4);
    let take = LayerTake::prepare(&mut p, None, &at(2));
    assert_eq!(names(&p), ["Vocal", "Vocal 2", "Keys", "Hall"]);
    let layer = &p.tracks[1];
    assert_eq!(layer.parent, Some(VOCAL));
    assert_eq!(layer.kind, TrackKind::Audio);
    assert_eq!((layer.volume_db, layer.pan), (0.0, 0.0));
    assert_eq!(layer.input, Some(InputChannels::Mono(1)));
    assert_eq!(layer.color, Rgb(138, 63, 213), "etwas heller");
    assert_eq!(armed(&p), ["Vocal 2"]);
    assert_eq!(take.moves(), [(VOCAL, layer.id)]);
    assert_eq!(get(&p, VOCAL).clips.len(), 1);
    valid(&p);
}

#[test]
fn a_clip_that_ends_at_the_start_does_not_count_a_muted_one_does() {
    let mut p = project();
    add_clip(&mut p, VOCAL, 0, 2);
    let take = LayerTake::prepare(&mut p, None, &at(2));
    assert!(take.moves().is_empty());

    add_clip(&mut p, VOCAL, 2, 4);
    p.tracks[0].clips[1].muted = true;
    let take = LayerTake::prepare(&mut p, None, &at(2));
    assert_eq!(take.moves().len(), 1);
}

#[test]
fn a_take_group_occupies_its_whole_range() {
    let mut p = project();
    p.tracks[0].take_groups.push(TakeGroup {
        id: TakeGroupId(0),
        start: Tick(0),
        length: Tick(4 * SEC),
        takes: vec![Take {
            id: TakeId(0),
            name: "Take 1".into(),
            asset: AssetId(0),
            offset: Tick::ZERO,
            lead: Tick::ZERO,
            length: Tick(SEC),
            gain_db: 0.0,
        }],
        comp: Vec::new(),
    });
    let take = LayerTake::prepare(&mut p, None, &at(3));
    assert_eq!(take.moves().len(), 1);
}

#[test]
fn the_first_free_lane_wins_main_before_layers() {
    let mut p = project();
    let two = add_layer(&mut p, VOCAL, "Vocal 2");
    let three = add_layer(&mut p, VOCAL, "Vocal 3");
    p.tracks[0].rec_arm = false;
    p.track_mut(two).unwrap().rec_arm = true;
    add_clip(&mut p, two, 0, 4);
    let mut q = p.clone();
    let take = LayerTake::prepare(&mut q, None, &at(1));
    assert_eq!(take.moves(), [(two, VOCAL)], "die Hauptspur ist frei");

    add_clip(&mut p, VOCAL, 0, 4);
    let mut q = p.clone();
    let take = LayerTake::prepare(&mut q, None, &at(1));
    assert_eq!(take.moves(), [(two, three)]);
    assert_eq!(q.tracks.len(), p.tracks.len());

    add_clip(&mut p, three, 0, 4);
    let take = LayerTake::prepare(&mut p, None, &at(1));
    assert_eq!(names(&p)[..4], ["Vocal", "Vocal 2", "Vocal 3", "Vocal 4"]);
    assert_eq!(take.moves().len(), 1);
    valid(&p);
}

#[test]
fn two_armed_tracks_of_a_family_get_their_own_lanes() {
    let mut p = project();
    let two = add_layer(&mut p, VOCAL, "Vocal 2");
    p.track_mut(two).unwrap().rec_arm = true;
    p.track_mut(two).unwrap().input = Some(InputChannels::Mono(3));
    add_clip(&mut p, VOCAL, 0, 4);
    let take = LayerTake::prepare(&mut p, None, &at(1));
    assert_eq!(armed(&p), ["Vocal 2", "Vocal 3"]);
    assert_eq!(p.tracks[1].input, Some(InputChannels::Mono(3)), "bleibt");
    assert_eq!(p.tracks[2].input, Some(InputChannels::Mono(1)));
    assert_eq!(take.moves(), [(VOCAL, p.tracks[2].id)]);
    valid(&p);
}

#[test]
fn punch_and_loop_look_at_their_range() {
    let range = Some((Tick(4 * SEC), Tick(8 * SEC)));
    let punch = |start: u64| Spot {
        start: Tick(start * SEC),
        punch: range,
        looped: None,
    };
    let looped = |start: u64| Spot {
        start: Tick(start * SEC),
        punch: None,
        looped: range,
    };
    let moved = |clip_from: u64, clip_to: u64, spot: Spot| {
        let mut p = project();
        add_clip(&mut p, VOCAL, clip_from, clip_to);
        !LayerTake::prepare(&mut p, None, &spot).moves().is_empty()
    };
    assert!(moved(6, 7, punch(0)), "Material im Bereich");
    assert!(
        !moved(0, 2, punch(0)),
        "vor dem Bereich wird nichts behalten"
    );
    assert!(!moved(8, 9, punch(0)));
    assert!(moved(6, 7, looped(4)));
    assert!(
        moved(0, 2, looped(1)),
        "vor der Schleife liegt der Start belegt"
    );
    assert!(!moved(0, 2, looped(3)));
    // Hinter der Schleife greift sie nicht, es zählt der Startpunkt.
    assert!(!moved(6, 7, looped(9)));
    assert!(moved(9, 10, looped(9)));
}

#[test]
fn midi_bus_and_frozen_tracks_get_no_layer() {
    let mut p = project();
    p.tracks[0].rec_arm = false;
    p.tracks[1].rec_arm = true;
    p.tracks[2].rec_arm = true;
    add_clip(&mut p, VOCAL, 0, 4);
    let before = p.tracks.clone();
    let take = LayerTake::prepare(&mut p, None, &at(1));
    assert!(take.moves().is_empty());
    assert_eq!(p.tracks, before);
    let take = LayerTake::prepare(&mut p, Some(HALL), &at(1));
    assert!(take.moves().is_empty());
    let take = LayerTake::prepare(&mut p, Some(KEYS), &at(1));
    assert!(take.moves().is_empty());
    assert_eq!(p.tracks, before);

    let mut p = project();
    add_clip(&mut p, VOCAL, 0, 4);
    p.tracks[0].frozen = Some(FrozenTrack {
        path: "/f.wav".into(),
        hash: 1,
        bpm: 120.0,
        frames: 1,
        sample_rate: 48_000,
    });
    assert!(LayerTake::prepare(&mut p, None, &at(1)).moves().is_empty());
    assert_eq!(p.tracks.len(), 3);
}

#[test]
fn without_an_armed_track_the_clicked_audio_track_is_armed() {
    let mut p = project();
    p.tracks[0].rec_arm = false;
    add_clip(&mut p, VOCAL, 0, 4);
    let take = LayerTake::prepare(&mut p, Some(VOCAL), &at(1));
    assert_eq!(armed(&p), ["Vocal 2"]);
    assert_eq!(take.moves(), [(VOCAL, p.tracks[1].id)]);
    // Mit einer scharfen Spur zählt der Klick nicht.
    let mut p = project();
    let other = add_layer(&mut p, VOCAL, "Vocal 2");
    LayerTake::prepare(&mut p, Some(other), &at(1));
    assert_eq!(armed(&p), ["Vocal"]);
}

#[test]
fn abort_removes_the_empty_layer_and_restores_arm() {
    let mut p = project();
    p.tracks[0].rec_arm = false;
    add_clip(&mut p, VOCAL, 0, 4);
    let before = p.tracks.clone();
    let take = LayerTake::prepare(&mut p, Some(VOCAL), &at(1));
    assert_eq!(take.abort(&mut p), None);
    assert_eq!(p.tracks, before);
}

#[test]
fn abort_keeps_a_layer_the_user_put_something_on_as_one_step() {
    let mut p = project();
    add_clip(&mut p, VOCAL, 0, 4);
    let take = LayerTake::prepare(&mut p, None, &at(1));
    let layer = p.tracks[1].id;
    add_clip(&mut p, layer, 6, 7);
    let step = take.abort(&mut p).expect("Schritt");
    assert_eq!(armed(&p), ["Vocal"]);
    step.revert_project(&mut p);
    assert_eq!(p.tracks.len(), 3);
    // Was auf ihr lag, bringen die Schritte darüber wieder.
    step.apply_project(&mut p);
    assert_eq!(names(&p)[..2], ["Vocal", "Vocal 2"]);
}

/// Der Clip einer Aufnahme auf `track`, wie ihn der Import plant.
fn recorded(p: &mut Project, track: TrackId, from_ms: u64, to_ms: u64) -> ImportAudioEdit {
    let mut c = clip(p.next_clip_id().0, 0, 1);
    c.start = Tick(from_ms * SEC / 1000);
    c.length = Tick((to_ms - from_ms) * SEC / 1000);
    ImportAudioEdit {
        entries: vec![ImportEntry {
            new_track: None,
            insert_after: None,
            rename: None,
            track,
            clip: c,
        }],
    }
}

#[test]
fn the_step_from_the_start_describes_the_layer_and_the_arm() {
    let mut p = project();
    add_clip(&mut p, VOCAL, 0, 4);
    let before = p.tracks.clone();
    let take = LayerTake::prepare(&mut p, None, &at(1));
    let after = p.tracks.clone();
    take.step().revert_project(&mut p);
    assert_eq!(p.tracks, before);
    take.step().apply_project(&mut p);
    assert_eq!(p.tracks, after);
}

#[test]
fn an_open_step_is_amended_in_place_or_cancelled_with_the_redo_intact() {
    use crate::history::History;
    let mut p = project();
    add_clip(&mut p, VOCAL, 0, 4);
    let take = LayerTake::prepare(&mut p, None, &at(1));
    let mut history = History::default();
    history.push(take.step());
    history.undo_in(&mut p);
    let step = history.push_open(take.step());
    assert!(history.redo_label().is_none());
    history.cancel(step);
    assert_eq!(history.undo_len(), 0);
    assert!(history.redo_label().is_some(), "Abbruch lässt Wiederholen");

    let step = history.push_open(take.step());
    history.push(take.step());
    assert!(history.amend(step, take.step()));
    assert_eq!(history.undo_len(), 2, "am selben Platz");
    assert!(history.open_is_below_top(step));
    history.undo_in(&mut p);
    history.undo_in(&mut p);
    assert!(!history.can_amend(step));
    assert!(!history.amend(step, take.step()));
}

#[test]
fn a_take_is_one_step_with_layer_arm_and_clip() {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let mut p = project();
    add_clip(&mut p, VOCAL, 0, 4);
    let before = p.tracks.clone();
    let take = LayerTake::prepare(&mut p, None, &at(1));
    let layer = p.tracks[1].id;
    let clips = TakeEdit::Clips(recorded(&mut p, layer, 1000, 3000));
    let step = take.finish(&mut p, clips, &BTreeSet::new()).step;
    step.apply_project(&mut p);
    let after = p.tracks.clone();
    assert_eq!(get(&p, layer).clips.len(), 1);
    assert_eq!(step.label(), "Aufnahme");
    step.revert_project(&mut p);
    assert_eq!(p.tracks, before);
    step.apply_project(&mut p);
    assert_eq!(p.tracks, after);
    valid(&p);
}

#[test]
fn a_layer_that_got_no_clip_disappears_again() {
    let mut p = project();
    add_clip(&mut p, VOCAL, 0, 4);
    let before = p.tracks.clone();
    let take = LayerTake::prepare(&mut p, None, &at(1));
    let none = TakeEdit::Clips(ImportAudioEdit {
        entries: Vec::new(),
    });
    let step = take.finish(&mut p, none, &BTreeSet::new()).step;
    assert_eq!(p.tracks, before);
    assert!(step.layers.is_empty() && step.arms.is_empty());
}

#[test]
fn a_layer_whose_main_track_was_removed_becomes_a_normal_track() {
    let mut p = project();
    add_clip(&mut p, VOCAL, 0, 4);
    let take = LayerTake::prepare(&mut p, None, &at(1));
    p.tracks.retain(|t| t.id != VOCAL);
    crate::song::families::reseat(&mut p);
    take.step().apply_project(&mut p);
    assert_eq!(p.tracks[0].parent, None);
    valid(&p);
}

/// Plant eine Aufnahme auf `track` von `from_ms` bis `to_ms` und weicht aus.
fn dodged(p: &mut Project, track: TrackId, from_ms: u64, to_ms: u64) -> ImportAudioEdit {
    let mut edit = recorded(p, track, from_ms, to_ms);
    dodge(p, &mut edit);
    edit
}

#[test]
fn a_clip_that_runs_into_later_material_moves_to_a_free_layer() {
    let mut p = project();
    add_clip(&mut p, VOCAL, 4, 8);
    // 40 ms hinein: bleibt.
    let edit = dodged(&mut p, VOCAL, 1000, 4040);
    assert_eq!(edit.entries[0].track, VOCAL);
    // 60 ms hinein: neue Unterspur.
    let before = p.tracks.clone();
    let edit = dodged(&mut p, VOCAL, 1000, 4060);
    let entry = &edit.entries[0];
    let layer = entry.new_track.as_ref().expect("neue Unterspur");
    assert_eq!(
        (layer.name.as_str(), layer.parent, entry.track),
        ("Vocal 2", Some(VOCAL), layer.id)
    );
    assert_eq!(entry.insert_after, Some(VOCAL));
    assert_eq!(p.tracks, before, "der Edit ist noch nicht angewendet");
    edit.apply_project(&mut p);
    valid(&p);
    assert_eq!(names(&p)[..2], ["Vocal", "Vocal 2"]);
    edit.revert_project(&mut p);
    assert_eq!(p.tracks, before);
}

#[test]
fn a_free_layer_is_used_before_a_new_one_and_earlier_material_does_not_count() {
    let mut p = project();
    // Endet 30 ms hinter dem Beginn des Clips: die Latenz, kein späteres Material.
    add_clip(&mut p, VOCAL, 0, 1);
    let edit = dodged(&mut p, VOCAL, 970, 3000);
    assert_eq!(edit.entries[0].track, VOCAL);
    let two = add_layer(&mut p, VOCAL, "Vocal 2");
    add_clip(&mut p, VOCAL, 4, 8);
    let edit = dodged(&mut p, VOCAL, 2000, 6000);
    assert_eq!(edit.entries[0].track, two);
    assert_eq!(edit.entries[0].new_track, None);
    add_clip(&mut p, two, 0, 3);
    let edit = dodged(&mut p, VOCAL, 2000, 6000);
    assert_eq!(edit.entries[0].new_track.as_ref().unwrap().name, "Vocal 3");
    assert_eq!(edit.entries[0].insert_after, Some(two));
}

#[test]
fn the_monitor_switch_wanders_and_comes_back_when_the_layer_goes() {
    let mut p = project();
    add_clip(&mut p, VOCAL, 0, 4);
    let mut monitor = MonitorState::default();
    monitor.toggle(VOCAL);
    let take = LayerTake::prepare(&mut p, None, &at(1));
    let layer = p.tracks[1].id;
    for &(from, to) in take.moves() {
        monitor.follow(from, to);
    }
    monitor.changes(&p);
    assert!(monitor.is_on(layer) && !monitor.is_on(VOCAL));
    let gone = p.tracks.remove(1);
    monitor.changes(&p);
    assert!(monitor.is_on(VOCAL), "Unterspur weg");
    p.tracks.insert(1, gone);
    monitor.changes(&p);
    assert!(monitor.is_on(layer) && !monitor.is_on(VOCAL), "Redo");
    monitor.unfollow(VOCAL, layer);
    assert!(monitor.is_on(VOCAL) && !monitor.is_on(layer));
}

#[test]
fn a_clip_that_dodges_onto_an_unused_new_layer_keeps_it() {
    let mut p = project();
    // Vocal ist am Start frei, hat aber später Material, Gitarre ist belegt.
    let two = add_layer(&mut p, VOCAL, "Vocal 2");
    p.track_mut(two).unwrap().rec_arm = true;
    add_clip(&mut p, VOCAL, 4, 8);
    add_clip(&mut p, two, 0, 2);
    let take = LayerTake::prepare(&mut p, None, &at(1));
    assert_eq!(armed(&p), ["Vocal", "Vocal 3"]);
    // Nur die Datei von Vocal kommt an, die neue Lage bleibt ohne eigene Aufnahme.
    let clips = TakeEdit::Clips(recorded(&mut p, VOCAL, 1000, 6000));
    let step = take.finish(&mut p, clips, &BTreeSet::new()).step;
    step.apply_project(&mut p);
    valid(&p);
    let takes = |t: &Track| t.clips.iter().filter(|c| c.start == Tick(SEC)).count();
    assert_eq!(
        p.tracks.iter().map(takes).sum::<usize>(),
        1,
        "{:?}",
        names(&p)
    );
}

#[test]
fn a_new_layer_behind_a_removed_one_stays_in_the_family() {
    let mut p = project();
    add_clip(&mut p, VOCAL, 0, 2);
    let mut edit = recorded(&mut p, VOCAL, 2000, 6000);
    let gone = add_layer(&mut p, VOCAL, "Vocal 2");
    add_clip(&mut p, VOCAL, 4, 8);
    add_clip(&mut p, gone, 0, 3);
    dodge(&mut p, &mut edit);
    p.tracks.retain(|t| t.id != gone);
    edit.apply_project(&mut p);
    valid(&p);
}

#[test]
fn finishing_keeps_the_lanes_of_other_takes() {
    let mut p = project();
    add_clip(&mut p, VOCAL, 0, 4);
    let take = LayerTake::prepare(&mut p, None, &at(1));
    let layer = p.tracks[1].id;
    let keep = BTreeSet::from([layer]);
    let none = TakeEdit::Clips(ImportAudioEdit {
        entries: Vec::new(),
    });
    take.finish(&mut p, none, &keep);
    assert!(p.track(layer).is_some_and(|t| t.rec_arm));
}
