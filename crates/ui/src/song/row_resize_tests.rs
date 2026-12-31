//! Tests der frei gezogenen Zeilenhöhen (ADR 0094): Ziehen, Grenzen, Stufen des Inhalts,
//! Bündigkeit, Treffer, Zurücksetzen und Merken.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, TestAppContext,
    VisualTestContext, point, px, size,
};
use rustdaw_model::{
    AssetId, AutoTarget, Clip, ClipContent, ClipId, Project, Rgb, Send, Slot, Take, TakeGroup,
    TakeGroupId, TakeId, Tick, Track, TrackId, TrackKind,
};

use crate::design::{TRACK_BIG_ROW_H, TRACK_ROW_H, TRACK_TALL_ROW_H};
use crate::layout_tests::{assert_apart, assert_inside, bounds};
use crate::pages::song::{SongEvent, SongPage};
use crate::song::row_size::{
    HeadTier, MAX_ROW_H, MIN_ROW_H, RowSizes, SlotView, head_tier, slot_capacity, slot_view,
    snap_height,
};
use crate::song::track_keys::Step;
use crate::song::track_layout::COLLAPSED_ROW_H;
use crate::song::track_list::SlotWindow;
use crate::song::track_ops::TrackMenuItem;
use crate::theme::Theme;
use crate::timeline::rows::RowHeights;

type Events = Rc<RefCell<Vec<SongEvent>>>;

/// Audio Spur mit Clip, Inserts auf A, C und H und einem Send, eine MIDI und eine Send Spur.
fn project() -> Project {
    let mut p = Project::new("t");
    for (name, kind) in [
        ("Vocal", TrackKind::Audio),
        ("Keys", TrackKind::Midi),
        ("Hall", TrackKind::Bus),
    ] {
        let id = p.next_track_id();
        p.tracks.push(Track::new(id, name, Rgb(200, 80, 80), kind));
    }
    let hall = p.tracks[2].id;
    for (slot, name) in [(0, "EQ"), (2, "Comp"), (7, "Limiter")] {
        p.tracks[0].inserts[slot] = Slot::built_in(name);
    }
    p.tracks[0].sends[0] = Send {
        target: Some(hall),
        level_db: -12.0,
        ..Send::default()
    };
    p.tracks[0].clips.push(Clip {
        comp_of: None,
        muted: false,
        loop_len: None,
        loop_phase: Tick::ZERO,
        lanes: Vec::new(),
        id: ClipId(1),
        start: Tick(0),
        length: Tick(7680),
        offset: Tick::ZERO,
        name: "Clip".into(),
        color: None,
        content: ClipContent::Audio {
            warp: None,
            asset: AssetId(0),
            gain_db: 0.0,
            fades: rustdaw_model::Fades::NONE,
            reversed: false,
            transpose_cents: 0,
            markers: Vec::new(),
        },
    });
    p
}

fn open(
    project: Project,
    (width, height): (f32, f32),
    cx: &mut TestAppContext,
) -> (Entity<SongPage>, Events, &mut VisualTestContext) {
    let (page, cx) = cx.add_window_view(|_, cx| SongPage::with_project(project, Theme::dark(), cx));
    cx.simulate_resize(size(px(width), px(height)));
    let events: Events = Rc::default();
    let sink = events.clone();
    cx.update(|_, cx| {
        cx.subscribe(&page, move |_, event: &SongEvent, _| {
            sink.borrow_mut().push(event.clone())
        })
        .detach();
    });
    cx.run_until_parked();
    (page, events, cx)
}

const WIDE: (f32, f32) = (1920.0, 1400.0);

fn ids(page: &Entity<SongPage>, cx: &mut VisualTestContext) -> Vec<TrackId> {
    page.read_with(cx, |p, _| p.project().tracks.iter().map(|t| t.id).collect())
}

fn row_height(cx: &mut VisualTestContext, track: TrackId) -> f32 {
    f32::from(bounds(cx, &format!("track-row-{}", track.0)).size.height)
}

fn shown(cx: &mut VisualTestContext, id: &str) -> bool {
    let id: &'static str = Box::leak(id.to_owned().into_boxed_str());
    cx.debug_bounds(id).is_some()
}

/// Zieht die Greifzone `grip` um `dy` Pixel.
fn drag(cx: &mut VisualTestContext, grip: &str, dy: f32, modifiers: Modifiers) {
    let from = bounds(cx, grip).center();
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    let to = point(from.x, from.y + px(dy));
    cx.simulate_mouse_move(to, Some(MouseButton::Left), modifiers);
    cx.run_until_parked();
    cx.simulate_mouse_up(to, MouseButton::Left, modifiers);
    cx.run_until_parked();
}

fn double_click(cx: &mut VisualTestContext, id: &str) {
    let position = bounds(cx, id).center();
    cx.simulate_event(MouseDownEvent {
        position,
        button: MouseButton::Left,
        modifiers: Modifiers::default(),
        click_count: 2,
        first_mouse: false,
    });
    cx.simulate_event(MouseUpEvent {
        position,
        button: MouseButton::Left,
        modifiers: Modifiers::default(),
        click_count: 2,
    });
    cx.run_until_parked();
}

fn set_heights(page: &Entity<SongPage>, cx: &mut VisualTestContext, spec: String) {
    page.update(cx, |p, cx| p.set_row_heights(&spec, cx));
    cx.run_until_parked();
}

fn changes(events: &Events) -> usize {
    events
        .borrow()
        .iter()
        .filter(|e| matches!(e, SongEvent::RowHeights))
        .count()
}

/// Jede Spurzeile der Liste liegt genau neben ihrer Zeile der Zeitleiste.
fn assert_rows_match(page: &Entity<SongPage>, cx: &mut VisualTestContext) {
    cx.run_until_parked();
    let timeline = page.read_with(cx, |p, _| p.timeline().clone());
    let area = bounds(cx, "song-timeline");
    let expected: Vec<(TrackId, f32, f32)> = timeline.read_with(cx, |tl, _| {
        let rows = tl.row_layout();
        tl.project()
            .tracks
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let top = tl.header_height() + rows.top(i) - tl.scroll_y();
                (t.id, top, rows.height(i))
            })
            .collect()
    });
    for track in ids(page, cx) {
        let row = bounds(cx, &format!("track-row-{}", track.0));
        let (_, top, height) = *expected
            .iter()
            .find(|(id, ..)| *id == track)
            .expect("Zeile der Zeitleiste");
        assert_eq!(row.size.height, px(height), "Höhe der Spur {}", track.0);
        assert_eq!(row.top(), area.top() + px(top), "Lage der Spur {}", track.0);
    }
}

#[test]
fn heights_are_limited_and_snap_gently() {
    let marks = [TRACK_ROW_H, TRACK_BIG_ROW_H];
    assert_eq!(snap_height(3.0, &marks), MIN_ROW_H);
    assert_eq!(snap_height(5000.0, &marks), MAX_ROW_H);
    assert_eq!(snap_height(f32::NAN, &marks), MIN_ROW_H);
    assert_eq!(snap_height(124.0, &marks), TRACK_BIG_ROW_H);
    assert_eq!(snap_height(132.0, &marks), TRACK_BIG_ROW_H);
    assert_eq!(snap_height(120.0, &marks), 120.0);
    assert_eq!(snap_height(150.4, &marks), 150.0);
}

#[test]
fn content_goes_in_steps() {
    let tiers: Vec<HeadTier> = [24.0, 47.0, 48.0, 72.0, 96.0, 114.0, 600.0]
        .into_iter()
        .map(head_tier)
        .collect();
    assert_eq!(
        tiers,
        [
            HeadTier::Row,
            HeadTier::Row,
            HeadTier::Buttons,
            HeadTier::View,
            HeadTier::Mode,
            HeadTier::Full,
            HeadTier::Full
        ]
    );
    assert_eq!(slot_capacity(MIN_ROW_H), 1);
    assert_eq!(slot_capacity(TRACK_BIG_ROW_H), 5);
    assert_eq!(slot_capacity(TRACK_TALL_ROW_H), 10);
}

#[test]
fn occupied_slots_come_first_and_the_rest_is_counted() {
    let used = [
        true, false, true, false, false, false, false, true, false, false,
    ];
    let view = |window, height| slot_view(window, height, true, &used);
    let of = |slots: &[usize], hidden| SlotView {
        slots: slots.to_vec(),
        hidden,
    };
    // Zwei Plätze: A und C sind belegt, H zählt nur.
    assert_eq!(view(SlotWindow::All, 50.0), of(&[0, 2], 1));
    assert_eq!(view(SlotWindow::AE, 24.0), of(&[0], 1));
    assert_eq!(view(SlotWindow::AE, 76.0), of(&[0, 1, 2], 0));
    // Mit mehr Höhe erscheinen weitere Plätze ohne A-J.
    assert_eq!(
        view(SlotWindow::AE, 180.0).slots,
        (0..7).collect::<Vec<_>>()
    );
    assert_eq!(
        view(SlotWindow::FJ, 180.0).slots,
        (3..10).collect::<Vec<_>>()
    );
    assert_eq!(view(SlotWindow::AE, 600.0).slots.len(), 10);
    // Ohne eigene Höhe gilt das Fenster.
    assert_eq!(
        slot_view(SlotWindow::AE, TRACK_TALL_ROW_H, false, &used),
        of(&[0, 1, 2, 3, 4], 0)
    );
}

#[test]
fn heights_survive_their_text_form() {
    let p = project();
    let mut sizes = RowSizes::default();
    sizes.set_master(Some(180.0));
    sizes.set_track(p.tracks[1].id, Some(60.0));
    sizes.set_track(TrackId(99), Some(60.0));
    let text = sizes.encode(&p);
    assert!(!text.contains(char::is_whitespace), "{text}");
    let back = RowSizes::decode(&text);
    assert_eq!(back.master(), Some(180.0));
    assert_eq!(back.track(p.tracks[1].id), Some(60.0));
    assert_eq!(back.track(TrackId(99)), None, "gelöschte Spuren fallen weg");
    assert_eq!(RowSizes::decode("kaputt,:,7:x,m:"), RowSizes::default());
    assert_eq!(RowSizes::default().encode(&p), "");
}

#[gpui::test]
fn dragging_changes_only_this_track(cx: &mut TestAppContext) {
    let (page, events, cx) = open(project(), WIDE, cx);
    let tracks = ids(&page, cx);
    let revision = page.read_with(cx, |p, _| p.project().clone());
    drag(
        cx,
        &format!("row-grip-{}", tracks[1].0),
        72.0,
        Modifiers::default(),
    );
    assert_eq!(row_height(cx, tracks[1]), 200.0);
    assert_eq!(row_height(cx, tracks[0]), TRACK_BIG_ROW_H);
    assert_eq!(row_height(cx, tracks[2]), TRACK_BIG_ROW_H);
    assert_rows_match(&page, cx);
    // Auch in der Zeitleiste lässt sich ziehen.
    let grip = format!("row-grip-timeline-{}", tracks[2].0);
    drag(cx, &grip, -64.0, Modifiers::default());
    assert_eq!(row_height(cx, tracks[2]), 64.0);
    assert_rows_match(&page, cx);
    assert_eq!(changes(&events), 2, "eine Meldung je Zug");
    assert_eq!(
        page.read_with(cx, |p, _| p.project().clone()),
        revision,
        "kein Edit am Projekt"
    );
}

#[gpui::test]
fn the_height_stays_in_its_limits(cx: &mut TestAppContext) {
    let (page, _, cx) = open(project(), WIDE, cx);
    let track = ids(&page, cx)[0];
    let grip = format!("row-grip-{}", track.0);
    drag(cx, &grip, -500.0, Modifiers::default());
    assert_eq!(row_height(cx, track), MIN_ROW_H);
    drag(cx, &grip, 2000.0, Modifiers::default());
    assert_eq!(row_height(cx, track), MAX_ROW_H);
    assert_rows_match(&page, cx);
}

#[gpui::test]
fn a_click_on_the_grip_changes_nothing(cx: &mut TestAppContext) {
    let (page, events, cx) = open(project(), WIDE, cx);
    let track = ids(&page, cx)[0];
    drag(
        cx,
        &format!("row-grip-{}", track.0),
        0.0,
        Modifiers::default(),
    );
    assert_eq!(row_height(cx, track), TRACK_BIG_ROW_H);
    assert_eq!(changes(&events), 0);
}

#[gpui::test]
fn no_content_overlaps_at_any_height(cx: &mut TestAppContext) {
    let (page, _, cx) = open(project(), WIDE, cx);
    let tracks = ids(&page, cx);
    for height in (24..=300).step_by(4) {
        let spec: Vec<String> = tracks.iter().map(|t| format!("{}:{height}", t.0)).collect();
        set_heights(&page, cx, format!("m:{height},{}", spec.join(",")));
        for track in &tracks {
            let n = track.0;
            let row = bounds(cx, &format!("track-row-{n}"));
            assert_eq!(row.size.height, px(height as f32));
            let volume = format!("SongPage:TrackVolume(TrackId({n}))");
            let mut parts: Vec<String> = ["name", "solo", "mute", "rec"]
                .iter()
                .map(|p| format!("track-{p}-{n}"))
                .chain([volume.clone()])
                .chain(["row-view", "row-mode"].iter().map(|p| format!("{p}-{n}")))
                .chain(
                    ["input", "output", "vol", "pan"]
                        .iter()
                        .map(|p| format!("io-{p}-{n}")),
                )
                .chain((0..10).flat_map(|s| {
                    ["insert-chip", "insert-plus", "send-chip", "send-plus"]
                        .map(|p| format!("{p}-{n}-{s}"))
                }))
                .collect();
            parts.retain(|id| shown(cx, id));
            for id in &parts {
                assert_inside(cx, id, row);
            }
            assert_apart(cx, &parts);
            assert!(shown(cx, &format!("track-solo-{n}")), "{height}");
            assert!(shown(cx, &format!("track-mute-{n}")), "{height}");
            let h = height as f32;
            assert_eq!(shown(cx, &volume), h >= 114.0, "{n} {h}");
            assert_eq!(shown(cx, &format!("row-mode-{n}")), h >= 96.0);
            assert_eq!(shown(cx, &format!("row-view-{n}")), h >= 72.0);
        }
        let master = bounds(cx, "master-row");
        let mut parts: Vec<String> = [
            "master-label",
            "row-view-master",
            "row-mode-master",
            "SongPage:MasterVolume",
            "io-output-master",
            "io-vol-master",
        ]
        .iter()
        .map(|s| (*s).to_owned())
        .chain((0..10).map(|s| format!("master-insert-plus-{s}")))
        .collect();
        parts.retain(|id| shown(cx, id));
        for id in &parts {
            assert_inside(cx, id, master);
        }
        assert_apart(cx, &parts);
    }
}

#[gpui::test]
fn low_rows_show_the_occupied_slots_and_count_the_hidden(cx: &mut TestAppContext) {
    let (page, _, cx) = open(project(), WIDE, cx);
    let n = ids(&page, cx)[0].0;
    set_heights(&page, cx, format!("{n}:30"));
    assert!(shown(cx, &format!("insert-chip-{n}-0")));
    assert!(!shown(cx, &format!("insert-chip-{n}-2")));
    assert!(shown(cx, &format!("slots-hidden-inserts-{n}")));
    set_heights(&page, cx, format!("{n}:200"));
    assert!(shown(cx, &format!("insert-chip-{n}-7")));
    assert!(!shown(cx, &format!("slots-hidden-inserts-{n}")));
}

#[gpui::test]
fn shift_drags_every_row_and_the_double_click_resets(cx: &mut TestAppContext) {
    let (page, _, cx) = open(project(), WIDE, cx);
    let tracks = ids(&page, cx);
    let shift = Modifiers::shift();
    drag(cx, &format!("row-grip-{}", tracks[1].0), -68.0, shift);
    for track in &tracks {
        assert_eq!(row_height(cx, *track), 60.0);
    }
    assert_eq!(f32::from(bounds(cx, "master-row").size.height), 60.0);
    assert_rows_match(&page, cx);
    double_click(cx, &format!("row-grip-{}", tracks[0].0));
    assert_eq!(row_height(cx, tracks[0]), TRACK_BIG_ROW_H);
    assert_eq!(row_height(cx, tracks[1]), 60.0);
    double_click(cx, "row-grip-master");
    assert_eq!(
        f32::from(bounds(cx, "master-row").size.height),
        TRACK_BIG_ROW_H
    );
    assert_rows_match(&page, cx);
}

#[gpui::test]
fn the_menu_resets_the_height(cx: &mut TestAppContext) {
    let (page, _, cx) = open(project(), WIDE, cx);
    let track = ids(&page, cx)[0];
    set_heights(&page, cx, format!("{}:200", track.0));
    page.update(cx, |p, cx| {
        p.open_menu(track, point(px(40.0), px(200.0)), cx);
        p.pick_menu_item(TrackMenuItem::ResetHeight, cx);
    });
    cx.run_until_parked();
    assert_eq!(row_height(cx, track), TRACK_BIG_ROW_H);
    assert_eq!(page.read_with(cx, |p, _| p.row_heights_spec()), "");
}

#[gpui::test]
fn folding_keeps_the_height_and_dragging_unfolds(cx: &mut TestAppContext) {
    let (page, _, cx) = open(project(), WIDE, cx);
    let tracks = ids(&page, cx);
    set_heights(&page, cx, format!("{}:180", tracks[0].0));
    page.update(cx, |p, cx| p.set_all_collapsed(true, cx));
    cx.run_until_parked();
    assert_eq!(row_height(cx, tracks[0]), COLLAPSED_ROW_H);
    page.update(cx, |p, cx| p.set_all_collapsed(false, cx));
    cx.run_until_parked();
    assert_eq!(row_height(cx, tracks[0]), 180.0);
    // A-J ändert nur Zeilen ohne eigene Höhe.
    page.update(cx, |p, cx| p.set_insert_window(SlotWindow::All, cx));
    cx.run_until_parked();
    assert_eq!(row_height(cx, tracks[0]), 180.0);
    assert_eq!(row_height(cx, tracks[1]), TRACK_TALL_ROW_H);
    page.update(cx, |p, cx| p.toggle_collapsed(tracks[1], cx));
    cx.run_until_parked();
    drag(
        cx,
        &format!("row-grip-{}", tracks[1].0),
        60.0,
        Modifiers::default(),
    );
    assert_eq!(row_height(cx, tracks[1]), COLLAPSED_ROW_H + 60.0);
    assert!(!page.read_with(cx, |p, _| p.is_collapsed(tracks[1])));
    assert_rows_match(&page, cx);
}

#[gpui::test]
fn mixed_heights_stay_flush_with_takes_and_lanes(cx: &mut TestAppContext) {
    let mut p = project();
    p.tracks[0].take_groups.push(TakeGroup {
        id: TakeGroupId(0),
        start: Tick(0),
        length: Tick(3840),
        takes: vec![Take {
            id: TakeId(0),
            name: "Take 1".into(),
            asset: AssetId(0),
            offset: Tick::ZERO,
            lead: Tick::ZERO,
            length: Tick(3840),
            gain_db: 0.0,
        }],
        comp: Vec::new(),
    });
    let (page, _, cx) = open(p, WIDE, cx);
    let tracks = ids(&page, cx);
    page.update(cx, |p, cx| {
        p.toggle_takes(tracks[0], cx);
        p.add_lane(AutoTarget::TrackPan(tracks[0]), cx);
        p.add_lane(AutoTarget::MasterVolume, cx);
        p.add_lane(AutoTarget::TrackVolume(tracks[1]), cx);
    });
    set_heights(
        &page,
        cx,
        format!("m:40,{}:30,{}:260", tracks[0].0, tracks[1].0),
    );
    assert_rows_match(&page, cx);
    // Die Seitenleiste nimmt dieselben Höhen.
    page.update(cx, |p, cx| p.set_compact(true, cx));
    cx.run_until_parked();
    assert_eq!(row_height(cx, tracks[1]), TRACK_ROW_H);
    assert!(!shown(cx, &format!("row-grip-{}", tracks[1].0)));
    page.update(cx, |p, cx| p.set_compact(false, cx));
    cx.run_until_parked();
    assert_eq!(row_height(cx, tracks[1]), 260.0);
    assert_rows_match(&page, cx);
}

#[gpui::test]
fn the_dragged_row_stays_under_the_mouse(cx: &mut TestAppContext) {
    let mut p = project();
    for i in 0..30 {
        let id = p.next_track_id();
        p.tracks.push(Track::new(
            id,
            format!("S{i}"),
            Rgb(1, 2, 3),
            TrackKind::Audio,
        ));
    }
    // Die letzte Spur vor "+ Spur" und der Send Spur, weit unten in der Liste.
    let last = p
        .tracks
        .iter()
        .rfind(|t| t.kind != TrackKind::Bus)
        .map(|t| t.id)
        .expect("Spur");
    let (page, _, cx) = open(p, (1920.0, 900.0), cx);
    let timeline = page.read_with(cx, |p, _| p.timeline().clone());
    // Ganz ans Ende der Liste, dort würde das Kürzen der Zeile sonst alles nach unten ziehen.
    timeline.update(cx, |tl, cx| tl.set_scroll_y(100_000.0, cx));
    page.update(cx, |p, cx| {
        p.select_track(Some(last), cx);
        p.step_selection(Step::Next, cx);
        p.step_selection(Step::Prev, cx);
    });
    cx.run_until_parked();
    let grip = format!("row-grip-{}", last.0);
    let before = bounds(cx, &format!("track-row-{}", last.0)).top();
    for modifiers in [Modifiers::default(), Modifiers::shift()] {
        let from = bounds(cx, &grip).center();
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        let to = point(from.x, from.y - px(60.0));
        cx.simulate_mouse_move(to, Some(MouseButton::Left), modifiers);
        cx.run_until_parked();
        let during = bounds(cx, &format!("track-row-{}", last.0)).top();
        assert_eq!(during, before, "{modifiers:?}");
        assert_rows_match(&page, cx);
        cx.simulate_mouse_move(from, Some(MouseButton::Left), modifiers);
        cx.run_until_parked();
        cx.simulate_mouse_up(from, MouseButton::Left, modifiers);
        cx.run_until_parked();
    }
}

#[gpui::test]
fn a_clip_is_hit_in_a_low_row(cx: &mut TestAppContext) {
    let (page, _, cx) = open(project(), WIDE, cx);
    let track = ids(&page, cx)[0];
    set_heights(&page, cx, format!("{}:24", track.0));
    let timeline = page.read_with(cx, |p, _| p.timeline().clone());
    let area = bounds(cx, "song-timeline");
    let (x, top, height) = timeline.read_with(cx, |tl, _| {
        let rows = tl.row_layout();
        let x = tl.viewport().tick_to_x(Tick(1920)) as f32;
        (x, tl.header_height() + rows.top(0), rows.height(0))
    });
    assert_eq!(height, 24.0);
    // Knapp über der Greifzone gehört die Zeile noch dem Clip.
    let at = point(area.left() + px(x), area.top() + px(top + height - 5.0));
    cx.simulate_click(at, Modifiers::default());
    cx.run_until_parked();
    assert_eq!(
        timeline.read_with(cx, |tl, _| tl.selected()),
        Some(ClipId(1))
    );
}

#[gpui::test]
fn heights_work_in_a_narrow_window_and_go_to_a_new_page(cx: &mut TestAppContext) {
    let (page, _, cx) = open(project(), (1280.0, 800.0), cx);
    let tracks = ids(&page, cx);
    let grip = format!("row-grip-{}", tracks[0].0);
    drag(cx, &grip, -100.0, Modifiers::default());
    assert_eq!(row_height(cx, tracks[0]), TRACK_BIG_ROW_H - 100.0);
    assert_rows_match(&page, cx);
    let spec = page.read_with(cx, |p, _| p.row_heights_spec());
    page.update(cx, |p, cx| {
        p.set_row_heights("", cx);
    });
    cx.run_until_parked();
    assert_eq!(row_height(cx, tracks[0]), TRACK_BIG_ROW_H);
    let second = page.clone();
    set_heights(&second, cx, spec);
    let track = ids(&second, cx)[0];
    assert_eq!(row_height(cx, track), TRACK_BIG_ROW_H - 100.0);
}
