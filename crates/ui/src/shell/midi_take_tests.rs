//! MIDI Aufnahme in der Shell (ADR 0081): Aufnahme Knopf, MIDI Eingang und Tastaturklavier,
//! Vorzähler, Stopp und Rückgängig. Die Position kommt wie von der app als Ereignis, der Kopf
//! läuft danach höchstens ein Sechzehntel weiter.

use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{TestAppContext, VisualTestContext};
use rustdaw_model::{Clip, ClipContent, Note, Rgb, Track, TrackId, TrackKind};

use super::*;
use crate::link::{Landing, LiveMsg, Recorded, RecordingLink};
use crate::mock::demo_rows;
use crate::song::import::{AudioInfo, AudioProbe, ProbeError};

const BAR: u64 = 3840;
/// So weit läuft der Kopf höchstens über die gemeldete Position hinaus.
const AHEAD: u64 = 239;

const KEYS: TrackId = TrackId(1);
const MIC: TrackId = TrackId(2);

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

/// Eine MIDI Spur (`keys` scharf) und eine Audio Spur (`mic` scharf).
fn open(
    cx: &mut TestAppContext,
    keys: bool,
    mic: bool,
) -> (Entity<Shell>, RecordingLink, &mut VisualTestContext) {
    let probe = RecordingLink::new();
    let link = Box::new(probe.clone());
    let (shell, cx) = cx.add_window_view(|_, cx| Shell::new(link, demo_rows(), cx));
    shell.update(cx, |shell, cx| {
        shell.song_page.update(cx, |page, cx| {
            page.set_audio_probe(Arc::new(TwoSeconds));
            page.edit_project(cx, |p| {
                *p = Project::new("T");
                let mut track = Track::new(KEYS, "Keys", Rgb(1, 2, 3), TrackKind::Midi);
                track.rec_arm = keys;
                p.tracks.push(track);
                let mut track = Track::new(MIC, "Mic", Rgb(4, 5, 6), TrackKind::Audio);
                track.rec_arm = mic;
                p.tracks.push(track);
            });
        });
    });
    cx.run_until_parked();
    (shell, probe, cx)
}

/// Die app meldet: die Wiedergabe läuft an `tick`.
fn position(shell: &mut Shell, probe: &RecordingLink, tick: u64, cx: &mut Context<Shell>) {
    probe.push_event(Event::Transport {
        playing: true,
        bpm: 120.0,
    });
    probe.push_event(Event::Position { tick, plan: 1 });
    shell.tick(cx);
}

/// Die Tasten des MIDI Eingangs, dann ein Takt der Oberfläche.
fn midi(
    shell: &mut Shell,
    probe: &RecordingLink,
    pitch: u8,
    velocity: u8,
    cx: &mut Context<Shell>,
) {
    probe.push_played(pitch, velocity);
    shell.tick(cx);
}

fn clips(shell: &Shell, track: TrackId, cx: &App) -> Vec<Clip> {
    let project = shell.song_page.read(cx).project();
    project.track(track).expect("Spur").clips.clone()
}

fn notes(clip: &Clip) -> &[Note] {
    match &clip.content {
        ClipContent::Midi { notes } => notes,
        ClipContent::Audio { .. } => panic!("MIDI Clip erwartet"),
    }
}

fn live(shell: &Shell, cx: &App) -> Vec<(TrackId, Clip)> {
    shell.song_page.read(cx).live_midi(cx)
}

fn status(shell: &Shell) -> String {
    shell
        .status
        .as_ref()
        .map_or_else(String::new, |(text, _)| text.to_string())
}

#[gpui::test]
fn an_armed_midi_track_records_without_any_audio_track(cx: &mut TestAppContext) {
    let (shell, probe, cx) = open(cx, true, false);
    shell.update(cx, |shell, cx| {
        shell.toggle_recording(cx);
        assert!(shell.chrome.recording);
        assert!(probe.record_calls().is_empty(), "kein Eingang geöffnet");
        assert!(probe.sent().contains(&Command::Play));
        assert!(!status(shell).contains("scharf"));
    });
}

#[gpui::test]
fn without_any_armed_track_the_status_says_so(cx: &mut TestAppContext) {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let (shell, probe, cx) = open(cx, false, false);
    shell.update(cx, |shell, cx| {
        shell.toggle_recording(cx);
        assert_eq!(
            status(shell),
            "Keine Spur scharf, es wird nichts aufgenommen"
        );
        assert!(probe.record_calls().is_empty());
        assert!(!probe.sent().contains(&Command::Play));
    });
}

#[gpui::test]
fn notes_of_the_midi_input_become_one_clip_and_one_undo_step(cx: &mut TestAppContext) {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let (shell, probe, cx) = open(cx, true, false);
    shell.update(cx, |shell, cx| {
        shell.toggle_recording(cx);
        position(shell, &probe, BAR + 960, cx);
        midi(shell, &probe, 60, 90, cx);
        position(shell, &probe, BAR + 1920, cx);
        midi(shell, &probe, 60, 0, cx);
        assert!(clips(shell, KEYS, cx).is_empty(), "noch nichts im Projekt");
        shell.stop(cx);
        let recorded = clips(shell, KEYS, cx);
        assert_eq!(recorded.len(), 1);
        assert_eq!(recorded[0].start, Tick(BAR));
        assert_eq!(recorded[0].length, Tick(BAR));
        let note = notes(&recorded[0])[0];
        assert!((960..=960 + AHEAD).contains(&note.start.0), "{note:?}");
        assert!(
            (960 - AHEAD..=960 + AHEAD).contains(&note.length.0),
            "{note:?}"
        );
        assert_eq!(status(shell), "1 Note aufgenommen");
        assert!(live(shell, cx).is_empty());
        shell.undo(cx);
        assert!(clips(shell, KEYS, cx).is_empty());
        assert!(!shell.state.history().can_undo(), "genau ein Schritt");
        shell.redo(cx);
        assert_eq!(clips(shell, KEYS, cx), recorded);
    });
}

#[gpui::test]
fn notes_of_the_typing_keyboard_are_recorded_too(cx: &mut TestAppContext) {
    let (shell, probe, cx) = open(cx, true, false);
    let key = |velocity| PianoRollEvent::LiveNote {
        pitch: 64,
        velocity,
        at: Instant::now(),
    };
    shell.update(cx, |shell, cx| {
        shell.toggle_recording(cx);
        position(shell, &probe, 960, cx);
        shell.apply_piano(&key(100), cx);
        position(shell, &probe, 1920, cx);
        shell.apply_piano(&key(0), cx);
        shell.stop(cx);
        let recorded = clips(shell, KEYS, cx);
        assert_eq!(recorded.len(), 1);
        assert_eq!(notes(&recorded[0])[0].pitch, 64);
    });
}

#[gpui::test]
fn the_clip_grows_while_recording_and_the_project_stays_untouched(cx: &mut TestAppContext) {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let (shell, probe, cx) = open(cx, true, false);
    shell.update(cx, |shell, cx| {
        shell.toggle_recording(cx);
        position(shell, &probe, 0, cx);
        assert!(live(shell, cx).is_empty(), "ohne Note kein Clip");
        midi(shell, &probe, 60, 90, cx);
        let early = live(shell, cx)[0].1.length.0;
        position(shell, &probe, 2 * BAR, cx);
        let shown = live(shell, cx);
        assert_eq!(shown[0].0, KEYS);
        assert_eq!(shown[0].1.name, "Aufnahme…");
        assert!(shown[0].1.length.0 >= 2 * BAR && shown[0].1.length.0 > early);
        assert!(clips(shell, KEYS, cx).is_empty());
        assert!(!shell.state.history().can_undo());
    });
}

#[gpui::test]
fn nothing_played_makes_no_clip_and_no_step(cx: &mut TestAppContext) {
    let (shell, probe, cx) = open(cx, true, false);
    shell.update(cx, |shell, cx| {
        shell.toggle_recording(cx);
        position(shell, &probe, BAR, cx);
        shell.stop(cx);
        assert!(clips(shell, KEYS, cx).is_empty());
        assert!(!shell.state.history().can_undo());
    });
}

#[gpui::test]
fn keys_from_the_count_in_are_not_recorded(cx: &mut TestAppContext) {
    let (shell, probe, cx) = open(cx, true, false);
    shell.update(cx, |shell, cx| {
        probe.set_position_held(true);
        shell.toggle_recording(cx);
        position(shell, &probe, BAR, cx);
        midi(shell, &probe, 60, 90, cx);
        midi(shell, &probe, 60, 0, cx);
        std::thread::sleep(Duration::from_micros(
            crate::song::midi_take::EARLY_US + 20_000,
        ));
        probe.set_position_held(false);
        position(shell, &probe, BAR, cx);
        shell.stop(cx);
        assert!(clips(shell, KEYS, cx).is_empty());
    });
}

#[gpui::test]
fn the_record_button_and_pause_and_space_end_the_take(cx: &mut TestAppContext) {
    type End = fn(&mut Shell, &mut Context<Shell>);
    let ends: [End; 3] = [
        |s, cx| s.toggle_recording(cx),
        |s, cx| s.pause(cx),
        |s, cx| s.toggle_play(cx),
    ];
    for end in ends {
        let (shell, probe, cx) = open(cx, true, false);
        shell.update(cx, |shell, cx| {
            shell.toggle_recording(cx);
            position(shell, &probe, BAR, cx);
            // Gehalten bis zum Ende: es hängt keine Note.
            midi(shell, &probe, 60, 90, cx);
            position(shell, &probe, BAR + 960, cx);
            end(shell, cx);
            assert!(!shell.chrome.recording);
            let recorded = clips(shell, KEYS, cx);
            assert_eq!(recorded.len(), 1);
            let note = notes(&recorded[0])[0];
            assert!(note.start.0 + note.length.0 <= 960 + AHEAD, "{note:?}");
            // Ein späteres Loslassen gehört zu keiner Aufnahme mehr.
            midi(shell, &probe, 60, 0, cx);
            assert_eq!(clips(shell, KEYS, cx), recorded);
        });
    }
}

#[gpui::test]
fn a_loop_jump_ends_the_held_note_and_the_passes_share_one_clip(cx: &mut TestAppContext) {
    let (shell, probe, cx) = open(cx, true, false);
    shell.update(cx, |shell, cx| {
        shell.set_looping(true, cx);
        let (from, to) = shell.song_page.read(cx).loop_range(cx).expect("Schleife");
        shell.toggle_recording(cx);
        position(shell, &probe, from.0, cx);
        midi(shell, &probe, 60, 90, cx);
        position(shell, &probe, to.0 - 480, cx);
        position(shell, &probe, from.0 + 480, cx);
        midi(shell, &probe, 62, 90, cx);
        midi(shell, &probe, 62, 0, cx);
        shell.stop(cx);
        let recorded = clips(shell, KEYS, cx);
        assert_eq!(recorded.len(), 1);
        assert_eq!(notes(&recorded[0]).len(), 2);
        let first = notes(&recorded[0]).iter().find(|n| n.pitch == 60).unwrap();
        assert_eq!(recorded[0].start.0 + first.start.0 + first.length.0, to.0);
        assert!(recorded[0].end() <= to);
    });
}

#[gpui::test]
fn audio_and_midi_of_one_recording_are_one_undo_step(cx: &mut TestAppContext) {
    let (shell, probe, cx) = open(cx, true, true);
    shell.update(cx, |shell, cx| {
        shell.toggle_recording(cx);
        assert_eq!(probe.record_calls(), ["start"]);
        position(shell, &probe, 0, cx);
        midi(shell, &probe, 60, 90, cx);
        position(shell, &probe, 960, cx);
        midi(shell, &probe, 60, 0, cx);
        shell.stop(cx);
        assert_eq!(probe.record_calls(), ["start", "stop"]);
        probe.push_recorded(Recorded {
            path: Some(PathBuf::from("/r/rec-1.wav")),
            start: Tick(0),
            lead_micros: 0,
            wait_micros: Some(0),
            note: None,
            landing: Landing::Armed,
        });
        shell.tick(cx);
    });
    cx.run_until_parked();
    shell.update(cx, |shell, cx| {
        assert_eq!(clips(shell, KEYS, cx).len(), 1);
        assert_eq!(clips(shell, MIC, cx).len(), 1);
        shell.undo(cx);
        assert!(clips(shell, KEYS, cx).is_empty());
        assert!(clips(shell, MIC, cx).is_empty());
        assert!(!shell.state.history().can_undo(), "ein Schritt");
        shell.redo(cx);
        assert_eq!(clips(shell, KEYS, cx).len(), 1);
        assert_eq!(clips(shell, MIC, cx).len(), 1);
    });
}

#[gpui::test]
fn punch_limits_what_the_take_keeps(cx: &mut TestAppContext) {
    let (shell, probe, cx) = open(cx, true, false);
    shell.update(cx, |shell, cx| {
        shell.set_looping(true, cx);
        shell.toggle_punch(cx);
        let (_, to) = shell.song_page.read(cx).loop_range(cx).expect("Bereich");
        shell.toggle_recording(cx);
        position(shell, &probe, to.0 - 480, cx);
        midi(shell, &probe, 60, 90, cx);
        position(shell, &probe, to.0 + 960, cx);
        midi(shell, &probe, 60, 0, cx);
        midi(shell, &probe, 62, 90, cx);
        shell.stop(cx);
        let recorded = clips(shell, KEYS, cx);
        assert_eq!(recorded.len(), 1);
        assert_eq!(recorded[0].end(), to);
        let kept = notes(&recorded[0]);
        assert_eq!(kept.len(), 1, "{kept:?}");
        assert_eq!(
            recorded[0].start.0 + kept[0].start.0 + kept[0].length.0,
            to.0
        );
    });
}

#[gpui::test]
fn a_seek_ends_the_held_note_where_it_was(cx: &mut TestAppContext) {
    let (shell, probe, cx) = open(cx, true, false);
    shell.update(cx, |shell, cx| {
        shell.toggle_recording(cx);
        position(shell, &probe, 0, cx);
        midi(shell, &probe, 60, 90, cx);
        position(shell, &probe, 480, cx);
        shell.seek(Tick(8 * BAR), cx);
        position(shell, &probe, 8 * BAR, cx);
        midi(shell, &probe, 60, 0, cx);
        shell.stop(cx);
        let recorded = clips(shell, KEYS, cx);
        assert_eq!(recorded.len(), 1);
        let note = notes(&recorded[0])[0];
        assert!(note.length.0 <= 480 + AHEAD, "{note:?}");
        assert_eq!(recorded[0].length, Tick(BAR));
    });
}

#[gpui::test]
fn resampling_the_master_takes_the_midi_along(cx: &mut TestAppContext) {
    let (shell, probe, cx) = open(cx, true, false);
    shell.update(cx, |shell, cx| {
        shell.record_master = true;
        shell.toggle_recording(cx);
        assert_eq!(probe.record_calls(), ["start_master"]);
        position(shell, &probe, 0, cx);
        midi(shell, &probe, 60, 90, cx);
        shell.stop(cx);
        assert_eq!(clips(shell, KEYS, cx).len(), 1);
    });
}

#[gpui::test]
fn live_notes_sound_on_every_armed_midi_track(cx: &mut TestAppContext) {
    let (shell, probe, cx) = open(cx, true, false);
    shell.update(cx, |shell, cx| {
        shell.song_page.update(cx, |page, cx| {
            page.edit_project(cx, |p| {
                let mut track = Track::new(TrackId(3), "Pad", Rgb(7, 8, 9), TrackKind::Midi);
                track.rec_arm = true;
                p.tracks.push(track);
            });
        });
        shell.tick(cx);
        assert_eq!(probe.targets().last(), Some(&vec![0, 2]), "MIDI Eingang");
        shell.apply_piano(
            &PianoRollEvent::LiveNote {
                pitch: 60,
                velocity: 90,
                at: Instant::now(),
            },
            cx,
        );
        let played: Vec<usize> = probe
            .live()
            .iter()
            .filter_map(|m| match m {
                LiveMsg::On { track, .. } => Some(*track),
                _ => None,
            })
            .collect();
        assert_eq!(played, [0, 2]);
    });
}

/// Start der ersten Note im einzigen Clip der Keys Spur, absolut.
fn first_start(shell: &Shell, cx: &App) -> u64 {
    let recorded = clips(shell, KEYS, cx);
    assert_eq!(recorded.len(), 1);
    recorded[0].start.0 + notes(&recorded[0])[0].start.0
}

/// So weit darf eine Note von der Position beim Anschlag abweichen (rund 45 ms). Weit unter den
/// 100 ms (192 Ticks) bis zum Abholen und genug Luft für einen ausgelasteten Rechner.
fn near(tick: u64, wanted: u64) -> bool {
    tick.abs_diff(wanted) <= 90
}

#[gpui::test]
fn a_note_lands_where_it_was_struck_not_where_it_was_fetched(cx: &mut TestAppContext) {
    let (shell, probe, cx) = open(cx, true, false);
    shell.update(cx, |shell, cx| {
        shell.toggle_recording(cx);
        position(shell, &probe, 1920, cx);
        probe.push_played_at(60, 90, Instant::now());
        // Die Oberfläche holt die Note erst 100 ms später ab (192 Ticks).
        std::thread::sleep(Duration::from_millis(100));
        shell.tick(cx);
        position(shell, &probe, 2880, cx);
        midi(shell, &probe, 60, 0, cx);
        shell.stop(cx);
        let start = first_start(shell, cx);
        assert!(near(start, 1920), "{start}");
    });
}

#[gpui::test]
fn the_typing_keyboard_brings_its_own_time(cx: &mut TestAppContext) {
    let (shell, probe, cx) = open(cx, true, false);
    shell.update(cx, |shell, cx| {
        shell.toggle_recording(cx);
        position(shell, &probe, 1920, cx);
        let struck = Instant::now();
        std::thread::sleep(Duration::from_millis(100));
        let key = |velocity, at| PianoRollEvent::LiveNote {
            pitch: 64,
            velocity,
            at,
        };
        shell.apply_piano(&key(100, struck), cx);
        position(shell, &probe, 2880, cx);
        shell.apply_piano(&key(0, Instant::now()), cx);
        shell.stop(cx);
        let start = first_start(shell, cx);
        assert!(near(start, 1920), "{start}");
    });
}

#[gpui::test]
fn capture_midi_uses_the_time_of_the_stroke(cx: &mut TestAppContext) {
    let (shell, probe, cx) = open(cx, false, false);
    shell.update(cx, |shell, cx| {
        shell.song_page.update(cx, |page, cx| {
            page.select_track(Some(KEYS), cx);
        });
        shell.tick(cx);
        position(shell, &probe, 1920, cx);
        probe.push_played_at(60, 90, Instant::now());
        std::thread::sleep(Duration::from_millis(100));
        shell.tick(cx);
        midi(shell, &probe, 60, 0, cx);
        shell.capture_midi(cx);
        let start = first_start(shell, cx);
        assert!(near(start, 1920), "{start}");
    });
}
