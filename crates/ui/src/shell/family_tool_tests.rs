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
