use std::cell::RefCell;
use std::rc::Rc;

use super::*;
use crate::layout_tests::bounds;
use crate::timeline::warpmarkers::{STRIP, WarpRequest};
use gpui::{Modifiers, TestAppContext, VisualTestContext, point};
use rustdaw_model::{AssetId, ClipContent, Fades, WarpMarker};

const LENGTH: u64 = 3840 * 4;

/// Demo Projekt mit einem langen Audio Clip ganz vorn auf der ersten Spur.
fn one_clip(markers: Vec<WarpMarker>) -> (Arc<Project>, ClipId) {
    let mut project = crate::song::demo::demo_project();
    let track = &mut project.tracks[0];
    track.clips.truncate(1);
    let clip = &mut track.clips[0];
    clip.start = Tick::ZERO;
    clip.length = Tick(LENGTH);
    clip.content = ClipContent::Audio {
        warp: None,
        asset: AssetId(1),
        gain_db: 0.0,
        fades: Fades::NONE,
        reversed: false,
        transpose_cents: 0,
        markers,
    };
    let id = clip.id;
    (Arc::new(project), id)
}

fn three() -> Vec<WarpMarker> {
    [0, LENGTH / 2, LENGTH]
        .map(|tick| WarpMarker {
            source_seconds: tick as f64 / 1920.0,
            tick: Tick(tick),
        })
        .to_vec()
}

struct Song {
    view: gpui::Entity<TimelineView>,
    requests: Rc<RefCell<Vec<WarpRequest>>>,
    clip: ClipId,
}

impl Song {
    /// Fensterpunkt bei `fx` (Anteil der Clip Breite) im oberen Streifen.
    fn strip(&self, cx: &mut VisualTestContext, fx: f32) -> Point<Pixels> {
        self.view.read_with(cx, |view, _| {
            let (rect, _) = view.fade_rect(self.clip).expect("Clip");
            let origin = view.bounds.get().origin;
            point(
                origin.x + px(rect.x + rect.w * fx),
                origin.y + px(rect.y + STRIP / 2.0),
            )
        })
    }
}

fn open(cx: &mut TestAppContext, markers: Vec<WarpMarker>) -> (Song, &mut VisualTestContext) {
    let (project, clip) = one_clip(markers);
    let (view, cx) = cx.add_window_view(|_, _| TimelineView::new(project, Theme::dark()));
    let requests = Rc::new(RefCell::new(Vec::new()));
    let sink = requests.clone();
    cx.update(|_, cx| {
        cx.subscribe(&view, move |_, event: &TimelineEvent, _| {
            if let TimelineEvent::Warp(request) = event {
                sink.borrow_mut().push(request.clone());
            }
        })
        .detach();
    });
    cx.run_until_parked();
    (
        Song {
            view,
            requests,
            clip,
        },
        cx,
    )
}

fn press(cx: &mut VisualTestContext, id: &str) {
    let at = bounds(cx, id).center();
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
}

fn down(cx: &mut VisualTestContext, at: Point<Pixels>, button: MouseButton, clicks: usize) {
    cx.simulate_event(gpui::MouseDownEvent {
        position: at,
        button,
        modifiers: Modifiers::none(),
        click_count: clicks,
        first_mouse: false,
    });
    cx.run_until_parked();
}

/// Rechtsklick auf die Mitte des Clips, dann "Warp Marker…".
fn show(song: &Song, cx: &mut VisualTestContext) {
    let at = song.strip(cx, 0.3) + point(px(0.0), px(20.0));
    down(cx, at, MouseButton::Right, 1);
    press(cx, "clip-menu-warp");
}

#[gpui::test]
fn a_double_click_in_the_strip_asks_for_a_marker(cx: &mut TestAppContext) {
    let (song, cx) = open(cx, Vec::new());
    let at = song.strip(cx, 0.25);
    // Ohne Anzeige tut der Doppelklick nichts.
    down(cx, at, MouseButton::Left, 2);
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    assert!(song.requests.borrow().is_empty());

    show(&song, cx);
    down(cx, at, MouseButton::Left, 2);
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    let requests = song.requests.borrow();
    assert_eq!(requests.len(), 1);
    let WarpRequest::Add { clip, tick, .. } = requests[0] else {
        panic!("{requests:?}");
    };
    assert_eq!(clip, song.clip);
    assert!(tick.0.abs_diff(LENGTH / 4) < 100, "{tick:?}");
}

#[gpui::test]
fn a_dragged_marker_is_reported_once_when_released(cx: &mut TestAppContext) {
    let (song, cx) = open(cx, three());
    show(&song, cx);
    let from = song.strip(cx, 0.5);
    let to = song.strip(cx, 0.625);
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    // Während des Zugs zeigt die Vorschau schon die neue Stelle, gemeldet ist nichts.
    let shown = song.view.read_with(cx, |v, _| {
        assert!(v.is_dragging());
        let project = v.warp_preview_project();
        let clip = placement_of(&project, song.clip).expect("Clip").clip;
        crate::song::warp_curve::markers_of(&clip).expect("Marker")[1].tick
    });
    assert!(shown > Tick(LENGTH / 2), "{shown:?}");
    assert!(song.requests.borrow().is_empty());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    let requests = song.requests.borrow();
    assert_eq!(requests.len(), 1);
    let WarpRequest::Move { markers, .. } = &requests[0] else {
        panic!("{requests:?}");
    };
    assert_eq!(markers[1].tick, shown);
    assert_eq!((markers[0], markers[2]), (three()[0], three()[2]));
}

#[gpui::test]
fn the_menus_delete_clear_and_quantize(cx: &mut TestAppContext) {
    let (song, cx) = open(cx, three());
    show(&song, cx);
    // "Transienten auf Raster legen" steht im Untermenü zuerst.
    press(cx, "warp-menu-0");
    let at = song.strip(cx, 0.5);
    down(cx, at, MouseButton::Right, 1);
    press(cx, "warp-menu-0");
    show(&song, cx);
    press(cx, "warp-menu-2");
    let requests = song.requests.borrow();
    assert!(
        matches!(
            requests[..],
            [
                WarpRequest::Quantize { .. },
                WarpRequest::Delete { index: 1, .. },
                WarpRequest::Clear { .. }
            ]
        ),
        "{requests:?}"
    );
}
