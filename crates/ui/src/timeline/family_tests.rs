//! Eingeklappte Unterspuren gehören zu ihrer Hauptspur (ADR 0096): Bereichs Werkzeuge und
//! Shuffle wirken auf sie mit, ausgeklappt gilt die Auswahl wie bei jeder Spur.

use std::sync::Arc;

use rustdaw_model::{
    AssetId, Clip, ClipContent, ClipId, Fades, Project, Rgb, Tick, Track, TrackId, TrackKind,
};

use super::*;
use crate::history::Edit;
use crate::timeline::edit::{Preview, placement_of};
use crate::timeline::group::{GroupClipEdit, group_previews};
use crate::timeline::shuffle::{
    shuffle_delete_edit, shuffle_duplicate_edit, shuffle_edit, shuffle_move_previews,
    shuffle_resize_previews,
};
use crate::timeline::timerange::{
    RangeOp, Refusal, TimeRange, copy_range, delete_range, duplicate_range, move_range_in,
    paste_range_in, split_range,
};
use crate::timeline::viewport::{Snap, Viewport};

const VOCAL: TrackId = TrackId(0);
const TWO: TrackId = TrackId(1);
const DRUMS: TrackId = TrackId(2);

fn clip(id: u32, start: u64, length: u64) -> Clip {
    Clip {
        id: ClipId(id),
        start: Tick(start),
        length: Tick(length),
        offset: Tick::ZERO,
        name: format!("c{id}"),
        color: None,
        content: ClipContent::Audio {
            asset: AssetId(1),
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

/// Vocal mit Clips 1 `[0, 1000)` und 2 `[2000, 3000)`, die Lage "Vocal 2" mit 11 `[500, 1500)`
/// und 12 `[3500, 4500)`, Drums mit 21 `[0, 4000)`.
fn full() -> Project {
    let mut p = Project::new("t");
    for (name, parent, clips) in [
        ("Vocal", None, vec![clip(1, 0, 1000), clip(2, 2000, 1000)]),
        (
            "Vocal 2",
            Some(VOCAL),
            vec![clip(11, 500, 1000), clip(12, 3500, 1000)],
        ),
        ("Drums", None, vec![clip(21, 0, 4000)]),
    ] {
        let id = p.next_track_id();
        let mut track = Track::new(id, name, Rgb(1, 2, 3), TrackKind::Audio);
        track.parent = parent;
        track.clips = clips;
        p.tracks.push(track);
    }
    p
}

/// Wie die Zeitleiste eingeklappt rechnet: ihre Kopie ohne die Lage, dazu die verdeckte.
fn folded() -> (Arc<Project>, Vec<Track>) {
    let mut view = full();
    let hidden = vec![view.tracks.remove(1)];
    (Arc::new(view), hidden)
}

fn ops_folded() -> Arc<Project> {
    let (view, hidden) = folded();
    edit_project(&view, &hidden)
}

fn ops_open() -> Arc<Project> {
    edit_project(&Arc::new(full()), &[])
}

/// `(Beginn, Länge)` der Clips der Spur, nach Beginn.
fn spans(p: &Project, track: TrackId) -> Vec<(u64, u64)> {
    let mut out: Vec<(u64, u64)> = p
        .track(track)
        .expect("Spur")
        .clips
        .iter()
        .map(|c| (c.start.0, c.length.0))
        .collect();
    out.sort_unstable();
    out
}

fn applied(edit: &GroupClipEdit) -> Project {
    let mut p = full();
    edit.apply_project(&mut p);
    p
}

fn ids() -> impl FnMut() -> ClipId {
    let mut next = 100;
    move || {
        next += 1;
        ClipId(next)
    }
}

fn range(start: u64, end: u64, tracks: &[TrackId]) -> TimeRange {
    TimeRange {
        start: Tick(start),
        end: Tick(end),
        tracks: tracks.to_vec(),
    }
}

#[test]
fn only_folded_layers_count_as_part_of_their_main_track() {
    let ops = ops_folded();
    let ids_in_order: Vec<TrackId> = ops.tracks.iter().map(|t| t.id).collect();
    assert_eq!(ids_in_order, [VOCAL, TWO, DRUMS]);
    assert_eq!(ops.layers(VOCAL).count(), 1);
    // Ausgeklappt ist die Lage eine Spur wie jede andere.
    let ops = ops_open();
    assert_eq!(ops.tracks.len(), 3);
    assert_eq!(ops.layers(VOCAL).count(), 0);
    // Ohne Unterspuren bleibt es dieselbe Kopie.
    let mut plain = full();
    plain.tracks.remove(1);
    let plain = Arc::new(plain);
    assert!(Arc::ptr_eq(&edit_project(&plain, &[]), &plain));
}

#[test]
fn a_range_on_a_folded_main_track_covers_its_layers() {
    let ops = ops_folded();
    let wide = with_layers(&ops, &range(0, 10, &[VOCAL, DRUMS]));
    assert_eq!(wide.tracks, [VOCAL, TWO, DRUMS]);
    assert_eq!(visible(&ops, wide).tracks, [VOCAL, DRUMS]);
    let ops = ops_open();
    assert_eq!(with_layers(&ops, &range(0, 10, &[VOCAL])).tracks, [VOCAL]);
}

#[test]
fn deleting_and_splitting_a_range_also_cuts_the_folded_layers() {
    let ops = ops_folded();
    let wide = with_layers(&ops, &range(800, 2200, &[VOCAL]));
    let edit = delete_range(&ops, &wide, RangeOp::Delete, false, &mut ids())
        .expect("geht")
        .expect("Edit");
    let after = applied(&edit);
    assert_eq!(spans(&after, VOCAL), [(0, 800), (2200, 800)]);
    assert_eq!(spans(&after, TWO), [(500, 300), (3500, 1000)]);
    assert_eq!(spans(&after, DRUMS), [(0, 4000)]);
    let edit = split_range(&ops, &wide, &mut ids())
        .expect("geht")
        .expect("Edit");
    assert_eq!(
        spans(&applied(&edit), TWO),
        [(500, 300), (800, 700), (3500, 1000)]
    );
    // Ausgeklappt bleibt die Lage liegen.
    let ops = ops_open();
    let only = with_layers(&ops, &range(800, 2200, &[VOCAL]));
    let edit = delete_range(&ops, &only, RangeOp::Delete, false, &mut ids())
        .expect("geht")
        .expect("Edit");
    assert_eq!(spans(&applied(&edit), TWO), [(500, 1000), (3500, 1000)]);
}

#[test]
fn rippling_a_range_out_moves_the_layers_once() {
    let ops = ops_folded();
    let wide = with_layers(&ops, &range(1600, 1900, &[VOCAL]));
    let edit = delete_range(&ops, &wide, RangeOp::Delete, true, &mut ids())
        .expect("geht")
        .expect("Edit");
    let after = applied(&edit);
    assert_eq!(spans(&after, VOCAL), [(0, 1000), (1700, 1000)]);
    assert_eq!(spans(&after, TWO), [(500, 1000), (3200, 1000)]);
    assert_eq!(spans(&after, DRUMS), [(0, 4000)]);
}

#[test]
fn duplicating_and_pasting_keep_each_part_on_its_lane() {
    let ops = ops_folded();
    let family = family_project(&full_without_layer(), &folded().1);
    let wide = with_layers(&ops, &range(0, 1500, &[VOCAL]));
    let change = duplicate_range(&ops, &wide, &mut ids())
        .expect("geht")
        .expect("Edit");
    let after = applied(&change.edit);
    assert_eq!(
        spans(&after, TWO),
        [(500, 1000), (2000, 1000), (3500, 1000)]
    );
    let board = copy_range(&ops, &wide).expect("Inhalt");
    let change = paste_range_in(
        &ops,
        &family,
        &board,
        Tick(8000),
        Snap::Off,
        Some(VOCAL),
        &mut ids(),
    )
    .expect("geht")
    .expect("Edit");
    let after = applied(&change.edit);
    assert_eq!(spans(&after, VOCAL).last(), Some(&(8000, 1000)));
    assert_eq!(spans(&after, TWO).last(), Some(&(8500, 1000)));
    assert_eq!(visible(&ops, change.range).tracks, [VOCAL]);
    // Auf eine Spur ohne Unterspuren passt der Bereich nicht, nichts wird geändert.
    let refused = paste_range_in(
        &ops,
        &family,
        &board,
        Tick(8000),
        Snap::Off,
        Some(DRUMS),
        &mut ids(),
    );
    assert_eq!(refused.map(|_| ()), Err(Refusal::Layers));
}

fn full_without_layer() -> Project {
    (*folded().0).clone()
}

#[test]
fn moving_a_range_takes_the_layers_along_or_refuses() {
    let ops = ops_folded();
    let family = family_project(&full_without_layer(), &folded().1);
    let wide = with_layers(&ops, &range(0, 1500, &[VOCAL]));
    let change = move_range_in(&ops, &family, &wide, Tick(6000), 0, false, &mut ids())
        .expect("geht")
        .expect("Edit");
    let after = applied(&change.edit);
    assert_eq!(spans(&after, VOCAL), [(2000, 1000), (6000, 1000)]);
    assert_eq!(spans(&after, TWO), [(3500, 1000), (6500, 1000)]);
    assert_eq!(visible(&ops, change.range).tracks, [VOCAL]);
    // Eine Zeile tiefer liegt Drums, ohne Unterspuren.
    let refused = move_range_in(&ops, &family, &wide, Tick(0), 1, false, &mut ids());
    assert_eq!(refused.map(|_| ()), Err(Refusal::Layers));
}

#[test]
fn shuffle_moves_the_later_clips_of_folded_layers_along() {
    let ops = ops_folded();
    // Löschen: ab dem Ende von Clip 1 rückt alles um seine Länge vor, die Lage mit.
    let edit = shuffle_delete_edit(&ops, &[ClipId(1)]).expect("Edit");
    let after = applied(&edit);
    assert_eq!(spans(&after, VOCAL), [(1000, 1000)]);
    assert_eq!(spans(&after, TWO), [(500, 1000), (2500, 1000)]);
    assert_eq!(spans(&after, DRUMS), [(0, 4000)]);
    // Duplizieren.
    let edit = shuffle_duplicate_edit(&ops, ClipId(1), ClipId(100)).expect("Edit");
    assert_eq!(spans(&applied(&edit), TWO), [(500, 1000), (4500, 1000)]);
    // Ausgeklappt bleibt die Lage stehen.
    let edit = shuffle_delete_edit(&ops_open(), &[ClipId(1)]).expect("Edit");
    assert_eq!(spans(&applied(&edit), TWO), [(500, 1000), (3500, 1000)]);
}

fn preview(ops: &Project, clip: u32, track: TrackId, start: u64) -> Preview {
    let place = placement_of(ops, ClipId(clip)).expect("Clip");
    Preview {
        clip: ClipId(clip),
        track,
        start: Tick(start),
        length: place.clip.length,
        offset: place.clip.offset,
        copy: false,
        looping: false,
    }
}

#[test]
fn shuffle_dragging_and_resizing_move_folded_layers_too() {
    let ops = ops_folded();
    let shuffled = |previews: Vec<Preview>| {
        applied(&shuffle_edit(&ops, &previews, false, || ClipId(100)).expect("Edit"))
    };
    // Auf derselben Spur wandert der Rest mit.
    let after = shuffled(shuffle_move_previews(&ops, preview(&ops, 1, VOCAL, 200)));
    assert_eq!(spans(&after, VOCAL), [(200, 1000), (2200, 1000)]);
    assert_eq!(spans(&after, TWO), [(500, 1000), (3700, 1000)]);
    // Auf eine andere Spur: an der alten Stelle schließt sich die Lücke.
    let after = shuffled(shuffle_move_previews(&ops, preview(&ops, 1, DRUMS, 9000)));
    assert_eq!(spans(&after, VOCAL), [(1000, 1000)]);
    assert_eq!(spans(&after, TWO), [(500, 1000), (2500, 1000)]);
    // Länger ziehen.
    let longer = Preview {
        length: Tick(1300),
        ..preview(&ops, 1, VOCAL, 0)
    };
    let after = shuffled(shuffle_resize_previews(
        &ops,
        longer,
        crate::timeline::edit::GrabZone::RightEdge,
    ));
    assert_eq!(spans(&after, TWO), [(500, 1000), (3800, 1000)]);
}

#[test]
fn a_folded_main_track_shows_one_line_per_hidden_lane() {
    let (_, mut hidden) = folded();
    let mut third = hidden[0].clone();
    third.id = TrackId(9);
    third.color = Rgb(9, 9, 9);
    hidden.push(third);
    let viewport = Viewport::new(1000.0, 0.05);
    let plain = (&[][..], Rgb(0, 0, 0));
    let marks = layer_marks(&hidden, VOCAL, &viewport, 100.0, 80.0, plain);
    // Zwei Lagen mit je zwei Clips.
    assert_eq!(marks.len(), 4);
    for (rect, _) in &marks {
        assert!(rect.y >= 100.0 && rect.y + rect.h <= 180.0, "{rect:?}");
        assert!(rect.h <= 3.0, "dezent: {rect:?}");
        assert!(rect.w > 0.0);
    }
    assert!(marks[0].0.y < marks[2].0.y, "je Lage eine eigene Linie");
    assert!(layer_marks(&hidden, DRUMS, &viewport, 100.0, 80.0, plain).is_empty());
    let lit = (&[ClipId(12)][..], Rgb(0, 0, 0));
    let marks = layer_marks(&hidden, VOCAL, &viewport, 100.0, 80.0, lit);
    assert_eq!(marks.iter().filter(|(_, c)| *c == Rgb(0, 0, 0)).count(), 2);
}

#[test]
fn dragging_a_folded_family_to_another_takes_the_lanes_along_or_stays() {
    let mut p = full();
    let bass = p.next_track_id();
    p.tracks
        .push(Track::new(bass, "Bass", Rgb(1, 2, 3), TrackKind::Audio));
    let two = p.next_track_id();
    let mut lane = Track::new(two, "Bass 2", Rgb(1, 2, 3), TrackKind::Audio);
    lane.parent = Some(bass);
    p.tracks.push(lane);
    // Beide Familien eingeklappt: Vocal, Drums, Bass sind die Zeilen.
    let mut view = p.clone();
    view.tracks.retain(|t| t.parent.is_none());
    let hidden: Vec<Track> = p
        .tracks
        .iter()
        .filter(|t| t.parent.is_some())
        .cloned()
        .collect();
    let ops = edit_project(&Arc::new(view), &hidden);
    let tracks = |to: TrackId| {
        let mut out: Vec<(u32, TrackId)> =
            group_previews(&ops, &p, &[ClipId(1), ClipId(11)], preview(&ops, 1, to, 0))
                .iter()
                .map(|p| (p.clip.0, p.track))
                .collect();
        out.sort_by_key(|(c, _)| *c);
        out
    };
    assert_eq!(tracks(bass), [(1, bass), (11, two)]);
    // Drums hat keine Lage: alle bleiben auf ihren Spuren.
    assert_eq!(tracks(DRUMS), [(1, VOCAL), (11, TWO)]);
}

#[test]
fn rippling_clips_of_a_folded_family_closes_the_gap_only_once() {
    let ops = ops_folded();
    let both = shuffle_delete_edit(&ops, &[ClipId(1), ClipId(11)]).expect("Edit");
    let after = applied(&both);
    assert_eq!(spans(&after, VOCAL), [(1000, 1000)]);
    assert_eq!(spans(&after, TWO), [(2500, 1000)]);
    // Ohne Clip der Hauptspur rückt die Lage für sich.
    let lane = shuffle_delete_edit(&ops, &[ClipId(11)]).expect("Edit");
    assert_eq!(spans(&applied(&lane), TWO), [(2500, 1000)]);
}
