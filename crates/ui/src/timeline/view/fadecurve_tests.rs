use super::*;
use crate::layout_tests::bounds;
use crate::timeline::fade::FadeEdge;
use gpui::{Modifiers, TestAppContext, VisualTestContext, point};
use rustdaw_model::{FadeCurve, Fades};

/// Demo Projekt, dessen erster Clip ein langer Audio Clip mit beiden Blenden ist.
fn faded_project() -> (Arc<Project>, TrackId, ClipId) {
    let mut project = crate::song::demo::demo_project();
    let track = &mut project.tracks[0];
    let clip = &mut track.clips[0];
    clip.start = Tick::ZERO;
    clip.length = Tick(3840 * 4);
    clip.content = rustdaw_model::ClipContent::Audio {
        warp: None,
        asset: rustdaw_model::AssetId(1),
        gain_db: 0.0,
        fades: Fades {
            fade_in: Tick(3840),
            fade_out: Tick(3840),
            ..Fades::NONE
        },
        reversed: false,
        transpose_cents: 0,
        markers: Vec::new(),
    };
    let ids = (track.id, clip.id);
    (Arc::new(project), ids.0, ids.1)
}

fn click(cx: &mut VisualTestContext, id: &str) {
    let at = bounds(cx, id).center();
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
}

#[gpui::test]
fn a_right_click_on_a_fade_offers_the_shapes_and_writes_one_step(cx: &mut TestAppContext) {
    let (project, _, clip) = faded_project();
    let before = project.clone();
    let (view, cx) = cx.add_window_view(|_, _| TimelineView::new(project, Theme::dark()));
    let events = Rc::new(RefCell::new(Vec::new()));
    let sink = events.clone();
    cx.update(|_, cx| {
        cx.subscribe(&view, move |_, event: &TimelineEvent, _| {
            if let TimelineEvent::GroupEdit(edit) = event {
                sink.borrow_mut().push(edit.clone());
            }
        })
        .detach();
    });
    cx.run_until_parked();
    let at = view.update(cx, |view, _| {
        let (rect, _) = view.fade_rect(clip).expect("Clip");
        let origin = view.bounds.get().origin;
        point(origin.x + px(rect.x + 4.0), origin.y + px(rect.y + 14.0))
    });
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
        assert!(matches!(
            view.menu,
            Some(Menu {
                target: MenuTarget::FadeCurve {
                    edge: FadeEdge::In,
                    ..
                },
                ..
            })
        ));
    });
    // Vierte Zeile: die S Kurve.
    click(cx, "fade-curve-3");
    let fades = view.read_with(cx, |view, _| view.fade_rect(clip).expect("Clip").1);
    assert_eq!(
        (fades.curve_in, fades.curve_out),
        (FadeCurve::SCurve, FadeCurve::Linear)
    );
    assert_eq!(events.borrow().len(), 1);
    let mut after = view.read_with(cx, |view, _| Project::clone(view.project()));
    events.borrow()[0].revert_project(&mut after);
    assert_eq!(after.tracks, before.tracks);
}

#[gpui::test]
fn the_clip_menu_opens_the_same_choice(cx: &mut TestAppContext) {
    let (project, track, clip) = faded_project();
    let (view, cx) = cx.add_window_view(|_, _| TimelineView::new(project, Theme::dark()));
    view.update(cx, |view, cx| {
        view.menu = Some(Menu {
            at: point(px(40.0), px(40.0)),
            target: MenuTarget::Clip {
                track,
                clip,
                playhead: Tick::ZERO,
                split: Tick::ZERO,
            },
        });
        cx.notify();
    });
    cx.run_until_parked();
    let items = view.read_with(cx, |view, _| {
        menu_items(view.project(), clip, Tick::ZERO, Tick::ZERO)
    });
    let ix = items
        .iter()
        .position(|i| *i == ClipMenuItem::FadeOutCurve)
        .expect("Eintrag");
    // Einfügen fehlt ohne Zwischenablage, "In neue Spur rendern" steht erst dahinter.
    click(cx, &format!("clip-menu-{ix}"));
    click(cx, "fade-curve-1");
    let fades = view.read_with(cx, |view, _| view.fade_rect(clip).expect("Clip").1);
    assert_eq!(fades.curve_out, FadeCurve::EqualPower);
}
