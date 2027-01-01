//! Bearbeitungen halten Familien aus Hauptspur und Unterspuren zusammen (ADR 0096): jede
//! einzeln, und zufällige Folgen, nach denen das Projekt ohne Reparatur gültig ist.

use std::time::{Duration, Instant};

use rustdaw_model::{
    Clip, ClipContent, ClipId, Project, ProjectDocument, Repair, Rgb, Slot, Take, TakeGroup, Tick,
    Track, TrackId, TrackKind,
};

use super::*;
use crate::fx_values::FxValues;
use crate::fxdrop::{FxDrag, FxSource, FxTarget, plan_drop};
use crate::history::{Edit, History};
use crate::mixer::move_effect::{copy_over_edit, move_effect_edit};
use crate::popup::effect_logic::InsertOwner;
use crate::song::comp_actions::take_to_track;
use crate::song::import::{ImportAudioEdit, ImportEntry};
use crate::song::inserts::{EFFECTS, insert_edit};
use crate::song::record_layers::{LayerTake, Spot, TakeEdit, dodge};
use crate::song::sends::{add_send_edit, can_have_sends};
use crate::song::track_keys::{MoveDir, move_step};
use crate::song::track_ops::{
    TrackManageEdit, clamp_gap, delete_edit, detach_edit, duplicate_edit, move_edit,
    selection_after_delete,
};

fn midi_clip(id: ClipId, start: u64) -> Clip {
    Clip {
        id,
        start: Tick(start),
        length: Tick(1920),
        offset: Tick::ZERO,
        name: "c".into(),
        color: None,
        content: ClipContent::Midi { notes: Vec::new() },
        comp_of: None,
        muted: false,
        loop_len: None,
        loop_phase: Tick::ZERO,
        lanes: Vec::new(),
    }
}

/// Aus Namen wie "Voc", "+Voc 2" (Unterspur der letzten Hauptspur), "Keys:midi", "Hall:bus".
fn project(spec: &[&str]) -> Project {
    let mut p = Project::new("t");
    let mut main = None;
    for entry in spec {
        let (name, kind) = match entry.split_once(':') {
            Some((name, "midi")) => (name, TrackKind::Midi),
            Some((name, _)) => (name, TrackKind::Bus),
            None => (*entry, TrackKind::Audio),
        };
        let id = p.next_track_id();
        let layer = name.strip_prefix('+');
        let mut track = Track::new(id, layer.unwrap_or(name), Rgb(100, 100, 100), kind);
        if layer.is_some() {
            track.parent = main;
        } else {
            main = Some(id);
        }
        track
            .clips
            .push(midi_clip(p.next_clip_id(), u64::from(id.0) * 3840));
        p.tracks.push(track);
    }
    p
}

fn id(p: &Project, name: &str) -> TrackId {
    p.tracks.iter().find(|t| t.name == name).expect(name).id
}

/// Die Namen, Unterspuren mit "+".
fn shape(p: &Project) -> Vec<String> {
    p.tracks
        .iter()
        .map(|t| format!("{}{}", if t.parent.is_some() { "+" } else { "" }, t.name))
        .collect()
}

fn check(p: &Project, context: &str) {
    let mut doc = ProjectDocument {
        project: p.clone(),
        ..ProjectDocument::default()
    };
    doc.check()
        .unwrap_or_else(|e| panic!("{context}: {e:?} {:?}", shape(p)));
    // Ein Send auf eine gelöschte Send Spur bleibt mit Absicht stehen (siehe `track_ops`).
    let dangling = |repair: &Repair| {
        matches!(repair, Repair::Send { track, slot }
            if p.track(*track).and_then(|t| t.sends.get(usize::from(*slot)))
                .and_then(|s| s.target)
                .is_some_and(|bus| p.track(bus).is_none()))
    };
    let mut repairs = doc.repair();
    repairs.retain(|r| !dangling(r));
    assert_eq!(repairs, [], "{context}: {:?}", shape(p));
}

const FAMILY: [&str; 6] = ["Git", "Voc", "+Voc 2", "+Voc 3", "Bass", "Hall:bus"];

/// Wendet an, prüft, nimmt zurück und wiederholt.
fn round_trip(p: &mut Project, edit: &dyn Edit) -> Vec<String> {
    let before = p.tracks.clone();
    edit.apply_project(p);
    check(p, "angewendet");
    let after = p.tracks.clone();
    edit.revert_project(p);
    assert_eq!(p.tracks, before, "Undo");
    edit.apply_project(p);
    assert_eq!(p.tracks, after, "Redo");
    shape(p)
}

#[test]
fn deleting_a_main_track_takes_its_layers_along() {
    let mut p = project(&FAMILY);
    let voc = id(&p, "Voc");
    assert_eq!(selection_after_delete(&p, voc), Some(id(&p, "Bass")));
    let edit = delete_edit(&p, voc).unwrap();
    assert_eq!(round_trip(&mut p, &edit), ["Git", "Bass", "Hall"]);
    // Eine Unterspur geht allein.
    let mut p = project(&FAMILY);
    let edit = delete_edit(&p, id(&p, "Voc 2")).unwrap();
    assert_eq!(
        round_trip(&mut p, &edit),
        ["Git", "Voc", "+Voc 3", "Bass", "Hall"]
    );
}

#[test]
fn a_family_moves_as_one_block_and_never_into_another() {
    let moved = |name: &str, gap: usize| {
        let mut p = project(&FAMILY);
        match move_edit(&p, id(&p, name), gap) {
            Some(edit) => round_trip(&mut p, &edit),
            None => shape(&p),
        }
    };
    let up = ["Voc", "+Voc 2", "+Voc 3", "Git", "Bass", "Hall"];
    assert_eq!(moved("Voc", 0), up);
    let down = ["Git", "Bass", "Voc", "+Voc 2", "+Voc 3", "Hall"];
    assert_eq!(moved("Voc", 5), down);
    // In den eigenen Block: nichts.
    assert_eq!(moved("Voc", 3), shape(&project(&FAMILY)));
    // Eine Spur kommt nie zwischen Haupt- und Unterspur.
    assert_eq!(moved("Git", 2), up);
    assert_eq!(
        moved("Bass", 2),
        ["Git", "Bass", "Voc", "+Voc 2", "+Voc 3", "Hall"]
    );
    let p = project(&FAMILY);
    assert_eq!(clamp_gap(&p, id(&p, "Git"), 3), Some(4));
    assert_eq!(clamp_gap(&p, id(&p, "Bass"), 3), Some(1));
}

#[test]
fn a_layer_only_moves_inside_its_family() {
    let moved = |name: &str, gap: usize| {
        let mut p = project(&FAMILY);
        match move_edit(&p, id(&p, name), gap) {
            Some(edit) => round_trip(&mut p, &edit),
            None => shape(&p),
        }
    };
    let swapped = ["Git", "Voc", "+Voc 3", "+Voc 2", "Bass", "Hall"];
    assert_eq!(moved("Voc 3", 0), swapped);
    assert_eq!(moved("Voc 2", 6), swapped);
}

#[test]
fn a_step_moves_past_a_whole_family() {
    let stepped = |name: &str, dir: MoveDir| {
        let mut p = project(&FAMILY);
        match move_step(&p, id(&p, name), dir) {
            Some(edit) => round_trip(&mut p, &edit),
            None => shape(&p),
        }
    };
    let git_down = ["Voc", "+Voc 2", "+Voc 3", "Git", "Bass", "Hall"];
    assert_eq!(stepped("Git", MoveDir::Down), git_down);
    assert_eq!(stepped("Voc", MoveDir::Up), git_down);
    let voc_down = ["Git", "Bass", "Voc", "+Voc 2", "+Voc 3", "Hall"];
    assert_eq!(stepped("Voc", MoveDir::Down), voc_down);
    assert_eq!(stepped("Bass", MoveDir::Up), voc_down);
    assert_eq!(stepped("Voc 2", MoveDir::Up), shape(&project(&FAMILY)));
    assert_eq!(stepped("Voc 3", MoveDir::Down), shape(&project(&FAMILY)));
}

#[test]
fn a_copy_of_a_main_track_brings_its_layers_behind_the_family() {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let mut p = project(&FAMILY);
    let voc = id(&p, "Voc");
    let edit = duplicate_edit(&mut p, voc, Rgb(10, 20, 30)).unwrap();
    assert_eq!(edit.source, voc);
    assert_eq!(
        round_trip(&mut p, &edit),
        [
            "Git",
            "Voc",
            "+Voc 2",
            "+Voc 3",
            "Voc Kopie",
            "+Voc 2 Kopie",
            "+Voc 3 Kopie",
            "Bass",
            "Hall"
        ]
    );
    assert_eq!(p.tracks[5].parent, Some(p.tracks[4].id));
    assert_ne!(p.tracks[5].clips[0].id, p.tracks[2].clips[0].id);
}

#[test]
fn a_copy_of_a_layer_is_another_layer() {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let mut p = project(&FAMILY);
    let two = id(&p, "Voc 2");
    let edit = duplicate_edit(&mut p, two, Rgb(10, 20, 30)).unwrap();
    assert_eq!(
        round_trip(&mut p, &edit),
        [
            "Git",
            "Voc",
            "+Voc 2",
            "+Voc 3",
            "+Voc 2 Kopie",
            "Bass",
            "Hall"
        ]
    );
}

fn with_take(
    p: &mut Project,
    track: TrackId,
) -> (rustdaw_model::TakeGroupId, rustdaw_model::TakeId) {
    let group = p.next_take_group_id();
    let take = p.next_take_id();
    p.track_mut(track).unwrap().take_groups.push(TakeGroup {
        id: group,
        start: Tick(96_000),
        length: Tick(3840),
        takes: vec![Take {
            id: take,
            name: "Take 1".into(),
            asset: rustdaw_model::AssetId(0),
            offset: Tick::ZERO,
            lead: Tick::ZERO,
            length: Tick(3840),
            gain_db: 0.0,
        }],
        comp: Vec::new(),
    });
    (group, take)
}

#[test]
fn a_take_as_its_own_track_lands_behind_the_family() {
    let mut p = project(&FAMILY);
    let voc = id(&p, "Voc");
    let (group, take) = with_take(&mut p, voc);
    let edit = take_to_track(&mut p, voc, group, take, Rgb(1, 1, 1)).unwrap();
    assert_eq!(
        round_trip(&mut p, &edit),
        [
            "Git",
            "Voc",
            "+Voc 2",
            "+Voc 3",
            "Voc Take 1",
            "Bass",
            "Hall"
        ]
    );
    let mut p = project(&FAMILY);
    let two = id(&p, "Voc 2");
    let (group, take) = with_take(&mut p, two);
    let edit = take_to_track(&mut p, two, group, take, Rgb(1, 1, 1)).unwrap();
    assert_eq!(
        round_trip(&mut p, &edit),
        [
            "Git",
            "Voc",
            "+Voc 2",
            "+Voc 3",
            "+Voc 2 Take 1",
            "Bass",
            "Hall"
        ]
    );
}

#[test]
fn imported_tracks_land_behind_the_family() {
    for anchor in ["Voc", "Voc 2"] {
        let mut p = project(&FAMILY);
        let new = Track::new(p.next_track_id(), "Neu", Rgb(1, 1, 1), TrackKind::Audio);
        let edit = ImportAudioEdit {
            entries: vec![ImportEntry {
                new_track: Some(new.clone()),
                insert_after: Some(id(&p, anchor)),
                rename: None,
                track: new.id,
                clip: midi_clip(p.next_clip_id(), 0),
            }],
        };
        assert_eq!(
            round_trip(&mut p, &edit),
            ["Git", "Voc", "+Voc 2", "+Voc 3", "Neu", "Bass", "Hall"],
            "{anchor}"
        );
    }
}

#[test]
fn a_layer_takes_no_effect_and_no_send() {
    let mut p = project(&FAMILY);
    let (voc, two, bus) = (id(&p, "Voc"), id(&p, "Voc 2"), id(&p, "Hall"));
    assert_eq!(insert_edit(&p, two, 0, &EFFECTS[1]), None);
    assert!(insert_edit(&p, voc, 0, &EFFECTS[1]).is_some());
    assert!(!can_have_sends(p.track(two).unwrap()));
    assert_eq!(add_send_edit(&p, two, 0, bus), None);

    p.track_mut(voc).unwrap().inserts[0] = Slot::built_in("EQ");
    let from = (InsertOwner::Track(voc), 0);
    let to = (InsertOwner::Track(two), 0);
    assert_eq!(move_effect_edit(&p, from, to), None);
    assert_eq!(copy_over_edit(&p, from, to), None);
    let slot = FxDrag {
        source: FxSource::Slot {
            owner: crate::fxdrop::FxOwner::Track(voc),
            slot: 0,
        },
        label: "EQ".into(),
    };
    let kind = FxDrag {
        source: FxSource::Kind(1),
        label: "Comp".into(),
    };
    for drag in [slot, kind] {
        for target in [FxTarget::Track(two), FxTarget::Slot(two, 3)] {
            for copy in [false, true] {
                let why = plan_drop(&p, &drag, target, copy).unwrap_err();
                assert_eq!(why, LAYER_NO_EFFECT.t());
            }
        }
    }
    let chain = crate::fx_chains::Chain {
        name: "K".into(),
        effects: Vec::new(),
    };
    let why = crate::fx_chains::LoadChainEdit::plan(
        &p,
        &FxValues::default(),
        InsertOwner::Track(two),
        &chain,
    )
    .unwrap_err();
    assert_eq!(why, LAYER_NO_EFFECT.t());
}

#[test]
fn detaching_makes_a_normal_track_behind_the_family() {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let mut p = project(&FAMILY);
    let edit = detach_edit(&p, id(&p, "Voc 2")).unwrap();
    assert_eq!(
        round_trip(&mut p, &edit),
        ["Git", "Voc", "+Voc 3", "Voc 2", "Bass", "Hall"]
    );
    assert_eq!(detach_edit(&p, id(&p, "Voc")), None);
    assert_eq!(edit.label(), "Spur Voc 2 eigenständig machen");
}

#[test]
fn reseating_puts_every_layer_back_behind_its_main_in_order() {
    let mut p = project(&FAMILY);
    let git = p.tracks.remove(0);
    p.tracks.insert(1, git);
    reseat(&mut p);
    assert_eq!(
        shape(&p),
        ["Voc", "+Voc 2", "+Voc 3", "Git", "Bass", "Hall"]
    );
    check(&p, "reseat");
    let voc = id(&p, "Voc");
    p.tracks.retain(|t| t.id != voc);
    reseat(&mut p);
    check(&p, "ohne Hauptspur");
}

/// xorshift, damit die Folgen ohne weitere Abhängigkeit wiederholbar sind.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n.max(1) as u64) as usize
    }
}

/// Eine zufällige Bearbeitung als Edit, `None`, wenn sie hier nicht geht.
fn random_edit(p: &mut Project, rng: &mut Rng) -> Option<Box<dyn Edit>> {
    let pick = |p: &Project, rng: &mut Rng| p.tracks.get(rng.below(p.tracks.len())).map(|t| t.id);
    let track = pick(p, rng)?;
    let other = pick(p, rng)?;
    Some(match rng.below(9) {
        0 => Box::new(TrackManageEdit::Delete(delete_edit(p, track)?)),
        1 if p.tracks.len() < 24 => Box::new(TrackManageEdit::Duplicate(duplicate_edit(
            p,
            track,
            Rgb(1, 2, 3),
        )?)),
        2 => {
            let gap = rng.below(p.tracks.len() + 1);
            Box::new(TrackManageEdit::Move(move_edit(p, track, gap)?))
        }
        3 => {
            let dir = if rng.below(2) == 0 {
                MoveDir::Up
            } else {
                MoveDir::Down
            };
            Box::new(TrackManageEdit::Move(move_step(p, track, dir)?))
        }
        4 => Box::new(TrackManageEdit::Detach(detach_edit(p, track)?)),
        5 if p.tracks.len() < 24 => {
            let new = Track::new(p.next_track_id(), "Neu", Rgb(1, 1, 1), TrackKind::Audio);
            Box::new(ImportAudioEdit {
                entries: vec![ImportEntry {
                    new_track: Some(new.clone()),
                    insert_after: Some(track),
                    rename: None,
                    track: new.id,
                    clip: midi_clip(p.next_clip_id(), 0),
                }],
            })
        }
        6 => Box::new(insert_edit(p, track, rng.below(3), &EFFECTS[1])?),
        7 => Box::new(add_send_edit(p, track, rng.below(2), other)?),
        _ if p.tracks.len() < 24 => {
            let (group, take) = with_take(p, track);
            let edit = take_to_track(p, track, group, take, Rgb(1, 1, 1));
            p.track_mut(track)?.take_groups.retain(|g| g.id != group);
            Box::new(edit?)
        }
        _ => return None,
    })
}

#[test]
fn random_edit_sequences_leave_a_valid_project() {
    let base = Instant::now();
    for seed in 1..400u64 {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut p = project(&["Git", "Voc", "+Voc 2", "Keys:midi", "Bass", "Hall:bus"]);
        p.tracks[0].rec_arm = true;
        let mut history = History::default();
        let mut now = base;
        let mut log = Vec::new();
        for _ in 0..60 {
            now += Duration::from_secs(1);
            let action = rng.below(10);
            match action {
                0 => {
                    log.push("undo".to_owned());
                    history.undo_in(&mut p);
                }
                1 => {
                    log.push("redo".to_owned());
                    history.redo_in(&mut p);
                }
                2 if p.tracks.len() < 24 => {
                    let spot = Spot {
                        start: Tick(rng.below(8) as u64 * 3840),
                        punch: None,
                        looped: None,
                    };
                    let selected = p.tracks.get(rng.below(p.tracks.len())).map(|t| t.id);
                    let take = LayerTake::prepare(&mut p, selected, &spot);
                    log.push(format!("record {spot:?} {take:?}"));
                    let step = (!take.is_empty()).then(|| history.push_open(take.step()));
                    check(&p, &format!("seed {seed}: {log:#?}"));
                    // Während der Aufnahme wird weiter gearbeitet.
                    for _ in 0..rng.below(4) {
                        now += Duration::from_secs(1);
                        if rng.below(3) == 0 {
                            log.push("dabei undo".to_owned());
                            history.undo_in(&mut p);
                        } else if let Some(edit) = random_edit(&mut p, &mut rng) {
                            log.push(format!("dabei {edit:?}"));
                            edit.apply_project(&mut p);
                            history.push_at(Boxed(edit), now);
                        }
                        check(&p, &format!("seed {seed}: {log:#?}"));
                    }
                    let undone = step.is_some_and(|step| !history.can_amend(step));
                    if undone {
                        take.step().apply_project(&mut p);
                    }
                    let targets = take.targets(&p);
                    if rng.below(3) == 0 || targets.is_empty() {
                        log.push("abbruch".to_owned());
                        let rest = take.abort(&mut p);
                        match (step, rest) {
                            (Some(step), Some(edit)) => {
                                history.amend(step, edit);
                            }
                            (Some(step), None) => history.cancel(step),
                            _ => {}
                        }
                    } else {
                        let entries = targets
                            .into_iter()
                            .map(|track| ImportEntry {
                                new_track: None,
                                insert_after: None,
                                rename: None,
                                track,
                                clip: Clip {
                                    start: spot.start,
                                    length: Tick(3840 * (1 + rng.below(3)) as u64),
                                    ..midi_clip(p.next_clip_id(), 0)
                                },
                            })
                            .collect();
                        let mut clips = TakeEdit::Clips(ImportAudioEdit { entries });
                        log.push("aufgenommen".to_owned());
                        if take.is_empty() {
                            if let TakeEdit::Clips(edit) = &mut clips {
                                dodge(&mut p, edit);
                                edit.apply_project(&mut p);
                                history.push_at(edit.clone(), now);
                            }
                        } else {
                            let done = take.finish(&mut p, clips, &Default::default()).step;
                            done.apply_project(&mut p);
                            if !step.is_some_and(|step| history.amend(step, done.clone())) {
                                history.push_at(done, now);
                            }
                        }
                    }
                }
                _ => {
                    if let Some(edit) = random_edit(&mut p, &mut rng) {
                        log.push(format!("{edit:?}"));
                        edit.apply_project(&mut p);
                        history.push_at(Boxed(edit), now);
                    }
                }
            }
            check(&p, &format!("seed {seed}: {log:#?}"));
        }
        // Alles zurück und wieder vor bleibt gültig.
        while history.undo_in(&mut p).is_some() {
            check(&p, &format!("seed {seed} zurück: {log:#?}"));
        }
        while history.redo_in(&mut p).is_some() {
            check(&p, &format!("seed {seed} vor: {log:#?}"));
        }
    }
}

/// Ein Edit hinter einem Zeiger, damit die Historie ihn annimmt.
#[derive(Debug)]
struct Boxed(Box<dyn Edit>);

impl Edit for Boxed {
    fn apply(&self, _out: &mut crate::history::Commands) {}

    fn revert(&self, _out: &mut crate::history::Commands) {}

    fn apply_project(&self, project: &mut Project) {
        self.0.apply_project(project);
    }

    fn revert_project(&self, project: &mut Project) {
        self.0.revert_project(project);
    }

    fn label(&self) -> String {
        self.0.label()
    }
}
