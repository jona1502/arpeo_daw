//! Aufnahme auf Unterspuren in der Shell (ADR 0096): Reihenfolge beim Start, Abbruch, der eine
//! Undo Schritt und die Einstellung.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui::{TestAppContext, VisualTestContext};
use rustdaw_model::{
    AssetId, Clip, ClipContent, ClipId, Fades, InputChannels, ProjectDocument, Rgb, Track, TrackId,
    TrackKind,
};

use super::*;
use crate::link::{Landing, Recorded, RecordingLink};
use crate::mixer::InsertChoice;
use crate::mixer::view::MixerEvent;
use crate::mock::demo_rows;
use crate::prefs::{MemoryPreferences, Preferences};
use crate::song::clip_load::{ClipLoadPort, ClipLoads};
use crate::song::import::{AudioInfo, AudioProbe, ProbeError};

const MIC: TrackId = TrackId(0);

/// Jede Audio Datei ist zwei Sekunden lang.
struct TwoSeconds;

impl AudioProbe for TwoSeconds {
    fn probe(&self, _: &Path) -> Result<AudioInfo, ProbeError> {
        Ok(AudioInfo {
            duration_seconds: 2.0,
            peaks: vec![0.5],
            detail: None,
        })
    }
}

/// Die app meldet: alles geladen, für jeden Stand.
struct Loaded;

impl ClipLoadPort for Loaded {
    fn version(&self) -> u64 {
        1
    }

    fn read(&self, out: &mut ClipLoads) {
        out.tracking = true;
        out.revision = u64::MAX;
    }
}

fn material(id: u32, from: u64, to: u64) -> Clip {
    Clip {
        id: ClipId(id),
        start: Tick(from),
        length: Tick(to - from),
        offset: Tick::ZERO,
        name: "alt".into(),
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

/// Eine Audio Spur "Mic" (scharf), mit Material von 0 bis 4 s, wenn `occupied`.
fn open(
    cx: &mut TestAppContext,
    occupied: bool,
) -> (Entity<Shell>, RecordingLink, &mut VisualTestContext) {
    let probe = RecordingLink::new();
    let link = Box::new(probe.clone());
    let (shell, cx) = cx.add_window_view(|_, cx| Shell::new(link, demo_rows(), cx));
    shell.update(cx, |shell, cx| {
        shell.song_page.update(cx, |page, cx| {
            page.set_audio_probe(Arc::new(TwoSeconds));
            page.edit_project(cx, |p| {
                *p = Project::new("T");
                let id = p.next_track_id();
                let mut track = Track::new(id, "Mic", Rgb(4, 5, 6), TrackKind::Audio);
                track.rec_arm = true;
                track.input = Some(InputChannels::Mono(1));
                if occupied {
                    let clip = p.next_clip_id();
                    track.clips.push(material(clip.0, 0, 7680));
                }
                p.tracks.push(track);
            });
        });
    });
    cx.run_until_parked();
    (shell, probe, cx)
}

fn project(shell: &Shell, cx: &App) -> Project {
    shell.song_page.read(cx).project().clone()
}

fn valid(project: &Project) {
    let mut doc = ProjectDocument {
        project: project.clone(),
        ..ProjectDocument::default()
    };
    doc.check().expect("gültig");
    assert_eq!(doc.repair(), []);
}

fn take(wait_micros: Option<u64>, path: Option<&str>) -> Recorded {
    Recorded {
        path: path.map(PathBuf::from),
        start: Tick(0),
        lead_micros: 0,
        wait_micros,
        note: None,
        landing: Landing::Armed,
    }
}

/// Stoppt, liefert die Datei und wartet auf den Clip.
fn land(
    shell: &Entity<Shell>,
    probe: &RecordingLink,
    cx: &mut VisualTestContext,
    recorded: Recorded,
) {
    shell.update(cx, |shell, cx| shell.stop(cx));
    cx.run_until_parked();
    probe.push_recorded(recorded);
    shell.update(cx, |shell, cx| shell.collect_recordings(cx));
    cx.run_until_parked();
}

#[gpui::test]
fn the_layer_is_there_before_the_input_starts_and_play_does_not_wait(cx: &mut TestAppContext) {
    let (shell, probe, cx) = open(cx, true);
    shell.update(cx, |shell, cx| {
        shell.set_clip_load_port(Rc::new(Loaded));
        shell.clip_loads.refresh();
        shell.publish_song(Instant::now(), cx);
        assert!(shell.play_ready(cx));
        shell.toggle_recording(cx);
        let after = project(shell, cx);
        assert_eq!(after.tracks.len(), 2);
        let layer = &after.tracks[1];
        let tracks = probe.record_tracks();
        assert_eq!(tracks.len(), 1);
        assert_eq!(
            (tracks[0][0].track, tracks[0][0].input),
            (layer.id, Some(InputChannels::Mono(1)))
        );
        // Der Eingang startet, bevor Play die Position laufen lässt, und Play wartet nicht auf
        // den neuen Plan: die Aufnahme beginnt so früh wie ohne Unterspur.
        assert!(!shell.state.play_waiting(), "Play wartet nicht");
        assert!(probe.sent().contains(&Command::Play));
        assert!(!probe.sent_at_record_start().contains(&Command::Play));
    });
}

#[gpui::test]
fn a_take_on_a_layer_is_one_undo_step_that_can_be_redone(cx: &mut TestAppContext) {
    let (shell, probe, cx) = open(cx, true);
    let before = shell.read_with(cx, project);
    let steps = shell.read_with(cx, |s, _| s.state.history().undo_len());
    shell.update(cx, |shell, cx| {
        shell.toggle_monitor(MIC, cx);
        shell.toggle_recording(cx);
    });
    cx.run_until_parked();
    shell.read_with(cx, |shell, _| {
        // Das Anlegen ist schon aufgezeichnet, die Clips kommen in denselben Schritt.
        assert_eq!(shell.state.history().undo_len(), steps + 1);
    });
    land(&shell, &probe, cx, take(Some(0), Some("/r/mic.wav")));
    let after = shell.read_with(cx, project);
    let layer = after.tracks[1].id;
    assert_eq!(after.tracks[0].clips, before.tracks[0].clips);
    assert_eq!(after.tracks[1].clips.len(), 1);
    assert!(after.tracks[1].rec_arm && !after.tracks[0].rec_arm);
    valid(&after);
    shell.read_with(cx, |shell, _| {
        assert_eq!(shell.state.history().undo_len(), steps + 1);
        assert!(shell.monitor.is_on(layer) && !shell.monitor.is_on(MIC));
    });
    shell.update(cx, |shell, cx| shell.undo(cx));
    cx.run_until_parked();
    assert_eq!(shell.read_with(cx, project).tracks, before.tracks);
    shell.read_with(cx, |shell, _| assert!(shell.monitor.is_on(MIC)));
    shell.update(cx, |shell, cx| shell.redo(cx));
    cx.run_until_parked();
    assert_eq!(shell.read_with(cx, project).tracks, after.tracks);
}

#[gpui::test]
fn undo_and_redo_still_work_after_more_edits(cx: &mut TestAppContext) {
    let (shell, probe, cx) = open(cx, true);
    let before = shell.read_with(cx, project);
    shell.update(cx, |shell, cx| shell.toggle_recording(cx));
    cx.run_until_parked();
    let layer = shell.read_with(cx, project).tracks[1].id;
    // Während der Aufnahme und danach wird an der Unterspur weiter gearbeitet.
    let volume = |shell: &Entity<Shell>, cx: &mut VisualTestContext, from, to| {
        shell.update(cx, |shell, cx| {
            shell.apply_mixer(
                &MixerEvent::Volume {
                    track: layer,
                    from,
                    to,
                },
                cx,
            );
        });
        cx.run_until_parked();
    };
    volume(&shell, cx, 0.0, -3.0);
    land(&shell, &probe, cx, take(Some(0), Some("/r/mic.wav")));
    volume(&shell, cx, -3.0, -9.0);
    let after = shell.read_with(cx, project);
    assert_eq!(after.tracks[1].volume_db, -9.0);
    let mut undone = 0;
    while shell.read_with(cx, |s, _| s.state.history().can_undo()) {
        shell.update(cx, |shell, cx| shell.undo(cx));
        cx.run_until_parked();
        undone += 1;
        valid(&shell.read_with(cx, project));
    }
    assert_eq!(shell.read_with(cx, project).tracks, before.tracks);
    for _ in 0..undone {
        shell.update(cx, |shell, cx| shell.redo(cx));
        cx.run_until_parked();
    }
    assert_eq!(shell.read_with(cx, project).tracks, after.tracks);
}

/// Eine Hauptspur, deren Anlegen sich zurücknehmen lässt, und eine laufende Aufnahme.
fn recording_on_an_added_track(
    cx: &mut TestAppContext,
) -> (Entity<Shell>, RecordingLink, &mut VisualTestContext) {
    let (shell, probe, cx) = open(cx, true);
    shell.update(cx, |shell, cx| {
        let mic = project(shell, cx).tracks[0].clone();
        let edit = crate::history::AddTrackEdit { track: mic };
        shell.song_page.update(cx, |page, cx| {
            page.edit_project(cx, |p| {
                p.tracks.clear();
                edit.apply_project(p);
            });
        });
        shell.state.record(edit);
        shell.toggle_recording(cx);
    });
    cx.run_until_parked();
    (shell, probe, cx)
}

#[gpui::test]
fn undoing_during_the_recording_does_not_lose_the_take(cx: &mut TestAppContext) {
    // Einmal nur das Anlegen der Lage, dann auch die Hauptspur darunter.
    for undos in [1, 2] {
        let (shell, probe, cx) = recording_on_an_added_track(cx);
        for _ in 0..undos {
            shell.update(cx, |shell, cx| shell.undo(cx));
            cx.run_until_parked();
            valid(&shell.read_with(cx, project));
        }
        land(&shell, &probe, cx, take(Some(0), Some("/r/mic.wav")));
        let after = shell.read_with(cx, project);
        valid(&after);
        let clips: usize = after.tracks.iter().map(|t| t.clips.len()).sum();
        assert_eq!(clips, 3 - undos, "die Aufnahme ist nicht verloren");
    }
}

#[gpui::test]
fn duplicating_while_recording_survives_undo_and_redo(cx: &mut TestAppContext) {
    let (shell, probe, cx) = open(cx, true);
    let before = shell.read_with(cx, project);
    shell.update(cx, |shell, cx| shell.toggle_recording(cx));
    cx.run_until_parked();
    shell.update(cx, |shell, cx| {
        shell
            .song_page
            .update(cx, |page, cx| page.duplicate_track(MIC, cx));
    });
    cx.run_until_parked();
    land(&shell, &probe, cx, take(Some(0), Some("/r/mic.wav")));
    let after = shell.read_with(cx, project);
    valid(&after);
    for _ in 0..2 {
        shell.update(cx, |shell, cx| shell.undo(cx));
        cx.run_until_parked();
        valid(&shell.read_with(cx, project));
    }
    assert_eq!(shell.read_with(cx, project).tracks, before.tracks);
    for _ in 0..2 {
        shell.update(cx, |shell, cx| shell.redo(cx));
        cx.run_until_parked();
    }
    assert_eq!(shell.read_with(cx, project).tracks, after.tracks);
}

#[gpui::test]
fn a_take_without_material_leaves_nothing_behind(cx: &mut TestAppContext) {
    for recorded in [take(None, Some("/r/a.wav")), take(Some(0), None)] {
        let (shell, probe, cx) = open(cx, true);
        let before = shell.read_with(cx, project);
        let steps = shell.read_with(cx, |s, _| s.state.history().undo_len());
        shell.update(cx, |shell, cx| {
            shell.toggle_monitor(MIC, cx);
            shell.toggle_recording(cx);
        });
        cx.run_until_parked();
        land(&shell, &probe, cx, recorded);
        assert_eq!(shell.read_with(cx, project).tracks, before.tracks);
        shell.read_with(cx, |shell, _| {
            assert_eq!(shell.state.history().undo_len(), steps);
            assert!(shell.monitor.is_on(MIC));
        });
    }
}

#[gpui::test]
fn a_take_that_never_reaches_the_punch_leaves_nothing_behind(cx: &mut TestAppContext) {
    let (shell, probe, cx) = open(cx, true);
    let before = shell.read_with(cx, project);
    shell.update(cx, |shell, cx| {
        shell.toggle_recording(cx);
        // Der Punch Bereich liegt weit hinter dem Ende der Datei.
        shell.punch_take = Some((Tick(96_000), Tick(99_000)));
    });
    cx.run_until_parked();
    land(&shell, &probe, cx, take(Some(0), Some("/r/mic.wav")));
    assert_eq!(shell.read_with(cx, project).tracks, before.tracks);
}

#[gpui::test]
fn a_clip_that_runs_into_later_material_lands_on_a_layer(cx: &mut TestAppContext) {
    let (shell, probe, cx) = open(cx, false);
    shell.update(cx, |shell, cx| {
        shell.song_page.update(cx, |page, cx| {
            page.edit_project(cx, |p| {
                p.tracks[0].clips.push(material(50, 1920, 7680));
            });
        });
        shell.toggle_recording(cx);
    });
    cx.run_until_parked();
    let before = shell.read_with(cx, project);
    assert_eq!(before.tracks.len(), 1, "am Start frei");
    land(&shell, &probe, cx, take(Some(0), Some("/r/mic.wav")));
    let after = shell.read_with(cx, project);
    assert_eq!(after.tracks.len(), 2);
    assert_eq!(after.tracks[0].clips, before.tracks[0].clips);
    assert_eq!(after.tracks[1].clips.len(), 1);
    assert_eq!(after.tracks[1].parent, Some(MIC));
    valid(&after);
    shell.update(cx, |shell, cx| shell.undo(cx));
    cx.run_until_parked();
    assert_eq!(shell.read_with(cx, project).tracks, before.tracks);
}

#[gpui::test]
fn a_loop_recording_puts_the_whole_group_on_one_layer(cx: &mut TestAppContext) {
    let (shell, probe, cx) = open(cx, true);
    let before = shell.read_with(cx, project);
    shell.update(cx, |shell, cx| {
        shell.set_looping(true, cx);
        shell.toggle_recording(cx);
        // Eine Schleife von 0,5 s: die Datei trägt vier Durchgänge.
        shell.loop_take = Some((Tick(0), Tick(960)));
    });
    cx.run_until_parked();
    land(&shell, &probe, cx, take(Some(0), Some("/r/mic.wav")));
    let after = shell.read_with(cx, project);
    assert_eq!(after.tracks[0], {
        let mut mic = before.tracks[0].clone();
        mic.rec_arm = false;
        mic
    });
    assert_eq!(after.tracks[1].take_groups.len(), 1);
    valid(&after);
    let text = status(&shell, cx);
    assert!(!text.contains("Ohne Clip"), "{text}");
    shell.update(cx, |shell, cx| shell.undo(cx));
    cx.run_until_parked();
    assert_eq!(shell.read_with(cx, project).tracks, before.tracks);
}

#[gpui::test]
fn switched_off_it_records_onto_the_armed_track_as_before(cx: &mut TestAppContext) {
    let (shell, probe, cx) = open(cx, true);
    shell.update(cx, |shell, cx| {
        let prefs = MemoryPreferences::default();
        prefs.set_record_layers(false);
        shell.set_preferences(Rc::new(prefs), cx);
        shell.toggle_recording(cx);
    });
    cx.run_until_parked();
    assert_eq!(shell.read_with(cx, project).tracks.len(), 1);
    land(&shell, &probe, cx, take(Some(0), Some("/r/mic.wav")));
    let after = shell.read_with(cx, project);
    assert_eq!((after.tracks.len(), after.tracks[0].clips.len()), (1, 2));
}

#[gpui::test]
fn the_clicked_audio_track_records_when_none_is_armed(cx: &mut TestAppContext) {
    let (shell, probe, cx) = open(cx, false);
    shell.update(cx, |shell, cx| {
        shell.song_page.update(cx, |page, cx| {
            page.edit_project(cx, |p| p.tracks[0].rec_arm = false);
            page.select_track(Some(MIC), cx);
        });
        shell.toggle_recording(cx);
        assert!(project(shell, cx).tracks[0].rec_arm);
        assert_eq!(probe.record_calls(), ["start"]);
    });
}

#[gpui::test]
fn effects_and_sends_on_a_layer_are_refused_with_a_hint(cx: &mut TestAppContext) {
    let (shell, _, cx) = open(cx, true);
    shell.update(cx, |shell, cx| shell.toggle_recording(cx));
    cx.run_until_parked();
    let before = shell.read_with(cx, project);
    let layer = before.tracks[1].id;
    let cases = [
        (
            MixerEvent::Insert {
                track: layer,
                slot: 0,
                choice: InsertChoice::Effect(1),
            },
            crate::song::families::LAYER_NO_EFFECT.t(),
        ),
        (
            MixerEvent::AddSend {
                track: layer,
                target: MIC,
            },
            crate::song::families::LAYER_NO_SEND.t(),
        ),
    ];
    for (event, hint) in cases {
        shell.update(cx, |shell, cx| {
            shell.apply_mixer(&event, cx);
            let (text, _) = shell.status.as_ref().expect("Hinweis");
            assert_eq!(text.as_ref(), hint);
        });
        assert_eq!(shell.read_with(cx, project).tracks, before.tracks);
    }
}

#[gpui::test]
fn detaching_a_layer_is_one_undo_step(cx: &mut TestAppContext) {
    let (shell, probe, cx) = open(cx, true);
    shell.update(cx, |shell, cx| shell.toggle_recording(cx));
    cx.run_until_parked();
    land(&shell, &probe, cx, take(Some(0), Some("/r/mic.wav")));
    let before = shell.read_with(cx, project);
    let layer = before.tracks[1].id;
    shell.update(cx, |shell, cx| {
        shell
            .song_page
            .update(cx, |page, cx| page.detach_layer(layer, cx));
    });
    cx.run_until_parked();
    assert_eq!(shell.read_with(cx, project).tracks[1].parent, None);
    valid(&shell.read_with(cx, project));
    shell.update(cx, |shell, cx| shell.undo(cx));
    cx.run_until_parked();
    assert_eq!(shell.read_with(cx, project).tracks, before.tracks);
}

/// Wie [`open`], dazu eine scharfe MIDI Spur, und eine laufende Aufnahme mit einer Note.
fn recording_with_midi(
    cx: &mut TestAppContext,
) -> (Entity<Shell>, RecordingLink, &mut VisualTestContext) {
    let (shell, probe, cx) = open(cx, true);
    shell.update(cx, |shell, cx| {
        shell.song_page.update(cx, |page, cx| {
            page.edit_project(cx, |p| {
                let id = p.next_track_id();
                let mut keys = Track::new(id, "Keys", Rgb(1, 2, 3), TrackKind::Midi);
                keys.rec_arm = true;
                p.tracks.push(keys);
            });
        });
        // Ein älterer Schritt, mit dem nichts verschmelzen darf.
        shell.apply_mixer(
            &MixerEvent::Volume {
                track: MIC,
                from: 0.0,
                to: -3.0,
            },
            cx,
        );
        shell.toggle_recording(cx);
        probe.push_event(Event::Transport {
            playing: true,
            bpm: 120.0,
        });
        probe.push_event(Event::Position { tick: 0, plan: 1 });
        shell.tick(cx);
        probe.push_played(60, 100);
        shell.tick(cx);
        probe.push_played(60, 0);
        shell.tick(cx);
    });
    cx.run_until_parked();
    (shell, probe, cx)
}

#[gpui::test]
fn midi_and_a_layer_take_are_one_step(cx: &mut TestAppContext) {
    let (shell, probe, cx) = recording_with_midi(cx);
    // Scharfschaltung wie vor der Aufnahme: nur das Anlegen der Lage unterscheidet sie.
    let steps = shell.read_with(cx, |s, _| s.state.history().undo_len());
    land(&shell, &probe, cx, take(Some(0), Some("/r/mic.wav")));
    let after = shell.read_with(cx, project);
    assert_eq!(after.tracks[1].clips.len(), 1);
    assert_eq!(after.tracks[2].clips.len(), 1);
    shell.read_with(cx, |shell, _| {
        assert_eq!(shell.state.history().undo_len(), steps);
    });
    shell.update(cx, |shell, cx| shell.undo(cx));
    cx.run_until_parked();
    let undone = shell.read_with(cx, project);
    assert_eq!(undone.tracks.len(), 2);
    assert!(undone.tracks[1].clips.is_empty() && undone.tracks[0].rec_arm);
}

#[gpui::test]
fn an_empty_audio_take_does_not_join_the_midi_step_with_older_ones(cx: &mut TestAppContext) {
    let (shell, probe, cx) = recording_with_midi(cx);
    // Der Punch Bereich liegt weit hinter dem Ende der Datei.
    shell.update(cx, |shell, _| {
        shell.punch_take = Some((Tick(96_000), Tick(99_000)));
    });
    let steps = shell.read_with(cx, |s, _| s.state.history().undo_len());
    land(&shell, &probe, cx, take(Some(0), Some("/r/mic.wav")));
    let after = shell.read_with(cx, project);
    assert_eq!(after.tracks.len(), 2, "keine Lage");
    // Das Anlegen ist weg, der MIDI Clip ist dazu gekommen und bleibt ein eigener Schritt.
    shell.read_with(cx, |shell, _| {
        assert_eq!(shell.state.history().undo_len(), steps);
    });
    shell.update(cx, |shell, cx| shell.undo(cx));
    cx.run_until_parked();
    let undone = shell.read_with(cx, project);
    assert_eq!(undone.tracks.len(), 2);
    assert!(undone.tracks[1].clips.is_empty());
    assert_eq!(undone.tracks[0].volume_db, -3.0, "nur der MIDI Schritt");
}

/// Stoppt und holt die Datei ab, der Hintergrundjob (Länge und Peaks) läuft noch nicht.
fn collect(
    shell: &Entity<Shell>,
    probe: &RecordingLink,
    cx: &mut VisualTestContext,
    recorded: Recorded,
) {
    shell.update(cx, |shell, cx| shell.stop(cx));
    cx.run_until_parked();
    probe.push_recorded(recorded);
    shell.update(cx, |shell, cx| shell.collect_recordings(cx));
}

fn record(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    shell.update(cx, |shell, cx| shell.toggle_recording(cx));
    cx.run_until_parked();
}

fn mic() -> Recorded {
    take(Some(0), Some("/r/mic.wav"))
}

/// Alle Clips, die nicht das alte Material sind.
fn taken(project: &Project) -> usize {
    let clips = project.tracks.iter().flat_map(|t| &t.clips);
    clips.filter(|c| c.name != "alt").count()
}

fn status(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> String {
    shell.read_with(cx, |shell, _| {
        let status = shell.status.as_ref();
        status.map_or_else(String::new, |(text, _)| text.to_string())
    })
}

/// Zurück bis zum Anfang und wieder vor: jeder Stand ist gültig, der letzte derselbe.
fn history_holds(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    let after = shell.read_with(cx, project);
    let mut undone = 0;
    while shell.read_with(cx, |s, _| s.state.history().can_undo()) {
        shell.update(cx, |shell, cx| shell.undo(cx));
        cx.run_until_parked();
        undone += 1;
        valid(&shell.read_with(cx, project));
    }
    for _ in 0..undone {
        shell.update(cx, |shell, cx| shell.redo(cx));
        cx.run_until_parked();
        valid(&shell.read_with(cx, project));
    }
    assert_eq!(shell.read_with(cx, project).tracks, after.tracks);
}

/// Was der Nutzer in der Zeit zwischen Stopp und Clip tun kann. `layer` ist die neue Unterspur.
fn during_reading(shell: &Entity<Shell>, cx: &mut VisualTestContext, action: &str, layer: TrackId) {
    shell.update(cx, |shell, cx| match action {
        "undo" => shell.undo(cx),
        "undo redo" => {
            shell.undo(cx);
            shell.redo(cx);
        }
        "undo undo" => {
            shell.undo(cx);
            shell.undo(cx);
        }
        _ => shell.song_page.update(cx, |page, cx| match action {
            "Unterspur löschen" => page.delete_track(layer, cx),
            "Hauptspur löschen" => page.delete_track(MIC, cx),
            "eigenständig" => page.detach_layer(layer, cx),
            other => panic!("{other}"),
        }),
    });
}

#[gpui::test]
fn whatever_happens_while_the_file_is_read_the_take_lands(cx: &mut TestAppContext) {
    for action in [
        "undo",
        "undo redo",
        "undo undo",
        "Unterspur löschen",
        "Hauptspur löschen",
        "eigenständig",
    ] {
        let (shell, probe, cx) = open(cx, true);
        // Ein Schritt von vorher, damit "undo undo" etwas zurückzunehmen hat.
        shell.update(cx, |shell, cx| {
            shell.apply_mixer(
                &MixerEvent::Volume {
                    track: MIC,
                    from: 0.0,
                    to: -3.0,
                },
                cx,
            );
        });
        record(&shell, cx);
        let layer = shell.read_with(cx, project).tracks[1].id;
        collect(&shell, &probe, cx, mic());
        during_reading(&shell, cx, action, layer);
        cx.run_until_parked();
        let after = shell.read_with(cx, project);
        valid(&after);
        assert_eq!(taken(&after), 1, "{action}: {}", status(&shell, cx));
        history_holds(&shell, cx);
    }
}

#[gpui::test]
fn a_take_whose_track_was_deleted_says_where_the_file_is(cx: &mut TestAppContext) {
    // Ohne Material nimmt die Spur selbst auf, es gibt keine Unterspur, die wiederkommt.
    let (shell, probe, cx) = open(cx, false);
    record(&shell, cx);
    collect(&shell, &probe, cx, mic());
    shell.update(cx, |shell, cx| {
        shell
            .song_page
            .update(cx, |page, cx| page.delete_track(MIC, cx));
    });
    cx.run_until_parked();
    assert_eq!(taken(&shell.read_with(cx, project)), 0);
    let text = status(&shell, cx);
    assert!(text.contains("/r/mic.wav"), "{text}");
}

#[gpui::test]
fn another_project_while_the_file_is_read_or_delivered_names_the_file(cx: &mut TestAppContext) {
    for delivered in [true, false] {
        let (shell, probe, cx) = open(cx, true);
        record(&shell, cx);
        let switch = |shell: &Entity<Shell>, cx: &mut VisualTestContext| {
            shell.update(cx, |shell, cx| {
                shell.song_page.update(cx, |page, cx| {
                    let other = ProjectDocument::default();
                    page.replace_document(&other, Default::default(), cx);
                });
            });
        };
        if delivered {
            collect(&shell, &probe, cx, mic());
            switch(&shell, cx);
        } else {
            shell.update(cx, |shell, cx| shell.stop(cx));
            switch(&shell, cx);
            probe.push_recorded(mic());
            shell.update(cx, |shell, cx| shell.collect_recordings(cx));
        }
        cx.run_until_parked();
        assert_eq!(taken(&shell.read_with(cx, project)), 0);
        let text = status(&shell, cx);
        assert!(text.contains("/r/mic.wav"), "{delivered}: {text}");
    }
}

#[gpui::test]
fn the_window_does_not_close_while_the_file_is_read(cx: &mut TestAppContext) {
    let (shell, probe, cx) = open(cx, false);
    record(&shell, cx);
    collect(&shell, &probe, cx, mic());
    shell.update(cx, |shell, cx| assert!(!shell.may_close(cx)));
    cx.run_until_parked();
    assert_eq!(taken(&shell.read_with(cx, project)), 1);
}

#[gpui::test]
fn a_new_recording_keeps_the_range_of_the_one_before(cx: &mut TestAppContext) {
    let (shell, probe, cx) = open(cx, false);
    record(&shell, cx);
    // Die erste Aufnahme lief mit Punch bis 1 s, die Datei ist 2 s lang.
    shell.update(cx, |shell, cx| {
        shell.punch_take = Some((Tick(0), Tick(1920)));
        shell.stop(cx);
    });
    record(&shell, cx);
    probe.push_recorded(mic());
    shell.update(cx, |shell, cx| shell.collect_recordings(cx));
    cx.run_until_parked();
    let after = shell.read_with(cx, project);
    let clips = after.tracks.iter().flat_map(|t| &t.clips);
    let lengths: Vec<Tick> = clips.map(|c| c.length).collect();
    assert_eq!(lengths, [Tick(1920)]);
}

#[gpui::test]
fn an_aborted_take_leaves_the_layer_of_the_next_one(cx: &mut TestAppContext) {
    // Die zweite Aufnahme läuft schon, wenn die erste ohne Material ausgewertet wird.
    for second_has_material in [true, false] {
        let (shell, probe, cx) = open(cx, true);
        let before = shell.read_with(cx, project);
        let steps = shell.read_with(cx, |s, _| s.state.history().undo_len());
        record(&shell, cx);
        let layer = shell.read_with(cx, project).tracks[1].id;
        shell.update(cx, |shell, cx| shell.stop(cx));
        record(&shell, cx);
        probe.push_recorded(take(None, Some("/r/a.wav")));
        shell.update(cx, |shell, cx| shell.collect_recordings(cx));
        cx.run_until_parked();
        assert!(shell.read_with(cx, project).track(layer).is_some());
        let second = if second_has_material {
            mic()
        } else {
            take(None, Some("/r/b.wav"))
        };
        land(&shell, &probe, cx, second);
        let after = shell.read_with(cx, project);
        valid(&after);
        if second_has_material {
            assert_eq!(after.track(layer).map(|t| t.clips.len()), Some(1));
            history_holds(&shell, cx);
        } else {
            assert_eq!(after.tracks, before.tracks);
            assert_eq!(
                shell.read_with(cx, |s, _| s.state.history().undo_len()),
                steps
            );
        }
    }
}

/// Eine Datei, die sich nicht lesen lässt.
struct Broken;

impl AudioProbe for Broken {
    fn probe(&self, _: &Path) -> Result<AudioInfo, ProbeError> {
        Err(ProbeError::Unsupported)
    }
}

#[gpui::test]
fn an_unreadable_file_is_named(cx: &mut TestAppContext) {
    for landing in [
        Landing::Armed,
        Landing::NewTrackStarting("Resample".to_owned()),
    ] {
        let (shell, probe, cx) = open(cx, false);
        shell.update(cx, |shell, cx| {
            shell.set_audio_probe(Arc::new(Broken), cx);
        });
        record(&shell, cx);
        let recorded = Recorded { landing, ..mic() };
        land(&shell, &probe, cx, recorded);
        let text = status(&shell, cx);
        assert!(text.contains("/r/mic.wav"), "{text}");
    }
}

fn names(project: &Project) -> Vec<String> {
    project.tracks.iter().map(|t| t.name.clone()).collect()
}

/// "Mic" mit der automatisch benannten Unterspur "Mic 2" und einer selbst benannten.
fn add_layers(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    shell.update(cx, |shell, cx| {
        shell.song_page.update(cx, |page, cx| {
            page.edit_project(cx, |p| {
                for name in ["Mic 2", "Doppelung"] {
                    let id = p.next_track_id();
                    let mut track = Track::new(id, name, Rgb(4, 5, 6), TrackKind::Audio);
                    track.parent = Some(MIC);
                    p.tracks.push(track);
                }
            });
        });
    });
    cx.run_until_parked();
}

/// Mixer und Einstellungsfenster melden denselben Weg.
fn rename_in_mixer(shell: &Entity<Shell>, cx: &mut VisualTestContext, name: &str) {
    shell.update(cx, |shell, cx| {
        let event = MixerEvent::Rename {
            track: MIC,
            name: name.into(),
        };
        shell.apply_mixer(&event, cx);
    });
    cx.run_until_parked();
}

#[gpui::test]
fn renaming_the_main_track_takes_its_layers_along_in_one_step(cx: &mut TestAppContext) {
    for way in ["Mixer", "Spurliste"] {
        let (shell, _, cx) = open(cx, false);
        add_layers(&shell, cx);
        let before = shell.read_with(cx, project);
        let steps = shell.read_with(cx, |s, _| s.state.history().undo_len());
        if way == "Mixer" {
            rename_in_mixer(&shell, cx, "Lead");
        } else {
            shell.update(cx, |shell, cx| {
                shell
                    .song_page
                    .update(cx, |page, cx| page.begin_rename(MIC, cx));
            });
            cx.run_until_parked();
            cx.simulate_keystrokes("backspace backspace backspace");
            cx.simulate_input("Lead");
            cx.simulate_keystrokes("enter");
            cx.run_until_parked();
        }
        let after = shell.read_with(cx, project);
        assert_eq!(names(&after), ["Lead", "Lead 2", "Doppelung"], "{way}");
        shell.read_with(cx, |s, _| {
            assert_eq!(s.state.history().undo_len(), steps + 1, "{way}");
        });
        shell.update(cx, |shell, cx| shell.undo(cx));
        cx.run_until_parked();
        assert_eq!(shell.read_with(cx, project).tracks, before.tracks, "{way}");
        shell.update(cx, |shell, cx| shell.redo(cx));
        cx.run_until_parked();
        assert_eq!(shell.read_with(cx, project).tracks, after.tracks, "{way}");
    }
}

#[gpui::test]
fn renaming_while_recording_leaves_the_take_alone(cx: &mut TestAppContext) {
    let (shell, probe, cx) = open(cx, true);
    record(&shell, cx);
    rename_in_mixer(&shell, cx, "Lead");
    assert_eq!(names(&shell.read_with(cx, project)), ["Lead", "Lead 2"]);
    assert_eq!(probe.record_tracks().len(), 1, "die Aufnahme läuft weiter");
    land(&shell, &probe, cx, mic());
    let after = shell.read_with(cx, project);
    assert_eq!(names(&after), ["Lead", "Lead 2"]);
    assert_eq!(taken(&after), 1);
    assert_eq!(after.tracks[1].clips.len(), 1);
    history_holds(&shell, cx);
}
