//! Fehlende Dateien ohne gpui: Liste, Abweichung, Geschwister und der Edit (ADR 0083).

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use rustdaw_model::{
    AssetId, Clip, ClipContent, ClipId, Fades, Instrument, Project, Rgb, Take, TakeGroup,
    TakeGroupId, TakeId, Tick, Track, TrackId, TrackKind,
};

use super::*;
use crate::history::Edit;
use crate::song::import::{AssetInfo, AssetTable};

fn info(path: &str, seconds: f64) -> AssetInfo {
    AssetInfo {
        path: PathBuf::from(path),
        duration_seconds: seconds,
        nominal_ticks: Tick(1),
        peaks: Vec::new(),
        detail: None,
    }
}

fn clip(id: u32, asset: AssetId, offset: u64, length: u64) -> Clip {
    Clip {
        id: ClipId(id),
        name: "c".to_owned(),
        color: None,
        comp_of: None,
        muted: false,
        loop_len: None,
        loop_phase: Tick::ZERO,
        lanes: Vec::new(),
        start: Tick::ZERO,
        length: Tick(length),
        offset: Tick(offset),
        content: ClipContent::Audio {
            asset,
            gain_db: 0.0,
            fades: Fades::default(),
            warp: None,
            reversed: false,
            transpose_cents: 0,
            markers: Vec::new(),
        },
    }
}

/// Zwei Clips, ein Take und ein Sampler auf derselben Datei, dazu eine vorhandene.
fn fixture() -> (Project, AssetTable) {
    let mut assets = AssetTable::new();
    let gone = assets.register(info("/alt/kick.wav", 0.0));
    let here = assets.register(info("/da/snare.wav", 1.0));
    let mut project = Project::new("x");
    let id = TrackId(1);
    let mut track = Track::new(id, "A", Rgb(1, 1, 1), TrackKind::Audio);
    track.clips.push(clip(1, gone, 0, 960));
    track.clips.push(clip(2, gone, 960, 960));
    track.clips.push(clip(3, here, 0, 960));
    track.take_groups.push(TakeGroup {
        id: TakeGroupId(1),
        start: Tick::ZERO,
        length: Tick(960),
        takes: vec![Take {
            id: TakeId(1),
            name: String::new(),
            asset: gone,
            offset: Tick::ZERO,
            lead: Tick::ZERO,
            length: Tick(960),
            gain_db: 0.0,
        }],
        comp: Vec::new(),
    });
    project.tracks.push(track);
    let mut sampler = Track::new(TrackId(2), "S", Rgb(1, 1, 1), TrackKind::Midi);
    sampler.instrument = Some(Instrument {
        sample: Some(gone),
        ..Instrument::default()
    });
    project.tracks.push(sampler);
    (project, assets)
}

fn gone_set() -> HashSet<PathBuf> {
    HashSet::from([PathBuf::from("/alt/kick.wav")])
}

#[test]
fn the_list_names_every_user_of_a_missing_file() {
    let (project, assets) = fixture();
    let list = missing_files(&project, &assets, &gone_set());
    assert_eq!(list.len(), 1);
    let file = &list[0];
    assert_eq!(file.path, Path::new("/alt/kick.wav"));
    assert_eq!(file.name(), "kick.wav");
    assert_eq!(
        (file.usage.clips, file.usage.takes, file.usage.samplers),
        (2, 1, 1)
    );
    // 120 bpm: der zweite Clip reicht bis 1920 Ticks, das ist eine Sekunde.
    assert!(
        (file.needed_seconds - 1.0).abs() < 1e-6,
        "{}",
        file.needed_seconds
    );
    assert_eq!(file.known_seconds, None);
}

#[test]
fn a_too_short_or_different_file_is_a_mismatch() {
    let (project, assets) = fixture();
    let mut file = missing_files(&project, &assets, &gone_set()).remove(0);
    assert_eq!(mismatch(&file, 1.0), None);
    assert_eq!(mismatch(&file, 30.0), None, "länger ist erlaubt");
    assert!(mismatch(&file, 0.5).is_some());
    file.known_seconds = Some(3.0);
    assert!(mismatch(&file, 30.0).is_some(), "die Länge war bekannt");
    assert_eq!(mismatch(&file, 3.01), None);
}

#[test]
fn the_other_files_are_looked_for_relative_to_the_chosen_one() {
    let found = sibling_candidates(
        Path::new("/home/a/proj/Audio/kick.wav"),
        Path::new("/mnt/proj/Audio/kick.wav"),
        Path::new("/home/a/proj/Loops/hat.wav"),
    );
    assert!(
        found.contains(&PathBuf::from("/mnt/proj/Loops/hat.wav")),
        "{found:?}"
    );
    // Umbenannter Ordner: derselbe Ordner wie die gewählte Datei.
    let found = sibling_candidates(
        Path::new("/alt/drums/kick.wav"),
        Path::new("/neu/schlagzeug/kick.wav"),
        Path::new("/alt/drums/snare.wav"),
    );
    assert!(
        found.contains(&PathBuf::from("/neu/schlagzeug/snare.wav")),
        "{found:?}"
    );
}

#[test]
fn the_edit_swaps_every_reference_and_back() {
    let (mut project, mut assets) = fixture();
    let before = project.clone();
    let old = AssetId(0);
    let new = assets.add(info("/neu/kick.wav", 2.0));
    assert_ne!(new, old);
    let edit = RelinkEdit::plan(&project, &[(old, new)]).expect("etwas zu tun");
    edit.apply_project(&mut project);
    assert!(
        project
            .tracks
            .iter()
            .flat_map(Track::assets)
            .all(|a| a != old)
    );
    assert_eq!(
        project
            .tracks
            .iter()
            .flat_map(Track::assets)
            .filter(|a| *a == new)
            .count(),
        4
    );
    let mut kept = BTreeSet::new();
    edit.assets(&mut kept);
    assert!(kept.contains(&old) && kept.contains(&new));
    edit.revert_project(&mut project);
    assert_eq!(project, before);
    assert!(RelinkEdit::plan(&project, &[(AssetId(99), new)]).is_none());
}
