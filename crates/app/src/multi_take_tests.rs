//! Aufnahme je Eingang mit einem künstlichen Gerät: Trennung der Kanäle, Ausrichtung auch bei
//! vollem Ring, gemeinsamer Eingang, fehlender Kanal, Fehler einer Datei.

use std::path::{Path, PathBuf};
use std::time::Duration;

use rustdaw_model::TrackId;

use super::*;
use crate::input_channels::InputChannels;

const RATE: u32 = 48_000;

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("arpeo-multi-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const GLOBAL: InputChannels = InputChannels::Stereo(0);

fn wanted(track: u32, name: &str, input: Option<InputChannels>) -> Wanted {
    Wanted {
        track: TrackId(track),
        name: name.to_owned(),
        input,
        number: 1,
    }
}

/// Kanal `c` des Frames `f`: beides ablesbar.
fn sample(c: usize, f: usize) -> f32 {
    (c + 1) as f32 * 0.1 + f as f32 * 1e-6
}

fn block(channels: usize, frames: std::ops::Range<usize>) -> Vec<f32> {
    frames
        .flat_map(|f| (0..channels).map(move |c| sample(c, f)))
        .collect()
}

fn read(path: &Path) -> (u16, Vec<f32>) {
    let mut r = hound::WavReader::open(path).unwrap();
    let channels = r.spec().channels;
    (channels, r.samples::<f32>().map(Result::unwrap).collect())
}

fn file_of(out: &Outcome, track: u32) -> &TrackTake {
    out.files
        .iter()
        .find(|f| f.track == TrackId(track))
        .expect("Datei der Spur")
}

#[test]
fn voice_and_guitar_land_in_their_own_files_with_their_channels() {
    let dir = Dir::new("split");
    let tracks = vec![
        wanted(1, "Stimme", Some(InputChannels::Mono(0))),
        wanted(2, "Gitarre", Some(InputChannels::Stereo(2))),
    ];
    let plan = plan(&dir.0, tracks, GLOBAL, 4, 7);
    assert!(plan.split && plan.notes.is_empty());
    let (mut sink, rec) = start(plan, RATE, 4).unwrap();
    sink.push(&block(4, 0..300));
    sink.push(&block(4, 300..500));
    drop(sink);
    let out = rec.finish();
    assert_eq!(out.problems, Vec::<String>::new());
    assert_eq!(out.dropped, 0);

    let voice = file_of(&out, 1);
    assert_eq!(voice.name, "Stimme 01");
    assert_eq!(voice.path, dir.0.join("Stimme 01.wav"));
    let (channels, got) = read(&voice.path);
    assert_eq!(channels, 1);
    assert_eq!(got, (0..500).map(|f| sample(0, f)).collect::<Vec<_>>());

    let guitar = file_of(&out, 2);
    let (channels, got) = read(&guitar.path);
    assert_eq!(channels, 2);
    let want: Vec<f32> = (0..500)
        .flat_map(|f| [sample(2, f), sample(3, f)])
        .collect();
    assert_eq!(got, want);
}

#[test]
fn tracks_with_the_same_input_share_one_file() {
    let dir = Dir::new("shared");
    let mono2 = Some(InputChannels::Mono(1));
    let tracks = vec![wanted(1, "Stimme", mono2), wanted(2, "Dopplung", mono2)];
    let (mut sink, rec) = start(plan(&dir.0, tracks, GLOBAL, 2, 7), RATE, 2).unwrap();
    sink.push(&block(2, 0..64));
    drop(sink);
    let out = rec.finish();
    let (a, b) = (file_of(&out, 1), file_of(&out, 2));
    assert_eq!(a.path, b.path);
    assert_eq!(
        (a.name.as_str(), b.name.as_str()),
        ("Stimme 01", "Dopplung 01")
    );
    assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 1);
}

#[test]
fn without_a_choice_on_any_track_it_is_one_file_like_before() {
    let dir = Dir::new("legacy");
    let tracks = vec![wanted(1, "A", None), wanted(2, "B", None)];
    let plan = plan(&dir.0, tracks, InputChannels::Mono(1), 2, 7);
    assert!(!plan.split);
    let (mut sink, rec) = start(plan, RATE, 2).unwrap();
    sink.push(&block(2, 0..32));
    drop(sink);
    let out = rec.finish();
    assert!(out.files.is_empty());
    assert_eq!(out.path, Some(dir.0.join("rec-7.wav")));
    let (channels, got) = read(&dir.0.join("rec-7.wav"));
    assert_eq!(channels, 1);
    assert_eq!(got, (0..32).map(|f| sample(1, f)).collect::<Vec<_>>());
}

#[test]
fn a_channel_the_device_does_not_have_is_named_and_the_global_choice_records() {
    let dir = Dir::new("missing");
    let tracks = vec![
        wanted(1, "Stimme", Some(InputChannels::Mono(0))),
        wanted(2, "Gitarre", Some(InputChannels::Mono(4))),
    ];
    let plan = plan(&dir.0, tracks, GLOBAL, 2, 7);
    assert_eq!(
        plan.notes,
        ["Gitarre: Mono Eingang 5 fehlt am Gerät, aufgenommen wird Stereo 1+2"]
    );
    let (mut sink, rec) = start(plan, RATE, 2).unwrap();
    sink.push(&block(2, 0..32));
    drop(sink);
    let out = rec.finish();
    let (channels, got) = read(&file_of(&out, 2).path);
    assert_eq!(channels, 2);
    assert_eq!(got[..2], [sample(0, 0), sample(1, 0)], "keine Stille");
}

#[test]
fn the_stream_opens_wide_enough_for_every_choice_the_device_has() {
    let mono = |c| Some(InputChannels::Mono(c));
    let choices = [mono(5), None, mono(40)];
    // Mit eigener Wahl alle Kanäle des Geräts, damit PipeWire keine zusammenmischt.
    assert_eq!(needed_channels(GLOBAL, choices, 8), 8);
    assert_eq!(needed_channels(GLOBAL, [mono(0)], 32), 32);
    assert_eq!(needed_channels(InputChannels::Mono(1), [None], 8), 2);
    // Unbekannt oder unglaubwürdig viele: nur so weit wie die Wahlen.
    assert_eq!(needed_channels(GLOBAL, choices, u16::MAX), 41);
    assert_eq!(needed_channels(GLOBAL, [mono(5)], 64), 6);
}

#[test]
fn a_full_ring_keeps_all_files_sample_aligned() {
    let dir = Dir::new("overrun");
    let tracks = vec![
        wanted(1, "Stimme", Some(InputChannels::Mono(0))),
        wanted(2, "Gitarre", Some(InputChannels::Stereo(2))),
    ];
    // Ein Ring für 64 Frames: der erste Stoß läuft über.
    let (mut sink, rec) = start_with_ring(plan(&dir.0, tracks, GLOBAL, 4, 7), RATE, 4, 64).unwrap();
    sink.push(&block(4, 0..5_000));
    let mut at = 5_000;
    for _ in 0..200 {
        std::thread::sleep(Duration::from_millis(1));
        sink.push(&block(4, at..at + 16));
        at += 16;
    }
    // Der letzte Stoß läuft wieder über, sein Verlust steht beim Stopp noch aus.
    sink.push(&block(4, at..at + 1_000));
    at += 1_000;
    drop(sink);
    let out = rec.finish();
    assert!(out.dropped > 0);
    let (_, voice) = read(&file_of(&out, 1).path);
    let (_, guitar) = read(&file_of(&out, 2).path);
    assert_eq!(voice.len(), at, "fehlende Samples als Stille");
    assert_eq!(guitar.len(), 2 * at);
    // Jedes Sample ist entweder Stille oder genau das seines Frames.
    for (f, &s) in voice.iter().enumerate() {
        assert!(s == 0.0 || s == sample(0, f), "Frame {f}: {s}");
    }
    for (f, s) in guitar.as_chunks::<2>().0.iter().enumerate() {
        assert!(s[0] == 0.0 || s[0] == sample(2, f), "Frame {f}: {s:?}");
        assert!(s[1] == 0.0 || s[1] == sample(3, f), "Frame {f}: {s:?}");
    }
    assert!(voice.iter().any(|&s| s != 0.0));
}

/// `/dev/full` meldet beim Schreiben "kein Platz mehr", wie eine volle Platte.
#[cfg(target_os = "linux")]
#[test]
fn a_full_disk_for_one_file_keeps_the_others_and_names_the_track() {
    let dir = Dir::new("full");
    let tracks = vec![
        wanted(1, "Stimme", Some(InputChannels::Mono(0))),
        wanted(2, "Gitarre", Some(InputChannels::Mono(1))),
    ];
    let mut plan = plan(&dir.0, tracks, GLOBAL, 2, 7);
    plan.lanes[1].path = PathBuf::from("/dev/full");
    let (mut sink, rec) = start(plan, RATE, 2).unwrap();
    sink.push(&block(2, 0..20_000));
    drop(sink);
    let out = rec.finish();
    assert_eq!(out.files.len(), 1);
    assert_eq!(file_of(&out, 1).path, dir.0.join("Stimme 01.wav"));
    assert_eq!(read(&file_of(&out, 1).path).1.len(), 20_000);
    assert_eq!(out.path, Some(dir.0.join("Stimme 01.wav")));
    let [why] = out.problems.as_slice() else {
        panic!("eine Meldung: {:?}", out.problems);
    };
    assert!(why.starts_with("Gitarre: Aufnahme gescheitert"), "{why}");
}

#[test]
fn a_file_that_cannot_be_created_does_not_stop_the_others() {
    let dir = Dir::new("create");
    let tracks = vec![
        wanted(1, "Stimme", Some(InputChannels::Mono(0))),
        wanted(2, "Gitarre", Some(InputChannels::Mono(1))),
    ];
    let mut plan = plan(&dir.0, tracks, GLOBAL, 2, 7);
    plan.lanes[0].path = dir.0.join("gibt/es/nicht.wav");
    let (mut sink, rec) = start(plan, RATE, 2).unwrap();
    sink.push(&block(2, 0..8));
    drop(sink);
    let out = rec.finish();
    assert_eq!(out.files.len(), 1);
    assert_eq!(out.files[0].track, TrackId(2));
    assert!(
        out.problems[0].starts_with("Stimme: "),
        "{:?}",
        out.problems
    );
}

#[test]
fn silence_and_a_dead_side_are_told_per_track() {
    let dir = Dir::new("heard");
    let tracks = vec![
        wanted(1, "Stumm", Some(InputChannels::Mono(2))),
        wanted(2, "Halb", Some(InputChannels::Stereo(0))),
        wanted(3, "Voll", Some(InputChannels::Mono(0))),
    ];
    let (mut sink, rec) = start(plan(&dir.0, tracks, GLOBAL, 4, 7), RATE, 4).unwrap();
    // Drei Sekunden, nur Kanal 1 hat Signal.
    let second: Vec<f32> = (0..RATE).flat_map(|_| [0.5, 0.0, 0.0, 0.0]).collect();
    for _ in 0..3 {
        sink.push(&second);
        std::thread::sleep(Duration::from_millis(100));
    }
    drop(sink);
    let out = rec.finish();
    assert_eq!(file_of(&out, 1).heard, Heard::Silence);
    assert_eq!(
        file_of(&out, 2).heard,
        Heard::OneSide {
            side: 0,
            input: InputChannels::Mono(0)
        }
    );
    assert_eq!(file_of(&out, 3).heard, Heard::Signal);
}

#[test]
fn names_from_tracks_become_safe_file_names_and_never_overwrite() {
    let dir = Dir::new("names");
    std::fs::write(dir.0.join("AC_DC_ 01.wav"), b"alt").unwrap();
    let tracks = vec![
        wanted(1, "AC/DC:", Some(InputChannels::Mono(0))),
        wanted(2, "..", Some(InputChannels::Mono(1))),
    ];
    let plan = plan(&dir.0, tracks, GLOBAL, 2, 7);
    let names: Vec<_> = plan
        .lanes
        .iter()
        .map(|l| l.path.file_name().unwrap().to_str().unwrap())
        .collect();
    assert_eq!(names, ["AC_DC_ 01-2.wav", "Spur 01.wav"]);
}

#[test]
fn live_peaks_come_per_input_with_its_tracks() {
    let dir = Dir::new("live");
    let tracks = vec![
        wanted(1, "Stimme", Some(InputChannels::Mono(0))),
        wanted(2, "Gitarre", Some(InputChannels::Mono(1))),
    ];
    let (mut sink, mut rec) = start(plan(&dir.0, tracks, GLOBAL, 2, 7), RATE, 2).unwrap();
    sink.push(&[0.25, -0.5].repeat(512));
    let mut got = [Vec::new(), Vec::new()];
    for _ in 0..400 {
        for (i, live) in rec.drain_live().into_iter().enumerate() {
            assert_eq!(live.tracks, [TrackId(i as u32 + 1)]);
            got[i].extend(live.peaks);
        }
        if got.iter().all(|p| p.len() >= 2) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(got[0], [(0.25, 0.25), (0.25, 0.25)]);
    assert_eq!(got[1], [(-0.5, -0.5), (-0.5, -0.5)]);
    drop(sink);
    rec.finish();
}
