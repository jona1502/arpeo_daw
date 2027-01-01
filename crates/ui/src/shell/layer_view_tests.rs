//! Unterspuren sichtbar und bedienbar (ADR 0096) im Fenster: Spurliste, Mixer, Plugin Reihe,
//! Menüs und der Aufnahme Ablauf.

use gpui::{Modifiers, MouseButton, TestAppContext, VisualTestContext, size};
use rustdaw_model::{InputChannels, Rgb, Slot, Track, TrackId, TrackKind};

use super::*;
use crate::layout_tests::{assert_apart, assert_inside, bounds};
use crate::link::RecordingLink;
use crate::mock::demo_rows;
use crate::popup::effect_logic::InsertOwner;
use crate::song::track_layout::LAYER_ROW_H;
use crate::song::track_ops::TrackMenuItem;

const VOCAL: TrackId = TrackId(0);
const TWO: TrackId = TrackId(1);
const DRUMS: TrackId = TrackId(2);

/// Vocal (mit EQ und scharf), darunter "Vocal 2", dahinter Drums. `layer` ohne die Lage.
fn open(
    cx: &mut TestAppContext,
    layer: bool,
    (w, h): (f32, f32),
) -> (Entity<Shell>, RecordingLink, &mut VisualTestContext) {
    let probe = RecordingLink::new();
    let link = Box::new(probe.clone());
    let (shell, cx) = cx.add_window_view(|_, cx| Shell::new(link, demo_rows(), cx));
    cx.simulate_resize(size(px(w), px(h)));
    shell.update(cx, |shell, cx| {
        shell.song_page.update(cx, |page, cx| {
            page.edit_project(cx, |p| {
                *p = Project::new("T");
                let vocal = p.next_track_id();
                let mut track = Track::new(vocal, "Vocal", Rgb(200, 80, 40), TrackKind::Audio);
                track.rec_arm = true;
                track.input = Some(InputChannels::Mono(1));
                track.inserts[0] = Slot::built_in("EQ");
                p.tracks.push(track);
                if layer {
                    let id = p.next_track_id();
                    let mut track = Track::new(id, "Vocal 2", Rgb(220, 130, 100), TrackKind::Audio);
                    track.parent = Some(vocal);
                    p.tracks.push(track);
                }
                let id = p.next_track_id();
                p.tracks
                    .push(Track::new(id, "Drums", Rgb(20, 90, 200), TrackKind::Audio));
            });
        });
    });
    cx.run_until_parked();
    (shell, probe, cx)
}

fn click(cx: &mut VisualTestContext, id: &str) {
    let at = bounds(cx, id).center();
    cx.simulate_click(at, Modifiers::default());
    cx.run_until_parked();
}

fn has(cx: &mut VisualTestContext, id: &str) -> bool {
    let id: &'static str = Box::leak(id.to_owned().into_boxed_str());
    cx.debug_bounds(id).is_some()
}

fn project(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Project {
    shell.read_with(cx, |shell, cx| shell.song_page.read(cx).project().clone())
}

fn open_track_menu(cx: &mut VisualTestContext, id: TrackId) {
    let at = bounds(cx, &format!("track-name-{}", id.0)).center();
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    cx.run_until_parked();
}

fn pick(cx: &mut VisualTestContext, item: TrackMenuItem) {
    click(cx, &format!("track-menu-item-{item:?}"));
}

#[gpui::test]
fn a_layer_sits_indented_and_lower_under_its_main_track(cx: &mut TestAppContext) {
    let (_shell, _, cx) = open(cx, true, (1920.0, 1080.0));
    let main = bounds(cx, "track-row-0");
    let layer = bounds(cx, "track-row-1");
    let drums = bounds(cx, "track-row-2");
    assert_eq!(layer.top(), main.bottom());
    assert_eq!(drums.top(), layer.bottom());
    assert_eq!(layer.size.height, px(LAYER_ROW_H));
    assert!(layer.size.height < main.size.height);
    assert!(bounds(cx, "track-swatch-1").left() > bounds(cx, "track-swatch-0").left());
    // Die Linie zur Hauptspur beginnt an ihrer Unterkante.
    assert_eq!(bounds(cx, "layer-line-1").top(), layer.top());
    // Ruhiger Hinweis statt Plätzen, keine Sends, kein Ausgang.
    assert!(has(cx, "layer-hint-1"));
    assert!(!has(cx, "insert-plus-1-0"));
    assert!(!has(cx, "send-add-1-0"));
    assert!(!has(cx, "io-output-1"));
    for id in [
        "io-input-1",
        "io-vol-1",
        "io-pan-1",
        "SongPage:TrackVolume(TrackId(1))",
    ] {
        assert!(has(cx, id), "{id}");
    }
}

#[gpui::test]
fn the_arrow_folds_the_layers_and_shows_their_number(cx: &mut TestAppContext) {
    let (shell, _, cx) = open(cx, true, (1920.0, 1080.0));
    assert!(!has(cx, "layer-count-0"));
    click(cx, "layer-fold-0");
    assert!(!has(cx, "track-row-1"));
    assert!(has(cx, "layer-count-0"), "eingeklappt steht die Zahl da");
    assert_eq!(
        bounds(cx, "track-row-2").top(),
        bounds(cx, "track-row-0").bottom()
    );
    // Die Zeitleiste hat dieselben Zeilen.
    let rows = shell.read_with(cx, |s, cx| {
        let page = s.song_page.read(cx);
        page.timeline().read(cx).project().tracks.len()
    });
    assert_eq!(rows, 3, "Vocal, Drums und die Zeile + Spur");
    click(cx, "layer-fold-0");
    assert!(has(cx, "track-row-1"));
    // Gemerkt wie das übrige Einklappen: ein Undo oder neuer Stand lässt es stehen.
    click(cx, "layer-fold-0");
    shell.update(cx, |shell, cx| {
        shell
            .song_page
            .update(cx, |page, cx| page.add_track(TrackKind::Audio, cx));
    });
    cx.run_until_parked();
    assert!(!has(cx, "track-row-1"));
}

#[gpui::test]
fn a_project_without_layers_looks_as_before(cx: &mut TestAppContext) {
    let (_shell, _, cx) = open(cx, false, (1920.0, 1080.0));
    for id in ["layer-fold-0", "layer-line-0", "layer-hint-0"] {
        assert!(!has(cx, id), "{id}");
    }
    let main = bounds(cx, "track-row-0");
    let drums = bounds(cx, "track-row-1");
    assert_eq!(main.size.height, drums.size.height);
    assert!(has(cx, "insert-plus-1-0"));
    assert!(has(cx, "io-output-1"));
}

#[gpui::test]
fn nothing_overlaps_in_a_layer_row_at_1280(cx: &mut TestAppContext) {
    let (shell, _, cx) = open(cx, true, (1280.0, 720.0));
    let head = [
        "track-name-1",
        "track-rec-1",
        "track-monitor-1",
        "track-solo-1",
        "track-mute-1",
        "SongPage:TrackVolume(TrackId(1))",
        "track-meter-1",
    ]
    .map(str::to_owned);
    assert_apart(cx, &head);
    let row = bounds(cx, "track-row-1");
    for id in &head {
        assert_inside(cx, id, row);
    }
    // Mit I/O, etwa bei breitem Fenster, auch dort nichts übereinander.
    cx.simulate_resize(size(px(1920.0), px(1080.0)));
    cx.run_until_parked();
    let io = ["io-input-1", "io-vol-1", "io-pan-1"].map(str::to_owned);
    assert_apart(cx, &io);
    let row = bounds(cx, "track-row-1");
    for id in &io {
        assert_inside(cx, id, row);
    }
    // Auch die Hauptspur mit Pfeil bleibt sortiert.
    let main = ["track-name-0", "layer-fold-0", "track-menu-button-0"].map(str::to_owned);
    assert_apart(cx, &main);
    // Eingeklappt, also niedrig, mit Pfeil, Zahl und Einrückung.
    cx.simulate_resize(size(px(1280.0), px(720.0)));
    shell.update(cx, |shell, cx| {
        shell.song_page.update(cx, |page, cx| {
            page.toggle_collapsed(VOCAL, cx);
            page.toggle_collapsed(TWO, cx);
        });
    });
    cx.run_until_parked();
    for folded in [false, true] {
        let mut ids: Vec<String> = [
            "track-swatch-0",
            "layer-fold-0",
            "track-mute-0",
            "track-monitor-0",
        ]
        .map(str::to_owned)
        .to_vec();
        assert_apart(cx, &ids);
        let row = bounds(cx, "track-row-0");
        for id in &ids {
            assert_inside(cx, id, row);
        }
        if folded {
            break;
        }
        ids = [
            "track-swatch-1",
            "track-name-1",
            "track-mute-1",
            "track-monitor-1",
        ]
        .map(str::to_owned)
        .to_vec();
        assert_apart(cx, &ids);
        click(cx, "layer-fold-0");
    }
}

#[gpui::test]
fn recording_shows_the_new_layer_at_once_and_says_so(cx: &mut TestAppContext) {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let (shell, _, cx) = open(cx, false, (1280.0, 720.0));
    shell.update(cx, |shell, cx| {
        shell.song_page.update(cx, |page, cx| {
            page.edit_project(cx, |p| {
                // Material unter dem Abspielkopf, damit eine Unterspur entsteht.
                let mut clip = crate::song::demo::demo_project().tracks[0].clips[0].clone();
                clip.start = Tick::ZERO;
                p.tracks[0].clips.push(clip);
                // Viele Spuren davor: die neue Zeile liegt außerhalb des Sichtbaren.
                for _ in 0..8 {
                    let id = p.next_track_id();
                    p.tracks
                        .insert(0, Track::new(id, "Füll", Rgb(1, 1, 1), TrackKind::Audio));
                }
            });
        });
        shell.toggle_recording(cx);
    });
    cx.run_until_parked();
    let after = project(&shell, cx);
    let layer = after
        .tracks
        .iter()
        .find(|t| t.parent == Some(VOCAL))
        .expect("Unterspur");
    let row = bounds(cx, &format!("track-row-{}", layer.id.0));
    assert!(row.top() >= px(0.0) && row.bottom() <= px(720.0), "{row:?}");
    shell.read_with(cx, |shell, _| {
        let (text, _) = shell.status.as_ref().expect("Meldung");
        assert_eq!(text.as_ref(), "Nimmt auf Vocal 2 auf (Unterspur von Vocal)");
    });
}

#[gpui::test]
fn recording_into_a_folded_family_opens_it(cx: &mut TestAppContext) {
    let (shell, _, cx) = open(cx, true, (1920.0, 1080.0));
    click(cx, "layer-fold-0");
    shell.update(cx, |shell, cx| {
        shell.song_page.update(cx, |page, cx| {
            page.edit_project(cx, |p| {
                let mut clip = crate::song::demo::demo_project().tracks[0].clips[0].clone();
                clip.start = Tick::ZERO;
                p.tracks[0].clips.push(clip);
            });
        });
        shell.toggle_recording(cx);
    });
    cx.run_until_parked();
    assert!(has(cx, "track-row-1"));
}

#[gpui::test]
fn the_row_of_a_layer_keeps_its_buttons(cx: &mut TestAppContext) {
    let (shell, _, cx) = open(cx, true, (1920.0, 1080.0));
    click(cx, "track-mute-1");
    assert!(project(&shell, cx).track(TWO).is_some_and(|t| t.mute));
    shell.update(cx, |shell, cx| shell.undo(cx));
    cx.run_until_parked();
    assert!(project(&shell, cx).track(TWO).is_some_and(|t| !t.mute));
}

#[gpui::test]
fn the_menu_detaches_a_layer_in_one_undo_step(cx: &mut TestAppContext) {
    let (shell, _, cx) = open(cx, true, (1920.0, 1080.0));
    let before = project(&shell, cx);
    open_track_menu(cx, TWO);
    assert!(!has(cx, "track-menu-item-Freeze"));
    pick(cx, TrackMenuItem::Detach);
    assert!(
        project(&shell, cx)
            .track(TWO)
            .is_some_and(|t| t.parent.is_none())
    );
    assert!(has(cx, "insert-plus-1-0"), "eigene Kette");
    shell.update(cx, |shell, cx| shell.undo(cx));
    cx.run_until_parked();
    assert_eq!(project(&shell, cx).tracks, before.tracks);
}

#[gpui::test]
fn the_menu_of_the_main_track_names_the_layers_it_deletes(cx: &mut TestAppContext) {
    let (shell, _, cx) = open(cx, true, (1920.0, 1080.0));
    let before = project(&shell, cx);
    open_track_menu(cx, VOCAL);
    let label = bounds(cx, "track-menu-item-Delete");
    let menu = bounds(cx, "track-menu");
    assert!(label.right() <= menu.right());
    assert!(has(cx, "track-menu-delete-with-1"));
    pick(cx, TrackMenuItem::Delete);
    assert_eq!(project(&shell, cx).tracks.len(), 1);
    shell.update(cx, |shell, cx| shell.undo(cx));
    cx.run_until_parked();
    assert_eq!(project(&shell, cx).tracks, before.tracks);
    open_track_menu(cx, DRUMS);
    assert!(!has(cx, "track-menu-delete-with-1"));
}

#[gpui::test]
fn the_full_mixer_shows_a_layer_as_a_narrow_strip_next_to_its_main(cx: &mut TestAppContext) {
    let (shell, _, cx) = open(cx, true, (1600.0, 1000.0));
    shell.update(cx, |shell, cx| shell.toggle_full_mixer(cx));
    cx.run_until_parked();
    let main = bounds(cx, "full-mixer-strip-0");
    let layer = bounds(cx, "full-mixer-strip-1");
    let drums = bounds(cx, "full-mixer-strip-2");
    assert!(layer.size.width < main.size.width);
    assert!(layer.left() >= main.right() && layer.right() <= drums.left());
    // Näher an der Hauptspur als an der nächsten: sichtbar verbunden.
    assert!(layer.left() - main.right() < drums.left() - layer.right());
    assert_eq!(layer.top(), main.top());
    assert!(!has(cx, "fm-ins-1-0"));
    assert!(!has(cx, "full-mixer-output-1"));
    assert!(has(cx, "full-mixer-input-1"));
    // Fader stehen auf einer Linie.
    assert_eq!(
        bounds(cx, "full-mixer-fader-0").top(),
        bounds(cx, "full-mixer-fader-1").top()
    );
    click(cx, "layer-strip-fold-0");
    assert!(!has(cx, "full-mixer-strip-1"));
    assert!(has(cx, "layer-strip-count-0"));
}

#[gpui::test]
fn the_dock_mixer_shows_a_layer_as_a_narrow_strip(cx: &mut TestAppContext) {
    let (shell, _, cx) = open(cx, true, (1600.0, 1000.0));
    shell.update(cx, |shell, cx| shell.show_bottom_tab(BottomTab::Mixer, cx));
    cx.run_until_parked();
    let main = bounds(cx, "mixer-strip-0");
    let layer = bounds(cx, "mixer-strip-1");
    assert!(layer.size.width < main.size.width);
    assert_eq!(layer.left(), main.right());
    assert!(!has(cx, "mixer-insert-1-0"));
}

#[gpui::test]
fn a_selected_layer_shows_the_chain_of_its_main_track(cx: &mut TestAppContext) {
    let (shell, _, cx) = open(cx, true, (1600.0, 1000.0));
    shell.update(cx, |shell, cx| {
        shell.song_page.update(cx, |page, cx| {
            page.select_track(Some(TWO), cx);
        });
        shell.toggle_full_mixer(cx);
    });
    cx.run_until_parked();
    let owner = shell.read_with(cx, |s, cx| s.full_mixer.read(cx).chain_owner());
    assert_eq!(owner, Some(InsertOwner::Track(VOCAL)));
    assert!(has(cx, "chain-owner-0"), "Name der Hauptspur im Kopf");
    assert!(has(cx, "chain-layer-1"), "und für welche Unterspur");
}

#[gpui::test]
fn a_one_sided_take_on_a_dodged_layer_also_sets_the_armed_track(cx: &mut TestAppContext) {
    use crate::song::as_mono::{AsMonoEdit, MonoSwap};
    let (shell, _, cx) = open(cx, true, (1600.0, 1000.0));
    shell.update(cx, |shell, cx| {
        shell.song_page.update(cx, |page, cx| {
            let before = page.project().clone();
            let edit = AsMonoEdit {
                swaps: vec![MonoSwap {
                    track: TWO,
                    name: "Vocal 2 01".into(),
                    stereo: rustdaw_model::AssetId(1),
                    mono: rustdaw_model::AssetId(2),
                    from: None,
                    to: Some(InputChannels::Mono(0)),
                    also: Some((VOCAL, Some(InputChannels::Mono(1)))),
                }],
            };
            page.edit_project(cx, |p| edit.apply_project(p));
            let after = page.project();
            for id in [VOCAL, TWO] {
                assert_eq!(
                    after.track(id).and_then(|t| t.input),
                    Some(InputChannels::Mono(0)),
                    "{id:?}"
                );
            }
            page.edit_project(cx, |p| edit.revert_project(p));
            assert_eq!(page.project().tracks, before.tracks);
        });
    });
}

#[gpui::test]
fn folded_layers_still_count_for_the_length_of_the_song(cx: &mut TestAppContext) {
    let (shell, _, cx) = open(cx, true, (1920.0, 1080.0));
    let len = |shell: &Entity<Shell>, cx: &mut VisualTestContext| {
        shell.read_with(cx, |s, cx| {
            s.song_page.read(cx).timeline().read(cx).song_len()
        })
    };
    shell.update(cx, |shell, cx| {
        shell.song_page.update(cx, |page, cx| {
            page.edit_project(cx, |p| {
                // Nur die Unterspur hat einen Clip, weit hinten.
                let mut clip = crate::song::demo::demo_project().tracks[0].clips[0].clone();
                clip.start = Tick(96_000);
                p.tracks[1].clips.push(clip);
            });
        });
    });
    cx.run_until_parked();
    let open_len = len(&shell, cx);
    assert!(open_len > Tick(96_000));
    click(cx, "layer-fold-0");
    assert_eq!(len(&shell, cx), open_len);
}

#[gpui::test]
fn the_menu_opens_the_color_picker_of_a_layer(cx: &mut TestAppContext) {
    let (shell, _, cx) = open(cx, true, (1920.0, 1080.0));
    open_track_menu(cx, TWO);
    pick(cx, TrackMenuItem::Color);
    let picker = shell.read_with(cx, |s, cx| s.song_page.read(cx).color_picker());
    assert_eq!(picker, Some(TWO));
}

#[gpui::test]
fn the_settings_of_a_layer_offer_no_output_and_no_inserts(cx: &mut TestAppContext) {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let (shell, _, cx) = open(cx, true, (1920.0, 1080.0));
    let info = |id| {
        shell.read_with(cx, |s, cx| {
            let project = s.song_page.read(cx).project();
            crate::popup::track_settings_logic::info(project, id, false, false)
        })
    };
    let layer = info(TWO).expect("Spur");
    assert_eq!(layer.layer_of.as_deref(), Some("Vocal"));
    assert_eq!(layer.output_label, "über Vocal");
    assert!(layer.inserts.is_empty() && layer.outputs.is_empty() && !layer.can_send);
    let main = info(VOCAL).expect("Spur");
    assert_eq!((main.layer_of, main.inserts.len()), (None, 10));
}

/// Lange Namen: "Lead Vocal" mit der Lage "Lead Vocal 2".
fn lead_names(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    shell.update(cx, |shell, cx| {
        shell.song_page.update(cx, |page, cx| {
            page.edit_project(cx, |p| {
                p.tracks[0].name = "Lead Vocal".into();
                p.tracks[1].name = "Lead Vocal 2".into();
            });
        });
    });
    cx.run_until_parked();
}

#[gpui::test]
fn narrow_strips_cut_on_the_right_and_keep_the_number(cx: &mut TestAppContext) {
    let (shell, _, cx) = open(cx, true, (1600.0, 1000.0));
    lead_names(&shell, cx);
    shell.update(cx, |shell, cx| shell.toggle_full_mixer(cx));
    cx.run_until_parked();
    let strip = bounds(cx, "full-mixer-strip-1");
    for id in ["full-mixer-hint-text-1", "name-number-1"] {
        assert_inside(cx, id, strip);
        assert!(bounds(cx, id).size.width > px(0.0), "{id}");
    }
    shell.update(cx, |shell, cx| {
        shell.toggle_full_mixer(cx);
        shell.show_bottom_tab(BottomTab::Mixer, cx);
    });
    cx.run_until_parked();
    let strip = bounds(cx, "mixer-strip-1");
    for id in ["mixer-layer-hint-text-1", "name-number-1"] {
        assert_inside(cx, id, strip);
        assert!(bounds(cx, id).size.width > px(0.0), "{id}");
    }
    // Eine Zeile, kein Umbruch.
    assert!(bounds(cx, "mixer-layer-hint-text-1").size.height < px(24.0));
}

#[gpui::test]
fn the_hint_of_the_arrow_follows_the_new_state(cx: &mut TestAppContext) {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let (_shell, _, cx) = open(cx, true, (1920.0, 1080.0));
    let wait = |cx: &mut VisualTestContext| {
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(1));
        cx.run_until_parked();
    };
    let at = bounds(cx, "layer-fold-0").center();
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.run_until_parked();
    // Geklickt, bevor der Hinweis erscheint: der alte darf nicht mehr kommen.
    click(cx, "layer-fold-0");
    wait(cx);
    assert!(!has(cx, "hint Unterspuren einklappen"));
    cx.simulate_mouse_move(
        at + gpui::point(px(1.0), px(0.0)),
        None,
        Modifiers::default(),
    );
    wait(cx);
    assert!(has(cx, "hint Unterspuren ausklappen (1)"));
}
