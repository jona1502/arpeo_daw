use super::*;
use crate::layout_tests::bounds;
use gpui::{Modifiers, TestAppContext, VisualTestContext, point};
use rustdaw_model::{AutoTarget, Project};

/// Demo Projekt mit einem langen Audio Clip ganz vorn auf der ersten Spur.
fn one_clip() -> (Arc<Project>, ClipId) {
    let mut project = crate::song::demo::demo_project();
    let track = &mut project.tracks[0];
    track.clips.truncate(1);
    let clip = &mut track.clips[0];
    clip.start = Tick::ZERO;
    clip.length = Tick(3840 * 4);
    clip.content = rustdaw_model::ClipContent::Audio {
        warp: None,
        asset: rustdaw_model::AssetId(1),
        gain_db: 0.0,
        fades: rustdaw_model::Fades::NONE,
        reversed: false,
        transpose_cents: 0,
        markers: Vec::new(),
    };
    let id = clip.id;
    (Arc::new(project), id)
}

struct Song {
    view: gpui::Entity<TimelineView>,
    edits: Rc<RefCell<Vec<Box<ReplaceClipEdit>>>>,
    clip: ClipId,
}

impl Song {
    fn clip(&self, cx: &mut VisualTestContext) -> rustdaw_model::Clip {
        self.view.read_with(cx, |view, _| {
            placement_of(view.project(), self.clip).expect("Clip").clip
        })
    }

    /// Fensterpunkt bei `fx` (Anteil der Clip Breite) und `fy` (Anteil der Höhe der Kurve).
    fn at(&self, cx: &mut VisualTestContext, fx: f32, fy: f32) -> Point<Pixels> {
        self.view.read_with(cx, |view, _| {
            let (rect, _) = view.fade_rect(self.clip).expect("Clip");
            let plot = crate::timeline::clip_lane::plot(rect);
            let origin = view.bounds.get().origin;
            point(
                origin.x + px(plot.x + plot.w * fx),
                origin.y + px(plot.y + plot.h * fy),
            )
        })
    }
}

fn open(cx: &mut TestAppContext) -> (Song, &mut VisualTestContext) {
    let (project, clip) = one_clip();
    let (view, cx) = cx.add_window_view(|_, _| TimelineView::new(project, Theme::dark()));
    let edits = Rc::new(RefCell::new(Vec::new()));
    let sink = edits.clone();
    cx.update(|_, cx| {
        cx.subscribe(&view, move |_, event: &TimelineEvent, _| {
            if let TimelineEvent::Edit(edit) = event {
                sink.borrow_mut().push(edit.clone());
            }
        })
        .detach();
    });
    cx.run_until_parked();
    (Song { view, edits, clip }, cx)
}

fn press(cx: &mut VisualTestContext, id: &str) {
    let at = bounds(cx, id).center();
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
}

fn click(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
}

fn drag(cx: &mut VisualTestContext, from: Point<Pixels>, to: Point<Pixels>) {
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
}

/// Rechtsklick auf den Kopf des Clips, dann "Automation im Clip".
fn menu(song: &Song, cx: &mut VisualTestContext) {
    let at = song.at(cx, 0.5, 0.0) - point(px(0.0), px(6.0));
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
    cx.run_until_parked();
    press(cx, "clip-menu-automation");
}

#[gpui::test]
fn the_curve_lives_in_the_clip_and_every_gesture_is_one_step(cx: &mut TestAppContext) {
    let (song, cx) = open(cx);
    let before = song.clip(cx);
    menu(&song, cx);
    // Die zweite Zeile ist Pan.
    press(cx, "clip-auto-1");
    let lanes = song.clip(cx).lanes;
    assert_eq!(lanes.len(), 1);
    assert!(matches!(lanes[0].target, AutoTarget::TrackPan(_)));
    assert_eq!(song.edits.borrow().len(), 1);

    // Ein Klick setzt einen Punkt, gerechnet ab dem Beginn des Clips.
    let at = song.at(cx, 0.5, 0.5);
    click(cx, at);
    let points = song.clip(cx).lanes[0].points.clone();
    assert_eq!(points.len(), 1);
    assert_eq!(points[0].tick, Tick(3840 * 2));
    assert_eq!(song.edits.borrow().len(), 2);
    assert_eq!(song.clip(cx).start, before.start, "der Clip bleibt liegen");

    // Ziehen verschiebt ihn, ein Schritt.
    let to = song.at(cx, 0.75, 0.2);
    drag(cx, at, to);
    let moved = song.clip(cx).lanes[0].points.clone();
    assert_eq!(moved.len(), 1);
    assert_eq!(moved[0].tick, Tick(3840 * 3));
    assert!(moved[0].value > points[0].value);
    assert_eq!(song.edits.borrow().len(), 3);

    // Am Kopf greift man weiter den Clip, die Punkte wandern mit.
    let head = song.at(cx, 0.25, 0.0) - point(px(0.0), px(6.0));
    let right = song.at(cx, 0.5, 0.0) - point(px(0.0), px(6.0));
    drag(cx, head, right);
    let after = song.clip(cx);
    assert_eq!(after.start, Tick(3840));
    assert_eq!(after.lanes[0].points, moved);

    // Undo aller Schritte stellt den Anfang wieder her.
    let mut project = song.view.read_with(cx, |v, _| Project::clone(v.project()));
    for edit in song.edits.borrow().iter().rev() {
        edit.revert_project(&mut project);
    }
    assert_eq!(
        placement_of(&project, song.clip).expect("Clip").clip,
        before
    );
}

#[gpui::test]
fn points_are_deleted_and_the_lane_is_removed(cx: &mut TestAppContext) {
    let (song, cx) = open(cx);
    menu(&song, cx);
    press(cx, "clip-auto-0");
    let at = song.at(cx, 0.5, 0.5);
    click(cx, at);
    cx.dispatch_action(DeleteClip);
    cx.run_until_parked();
    let clip = song.clip(cx);
    assert_eq!(clip.lanes.len(), 1, "Entf löscht den Punkt, nicht den Clip");
    assert!(clip.lanes[0].points.is_empty());
    assert_eq!(song.edits.borrow().len(), 3);

    menu(&song, cx);
    press(cx, "clip-auto-remove");
    assert!(song.clip(cx).lanes.is_empty());
    assert_eq!(song.edits.borrow().len(), 4);
}
