//! Die Latenzzeile in der ganzen Shell: sie steht unter Pan und folgt der Engine.

use gpui::{TestAppContext, VisualTestContext, px, size};
use rustdaw_model::Slot;

use super::*;
use crate::link::RecordingLink;
use crate::mock::demo_rows;

/// Shell mit Tune und EQ auf der ersten Spur und einem EQ im Master.
fn open(
    cx: &mut TestAppContext,
) -> (
    Entity<Shell>,
    RecordingLink,
    TrackId,
    &mut VisualTestContext,
) {
    let probe = RecordingLink::new();
    let link = Box::new(probe.clone());
    let (shell, cx) = cx.add_window_view(|_, cx| Shell::new(link, demo_rows(), cx));
    cx.simulate_resize(size(px(1600.0), px(900.0)));
    let id = shell.update(cx, |shell, cx| {
        shell.song_page.update(cx, |page, cx| {
            page.edit_project(cx, |project| {
                *project = crate::song::demo::demo_project();
                project.tracks[0].inserts = Default::default();
                project.tracks[0].inserts[0] = Slot::built_in("Tune");
                project.tracks[0].inserts[1] = Slot::built_in("EQ");
                project.master_inserts = Default::default();
                project.master_inserts[0] = Slot::built_in("EQ");
                project.tracks[0].id
            })
        })
    });
    cx.run_until_parked();
    (shell, probe, id, cx)
}

fn tick(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    shell.update(cx, |shell, cx| shell.tick(cx));
    cx.run_until_parked();
}

#[gpui::test]
fn the_line_sits_below_pan_and_follows_the_engine(cx: &mut TestAppContext) {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let (shell, probe, id, cx) = open(cx);
    let owner = InsertOwner::Track(id);
    probe.set_latency((owner, 0), 20.0);
    probe.set_latency((owner, 1), 2.7);
    tick(&shell, cx);
    let line = crate::layout_tests::bounds(cx, &format!("latency-{}", id.0));
    let pan = crate::layout_tests::bounds(cx, &format!("io-pan-{}", id.0));
    let row = crate::layout_tests::bounds(cx, &format!("track-row-{}", id.0));
    assert!(line.origin.y >= pan.bottom_left().y, "unter Pan");
    assert!(line.bottom_left().y <= row.bottom_left().y, "in der Zeile");
    crate::layout_tests::bounds(cx, "latency-master");
    let text = |cx: &mut VisualTestContext| {
        shell.read_with(cx, |s, cx| s.song_page.read(cx).latency_of(Some(id), cx))
    };
    assert_eq!(
        text(cx).and_then(|c| c.label()).as_deref(),
        Some("Lat 22,7 ms")
    );
    probe.set_latency((owner, 0), 0.0);
    tick(&shell, cx);
    assert_eq!(
        text(cx).and_then(|c| c.label()).as_deref(),
        Some("Lat 2,7 ms")
    );
}

#[gpui::test]
fn the_plugin_row_of_the_full_mixer_shows_it_in_its_head(cx: &mut TestAppContext) {
    let (shell, probe, id, cx) = open(cx);
    probe.set_latency((InsertOwner::Track(id), 0), 20.0);
    probe.set_latency((InsertOwner::Master, 0), 3.0);
    shell.update(cx, |shell, cx| {
        shell
            .song_page
            .update(cx, |page, cx| page.select_track(Some(id), cx));
        shell.toggle_full_mixer(cx);
    });
    cx.run_until_parked();
    assert!(
        cx.debug_bounds("latency-chain").is_none(),
        "noch kein Stand"
    );
    tick(&shell, cx);
    let line = crate::layout_tests::bounds(cx, "latency-chain");
    let head = crate::layout_tests::bounds(cx, "chain-header");
    assert!(line.top() >= head.top() && line.bottom() <= head.bottom());
    // Der Master hat seine eigene Zahl.
    let master = crate::layout_tests::bounds(cx, "fm-master-device").center();
    cx.simulate_click(master, gpui::Modifiers::default());
    cx.run_until_parked();
    assert!(cx.debug_bounds("latency-chain").is_none(), "alte Zahl weg");
    tick(&shell, cx);
    crate::layout_tests::bounds(cx, "latency-chain");
}
