//! Eingefrorene Familie (ADR 0043 und 0096) in der Oberfläche: eine Änderung an einer Unterspur
//! taut die Hauptspur mit demselben Hinweis auf wie bei jeder eingefrorenen Spur, Undo friert
//! wieder ein.

use gpui::{Entity, TestAppContext, VisualTestContext, px, size};
use rustdaw_model::{
    AssetId, Clip, ClipContent, ClipId, Fades, Project, Rgb, Tick, Track, TrackId, TrackKind,
};

use super::*;
use crate::history::TrackFlag;
use crate::layout_tests::bounds;
use crate::mock::{MockEngine, demo_rows};

const VOCAL: TrackId = TrackId(0);
const TWO: TrackId = TrackId(1);

fn clip(id: u32) -> Clip {
    Clip {
        id: ClipId(id),
        start: Tick::ZERO,
        length: Tick(3840),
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

/// "Vocal" mit der Unterspur "Vocal 2", eingefroren.
fn open(cx: &mut TestAppContext) -> (Entity<Shell>, &mut VisualTestContext) {
    let link = Box::new(MockEngine::new(demo_rows()));
    let (shell, cx) = cx.add_window_view(|_, cx| Shell::new(link, demo_rows(), cx));
    cx.simulate_resize(size(px(1600.0), px(1000.0)));
    shell.update(cx, |shell, cx| {
        shell.song_page.update(cx, |page, cx| {
            page.edit_project(cx, |p| {
                *p = Project::new("T");
                for (name, parent, id) in [("Vocal", None, 1), ("Vocal 2", Some(VOCAL), 2)] {
                    let track = p.next_track_id();
                    let mut track = Track::new(track, name, Rgb(1, 2, 3), TrackKind::Audio);
                    track.parent = parent;
                    track.clips = vec![clip(id)];
                    p.tracks.push(track);
                }
            });
        });
    });
    cx.run_until_parked();
    shell.update(cx, |shell, cx| {
        shell
            .song_page
            .update(cx, |page, cx| page.freeze_as_is(VOCAL, 120.0, cx));
    });
    cx.run_until_parked();
    (shell, cx)
}

fn page<R>(
    shell: &Entity<Shell>,
    cx: &mut VisualTestContext,
    change: impl FnOnce(&mut SongPage, &mut gpui::Context<SongPage>) -> R,
) -> R {
    let result = shell.update(cx, |shell, cx| {
        shell.song_page.update(cx, |page, cx| change(page, cx))
    });
    cx.run_until_parked();
    result
}

fn frozen(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> bool {
    page(shell, cx, |page, _| page.is_frozen(VOCAL))
}

fn status(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> String {
    shell.read_with(cx, |shell, _| {
        let status = shell.status.as_ref();
        status.map_or_else(String::new, |(text, _)| text.to_string())
    })
}

fn undo(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    shell.update(cx, |shell, cx| shell.undo(cx));
    cx.run_until_parked();
}

#[gpui::test]
fn editing_a_layer_thaws_with_the_usual_hint_and_undo_freezes_again(cx: &mut TestAppContext) {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let (shell, cx) = open(cx);
    assert!(frozen(&shell, cx));
    for change in ["Pegel", "Stumm"] {
        page(&shell, cx, |page, cx| match change {
            "Pegel" => page.set_track_volume(TWO, -6.0, cx),
            _ => page.toggle_flag(TWO, TrackFlag::Mute, cx),
        });
        assert!(!frozen(&shell, cx), "{change}");
        assert!(status(&shell, cx).starts_with("Spur Vocal bearbeitet"));
        undo(&shell, cx);
        assert!(frozen(&shell, cx), "{change} zurück");
    }
}

#[gpui::test]
fn solo_on_a_layer_plays_live_only_while_it_lasts(cx: &mut TestAppContext) {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let (shell, cx) = open(cx);
    page(&shell, cx, |page, cx| {
        page.toggle_flag(TWO, TrackFlag::Solo, cx)
    });
    assert!(!frozen(&shell, cx));
    assert!(
        status(&shell, cx).contains("Solo"),
        "{}",
        status(&shell, cx)
    );
    page(&shell, cx, |page, cx| {
        page.toggle_flag(TWO, TrackFlag::Solo, cx)
    });
    assert!(frozen(&shell, cx));
}

#[gpui::test]
fn the_song_for_the_engine_plays_one_file_for_the_family(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    let clips = |p: &Project| -> Vec<usize> { p.tracks.iter().map(|t| t.clips.len()).collect() };
    let (song, own) = page(&shell, cx, |page, cx| {
        let song = page.song_snapshot(1, 120.0, false, Default::default(), cx);
        (song.project, page.project().clone())
    });
    assert_eq!(clips(&song), [1, 0]);
    assert_eq!(clips(&own), [1, 1], "das Projekt bleibt, wie es war");
    page(&shell, cx, |page, cx| page.unfreeze(VOCAL, cx));
    let song = page(&shell, cx, |page, cx| {
        page.song_snapshot(2, 120.0, false, Default::default(), cx)
            .project
    });
    assert_eq!(clips(&song), [1, 1]);
}

#[gpui::test]
fn the_head_of_a_frozen_layer_shows_the_snowflake(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    // Die drei Köpfe einer Unterspur: groß, mit eigener niedriger Höhe und eingeklappt.
    for form in ["groß", "niedrig", "eingeklappt"] {
        match form {
            "niedrig" => page(&shell, cx, |page, cx| page.set_row_heights("1:36", cx)),
            "eingeklappt" => page(&shell, cx, |page, cx| page.toggle_collapsed(TWO, cx)),
            _ => {}
        }
        let row = bounds(cx, "track-row-1");
        let mark = bounds(cx, "layer-frozen-1");
        assert!(
            mark.size.width > px(0.0) && mark.left() >= row.left() && mark.right() <= row.right(),
            "{form}: {mark:?} in {row:?}"
        );
        assert!(
            cx.debug_bounds("layer-frozen-0").is_none(),
            "nur Unterspuren"
        );
    }
    // Die schmale Zeile neben den Kanalzügen.
    page(&shell, cx, |page, cx| {
        page.set_track_view_mode(crate::song::track_view::TrackViewMode::Sidebar, cx)
    });
    let row = bounds(cx, "track-row-1");
    let mark = bounds(cx, "layer-frozen-1");
    assert!(
        mark.left() >= row.left() && mark.right() <= row.right(),
        "schmal: {mark:?} in {row:?}"
    );
    page(&shell, cx, |page, cx| page.unfreeze(VOCAL, cx));
    assert!(cx.debug_bounds("layer-frozen-1").is_none());
}
