use std::path::{Path, PathBuf};
use std::sync::Arc;

use rustdaw_io::{AudioBuffer, load_audio};
use rustdaw_model::{AssetId, Clip, ClipContent, ClipId, Project, Tick, WarpQuality};
use rustdaw_ui::song::export::{ExportDepth, ExportProgress, ExportSettings, Exporter};
use rustdaw_ui::song::freeze::{BounceRequest, FreezeProgress, FreezeRequest, TrackFreezer};
use rustdaw_ui::song::pitch::{FileLength, Variant, mirrored};
use rustdaw_ui::song::publish::{AssetSource, ClickSettings, SongSnapshot};

use super::*;
use crate::clip_loader::{ClipLoader, DEFAULT_WORKERS};
use crate::clip_sync::tests::WAIT;
use crate::export::FileExporter;
use crate::freeze::FileFreezer;
use crate::plan_build::tests::{add_clip, project};
use crate::song_port::SongOwner;

const SR: u32 = 48_000;
/// 2 Sekunden Datei, bei 120 BPM 3840 Ticks, ein Tick sind 25 Frames.
const FRAMES: usize = 96_000;
const FILE: FileLength = FileLength {
    ticks: Tick(3840),
    seconds: 2.0,
};

fn tmp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("arpeo-variant-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Ohne Wiederholung, links und rechts verschieden.
fn noise(i: usize, channel: u64) -> f32 {
    let x = (i as u64 * 2 + channel).wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 40;
    x as f32 / (1u64 << 24) as f32 - 0.5
}

fn write(path: &Path, channels: u16, frames: usize, wave: impl Fn(usize, u64) -> f32) {
    let spec = hound::WavSpec {
        channels,
        sample_rate: SR,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut w = hound::WavWriter::create(path, spec).unwrap();
    for i in 0..frames {
        for c in 0..u64::from(channels) {
            w.write_sample(wave(i, c)).unwrap();
        }
    }
    w.finalize().unwrap();
}

fn source(path: &Path) -> AssetSource {
    AssetSource {
        id: AssetId(1),
        path: path.to_path_buf(),
        duration_seconds: 2.0,
        nominal_ticks: Tick(3840),
    }
}

const BACKWARDS: Variant = Variant {
    warp: None,
    reversed: true,
    cents: 0,
    quality: WarpQuality::Tonal,
};

fn shifted(cents: i32) -> Variant {
    Variant {
        warp: None,
        reversed: false,
        cents,
        quality: WarpQuality::Tonal,
    }
}

fn set(clip: &mut Clip, is_reversed: bool, cents: i32) {
    if let ClipContent::Audio {
        reversed,
        transpose_cents,
        ..
    } = &mut clip.content
    {
        *reversed = is_reversed;
        *transpose_cents = cents;
    }
}

#[test]
fn a_reversed_file_is_the_source_backwards_and_the_source_stays() {
    let dir = tmp("file");
    let wav = dir.join("in.wav");
    write(&wav, 2, 1000, noise);
    let original = std::fs::read(&wav).unwrap();
    let out = dir.join("out");
    let path = ensure(&out, &wav, BACKWARDS, SR).unwrap();
    assert_eq!(path.parent(), Some(out.as_path()));
    let got = load_audio(&path, SR).unwrap();
    let mut want = load_audio(&wav, SR).unwrap();
    want.left.reverse();
    want.right.reverse();
    assert_eq!(got, want);
    assert_eq!(std::fs::read(&wav).unwrap(), original);
    // Beim zweiten Mal dieselbe Datei, andere Angaben eine andere.
    assert_eq!(ensure(&out, &wav, BACKWARDS, SR).unwrap(), path);
    assert_ne!(path_in(&out, &wav, shifted(100), SR).unwrap(), path);
    assert_ne!(path_in(&out, &wav, BACKWARDS, 44_100).unwrap(), path);
    // Kein halber Rest.
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 1);
}

#[test]
fn an_octave_up_keeps_length_and_channel_count() {
    let dir = tmp("octave");
    let wav = dir.join("in.wav");
    write(&wav, 1, 48_000, |i, _| {
        (std::f64::consts::TAU * 440.0 * i as f64 / f64::from(SR)).sin() as f32 * 0.5
    });
    let path = ensure(&dir.join("out"), &wav, shifted(1200), SR).unwrap();
    assert_eq!(hound::WavReader::open(&path).unwrap().spec().channels, 1);
    let out = load_audio(&path, SR).unwrap().left;
    assert_eq!(out.len(), 48_000);
    let rising = out[12_000..36_000]
        .windows(2)
        .filter(|w| w[0] < 0.0 && w[1] >= 0.0)
        .count();
    // Eine halbe Sekunde mit 880 Hz.
    assert!((438..=442).contains(&rising), "{rising}");
}

#[test]
fn a_broken_source_leaves_no_file() {
    let dir = tmp("broken");
    let wav = dir.join("in.wav");
    std::fs::write(&wav, b"nichts").unwrap();
    let out = dir.join("out");
    assert!(ensure(&out, &wav, BACKWARDS, SR).is_err());
    assert_eq!(std::fs::read_dir(&out).map_or(0, Iterator::count), 0);
    assert!(ensure(&out, &dir.join("fehlt.wav"), BACKWARDS, SR).is_err());
}

/// Ein Clip ab Tick 960, 1000 Ticks lang, ab Tick 500 der Datei: Frames 12 500 bis 37 500.
fn one_clip() -> Project {
    let mut p = project(120.0);
    add_clip(&mut p, 0, 1, (960, 1000, 500), 0.0);
    p
}

/// Rendert die Spur ab `from` bis zu ihrem Ende, vor Fader und Pan.
fn bounce(dir: &Path, p: &Project, wav: &Path, from: u64) -> AudioBuffer {
    let request = BounceRequest {
        render: FreezeRequest {
            project: Arc::new(p.clone()),
            assets: vec![source(wav)],
            track: p.tracks[0].id,
            params: Vec::new(),
            file_name: "gerendert.wav".to_owned(),
        },
        from: Tick(from),
        tail: false,
    };
    let file = FileFreezer::new(dir.join("render"))
        .bounce(&request, &FreezeProgress::new())
        .unwrap();
    load_audio(&file.path, file.sample_rate).unwrap()
}

/// Derselbe Ausschnitt vorwärts gerendert und dann umgedreht: die Rechnung der Engine rundet
/// jedes Sample gleich, egal wo es steht.
fn forward_backwards(dir: &Path, wav: &Path) -> AudioBuffer {
    let mut audio = bounce(dir, &one_clip(), wav, 960);
    let source = load_audio(wav, SR).unwrap();
    // Vorwärts ist es der Ausschnitt der Datei, bis auf die Rundung.
    for (got, want) in audio.left.iter().zip(&source.left[12_500..37_500]) {
        assert!((got - want).abs() < 1e-6);
    }
    audio.left.reverse();
    audio.right.reverse();
    audio
}

#[test]
fn a_reversed_clip_renders_its_excerpt_backwards_sample_for_sample() {
    let dir = tmp("bounce");
    let wav = dir.join("in.wav");
    write(&wav, 2, FRAMES, noise);
    let want = forward_backwards(&dir, &wav);
    assert_eq!(want.left.len(), 25_000);
    let mut p = one_clip();
    let clip = p.tracks[0].clips[0].clone();
    p.tracks[0].clips[0] = mirrored(&clip, FILE, &p.tempo_map);
    let got = bounce(&dir, &p, &wav, 960);
    assert_eq!(got.left, want.left);
    assert_eq!(got.right, want.right);

    // Geteilt klingt es genauso.
    let mut split = p.clone();
    let (a, b) = p.tracks[0].clips[0]
        .split_at(Tick(1360), ClipId(99))
        .unwrap();
    split.tracks[0].clips = vec![a, b];
    let got = bounce(&dir, &split, &wav, 960);
    assert_eq!(got.left, want.left);
    assert_eq!(got.right, want.right);

    // Vorne gekürzt fehlt genau der Anfang.
    let mut trimmed = p.clone();
    trimmed.tracks[0].clips[0] = p.tracks[0].clips[0].trim_start(Tick(1160)).unwrap();
    let got = bounce(&dir, &trimmed, &wav, 1160);
    assert_eq!(got.left, want.left[5_000..]);
    assert_eq!(got.right, want.right[5_000..]);
}

#[test]
fn zero_cents_change_no_sample_and_need_no_file() {
    let dir = tmp("neutral");
    let wav = dir.join("in.wav");
    write(&wav, 2, FRAMES, noise);
    let mut p = one_clip();
    let plain = bounce(&dir, &p, &wav, 960);
    set(&mut p.tracks[0].clips[0], false, 0);
    assert_eq!(Variant::of(&p.tracks[0].clips[0].content), None);
    let got = bounce(&dir, &p, &wav, 960);
    assert_eq!(got.left, plain.left);
    // Nur gerenderte Dateien sind entstanden, keine Fassung.
    assert!(std::fs::read_dir(dir.join("render")).unwrap().all(|e| {
        e.unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with("gerendert")
    }));
}

#[test]
fn the_export_plays_reversed_clips_and_their_pitch() {
    let dir = tmp("export");
    let wav = dir.join("in.wav");
    write(&wav, 2, FRAMES, |i, _| {
        (std::f64::consts::TAU * 440.0 * i as f64 / f64::from(SR)).sin() as f32 * 0.3
    });
    let mut p = project(120.0);
    add_clip(&mut p, 0, 1, (0, 1920, 0), 0.0);
    set(&mut p.tracks[0].clips[0], true, 1200);
    let mut settings = ExportSettings::new(dir.join("out"), "Lied".into(), SR);
    settings.depth = ExportDepth::Float32;
    settings.tail = false;
    let request = rustdaw_ui::song::export::ExportRequest {
        project: Arc::new(p),
        assets: vec![source(&wav)],
        params: Vec::new(),
        master_params: Vec::new(),
        master_gain: 1.0,
        settings,
    };
    let files = FileExporter::new(None)
        .with_variant_dir(dir.join("variants"))
        .export(&request, &ExportProgress::new())
        .unwrap();
    let out = load_audio(&files[0], SR).unwrap().left;
    assert_eq!(out.len(), 48_000);
    let rising = out[12_000..36_000]
        .windows(2)
        .filter(|w| w[0] < 0.0 && w[1] >= 0.0)
        .count();
    assert!((438..=442).contains(&rising), "{rising}");
}

fn snapshot(revision: u64, p: &Project, wav: &Path) -> SongSnapshot {
    SongSnapshot {
        revision,
        project: Arc::new(p.clone()),
        assets: vec![source(wav)],
        metronome: false,
        click: ClickSettings::default(),
        playing: None,
    }
}

/// Der Versatz und das erste Sample des einzigen Bereichs im nächsten Plan.
fn planned(owner: &mut SongOwner) -> (u64, f32) {
    let plan = owner.next_plan().expect("Plan");
    assert_eq!(plan.regions.len(), 1);
    let region = &plan.regions[0];
    let at = usize::try_from(region.source_offset_samples).unwrap();
    (region.source_offset_samples, region.audio.left()[at])
}

#[test]
fn until_the_file_is_there_the_clip_plays_as_before() {
    let dir = tmp("live");
    let wav = dir.join("in.wav");
    write(&wav, 2, FRAMES, noise);
    let audio = load_audio(&wav, SR).unwrap();
    let mut p = one_clip();
    let mut owner = SongOwner::new(ClipLoader::new(SR, DEFAULT_WORKERS).unwrap());
    owner.use_variant_dir(dir.join("variants"));
    owner.receive(snapshot(1, &p, &wav));
    owner.wait_idle(WAIT);
    assert_eq!(planned(&mut owner), (12_500, audio.left[12_500]));

    let clip = p.tracks[0].clips[0].clone();
    p.tracks[0].clips[0] = mirrored(&clip, FILE, &p.tempo_map);
    owner.receive(snapshot(2, &p, &wav));
    // Die Fassung ist noch nicht abgeholt: vorwärts an der alten Stelle.
    assert_eq!(planned(&mut owner), (12_500, audio.left[12_500]));
    owner.wait_idle(WAIT);
    // Rückwärts: das erste Sample ist das letzte des Ausschnitts.
    assert_eq!(planned(&mut owner), (58_500, audio.left[37_499]));

    // Eine neue Tonhöhe fehlt noch: der Clip spielt weiter rückwärts wie eben.
    set(&mut p.tracks[0].clips[0], true, 300);
    owner.receive(snapshot(3, &p, &wav));
    assert_eq!(planned(&mut owner), (58_500, audio.left[37_499]));
    owner.wait_idle(WAIT);
    assert_eq!(planned(&mut owner).0, 58_500);

    // Ganz zurück braucht keine Datei.
    let clip = p.tracks[0].clips[0].clone();
    p.tracks[0].clips[0] = mirrored(&clip, FILE, &p.tempo_map);
    set(&mut p.tracks[0].clips[0], false, 0);
    owner.receive(snapshot(4, &p, &wav));
    assert_eq!(planned(&mut owner), (12_500, audio.left[12_500]));
}
