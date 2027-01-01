//! Eingang je Spur in der Shell (ADR 0082): was die Engine über die Eingänge erfährt, die
//! Aufträge einer Aufnahme und wo ihre Dateien landen.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::{TestAppContext, VisualTestContext};
use rustdaw_model::{InputChannels, TrackId, TrackKind};

use super::*;
use crate::link::{Heard, InputPorts, Landing, Recorded, RecordingLink, TrackFile};
use crate::mock::demo_rows;
use crate::song::import::{AudioInfo, AudioProbe, ProbeError};

/// Jede Datei ist zwei Sekunden lang.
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

const MONO1: Option<InputChannels> = Some(InputChannels::Mono(0));
const MONO2: Option<InputChannels> = Some(InputChannels::Mono(1));

/// Die Shell mit den ersten beiden Audio Spuren der Demo als "Stimme" und "Gitarre".
fn open(
    cx: &mut TestAppContext,
) -> (
    Entity<Shell>,
    RecordingLink,
    [TrackId; 2],
    &mut VisualTestContext,
) {
    let probe = RecordingLink::new();
    let link = Box::new(probe.clone());
    let (shell, cx) = cx.add_window_view(|_, cx| Shell::new(link, demo_rows(), cx));
    let ids = shell.update(cx, |shell, cx| {
        shell.set_audio_probe(Arc::new(TwoSeconds), cx);
        shell.song_page.update(cx, |page, cx| {
            page.edit_project(cx, |project| {
                *project = crate::song::demo::demo_project();
                // Die Demo hat eine scharfe Spur, die Tests machen ihre selbst scharf. Ohne ihr
                // Material nehmen die Spuren selbst auf statt auf Unterspuren.
                project.tracks.iter_mut().for_each(|t| {
                    t.rec_arm = false;
                    t.clips.clear();
                });
                let mut audio = project
                    .tracks
                    .iter_mut()
                    .filter(|t| t.kind == TrackKind::Audio);
                let mut name = |n: &str| {
                    let track = audio.next().expect("zwei Audio Spuren");
                    track.name = n.to_owned();
                    track.id
                };
                [name("Stimme"), name("Gitarre")]
            })
        })
    });
    cx.run_until_parked();
    (shell, probe, ids, cx)
}

/// Macht die Spuren scharf und gibt ihnen ihren Eingang.
fn arm(
    shell: &Entity<Shell>,
    tracks: &[(TrackId, Option<InputChannels>)],
    cx: &mut VisualTestContext,
) {
    shell.update(cx, |shell, cx| {
        shell.song_page.update(cx, |page, cx| {
            page.edit_project(cx, |project| {
                for &(id, input) in tracks {
                    let track = project.track_mut(id).expect("Spur");
                    track.rec_arm = true;
                    track.input = input;
                }
            });
        });
        shell.sync_inputs(cx);
    });
}

#[gpui::test]
fn the_engine_learns_which_inputs_are_needed(cx: &mut TestAppContext) {
    let (shell, probe, [voice, guitar], cx) = open(cx);
    arm(&shell, &[(voice, MONO1), (guitar, MONO2)], cx);
    let last = probe.inputs().pop().expect("gemeldet");
    let got: Vec<_> = last.iter().map(|r| (r.track, r.input)).collect();
    assert_eq!(got, [(voice, MONO1), (guitar, MONO2)]);
    assert!(probe.port_requests() > 0);
}

#[gpui::test]
fn choosing_an_input_is_one_undo_step(cx: &mut TestAppContext) {
    let (shell, _, [voice, _], cx) = open(cx);
    let input = |shell: &Shell, cx: &App| {
        let project = shell.song_page.read(cx).project();
        project.track(voice).expect("Spur").input
    };
    shell.update(cx, |shell, cx| {
        shell.apply_mixer(
            &MixerEvent::Input {
                track: voice,
                input: MONO2,
            },
            cx,
        );
        assert_eq!(input(shell, cx), MONO2);
        shell.undo(cx);
        assert_eq!(input(shell, cx), None);
    });
}

#[gpui::test]
fn recording_asks_for_every_armed_track_with_its_input(cx: &mut TestAppContext) {
    let (shell, probe, [voice, guitar], cx) = open(cx);
    arm(&shell, &[(voice, MONO1), (guitar, MONO2)], cx);
    shell.update(cx, |shell, cx| shell.toggle_recording(cx));
    let tracks = probe.record_tracks().pop().expect("Aufnahme");
    let got: Vec<_> = tracks
        .iter()
        .map(|t| (t.track, t.name.as_str(), t.input, t.number))
        .collect();
    assert_eq!(
        got,
        [(voice, "Stimme", MONO1, 1), (guitar, "Gitarre", MONO2, 1)]
    );
}

#[gpui::test]
fn every_track_gets_its_own_file_in_one_undo_step(cx: &mut TestAppContext) {
    let (shell, probe, [voice, guitar], cx) = open(cx);
    arm(&shell, &[(voice, MONO1), (guitar, MONO2)], cx);
    let file = |track, name: &str, path: &str| TrackFile {
        track,
        path: PathBuf::from(path),
        name: name.to_owned(),
        heard: Heard::Signal,
    };
    let clips = |shell: &Shell, cx: &App, id: TrackId| {
        let project = shell.song_page.read(cx).project();
        project.track(id).expect("Spur").clips.clone()
    };
    let before = shell.update(cx, |shell, cx| {
        (clips(shell, cx, voice), clips(shell, cx, guitar))
    });
    probe.push_recorded(Recorded {
        path: Some("/r/Stimme 01.wav".into()),
        start: Tick(0),
        lead_micros: 0,
        wait_micros: Some(0),
        note: None,
        landing: Landing::Tracks(vec![
            file(voice, "Stimme 01", "/r/Stimme 01.wav"),
            file(guitar, "Gitarre 01", "/r/Gitarre 01.wav"),
        ]),
    });
    shell.update(cx, |shell, cx| shell.collect_recordings(cx));
    cx.run_until_parked();
    shell.update(cx, |shell, cx| {
        let new = |id, old: &[rustdaw_model::Clip]| {
            let now = clips(shell, cx, id);
            let added: Vec<_> = now.into_iter().filter(|c| !old.contains(c)).collect();
            assert_eq!(added.len(), 1, "ein neuer Clip");
            added[0].clone()
        };
        let (a, b) = (new(voice, &before.0), new(guitar, &before.1));
        assert_eq!(
            (a.name.as_str(), b.name.as_str()),
            ("Stimme 01", "Gitarre 01")
        );
        assert_eq!((a.start, a.length), (b.start, b.length));
        assert_ne!(a.content, b.content, "zwei Dateien");
        shell.undo(cx);
        assert_eq!(clips(shell, cx, voice), before.0);
        assert_eq!(clips(shell, cx, guitar), before.1);
    });
}

#[gpui::test]
fn an_input_the_device_lacks_is_said_in_the_status_line(cx: &mut TestAppContext) {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let (shell, probe, [voice, _], cx) = open(cx);
    probe.set_input_ports(Some(InputPorts {
        count: 2,
        names: Vec::new(),
        global: InputChannels::Stereo(0),
    }));
    arm(&shell, &[(voice, Some(InputChannels::Mono(4)))], cx);
    shell.update(cx, |shell, cx| {
        shell.tick_inputs(0.02, cx);
        let (text, _) = shell.status.as_ref().expect("Meldung");
        assert!(
            text.contains("Stimme") && text.contains("Mono Eingang 5 fehlt"),
            "{text}"
        );
    });
}

#[gpui::test]
fn the_peak_of_an_input_reaches_the_meter_of_its_track(cx: &mut TestAppContext) {
    let (shell, probe, [voice, guitar], cx) = open(cx);
    arm(&shell, &[(voice, MONO1), (guitar, MONO2)], cx);
    probe.push_input_peak(crate::link::InputPeak {
        track: guitar,
        left: 1.0,
        right: 1.0,
    });
    shell.update(cx, |shell, cx| {
        shell.tick_inputs(0.02, cx);
        let clipped = |id| {
            let meter = shell.inputs.show.meter(id).expect("Pegel");
            meter.read(cx).level().clipped()
        };
        assert!(clipped(guitar));
        assert!(!clipped(voice));
    });
}

#[gpui::test]
fn an_armed_track_shows_its_input_level_in_the_big_row(cx: &mut TestAppContext) {
    let (shell, _, [voice, _], cx) = open(cx);
    assert!(cx.debug_bounds("input-meter").is_none());
    arm(&shell, &[(voice, None)], cx);
    let meter = crate::layout_tests::bounds(cx, "input-meter");
    let row = crate::layout_tests::bounds(cx, &format!("track-head-{}", voice.0));
    assert!(meter.origin.y >= row.origin.y && meter.bottom_left().y <= row.bottom_left().y);
}
