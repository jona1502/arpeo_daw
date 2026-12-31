//! Offline Render der Warp Marker (ADR 0090): wo die Klicks landen, was neutrale Marker und
//! Teilen ändern und was bis zur fertigen Fassung klingt.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use rustdaw_io::load_audio;
use rustdaw_model::{
    AssetId, Clip, ClipContent, ClipId, Project, Tick, Warp, WarpMarker, WarpQuality,
};
use rustdaw_ui::song::freeze::{BounceRequest, FreezeProgress, FreezeRequest, TrackFreezer};
use rustdaw_ui::song::pitch::{FileLength, mirrored};
use rustdaw_ui::song::publish::{AssetSource, ClickSettings, SongSnapshot};

use crate::clip_loader::{ClipLoader, DEFAULT_WORKERS};
use crate::clip_sync::tests::WAIT;
use crate::freeze::FileFreezer;
use crate::plan_build::tests::{add_clip, project};
use crate::song_port::SongOwner;

const SR: u32 = 48_000;
/// 2 Sekunden Datei, bei 120 BPM 3840 Ticks, ein Tick sind 25 Frames.
const FRAMES: usize = 96_000;
const CLICKS: [usize; 3] = [24_000, 48_000, 72_000];
const FILE: FileLength = FileLength {
    ticks: Tick(3840),
    seconds: 2.0,
};

fn tmp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("arpeo-warp-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(path: &Path, wave: impl Fn(usize) -> f32) {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: SR,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut w = hound::WavWriter::create(path, spec).unwrap();
    for i in 0..FRAMES {
        w.write_sample(wave(i)).unwrap();
    }
    w.finalize().unwrap();
}

fn click(i: usize) -> f32 {
    if CLICKS.contains(&i) { 0.9 } else { 0.0 }
}

/// Ohne Wiederholung.
fn noise(i: usize) -> f32 {
    let x = (i as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 40;
    x as f32 / (1u64 << 24) as f32 - 0.5
}

fn marker(source_seconds: f64, tick: u64) -> WarpMarker {
    WarpMarker {
        source_seconds,
        tick: Tick(tick),
    }
}

fn warped(clip: &mut Clip, to: Vec<WarpMarker>, quality: WarpQuality) {
    if let ClipContent::Audio { markers, warp, .. } = &mut clip.content {
        *markers = to;
        *warp = Warp::new(120.0, false, quality);
    }
}

/// Ein Clip über die ganze Datei ab Tick 0.
fn one_clip() -> Project {
    let mut p = project(120.0);
    add_clip(&mut p, 0, 1, (0, 3840, 0), 0.0);
    p
}

/// Die Stelle 1 s der Datei klingt erst bei 1,25 s.
fn moved() -> Vec<WarpMarker> {
    vec![marker(0.0, 0), marker(1.0, 2400), marker(2.0, 3840)]
}

fn source(path: &Path) -> AssetSource {
    AssetSource {
        id: AssetId(1),
        path: path.to_path_buf(),
        duration_seconds: 2.0,
        nominal_ticks: Tick(3840),
    }
}

/// Rendert die erste Spur von Tick 0 bis zu ihrem Ende, vor Fader und Pan.
fn bounce(dir: &Path, p: &Project, wav: &Path) -> Vec<f32> {
    let request = BounceRequest {
        render: FreezeRequest {
            project: Arc::new(p.clone()),
            assets: vec![source(wav)],
            track: p.tracks[0].id,
            params: Vec::new(),
            file_name: "gerendert.wav".to_owned(),
        },
        from: Tick::ZERO,
        tail: false,
    };
    let file = FileFreezer::new(dir.join("render"))
        .bounce(&request, &FreezeProgress::new())
        .unwrap();
    load_audio(&file.path, file.sample_rate).unwrap().left
}

/// Die Stellen aller Spitzen über `level`, im Abstand von mindestens 100 ms.
fn peaks(audio: &[f32], level: f32) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::new();
    let mut i = 0;
    while i < audio.len() {
        if audio[i].abs() < level {
            i += 1;
            continue;
        }
        let end = (i + 4_800).min(audio.len());
        let at = (i..end).fold(i, |best, k| {
            if audio[k].abs() > audio[best].abs() {
                k
            } else {
                best
            }
        });
        out.push(at);
        i = end;
    }
    out
}

fn assert_near(got: &[usize], want: &[usize], tolerance: usize) {
    assert_eq!(got.len(), want.len(), "{got:?} statt {want:?}");
    for (g, w) in got.iter().zip(want) {
        assert!(g.abs_diff(*w) <= tolerance, "{got:?} statt {want:?}");
    }
}

/// So weit darf ein Anschlag zwischen zwei Markern beim Dehnen mit "Beats" liegen (20 ms).
const INNER: usize = 960;

/// Die Klicks bei `want`: der zweite sitzt auf einem Marker und damit samplegenau, die anderen
/// so genau, wie das Verfahren es kann.
fn assert_clicks(got: &[usize], want: &[usize], quality: WarpQuality) {
    let inner = match quality {
        WarpQuality::Beats => INNER,
        WarpQuality::Tonal => 4,
    };
    assert_near(got, want, inner);
    assert!(got[1].abs_diff(want[1]) <= 3, "{got:?} statt {want:?}");
}

#[test]
fn markers_in_the_neutral_places_change_no_sample() {
    let dir = tmp("neutral");
    let wav = dir.join("in.wav");
    write(&wav, noise);
    let mut p = one_clip();
    let plain = bounce(&dir, &p, &wav);
    warped(
        &mut p.tracks[0].clips[0],
        vec![marker(0.0, 0), marker(0.5, 960), marker(2.0, 3840)],
        WarpQuality::Beats,
    );
    assert_eq!(bounce(&dir, &p, &wav), plain);
}

#[test]
fn clicks_land_where_the_markers_put_them() {
    let dir = tmp("clicks");
    let wav = dir.join("in.wav");
    write(&wav, click);
    for quality in [WarpQuality::Beats, WarpQuality::Tonal] {
        let mut p = one_clip();
        warped(&mut p.tracks[0].clips[0], moved(), quality);
        let got = bounce(&dir, &p, &wav);
        assert_clicks(&peaks(&got, 0.4), &[30_000, 60_000, 78_000], quality);
    }
}

#[test]
fn a_tempo_change_keeps_the_markers_on_their_ticks() {
    let dir = tmp("tempo");
    let wav = dir.join("in.wav");
    write(&wav, click);
    let mut p = one_clip();
    warped(&mut p.tracks[0].clips[0], moved(), WarpQuality::Beats);
    // 100 statt 120 BPM: jeder Tick dauert 30 statt 25 Frames.
    p.tempo_map.set_tempo(Tick::ZERO, 100.0);
    let got = bounce(&dir, &p, &wav);
    let want = [36_000, 72_000, 93_600];
    assert_clicks(&peaks(&got, 0.4), &want, WarpQuality::Beats);
}

#[test]
fn reverse_pitch_and_markers_work_together() {
    let dir = tmp("all");
    let wav = dir.join("in.wav");
    write(&wav, click);
    let mut p = one_clip();
    let clip = p.tracks[0].clips[0].clone();
    p.tracks[0].clips[0] = mirrored(&clip, FILE, &p.tempo_map);
    warped(&mut p.tracks[0].clips[0], moved(), WarpQuality::Beats);
    if let ClipContent::Audio {
        transpose_cents, ..
    } = &mut p.tracks[0].clips[0].content
    {
        *transpose_cents = 200;
    }
    let got = bounce(&dir, &p, &wav);
    // Rückwärts liegen die Klicks bei denselben Zeiten der Datei.
    let want = [30_000, 60_000, 78_000];
    assert_clicks(&peaks(&got, 0.3), &want, WarpQuality::Beats);
}

#[test]
fn a_split_warped_clip_sounds_the_same_at_the_same_places() {
    let dir = tmp("split");
    let wav = dir.join("in.wav");
    write(&wav, |i| {
        let tone = (std::f64::consts::TAU * 220.0 * i as f64 / f64::from(SR)).sin() as f32;
        tone * 0.1 + click(i)
    });
    let mut p = one_clip();
    warped(&mut p.tracks[0].clips[0], moved(), WarpQuality::Tonal);
    let whole = bounce(&dir, &p, &wav);

    // Im ersten Abschnitt geteilt ist die Zuordnung dieselbe: jedes Sample gleich.
    let (a, b) = p.tracks[0].clips[0]
        .split_at(Tick(1800), ClipId(99))
        .unwrap();
    let mut split = p.clone();
    split.tracks[0].clips = vec![a, b];
    assert_eq!(bounce(&dir, &split, &wav), whole);

    // Im zweiten Abschnitt geteilt fehlt dem rechten Teil der erste: gleiche Stellen.
    let (a, b) = p.tracks[0].clips[0]
        .split_at(Tick(2700), ClipId(99))
        .unwrap();
    split.tracks[0].clips = vec![a, b];
    let got = bounce(&dir, &split, &wav);
    assert_eq!(got.len(), whole.len());
    assert_eq!(got[..2700 * 25], whole[..2700 * 25]);
    assert_near(&peaks(&got, 0.5), &peaks(&whole, 0.5), 3);

    // Vorne gekürzt fehlt nur der Anfang.
    let mut trimmed = p.clone();
    trimmed.tracks[0].clips[0] = p.tracks[0].clips[0].trim_start(Tick(600)).unwrap();
    let got = bounce(&dir, &trimmed, &wav);
    assert_eq!(got[600 * 25..], whole[600 * 25..]);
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

/// Das erste Sample des einzigen Bereichs im nächsten Plan.
fn first_sample(owner: &mut SongOwner) -> (u64, f32) {
    let plan = owner.next_plan().expect("Plan");
    assert_eq!(plan.regions.len(), 1);
    let region = &plan.regions[0];
    let at = usize::try_from(region.source_offset_samples).unwrap();
    (region.source_offset_samples, region.audio.left()[at])
}

#[test]
fn until_the_warped_file_is_there_the_clip_keeps_playing() {
    let dir = tmp("live");
    let wav = dir.join("in.wav");
    write(&wav, noise);
    let audio = load_audio(&wav, SR).unwrap();
    let mut p = project(120.0);
    add_clip(&mut p, 0, 1, (0, 1920, 960), 0.0);
    let mut owner = SongOwner::new(ClipLoader::new(SR, DEFAULT_WORKERS).unwrap());
    owner.use_variant_dir(dir.join("variants"));
    owner.receive(snapshot(1, &p, &wav));
    owner.wait_idle(WAIT);
    let plain = (24_000, audio.left[24_000]);
    assert_eq!(first_sample(&mut owner), plain);

    warped(
        &mut p.tracks[0].clips[0],
        vec![marker(0.5, 0), marker(1.0, 1440), marker(1.5, 1920)],
        WarpQuality::Tonal,
    );
    owner.receive(snapshot(2, &p, &wav));
    // Noch nicht gerechnet: ungedehnt an der alten Stelle.
    assert_eq!(first_sample(&mut owner), plain);
    owner.wait_idle(WAIT);
    let (offset, value) = first_sample(&mut owner);
    // Vor dem Clip liegen 0,5 s Material, gedehnt wie der erste Abschnitt auf 0,75 s.
    assert_eq!(offset, 36_000);

    // Nach dem Zug an einem Marker spielt bis zur neuen Fassung die alte, an derselben Stelle.
    warped(
        &mut p.tracks[0].clips[0],
        vec![marker(0.5, 0), marker(1.0, 960), marker(1.5, 1920)],
        WarpQuality::Tonal,
    );
    owner.receive(snapshot(3, &p, &wav));
    assert_eq!(first_sample(&mut owner), (offset, value));
    owner.wait_idle(WAIT);
    // Jetzt ohne Dehnung: die Datei von 0 an.
    assert_eq!(first_sample(&mut owner), plain);
}

#[test]
fn a_looped_warped_clip_repeats_the_same_warped_part() {
    let dir = tmp("loop");
    let wav = dir.join("in.wav");
    write(&wav, click);
    let mut p = one_clip();
    // Ein Durchlauf von 1,25 s: die Datei von 0 bis 1 s, um ein Viertel gedehnt.
    warped(
        &mut p.tracks[0].clips[0],
        vec![marker(0.0, 0), marker(1.0, 2400)],
        WarpQuality::Tonal,
    );
    p.tracks[0].clips[0].loop_len = Some(Tick(2400));
    p.tracks[0].clips[0].length = Tick(7200);
    let got = bounce(&dir, &p, &wav);
    assert_eq!(got.len(), 7200 * 25);
    // Der Klick bei 0,5 s klingt je Durchlauf bei 0,625 s.
    assert_near(&peaks(&got, 0.4), &[30_000, 90_000, 150_000], 4);
    // Ab der Naht (samt ihrer Entklickung) klingt jeder Durchlauf gleich.
    let pass = 2400 * 25;
    assert_eq!(got[pass + 480..2 * pass - 480], got[480..pass - 480]);
    assert_eq!(got[2 * pass + 480..3 * pass - 480], got[480..pass - 480]);

    // Geteilt an beliebiger Stelle klingt es genauso.
    let (a, b) = p.tracks[0].clips[0]
        .split_at(Tick(3000), ClipId(99))
        .unwrap();
    p.tracks[0].clips = vec![a, b];
    let split = bounce(&dir, &p, &wav);
    assert_near(&peaks(&split, 0.4), &[30_000, 90_000, 150_000], 4);
    assert_eq!(split[..3000 * 25 - 480], got[..3000 * 25 - 480]);
}
