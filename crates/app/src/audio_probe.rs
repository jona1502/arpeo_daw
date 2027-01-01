//! Leseschicht für die Oberfläche: öffnet WAV Dateien mit `hound` und liefert Dauer und grobe
//! Spitzenwerte für den Import auf die Song Seite.
//!
//! `ui` kennt laut TECHSTACK nur `protocol` und `model`, deshalb liest die app und reicht das
//! Ergebnis über den Trait [`AudioProbe`] hinein. Das Lesen läuft in einem Hintergrund Task der
//! Oberfläche, nie im Audio Thread. Die Dekodierung weiterer Formate (symphonia) ist Spur A.

use crate::i18n::CoreMsg;
use std::fs::File;
use std::io::{BufReader, BufWriter};
use std::path::{Path, PathBuf};

use rustdaw_ui::song::import::{AudioInfo, AudioProbe, MAX_ASSET_PEAKS, ProbeError};

use crate::peak_detail::DetailBuilder;

/// Frames je Spitzenwert, solange die Datei klein genug ist.
pub const PEAK_FRAMES: usize = 256;

/// Liest WAV Dateien mit `hound` (8 bis 32 Bit Ganzzahl und 32 Bit Gleitkomma).
#[derive(Clone, Copy, Debug, Default)]
pub struct HoundProbe;

/// Frames je Spitzenwert für eine Datei mit `frames` Frames: [`PEAK_FRAMES`], bei sehr langen
/// Dateien mehr, damit höchstens `max_peaks` Werte entstehen.
pub fn block_frames(frames: usize, max_peaks: usize) -> usize {
    frames.div_ceil(max_peaks.max(1)).max(PEAK_FRAMES)
}

/// Übersetzt einen Fehler von `hound`: ein Format, das `hound` nicht kann, ist "nicht
/// unterstützt", alles andere ist eine Datei, die sich nicht lesen lässt.
fn map_error(err: hound::Error) -> ProbeError {
    match err {
        hound::Error::Unsupported => ProbeError::Unsupported,
        other => ProbeError::Unreadable(other.to_string()),
    }
}

/// Größter Betrag je Block von `block` Frames über alle Kanäle. Ein angefangener Block am Ende
/// zählt mit. Nicht endliche Samples werden übergangen, Werte über 1 auf 1 begrenzt. Dieselben
/// Samples gehen zugleich in `detail`, die feine Min/Max Wellenform.
fn block_peaks(
    samples: impl Iterator<Item = Result<f32, hound::Error>>,
    channels: usize,
    block: usize,
    detail: &mut DetailBuilder,
) -> Result<Vec<f32>, hound::Error> {
    let mut peaks = Vec::new();
    let (mut peak, mut in_frame, mut in_block) = (0.0f32, 0, 0);
    for sample in samples {
        let sample = sample?;
        detail.push(&[sample]);
        let value = sample.abs();
        if value.is_finite() {
            peak = peak.max(value);
        }
        in_frame += 1;
        if in_frame == channels {
            in_frame = 0;
            in_block += 1;
            if in_block == block {
                peaks.push(peak.min(1.0));
                peak = 0.0;
                in_block = 0;
            }
        }
    }
    if in_block > 0 {
        peaks.push(peak.min(1.0));
    }
    Ok(peaks)
}

/// Eine noch freie Datei "<Name> mono.wav" neben `path`, sonst mit `-2`, `-3`, neu angelegt.
fn new_mono_file(path: &Path) -> Result<(PathBuf, File), String> {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .map_or_else(|| CoreMsg::TrackName.text(), str::to_owned);
    for n in 1u32..1000 {
        let tail = if n == 1 {
            String::new()
        } else {
            format!("-{n}")
        };
        let out = path.with_file_name(format!("{stem} mono{tail}.wav"));
        match File::create_new(&out) {
            Ok(file) => return Ok((out, file)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(format!("{}: {e}", out.display())),
        }
    }
    Err(CoreMsg::NoFreeFileName.text())
}

/// Kopiert jedes `channels`te Sample ab `side`.
fn copy_side<S: hound::Sample>(
    reader: &mut hound::WavReader<BufReader<File>>,
    writer: &mut hound::WavWriter<BufWriter<File>>,
    side: usize,
    channels: usize,
) -> Result<(), hound::Error> {
    for (i, sample) in reader.samples::<S>().enumerate() {
        let sample = sample?;
        if i % channels == side {
            writer.write_sample(sample)?;
        }
    }
    Ok(())
}

/// Schreibt den Kanal `side` der WAV Datei als einkanalige Datei im selben Format daneben
/// ("Als Mono", ADR 0082). Die Aufnahme bleibt, wie sie ist.
pub fn mono_copy(path: &Path, side: u16) -> Result<PathBuf, String> {
    let fail = |e: hound::Error| format!("{}: {e}", path.display());
    let mut reader = hound::WavReader::open(path).map_err(fail)?;
    let spec = reader.spec();
    if side >= spec.channels {
        return Err(CoreMsg::NoSuchChannelPage {
            channel: &path.display().to_string(),
        }
        .text());
    }
    let (out, file) = new_mono_file(path)?;
    let mono = hound::WavSpec {
        channels: 1,
        ..spec
    };
    let (side, channels) = (usize::from(side), usize::from(spec.channels));
    let written = hound::WavWriter::new(BufWriter::new(file), mono).and_then(|mut writer| {
        match spec.sample_format {
            hound::SampleFormat::Float => {
                copy_side::<f32>(&mut reader, &mut writer, side, channels)?;
            }
            hound::SampleFormat::Int => {
                copy_side::<i32>(&mut reader, &mut writer, side, channels)?;
            }
        }
        writer.finalize()
    });
    match written {
        Ok(()) => Ok(out),
        Err(e) => {
            // Eine halbe Datei nützt niemandem. Geht das Löschen nicht, bleibt sie liegen.
            let _ = std::fs::remove_file(&out);
            Err(fail(e))
        }
    }
}

impl AudioProbe for HoundProbe {
    fn probe(&self, path: &Path) -> Result<AudioInfo, ProbeError> {
        let mut reader = hound::WavReader::open(path).map_err(map_error)?;
        let spec = reader.spec();
        if spec.sample_rate == 0 {
            return Err(ProbeError::Unreadable(CoreMsg::ZeroRate.text()));
        }
        let frames = reader.duration() as usize;
        let channels = usize::from(spec.channels.max(1));
        let block = block_frames(frames, MAX_ASSET_PEAKS);
        let mut detail = DetailBuilder::new(channels);
        let peaks = match spec.sample_format {
            hound::SampleFormat::Float => {
                block_peaks(reader.samples::<f32>(), channels, block, &mut detail)
            }
            hound::SampleFormat::Int => {
                // Voller Ausschlag der Bit Tiefe, 16 Bit sind 32768.
                let full = (1u64 << (u32::from(spec.bits_per_sample).clamp(1, 32) - 1)) as f32;
                block_peaks(
                    reader.samples::<i32>().map(|s| s.map(|v| v as f32 / full)),
                    channels,
                    block,
                    &mut detail,
                )
            }
        }
        .map_err(map_error)?;
        Ok(AudioInfo {
            duration_seconds: frames as f64 / f64::from(spec.sample_rate),
            peaks,
            detail: detail.finish(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hound::{SampleFormat, WavSpec, WavWriter};
    use rustdaw_model::{Project, TempoMap, Tick, TimeSig};
    use rustdaw_ui::song::import::{
        AssetTable, DropTarget, MAX_ASSET_PEAKS, plan_import, probe_files,
    };
    use rustdaw_ui::theme::Theme;
    use std::path::PathBuf;

    /// Temporäre WAV Datei, die beim Verwerfen gelöscht wird.
    struct TempWav(PathBuf);

    impl TempWav {
        fn new(name: &str) -> Self {
            Self(
                std::env::temp_dir().join(format!("arpeo-probe-{}-{name}.wav", std::process::id())),
            )
        }
    }

    impl Drop for TempWav {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    fn spec(channels: u16, rate: u32, bits: u16, format: SampleFormat) -> WavSpec {
        WavSpec {
            channels,
            sample_rate: rate,
            bits_per_sample: bits,
            sample_format: format,
        }
    }

    /// Schreibt `frames` Frames mit 16 Bit, jeder Kanal mit dem Wert `levels[kanal]`.
    fn write_i16(file: &TempWav, rate: u32, frames: u32, levels: &[i16]) {
        let channels = u16::try_from(levels.len()).unwrap();
        let mut w =
            WavWriter::create(&file.0, spec(channels, rate, 16, SampleFormat::Int)).unwrap();
        for _ in 0..frames {
            for level in levels {
                w.write_sample(*level).unwrap();
            }
        }
        w.finalize().unwrap();
    }

    #[test]
    fn a_side_of_a_stereo_take_becomes_its_own_mono_file() {
        let file = TempWav::new("sides");
        write_i16(&file, 8000, 100, &[16_384, -8_192]);
        let mono = mono_copy(&file.0, 1).unwrap();
        let again = mono_copy(&file.0, 1).unwrap();
        assert_ne!(mono, again, "nichts wird überschrieben");
        assert_ne!(mono, file.0);
        let mut reader = hound::WavReader::open(&mono).unwrap();
        assert_eq!(reader.spec().channels, 1);
        let got: Vec<i16> = reader.samples().map(Result::unwrap).collect();
        assert_eq!(got, [-8_192; 100]);
        assert!(mono_copy(&file.0, 2).is_err(), "die Seite gibt es nicht");
        let _ = std::fs::remove_file(mono);
        let _ = std::fs::remove_file(again);
    }

    #[test]
    fn mono_duration_and_peaks() {
        let file = TempWav::new("mono");
        write_i16(&file, 8000, 16_000, &[16_384]);
        let info = HoundProbe.probe(&file.0).unwrap();
        assert!((info.duration_seconds - 2.0).abs() < 1e-9);
        assert_eq!(info.peaks.len(), 16_000usize.div_ceil(PEAK_FRAMES));
        assert!(
            info.peaks.iter().all(|p| (*p - 0.5).abs() < 1e-3),
            "{:?}",
            info.peaks
        );
    }

    #[test]
    fn stereo_peak_is_the_louder_channel() {
        let file = TempWav::new("stereo");
        write_i16(&file, 44_100, 1000, &[0, -8192]);
        let info = HoundProbe.probe(&file.0).unwrap();
        assert!((info.duration_seconds - 1000.0 / 44_100.0).abs() < 1e-9);
        assert!(info.peaks.iter().all(|p| (*p - 0.25).abs() < 1e-3));
    }

    #[test]
    fn float_files_are_read() {
        let file = TempWav::new("float");
        let mut w = WavWriter::create(&file.0, spec(1, 8000, 32, SampleFormat::Float)).unwrap();
        for i in 0..512 {
            w.write_sample(if i == 300 { 0.75f32 } else { 0.1 })
                .unwrap();
        }
        w.finalize().unwrap();
        let info = HoundProbe.probe(&file.0).unwrap();
        assert_eq!(info.peaks.len(), 2);
        assert!((info.peaks[0] - 0.1).abs() < 1e-6);
        assert!((info.peaks[1] - 0.75).abs() < 1e-6);
    }

    #[test]
    fn wav_detail_has_true_min_and_max() {
        let file = TempWav::new("detail");
        let mut w = WavWriter::create(&file.0, spec(1, 8000, 16, SampleFormat::Int)).unwrap();
        for i in 0..1000 {
            w.write_sample(if i % 2 == 0 { 16_384i16 } else { -8192 })
                .unwrap();
        }
        w.finalize().unwrap();
        let info = HoundProbe.probe(&file.0).unwrap();
        let detail = info.detail.expect("Feindaten");
        assert_eq!(detail.frames(), 1000);
        assert!(
            detail
                .level(0)
                .unwrap()
                .iter()
                .all(|&(lo, hi)| (lo + 0.25).abs() < 1e-3 && (hi - 0.5).abs() < 1e-3)
        );
    }

    #[test]
    fn empty_file_has_no_duration() {
        let file = TempWav::new("empty");
        write_i16(&file, 8000, 0, &[0]);
        let info = HoundProbe.probe(&file.0).unwrap();
        assert_eq!(info.duration_seconds, 0.0);
        assert!(info.peaks.is_empty());
    }

    #[test]
    fn missing_and_broken_files_are_unreadable() {
        let missing = TempWav::new("missing");
        assert!(matches!(
            HoundProbe.probe(&missing.0),
            Err(ProbeError::Unreadable(_))
        ));
        let broken = TempWav::new("broken");
        std::fs::write(&broken.0, b"das ist keine WAV Datei").unwrap();
        assert!(matches!(
            HoundProbe.probe(&broken.0),
            Err(ProbeError::Unreadable(_))
        ));
    }

    #[test]
    fn block_size_grows_for_very_long_files() {
        assert_eq!(block_frames(0, MAX_ASSET_PEAKS), PEAK_FRAMES);
        assert_eq!(block_frames(1_000_000, MAX_ASSET_PEAKS), PEAK_FRAMES);
        let long = MAX_ASSET_PEAKS * PEAK_FRAMES * 4;
        let block = block_frames(long, MAX_ASSET_PEAKS);
        assert_eq!(block, PEAK_FRAMES * 4);
        assert!(long.div_ceil(block) <= MAX_ASSET_PEAKS);
    }

    /// Von der Datei bis zur Länge in Ticks: zwei Sekunden bei 120 und bei 124 bpm.
    #[test]
    fn a_two_second_file_becomes_ticks_through_the_tempo_map() {
        let file = TempWav::new("ticks");
        write_i16(&file, 8000, 16_000, &[1000]);
        for (bpm, ticks) in [(120.0, 3840), (124.0, 3968)] {
            let mut project = Project::new("t");
            project.tempo_map = TempoMap::new(bpm, TimeSig::COMMON);
            let mut assets = AssetTable::new();
            let probed = probe_files(&HoundProbe, std::slice::from_ref(&file.0));
            let plan = plan_import(
                &mut project,
                &mut assets,
                &Theme::dark(),
                probed,
                DropTarget::new_track(Tick(960)),
            );
            let edit = plan.edit.expect("edit");
            assert_eq!(edit.entries[0].clip.length, Tick(ticks), "{bpm} bpm");
            assert_eq!(edit.entries[0].clip.start, Tick(960));
        }
    }
}
