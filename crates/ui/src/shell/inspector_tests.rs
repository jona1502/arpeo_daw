//! Tests der Ansicht "Seitenleiste": zwei Kanalzüge neben schmalen Spurzeilen.

use gpui::{Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px, size};
use rustdaw_model::{Slot, TrackId, TrackKind};

use super::beat_timeline_tests::{on_song, open_demo};
use super::*;
use crate::design::TRACK_SLIM_ROW_H;
use crate::layout_tests::{assert_apart, assert_inside, bounds, window};
use crate::prefs::{MemoryPreferences, Preferences};
use crate::song::track_view::{TrackView, TrackViewMode};
use crate::timeline::rows::RowHeights;

fn shown(cx: &mut VisualTestContext, id: &str) -> bool {
    let id: &'static str = Box::leak(id.to_owned().into_boxed_str());
    cx.debug_bounds(id).is_some()
}

fn click(cx: &mut VisualTestContext, id: &str) {
    let at = bounds(cx, id).center();
    cx.simulate_click(at, Modifiers::default());
    cx.run_until_parked();
}

fn ids(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<TrackId> {
    on_song(shell, cx, |p, _| {
        p.project().tracks.iter().map(|t| t.id).collect()
    })
}

fn sidebar(cx: &mut TestAppContext) -> (Entity<Shell>, &mut VisualTestContext) {
    let (shell, cx) = open_demo(cx);
    cx.simulate_resize(size(px(1280.0), px(720.0)));
    cx.run_until_parked();
    click(cx, "view-mode-sidebar");
    (shell, cx)
}

/// Schaltet die Master Spur der gezeigten Ansicht im Menü um.
fn toggle_master_row(cx: &mut VisualTestContext) {
    click(cx, "view-menu-button");
    click(cx, "view-menu-master");
    click(cx, "view-menu-button");
}

fn assert_rows_match(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    let timeline = on_song(shell, cx, |p, _| p.timeline().clone());
    let area = bounds(cx, "song-timeline");
    let (id, top, height) = timeline.read_with(cx, |tl, _| {
        let rows = tl.row_layout();
        let first = tl.project().tracks[0].id;
        (
            first.0,
            tl.header_height() + rows.top(0) - tl.scroll_y(),
            rows.height(0),
        )
    });
    let row = bounds(cx, &format!("track-row-{id}"));
    assert_eq!(row.size.height, px(height));
    assert_eq!(row.top(), area.top() + px(top));
}

#[gpui::test]
fn the_two_strips_show_the_selected_track_and_the_master(cx: &mut TestAppContext) {
    let (shell, cx) = open_demo(cx);
    assert!(!shown(cx, "inspector"), "Spalten Ansicht ohne Kanalzüge");
    click(cx, "view-mode-sidebar");
    let tracks = ids(&shell, cx);
    // Ohne Auswahl steht die erste Spur da.
    assert!(shown(cx, &format!("inspector-strip-{}", tracks[0].0)));
    assert!(shown(cx, "inspector-master"));
    click(cx, &format!("track-row-{}", tracks[1].0));
    let strip = format!("inspector-strip-{}", tracks[1].0);
    assert!(shown(cx, &strip));
    // Ein zweiter Klick schließt nichts.
    click(cx, &format!("track-row-{}", tracks[1].0));
    assert!(shown(cx, &strip));
    click(cx, "view-mode-columns");
    assert!(!shown(cx, "inspector"));
}

#[gpui::test]
fn a_deleted_track_and_undo_update_the_strip(cx: &mut TestAppContext) {
    let (shell, cx) = sidebar(cx);
    let tracks = ids(&shell, cx);
    on_song(&shell, cx, |p, cx| p.select_track(Some(tracks[2]), cx));
    assert!(shown(cx, &format!("inspector-strip-{}", tracks[2].0)));
    on_song(&shell, cx, |p, cx| p.delete_track(tracks[2], cx));
    assert!(!shown(cx, &format!("inspector-strip-{}", tracks[2].0)));
    let next = on_song(&shell, cx, |p, _| p.selected_track()).unwrap_or(tracks[0]);
    assert!(shown(cx, &format!("inspector-strip-{}", next.0)));
    shell.update(cx, |shell, cx| shell.undo(cx));
    cx.run_until_parked();
    assert!(shown(cx, "inspector"));
}

#[gpui::test]
fn a_send_track_has_no_sends(cx: &mut TestAppContext) {
    let (shell, cx) = sidebar(cx);
    let bus = on_song(&shell, cx, |p, cx| {
        p.add_track(TrackKind::Bus, cx);
        let id = p.project().tracks.last().map(|t| t.id);
        p.select_track(id, cx);
        id
    })
    .expect("Send Spur");
    assert!(shown(cx, &format!("inspector-strip-{}", bus.0)));
    assert!(shown(cx, "inspector-no-sends"));
}

#[gpui::test]
fn the_rows_are_slim_and_stay_flush_and_drawn_heights_survive(cx: &mut TestAppContext) {
    let (shell, cx) = open_demo(cx);
    let tracks = ids(&shell, cx);
    let first = tracks[0].0;
    on_song(&shell, cx, |p, cx| {
        p.set_row_heights(&format!("{first}:90"), cx)
    });
    let spec = on_song(&shell, cx, |p, _| p.row_heights_spec());
    click(cx, "view-mode-sidebar");
    let row = bounds(cx, &format!("track-row-{first}"));
    assert_eq!(row.size.height, px(TRACK_SLIM_ROW_H));
    assert_rows_match(&shell, cx);
    for button in ["mute", "solo", "rec", "monitor"] {
        assert_inside(cx, &format!("track-{button}-{first}"), row);
    }
    assert_inside(cx, &format!("SongPage:TrackVolume(TrackId({first}))"), row);
    assert!(!shown(cx, &format!("row-grip-{first}")));
    click(cx, &format!("track-mute-{first}"));
    assert!(on_song(&shell, cx, |p, _| p.project().tracks[0].mute));
    shell.update(cx, |shell, cx| shell.undo(cx));
    cx.run_until_parked();
    click(cx, "view-mode-columns");
    let row = bounds(cx, &format!("track-row-{first}"));
    assert_eq!(row.size.height, px(90.0));
    assert_rows_match(&shell, cx);
    assert_eq!(on_song(&shell, cx, |p, _| p.row_heights_spec()), spec);
    // Der Wechsel selbst ändert das Projekt nicht.
    let before = on_song(&shell, cx, |p, _| p.revision());
    click(cx, "view-mode-sidebar");
    assert_eq!(on_song(&shell, cx, |p, _| p.revision()), before);
}

#[gpui::test]
fn the_strip_buttons_and_the_automation_mode_edit_the_track(cx: &mut TestAppContext) {
    let (shell, cx) = sidebar(cx);
    let first = ids(&shell, cx)[0];
    click(cx, &format!("fm-m-{}", first.0));
    assert!(on_song(&shell, cx, |p, _| p.project().tracks[0].mute));
    click(cx, &format!("inspector-mode-{}", first.0));
    let lanes = on_song(&shell, cx, |p, _| p.project().tracks[0].lanes.len());
    assert_eq!(lanes, 1);
}

#[gpui::test]
fn fader_and_buttons_stay_inside_a_small_window(cx: &mut TestAppContext) {
    let (shell, cx) = sidebar(cx);
    let first = ids(&shell, cx)[0];
    let panel = bounds(cx, "inspector");
    let all = window(cx);
    assert_inside(cx, "inspector", all);
    for id in [
        format!("fm-m-{}", first.0),
        format!("fm-s-{}", first.0),
        format!("full-mixer-fader-{}", first.0),
        "full-mixer-fader-master".to_owned(),
        "fm-master-mono".to_owned(),
    ] {
        assert_inside(cx, &id, panel);
    }
    assert!(bounds(cx, "song-timeline").size.width > px(400.0));
    assert_eq!(
        on_song(&shell, cx, |p, _| p.track_view().mode),
        TrackViewMode::Sidebar
    );
}

fn with_effects(shell: &Entity<Shell>, cx: &mut VisualTestContext, slots: &[usize]) -> TrackId {
    let slots = slots.to_vec();
    on_song(shell, cx, move |p, cx| {
        p.edit_project(cx, |p| {
            for slot in slots {
                p.tracks[0].inserts[slot] = Slot::built_in("EQ");
            }
        });
        p.project().tracks[0].id
    })
}

fn drag_to(cx: &mut VisualTestContext, from: &str, to: impl Fn(&mut VisualTestContext) -> String) {
    let none = Modifiers::default();
    let from = bounds(cx, from).center();
    cx.simulate_mouse_down(from, MouseButton::Left, none);
    let away = point(from.x + px(20.0), from.y + px(20.0));
    cx.simulate_mouse_move(away, Some(MouseButton::Left), none);
    cx.run_until_parked();
    let id = to(cx);
    let at = bounds(cx, &id).center();
    cx.simulate_mouse_move(at, Some(MouseButton::Left), none);
    cx.run_until_parked();
    cx.simulate_mouse_up(at, MouseButton::Left, none);
    cx.run_until_parked();
}

#[gpui::test]
fn the_strips_show_one_plus_below_the_last_used_slot(cx: &mut TestAppContext) {
    let (shell, cx) = sidebar(cx);
    let id = ids(&shell, cx)[0].0;
    assert!(shown(cx, "inspector-inserts-title"));
    assert!(shown(cx, &format!("fm-ins-{id}-0")));
    assert!(!shown(cx, &format!("fm-ins-{id}-1")));
    assert!(shown(cx, "fm-ins-master-0"));
    assert!(!shown(cx, "fm-ins-master-1"));
    with_effects(&shell, cx, &[2]);
    for slot in 0..=3 {
        assert!(shown(cx, &format!("fm-ins-{id}-{slot}")), "{slot}");
    }
    assert!(!shown(cx, &format!("fm-ins-{id}-4")));
    // Die Lücken davor zeigen kein "+".
    assert!(!shown(cx, &format!("fm-ins-plus-{id}-0")));
    assert!(shown(cx, &format!("fm-ins-plus-{id}-3")));
}

#[gpui::test]
fn an_effect_can_be_dragged_onto_any_slot_of_the_strips(cx: &mut TestAppContext) {
    let (shell, cx) = sidebar(cx);
    // Hoch genug, dass alle zehn Plätze ohne Rollen zu sehen sind.
    cx.simulate_resize(size(px(1600.0), px(1200.0)));
    let id = with_effects(&shell, cx, &[0]).0;
    drag_to(cx, &format!("fm-ins-{id}-0"), |cx| {
        assert!(
            shown(cx, &format!("fm-ins-{id}-6")),
            "alle Plätze beim Ziehen"
        );
        format!("fm-ins-{id}-6")
    });
    let slots = on_song(&shell, cx, |p, _| p.project().tracks[0].inserts.clone());
    assert!(matches!(slots[6], Slot::Plugin { .. }));
    assert_eq!(slots[0], Slot::Empty);
    drag_to(cx, &format!("fm-ins-{id}-6"), |_| {
        "fm-ins-master-4".to_owned()
    });
    let master = on_song(&shell, cx, |p, _| p.project().master_inserts.clone());
    assert!(matches!(master[4], Slot::Plugin { .. }));
}

#[gpui::test]
fn the_strip_bottoms_are_level_and_clear_of_the_scale(cx: &mut TestAppContext) {
    let (shell, cx) = sidebar(cx);
    let id = ids(&shell, cx)[0].0;
    let mute = bounds(cx, &format!("fm-m-{id}"));
    for other in ["fm-master-mono", "fm-master-dim"] {
        let b = bounds(cx, other);
        assert_eq!(
            (b.top(), b.size.height),
            (mute.top(), mute.size.height),
            "{other}"
        );
    }
    let fader = bounds(cx, &format!("full-mixer-fader-{id}"));
    assert!(mute.top() - fader.bottom() >= px(8.0), "{fader:?} {mute:?}");
}

#[gpui::test]
fn names_stay_readable_and_buttons_visible_in_a_narrow_list(cx: &mut TestAppContext) {
    let (shell, cx) = sidebar(cx);
    let id = ids(&shell, cx)[0].0;
    toggle_master_row(cx);
    for width in [1280.0, 1920.0] {
        cx.simulate_resize(size(px(width), px(720.0)));
        cx.run_until_parked();
        for narrow in [false, true] {
            if narrow {
                let from = bounds(cx, "track-col-handle-end").center();
                let to = point(px(0.0), from.y);
                let left = MouseButton::Left;
                cx.simulate_mouse_down(from, left, Modifiers::default());
                cx.simulate_mouse_move(to, Some(left), Modifiers::default());
                cx.simulate_mouse_up(to, left, Modifiers::default());
                cx.run_until_parked();
            }
            let row = bounds(cx, &format!("track-row-{id}"));
            let name = bounds(cx, &format!("track-name-{id}"));
            assert!(name.size.width >= px(72.0), "{width} {narrow}: {name:?}");
            let mut parts = vec![format!("track-name-{id}")];
            for button in ["mute", "solo", "rec", "monitor"] {
                parts.push(format!("track-{button}-{id}"));
            }
            parts.push(format!("SongPage:TrackVolume(TrackId({id}))"));
            for part in &parts {
                assert_inside(cx, part, row);
            }
            assert_apart(cx, &parts);

            let master = bounds(cx, "master-row");
            assert_eq!(master.size.height, px(TRACK_SLIM_ROW_H));
            assert_eq!(bounds(cx, "master-label").left(), name.left());
            for part in ["master-label", "master-value", "SongPage:MasterVolume"] {
                assert_inside(cx, part, master);
            }
        }
    }
}

#[gpui::test]
fn a_layer_shows_a_hint_instead_of_slots(cx: &mut TestAppContext) {
    let (shell, cx) = sidebar(cx);
    let layer = on_song(&shell, cx, |p, cx| {
        p.edit_project(cx, |p| p.tracks[1].parent = Some(p.tracks[0].id));
        p.project().tracks[1].id
    });
    on_song(&shell, cx, |p, cx| p.select_track(Some(layer), cx));
    assert!(shown(cx, &format!("inspector-strip-{}", layer.0)));
    assert!(shown(cx, "inspector-hint"));
    assert!(!shown(cx, &format!("fm-ins-{}-0", layer.0)));
}

#[gpui::test]
fn another_project_shows_its_first_track(cx: &mut TestAppContext) {
    let (shell, cx) = sidebar(cx);
    let old = ids(&shell, cx)[2];
    on_song(&shell, cx, |p, cx| p.select_track(Some(old), cx));
    on_song(&shell, cx, |p, cx| {
        let mut other = rustdaw_model::ProjectDocument::default();
        let mut track = rustdaw_model::Track::new(
            TrackId(40),
            "Neu",
            rustdaw_model::Rgb(1, 2, 3),
            TrackKind::Audio,
        );
        track.inserts[0] = Slot::built_in("EQ");
        other.project.tracks.push(track);
        p.replace_document(&other, Default::default(), cx);
    });
    assert!(shown(cx, "inspector-strip-40"));
    assert!(shown(cx, "fm-ins-40-1"));
    assert!(!shown(cx, &format!("inspector-strip-{}", old.0)));
}

#[gpui::test]
fn a_saved_sidebar_shows_the_strips_at_the_start(cx: &mut TestAppContext) {
    let (shell, cx) = open_demo(cx);
    let prefs = std::rc::Rc::new(MemoryPreferences::default());
    prefs.set_track_view(TrackView {
        mode: TrackViewMode::Sidebar,
        ..TrackView::default()
    });
    shell.update(cx, |shell, cx| shell.set_preferences(prefs, cx));
    cx.run_until_parked();
    let id = ids(&shell, cx)[0].0;
    assert!(shown(cx, &format!("inspector-strip-{id}")));
    assert!(shown(cx, "inspector-master"));
    assert_eq!(
        bounds(cx, &format!("track-row-{id}")).size.height,
        px(TRACK_SLIM_ROW_H)
    );
}

#[gpui::test]
fn the_master_row_is_off_beside_the_strips_and_can_be_shown(cx: &mut TestAppContext) {
    let (shell, cx) = sidebar(cx);
    let id = ids(&shell, cx)[0].0;
    let revision = on_song(&shell, cx, |p, _| p.revision());
    assert!(!shown(cx, "master-row"));
    assert!(shown(cx, "inspector-master"), "der Kanalzug bleibt");
    assert_rows_match(&shell, cx);
    let header = bounds(cx, "list-header");
    // Die erste Spur rückt direkt unter den Kopf.
    let first = bounds(cx, &format!("track-row-{id}"));
    assert_eq!(first.top(), header.bottom());
    toggle_master_row(cx);
    assert!(shown(cx, "master-row"));
    assert_rows_match(&shell, cx);
    assert_eq!(
        bounds(cx, &format!("track-row-{id}")).top(),
        header.bottom() + px(TRACK_SLIM_ROW_H)
    );
    // Die Wahl gilt je Ansicht.
    click(cx, "view-mode-columns");
    assert!(shown(cx, "master-row"));
    toggle_master_row(cx);
    assert!(!shown(cx, "master-row"));
    assert_rows_match(&shell, cx);
    click(cx, "view-mode-sidebar");
    assert!(shown(cx, "master-row"));
    assert_eq!(on_song(&shell, cx, |p, _| p.revision()), revision);
}

#[gpui::test]
fn a_hidden_master_row_takes_its_automation_rows_with_it(cx: &mut TestAppContext) {
    let (shell, cx) = open_demo(cx);
    on_song(&shell, cx, |p, cx| p.toggle_master_lanes(cx));
    let rows = |cx: &mut VisualTestContext| {
        on_song(&shell, cx, |p, cx| {
            p.timeline().read(cx).project().tracks.len()
        })
    };
    let with = rows(cx);
    toggle_master_row(cx);
    assert!(rows(cx) < with, "Automation Zeilen des Masters fehlen auch");
    assert_rows_match(&shell, cx);
    toggle_master_row(cx);
    assert_eq!(rows(cx), with);
}

#[gpui::test]
fn both_views_fit_at_1280_in_both_languages(cx: &mut TestAppContext) {
    use crate::i18n::{Lang, scoped};
    for lang in Lang::ALL {
        let _lang = scoped(lang);
        let (shell, cx) = open_demo(cx);
        cx.simulate_resize(size(px(1280.0), px(720.0)));
        cx.run_until_parked();
        let id = ids(&shell, cx)[0].0;
        // Spalten: Titel, Wahl und Symbole liegen im Kopf.
        let header = bounds(cx, "list-header");
        for part in [
            "header-title-tracks",
            "header-title-inserts",
            "section-lane-label",
            "view-menu-button",
            "view-mode-columns",
            "view-mode-sidebar",
        ] {
            assert_inside(cx, part, header);
        }
        let tracks = bounds(cx, "header-column-tracks");
        assert_inside(cx, "section-lane-label", tracks);
        click(cx, "view-menu-button");
        let menu = bounds(cx, "view-menu");
        for item in ["inserts", "sends", "master"] {
            assert_inside(cx, &format!("view-menu-{item}"), menu);
        }
        click(cx, "view-menu-button");
        // Seitenleiste: Kanalzüge und schmale Zeile.
        click(cx, "view-mode-sidebar");
        let panel = bounds(cx, "inspector");
        for part in [
            format!("inspector-mode-{id}"),
            "inspector-mode-master".to_owned(),
            "fm-master-mono".to_owned(),
            "fm-master-dim".to_owned(),
            format!("fm-m-{id}"),
        ] {
            assert_inside(cx, &part, panel);
        }
        let row = bounds(cx, &format!("track-row-{id}"));
        assert_inside(cx, &format!("track-name-{id}"), row);
        click(cx, "view-mode-columns");
    }
}
