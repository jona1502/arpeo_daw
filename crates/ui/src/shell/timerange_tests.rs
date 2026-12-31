//! Der Zeitbereich in der ganzen Oberfläche: echte Maus und Tasten, Historie und Schleife
//! (ADR 0084).

use gpui::{
    Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext, point, px,
    size,
};
use rustdaw_model::{Project, Tick, TrackId};

use super::Shell;
use crate::layout_tests::bounds;
use crate::mock::{MockEngine, demo_rows};
use crate::pages::song::SongPage;
use crate::song::demo::demo_project;
use crate::song::lane_rows::LanesShown;
use crate::song::track_layout::{Collapsed, row_layout};
use crate::timeline::rows::RowHeights;
use crate::timeline::toolstrip::Tool;

const BEAT: u64 = 960;

fn open(cx: &mut TestAppContext) -> (Entity<Shell>, &mut VisualTestContext) {
    cx.update(|cx| {
        cx.bind_keys(crate::global_key_bindings());
        crate::timeline::actions::bind_keys(cx);
        crate::song::track_actions::bind_keys(cx);
    });
    let link = Box::new(MockEngine::new(demo_rows()));
    let (shell, cx) = cx.add_window_view(|_, cx| Shell::new(link, demo_rows(), cx));
    cx.simulate_resize(size(px(1600.0), px(1200.0)));
    on_song(&shell, cx, |page, cx| {
        page.edit_project(cx, |p| *p = demo_project())
    });
    (shell, cx)
}

fn on_song<R>(
    shell: &Entity<Shell>,
    cx: &mut VisualTestContext,
    f: impl FnOnce(&mut SongPage, &mut gpui::Context<SongPage>) -> R,
) -> R {
    let page = shell.read_with(cx, |shell, _| shell.song_page.clone());
    let out = page.update(cx, f);
    cx.run_until_parked();
    out
}

fn project(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Project {
    shell.read_with(cx, |shell, cx| shell.song_page.read(cx).project().clone())
}

/// `(Spur, Beginn, Länge)` aller Clips, sortiert.
fn layout(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<(u32, u64, u64)> {
    let p = project(shell, cx);
    let mut all: Vec<_> = p
        .tracks
        .iter()
        .flat_map(|t| t.clips.iter().map(|c| (t.id.0, c.start.0, c.length.0)))
        .collect();
    all.sort_unstable();
    all
}

fn undo_len(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> usize {
    shell.read_with(cx, |shell, _| shell.state.history().undo_len())
}

fn undo(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    shell.update(cx, |shell, cx| shell.undo(cx));
    cx.run_until_parked();
}

/// Der Fensterpunkt bei `beats` in der Mitte der Zeile `row`.
fn at(shell: &Entity<Shell>, row: usize, beats: u64, cx: &mut VisualTestContext) -> Point<Pixels> {
    let project = project(shell, cx);
    let rows = row_layout(&project, &Collapsed::default(), &LanesShown::default());
    let origin = bounds(cx, "song-timeline").origin;
    on_song(shell, cx, |page, cx| {
        let view = page.timeline().read(cx);
        let x = view.viewport().tick_to_x(Tick(beats * BEAT)) as f32;
        let y = view.header_h() + rows.top(row) + rows.height(row) / 2.0 - view.scroll_y();
        origin + point(px(x), px(y))
    })
}

fn drag(from: Point<Pixels>, to: Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
}

/// Klick in die erste Zeile gibt der Zeitleiste den Fokus, dann R.
fn pick_tool(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    let p = at(shell, 0, 2, cx);
    drag(p, p, cx);
    cx.simulate_keystrokes("r");
    cx.run_until_parked();
    let tool = on_song(shell, cx, |page, cx| page.timeline().read(cx).tool());
    assert_eq!(tool, Tool::TimeRange);
}

/// `(Beginn, Ende, Spuren)` des Bereichs in Schlägen.
fn range(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Option<(u64, u64, Vec<TrackId>)> {
    on_song(shell, cx, |page, cx| {
        page.timeline()
            .read(cx)
            .time_range()
            .map(|r| (r.start.0 / BEAT, r.end.0 / BEAT, r.tracks.clone()))
    })
}

fn ids(shell: &Entity<Shell>, rows: &[usize], cx: &mut VisualTestContext) -> Vec<TrackId> {
    let p = project(shell, cx);
    rows.iter().map(|r| p.tracks[*r].id).collect()
}

/// Werkzeug und Bereich über die ersten beiden Spuren, Schläge 4 bis 12.
fn with_range(cx: &mut TestAppContext) -> (Entity<Shell>, &mut VisualTestContext) {
    let (shell, cx) = open(cx);
    pick_tool(&shell, cx);
    let (from, to) = (at(&shell, 0, 4, cx), at(&shell, 1, 12, cx));
    drag(from, to, cx);
    let tracks = ids(&shell, &[0, 1], cx);
    assert_eq!(range(&shell, cx), Some((4, 12, tracks)));
    (shell, cx)
}

#[gpui::test]
fn every_range_key_is_one_undo_step(cx: &mut TestAppContext) {
    let (shell, cx) = with_range(cx);
    let before = layout(&shell, cx);
    for keys in ["delete", "ctrl-x", "ctrl-d", "s"] {
        let steps = undo_len(&shell, cx);
        cx.simulate_keystrokes(keys);
        cx.run_until_parked();
        assert_eq!(undo_len(&shell, cx), steps + 1, "{keys}");
        assert_ne!(layout(&shell, cx), before, "{keys}");
        undo(&shell, cx);
        assert_eq!(layout(&shell, cx), before, "{keys}");
        // Ein Duplikat schiebt den Bereich weiter, für die nächste Taste neu aufziehen.
        let (from, to) = (at(&shell, 0, 4, cx), at(&shell, 1, 12, cx));
        cx.simulate_keystrokes("escape");
        drag(from, to, cx);
    }
}

#[gpui::test]
fn copy_and_paste_put_the_range_at_the_playhead(cx: &mut TestAppContext) {
    let (shell, cx) = with_range(cx);
    let steps = undo_len(&shell, cx);
    cx.simulate_keystrokes("ctrl-c");
    assert_eq!(undo_len(&shell, cx), steps, "Kopieren ändert nichts");
    let before = layout(&shell, cx);
    on_song(&shell, cx, |page, cx| {
        page.set_playhead(Tick(100 * BEAT), cx)
    });
    cx.simulate_keystrokes("ctrl-v");
    cx.run_until_parked();
    assert_eq!(undo_len(&shell, cx), steps + 1);
    let after = layout(&shell, cx);
    let new = after.iter().filter(|c| c.1 >= 100 * BEAT).count();
    assert_eq!(after.len(), before.len() + new);
    assert!(new >= 2);
    let tracks = ids(&shell, &[0, 1], cx);
    assert_eq!(range(&shell, cx), Some((100, 108, tracks)));
}

#[gpui::test]
fn escape_and_another_tool_clear_the_range(cx: &mut TestAppContext) {
    let (shell, cx) = with_range(cx);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(range(&shell, cx), None);
    let (from, to) = (at(&shell, 0, 4, cx), at(&shell, 1, 12, cx));
    drag(from, to, cx);
    cx.simulate_keystrokes("e");
    cx.run_until_parked();
    assert_eq!(range(&shell, cx), None);
}

#[gpui::test]
fn a_click_without_drag_clears_and_escape_cancels_a_drag(cx: &mut TestAppContext) {
    let (shell, cx) = with_range(cx);
    let old = range(&shell, cx);
    let from = at(&shell, 2, 20, cx);
    let to = at(&shell, 2, 30, cx);
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    cx.simulate_keystrokes("escape");
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    assert_eq!(range(&shell, cx), old);
    drag(from, from, cx);
    assert_eq!(range(&shell, cx), None);
}

#[gpui::test]
fn the_edges_can_be_dragged_and_shift_extends(cx: &mut TestAppContext) {
    let (shell, cx) = with_range(cx);
    let tracks = ids(&shell, &[0, 1], cx);
    let (end, further) = (at(&shell, 0, 12, cx), at(&shell, 0, 16, cx));
    drag(end, further, cx);
    assert_eq!(range(&shell, cx), Some((4, 16, tracks.clone())));
    let (start, earlier) = (at(&shell, 1, 4, cx), at(&shell, 1, 2, cx));
    drag(start, earlier, cx);
    assert_eq!(range(&shell, cx), Some((2, 16, tracks)));
    let below = at(&shell, 2, 20, cx);
    let shift = Modifiers::shift();
    cx.simulate_mouse_down(below, MouseButton::Left, shift);
    cx.simulate_mouse_up(below, MouseButton::Left, shift);
    cx.run_until_parked();
    let tracks = ids(&shell, &[0, 1, 2], cx);
    assert_eq!(range(&shell, cx), Some((2, 20, tracks)));
}

#[gpui::test]
fn dragging_inside_moves_the_range_in_one_step(cx: &mut TestAppContext) {
    let (shell, cx) = with_range(cx);
    let before = layout(&shell, cx);
    let steps = undo_len(&shell, cx);
    let (from, to) = (at(&shell, 0, 8, cx), at(&shell, 0, 18, cx));
    drag(from, to, cx);
    assert_eq!(undo_len(&shell, cx), steps + 1);
    let tracks = ids(&shell, &[0, 1], cx);
    assert_eq!(range(&shell, cx), Some((14, 22, tracks)));
    assert!(layout(&shell, cx).iter().any(|c| c.1 == 14 * BEAT));
    undo(&shell, cx);
    assert_eq!(layout(&shell, cx), before);
}

#[gpui::test]
fn the_range_becomes_the_loop(cx: &mut TestAppContext) {
    let (shell, cx) = with_range(cx);
    cx.simulate_keystrokes("shift-l");
    cx.run_until_parked();
    let (on, loop_range) = shell.read_with(cx, |s, cx| {
        (s.chrome.looping, s.song_page.read(cx).loop_range(cx))
    });
    assert!(on);
    assert_eq!(loop_range, Some((Tick(4 * BEAT), Tick(12 * BEAT))));
}

#[gpui::test]
fn the_right_click_menu_acts_on_the_range(cx: &mut TestAppContext) {
    let (shell, cx) = with_range(cx);
    let steps = undo_len(&shell, cx);
    let inside = at(&shell, 0, 8, cx);
    cx.simulate_mouse_down(inside, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(inside, MouseButton::Right, Modifiers::default());
    cx.run_until_parked();
    // Ohne Zwischenablage fehlt "Einfügen", der letzte Eintrag ist "Löschen".
    let delete = bounds(cx, "range-menu-5").center();
    cx.simulate_mouse_down(delete, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    assert_eq!(undo_len(&shell, cx), steps + 1);
}
