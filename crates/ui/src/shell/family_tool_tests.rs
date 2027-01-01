//! Werkzeuge der Zeitleiste bei Familien aus Haupt- und Unterspuren (ADR 0096), mit echter Maus
//! und echten Tasten: eingeklappt gehören die Lagen zur Hauptspur, ausgeklappt nicht.

use gpui::{
    Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext, point, px,
    size,
};
use rustdaw_model::{
    AssetId, Clip, ClipContent, ClipId, Fades, Project, Rgb, Tick, Track, TrackId, TrackKind,
};

use super::*;
use crate::layout_tests::bounds;
use crate::mock::{MockEngine, demo_rows};
use crate::timeline::arrange::ArrangeRequest;
use crate::timeline::view::TimelineEvent;
use rustdaw_model::MoveMode;

const VOCAL: TrackId = TrackId(0);
const TWO: TrackId = TrackId(1);
const DRUMS: TrackId = TrackId(2);
const BAR: u64 = 3840;

fn clip(id: u32, start: u64, length: u64) -> Clip {
    Clip {
        id: ClipId(id),
        start: Tick(start),
        length: Tick(length),
        offset: Tick::ZERO,
        name: format!("c{id}"),
        color: None,
        content: ClipContent::Audio {
            asset: AssetId(900),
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

/// Vocal mit Clips in Takt 1 und 3, "Vocal 2" mit Clips in Takt 1 und 5, Drums über vier Takte.
fn open(cx: &mut TestAppContext) -> (Entity<Shell>, &mut VisualTestContext) {
    cx.update(|cx| {
        cx.bind_keys(crate::global_key_bindings());
        crate::timeline::actions::bind_keys(cx);
        crate::song::track_actions::bind_keys(cx);
    });
    let link = Box::new(MockEngine::new(demo_rows()));
    let (shell, cx) = cx.add_window_view(|_, cx| Shell::new(link, demo_rows(), cx));
    cx.simulate_resize(size(px(1600.0), px(1000.0)));
    shell.update(cx, |shell, cx| {
        shell.song_page.update(cx, |page, cx| {
            page.edit_project(cx, |p| {
                *p = Project::new("T");
                for (name, parent, clips) in [
                    ("Vocal", None, vec![clip(1, 0, BAR), clip(2, 2 * BAR, BAR)]),
                    (
                        "Vocal 2",
                        Some(VOCAL),
                        vec![clip(11, 0, BAR), clip(12, 4 * BAR, BAR)],
                    ),
                    ("Drums", None, vec![clip(21, 0, 4 * BAR)]),
                ] {
                    let id = p.next_track_id();
                    let mut track = Track::new(id, name, Rgb(10, 20, 30), TrackKind::Audio);
                    track.parent = parent;
                    track.clips = clips;
                    p.tracks.push(track);
                }
                // Der Zähler steht hinter den von Hand vergebenen Kennungen.
                while p.next_clip_id().0 < 30 {}
            });
        });
    });
    cx.run_until_parked();
    (shell, cx)
}

fn project(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Project {
    shell.read_with(cx, |shell, cx| shell.song_page.read(cx).project().clone())
}

/// `(Beginn, Länge)` der Clips der Spur in Vierteltakten.
fn spans(shell: &Entity<Shell>, track: TrackId, cx: &mut VisualTestContext) -> Vec<(u64, u64)> {
    let p = project(shell, cx);
    let mut out: Vec<(u64, u64)> = p
        .track(track)
        .expect("Spur")
        .clips
        .iter()
        .map(|c| (c.start.0 * 4 / BAR, c.length.0 * 4 / BAR))
        .collect();
    out.sort_unstable();
    out
}

fn fold(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    shell.update(cx, |shell, cx| {
        shell
            .song_page
            .update(cx, |page, cx| page.toggle_layers(VOCAL, cx));
    });
    cx.run_until_parked();
}

/// Fensterpunkt in der Zeile der Spur `track` beim Vierteltakt `quarter`.
fn at(
    shell: &Entity<Shell>,
    track: TrackId,
    quarter: u64,
    cx: &mut VisualTestContext,
) -> Point<Pixels> {
    let y = bounds(cx, &format!("track-row-{}", track.0)).center().y;
    let x = shell.read_with(cx, |shell, cx| {
        let page = shell.song_page.read(cx);
        let view = page.timeline().read(cx);
        view.viewport().tick_to_x(Tick(quarter * BAR / 4)) as f32
    });
    point(bounds(cx, "song-timeline").origin.x + px(x), y)
}

fn drag(from: Point<Pixels>, to: Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
}

/// Zieht auf der Spur Vocal den Bereich von Vierteltakt `a` bis `b` auf.
fn select_range(shell: &Entity<Shell>, a: u64, b: u64, cx: &mut VisualTestContext) {
    // Ein Klick ins Leere gibt der Zeitleiste den Fokus, dann das Werkzeug Zeitbereich.
    let empty = at(shell, VOCAL, 30, cx);
    drag(empty, empty, cx);
    cx.simulate_keystrokes("r");
    cx.run_until_parked();
    let (from, to) = (at(shell, VOCAL, a, cx), at(shell, VOCAL, b, cx));
    drag(from, to, cx);
}

fn undo_len(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> usize {
    shell.read_with(cx, |shell, _| shell.state.history().undo_len())
}

fn undo(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    shell.update(cx, |shell, cx| shell.undo(cx));
    cx.run_until_parked();
}

#[gpui::test]
fn deleting_a_range_over_a_folded_family_is_one_step(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    fold(&shell, cx);
    let before = project(&shell, cx);
    let steps = undo_len(&shell, cx);
    select_range(&shell, 0, 4, cx);
    cx.simulate_keystrokes("delete");
    cx.run_until_parked();
    assert_eq!(spans(&shell, VOCAL, cx), [(8, 4)]);
    assert_eq!(spans(&shell, TWO, cx), [(16, 4)]);
    assert_eq!(undo_len(&shell, cx), steps + 1);
    undo(&shell, cx);
    assert_eq!(project(&shell, cx).tracks, before.tracks);
}

#[gpui::test]
fn an_open_family_only_changes_the_selected_track(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    select_range(&shell, 0, 4, cx);
    cx.simulate_keystrokes("delete");
    cx.run_until_parked();
    assert_eq!(spans(&shell, VOCAL, cx), [(8, 4)]);
    assert_eq!(spans(&shell, TWO, cx), [(0, 4), (16, 4)]);
}

#[gpui::test]
fn cutting_and_pasting_a_folded_range_keeps_the_lanes(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    fold(&shell, cx);
    select_range(&shell, 0, 4, cx);
    cx.simulate_keystrokes("ctrl-x");
    cx.run_until_parked();
    assert_eq!(spans(&shell, TWO, cx), [(16, 4)]);
    shell.update(cx, |shell, cx| {
        shell.song_page.update(cx, |page, cx| {
            page.select_track(Some(VOCAL), cx);
            page.set_playhead(Tick(6 * BAR), cx);
        });
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("ctrl-v");
    cx.run_until_parked();
    assert_eq!(spans(&shell, VOCAL, cx), [(8, 4), (24, 4)]);
    assert_eq!(spans(&shell, TWO, cx), [(16, 4), (24, 4)]);
}

#[gpui::test]
fn a_shuffle_delete_moves_the_folded_layers_too(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    fold(&shell, cx);
    let steps = undo_len(&shell, cx);
    let clip = at(&shell, VOCAL, 2, cx);
    drag(clip, clip, cx);
    cx.simulate_keystrokes("3 delete");
    cx.run_until_parked();
    assert_eq!(spans(&shell, VOCAL, cx), [(4, 4)]);
    assert_eq!(spans(&shell, TWO, cx), [(0, 4), (12, 4)]);
    assert_eq!(undo_len(&shell, cx), steps + 1);
}

#[gpui::test]
fn the_folded_row_shows_that_clips_lie_below(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    let marks = |shell: &Entity<Shell>, cx: &mut VisualTestContext| {
        shell.read_with(cx, |s, cx| {
            let page = s.song_page.read(cx);
            page.timeline().read(cx).layer_mark_rects().len()
        })
    };
    assert_eq!(marks(&shell, cx), 0);
    fold(&shell, cx);
    assert_eq!(marks(&shell, cx), 2, "ein Strich je Clip der Lage");
    fold(&shell, cx);
    assert_eq!(marks(&shell, cx), 0);
}

#[gpui::test]
fn tools_over_all_tracks_always_take_the_layers(cx: &mut TestAppContext) {
    for folded in [false, true] {
        let (shell, cx) = open(cx);
        shell.update(cx, |shell, cx| {
            shell.song_page.update(cx, |page, cx| {
                page.edit_project(cx, |p| {
                    let id = p.next_section_id();
                    p.sections.push(rustdaw_model::Section {
                        id,
                        name: "A".into(),
                        start: Tick::ZERO,
                        length: Tick(BAR),
                        color: Rgb(1, 2, 3),
                    });
                });
            });
        });
        cx.run_until_parked();
        if folded {
            fold(&shell, cx);
        }
        let id = project(&shell, cx).sections[0].id;
        shell.update(cx, |shell, cx| {
            let timeline = shell.song_page.read(cx).timeline().clone();
            timeline.update(cx, |_, cx| {
                cx.emit(TimelineEvent::Arrange(ArrangeRequest::DuplicateSection {
                    id,
                    to: Tick(BAR),
                    mode: MoveMode::Insert,
                }));
            });
        });
        cx.run_until_parked();
        assert_eq!(
            spans(&shell, TWO, cx),
            [(0, 4), (4, 4), (20, 4)],
            "eingeklappt {folded}"
        );
        assert_eq!(spans(&shell, DRUMS, cx).len(), 3, "eingeklappt {folded}");
    }
}

/// Die gewählten Clips, nach Kennung.
fn selected(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<u32> {
    let mut ids: Vec<u32> = shell.read_with(cx, |shell, cx| {
        let page = shell.song_page.read(cx);
        let view = page.timeline().read(cx);
        view.selected_ids().iter().map(|c| c.0).collect()
    });
    ids.sort_unstable();
    ids
}

/// Ein Klick ins Leere gibt der Zeitleiste den Fokus, dann Strg+A.
fn press_select_all(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    let empty = at(shell, VOCAL, 30, cx);
    drag(empty, empty, cx);
    cx.simulate_keystrokes("ctrl-a");
    cx.run_until_parked();
}

fn keys(keys: &str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
}

/// Wählt die Spur `track` und setzt den Abspielkopf auf Takt `bar` (ab 0).
fn aim(shell: &Entity<Shell>, track: TrackId, bar: u64, cx: &mut VisualTestContext) {
    shell.update(cx, |shell, cx| {
        shell.song_page.update(cx, |page, cx| {
            page.select_track(Some(track), cx);
            page.set_playhead(Tick(bar * BAR), cx);
        });
    });
    cx.run_until_parked();
}

fn total(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> usize {
    project(shell, cx)
        .tracks
        .iter()
        .map(|t| t.clips.len())
        .sum()
}

#[gpui::test]
fn select_all_takes_the_clips_of_folded_layers(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    fold(&shell, cx);
    press_select_all(&shell, cx);
    assert_eq!(selected(&shell, cx), [1, 2, 11, 12, 21]);
    // Ein Schritt am Song lässt die verdeckten Clips gewählt.
    keys("0", cx);
    let p = project(&shell, cx);
    assert!(
        p.tracks.iter().flat_map(|t| &t.clips).all(|c| c.muted),
        "alle stumm"
    );
    assert_eq!(selected(&shell, cx), [1, 2, 11, 12, 21]);
}

#[gpui::test]
fn folding_after_a_single_selection_still_deselects(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    let clip = at(&shell, TWO, 2, cx);
    drag(clip, clip, cx);
    assert_eq!(selected(&shell, cx), [11]);
    fold(&shell, cx);
    assert!(selected(&shell, cx).is_empty());
}

#[gpui::test]
fn deleting_everything_takes_the_folded_layers_in_one_step(cx: &mut TestAppContext) {
    for mode in ["1", "3"] {
        let (shell, cx) = open(cx);
        fold(&shell, cx);
        let before = project(&shell, cx);
        let steps = undo_len(&shell, cx);
        press_select_all(&shell, cx);
        keys(mode, cx);
        keys("delete", cx);
        assert_eq!(total(&shell, cx), 0, "Modus {mode}");
        assert_eq!(undo_len(&shell, cx), steps + 1);
        undo(&shell, cx);
        assert_eq!(project(&shell, cx).tracks, before.tracks, "Modus {mode}");
    }
}

#[gpui::test]
fn copying_everything_keeps_the_lanes(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    fold(&shell, cx);
    press_select_all(&shell, cx);
    keys("ctrl-c", cx);
    let steps = undo_len(&shell, cx);
    aim(&shell, VOCAL, 8, cx);
    keys("ctrl-v", cx);
    assert_eq!(spans(&shell, VOCAL, cx), [(0, 4), (8, 4), (32, 4), (40, 4)]);
    assert_eq!(spans(&shell, TWO, cx), [(0, 4), (16, 4), (32, 4), (48, 4)]);
    assert_eq!(spans(&shell, DRUMS, cx), [(0, 16), (32, 16)]);
    assert_eq!(undo_len(&shell, cx), steps + 1);
}

#[gpui::test]
fn cutting_everything_and_pasting_brings_every_clip_back(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    fold(&shell, cx);
    press_select_all(&shell, cx);
    keys("ctrl-x", cx);
    assert_eq!(total(&shell, cx), 0);
    aim(&shell, VOCAL, 0, cx);
    keys("ctrl-v", cx);
    assert_eq!(spans(&shell, VOCAL, cx), [(0, 4), (8, 4)]);
    assert_eq!(spans(&shell, TWO, cx), [(0, 4), (16, 4)]);
    assert_eq!(spans(&shell, DRUMS, cx), [(0, 16)]);
}

#[gpui::test]
fn pasting_where_a_lane_is_missing_changes_nothing(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    fold(&shell, cx);
    press_select_all(&shell, cx);
    keys("ctrl-c", cx);
    let before = project(&shell, cx);
    let steps = undo_len(&shell, cx);
    aim(&shell, DRUMS, 8, cx);
    keys("ctrl-v", cx);
    assert_eq!(project(&shell, cx).tracks, before.tracks);
    assert_eq!(undo_len(&shell, cx), steps);
}

#[gpui::test]
fn duplicating_everything_keeps_each_clip_on_its_track(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    fold(&shell, cx);
    press_select_all(&shell, cx);
    keys("ctrl-d", cx);
    assert_eq!(spans(&shell, VOCAL, cx), [(0, 4), (8, 4), (20, 4), (28, 4)]);
    assert_eq!(spans(&shell, TWO, cx), [(0, 4), (16, 4), (20, 4), (36, 4)]);
    assert_eq!(spans(&shell, DRUMS, cx), [(0, 16), (20, 16)]);
    assert_eq!(
        selected(&shell, cx).len(),
        5,
        "die Kopien, auch die verdeckten"
    );
}

#[gpui::test]
fn dragging_the_selection_takes_the_folded_clips_along(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    fold(&shell, cx);
    press_select_all(&shell, cx);
    let (from, to) = (at(&shell, VOCAL, 2, cx), at(&shell, VOCAL, 6, cx));
    drag(from, to, cx);
    assert_eq!(spans(&shell, VOCAL, cx), [(4, 4), (12, 4)]);
    assert_eq!(spans(&shell, TWO, cx), [(4, 4), (20, 4)]);
    assert_eq!(spans(&shell, DRUMS, cx), [(4, 16)]);
    // Auch beim zweiten Zug bleiben die verdeckten dabei.
    let (from, to) = (at(&shell, VOCAL, 6, cx), at(&shell, VOCAL, 2, cx));
    drag(from, to, cx);
    assert_eq!(spans(&shell, TWO, cx), [(0, 4), (16, 4)]);
}

#[gpui::test]
fn resizing_the_selection_also_resizes_the_folded_clips(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    fold(&shell, cx);
    press_select_all(&shell, cx);
    let end = |quarter, shell: &Entity<Shell>, cx: &mut VisualTestContext| {
        let edge = at(shell, VOCAL, quarter, cx);
        point(edge.x - px(2.0), edge.y)
    };
    let (from, to) = (end(4, &shell, cx), end(8, &shell, cx));
    drag(from, to, cx);
    assert_eq!(spans(&shell, VOCAL, cx), [(0, 8), (8, 8)]);
    assert_eq!(spans(&shell, TWO, cx), [(0, 8), (16, 8)]);
}

#[gpui::test]
fn the_folded_row_shows_that_its_hidden_clips_are_selected(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    let lit = |shell: &Entity<Shell>, cx: &mut VisualTestContext| {
        shell.read_with(cx, |s, cx| {
            let page = s.song_page.read(cx);
            page.timeline().read(cx).selected_mark_count()
        })
    };
    fold(&shell, cx);
    assert_eq!(lit(&shell, cx), 0);
    press_select_all(&shell, cx);
    assert_eq!(lit(&shell, cx), 2);
    keys("escape", cx);
    assert_eq!(lit(&shell, cx), 0);
}
