//! Gerechnete Fassungen für Rückwärts und Tonhöhe (ADR 0088) und Warp Marker (ADR 0090).
//!
//! Eine Fassung ist die ganze Quelle, rückwärts, verschoben, gewarpt oder alles, als 32 Bit Float WAV in
//! der Rate der Engine. Die Engine spielt sie wie jede andere Datei, lange auch als Strom. Der
//! Name folgt aus Quelle, Fassung und Rate: eine vorhandene Datei wird wieder benutzt. Die Quelle
//! wird nur gelesen.
//!
//! [`ensure`] rechnet und blockiert, es läuft nur in Hintergrund Threads, nie im Audio Thread.
//! Wer die Fassungen an den Plan hängt, steht in [`resolve`].

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock, PoisonError};

use rustdaw_dsp::pitchshift::{self, Quality};
use rustdaw_dsp::warpstretch::{self, Anchor};
use rustdaw_model::WarpQuality;
use rustdaw_ui::song::pitch::Variant;

use crate::stretch_file::{self, FALLBACK_RATE, StretchCache};
use crate::stretch_refs;

pub mod resolve;

/// Steigt, wenn sich die Rechnung ändert: dann gelten alte Fassungen nicht mehr.
const VERSION: u32 = 1;
/// So viele zuletzt benutzte Fassungen bleiben liegen, auch wenn gerade kein Clip sie spielt,
/// damit Undo nicht neu rechnet.
const KEEP: usize = 16;
/// Längster Teil des Quellnamens im Namen der Fassung, in Zeichen.
const STEM_CHARS: usize = 48;

/// Die Rate, in der eine Fassung für `source` entsteht, wenn die Engine keine nennt.
pub fn rate_for(source: &Path) -> u32 {
    stretch_file::engine_rate()
        .or_else(|| stretch_file::wav_format(source).map(|(rate, _)| rate))
        .unwrap_or(FALLBACK_RATE)
}

/// Der Pfad der Fassung in `dir`, ob es sie gibt oder nicht. `Err`, wenn die Quelle fehlt.
pub fn path_in(dir: &Path, source: &Path, variant: Variant, rate: u32) -> Result<PathBuf, String> {
    let meta = std::fs::metadata(source).map_err(|e| e.to_string())?;
    let changed = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos());
    let full = std::fs::canonicalize(source).unwrap_or_else(|_| source.to_path_buf());
    let beats = variant.quality == WarpQuality::Beats;
    let mut key = format!(
        "{VERSION}|{}|{}|{changed}|{rate}|{}|{}|{beats}",
        full.display(),
        meta.len(),
        variant.reversed,
        variant.cents,
    );
    if let Some(curve) = &variant.warp {
        key.push_str(&format!("|{:?}", curve.points()));
    }
    // FNV-1a, über Läufe und Versionen stabil.
    let hash = key.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    });
    let stem: String = source
        .file_stem()
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned())
        .chars()
        .take(STEM_CHARS)
        .collect();
    let mut name = if stem.is_empty() {
        "audio".to_owned()
    } else {
        stem
    };
    if variant.reversed {
        name.push_str("-rueckwaerts");
    }
    if variant.cents != 0 {
        name.push_str(&format!("-{:+}ct", variant.cents));
    }
    if variant.warp.is_some() {
        name.push_str("-warp");
    }
    Ok(dir.join(format!("{name}-{hash:016x}.wav")))
}

/// Die Fassungen, die gerade gerechnet werden.
static BUSY: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static DONE: Condvar = Condvar::new();

fn busy() -> MutexGuard<'static, Vec<PathBuf>> {
    BUSY.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Solange er lebt, rechnet niemand sonst diese Fassung.
struct Turn(PathBuf);

impl Turn {
    fn take(path: &Path) -> Self {
        let mut list = busy();
        while list.iter().any(|p| p == path) {
            list = DONE.wait(list).unwrap_or_else(PoisonError::into_inner);
        }
        list.push(path.to_path_buf());
        Self(path.to_path_buf())
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        busy().retain(|p| p != &self.0);
        DONE.notify_all();
    }
}

/// Die Fassung `variant` von `source` in `dir`, gerechnet, falls es sie noch nicht gibt. Zwei
/// Aufrufer derselben Fassung rechnen sie einmal.
///
/// # Errors
///
/// Wenn die Quelle nicht lesbar ist oder sich nicht schreiben lässt.
pub fn ensure(dir: &Path, source: &Path, variant: Variant, rate: u32) -> Result<PathBuf, String> {
    // Die Quelle ist oft selbst eine gerechnete Datei, kein Aufräumen darf sie wegnehmen.
    let _held = stretch_refs::hold([source.to_path_buf()]);
    let path = path_in(dir, source, variant.clone(), rate)?;
    remember(&path);
    let _turn = Turn::take(&path);
    if path.is_file() {
        return Ok(path);
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    // Erst daneben schreiben: eine Datei unter dem richtigen Namen ist immer vollständig.
    let part = path.with_extension(format!("{}.part", std::process::id()));
    let written = write(source, &variant, rate, &part)
        .and_then(|()| std::fs::rename(&part, &path).map_err(|e| e.to_string()));
    if let Err(e) = written {
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    cache().record_in(dir, &path);
    Ok(path)
}

/// Rechnet die Fassung und schreibt sie nach `to`. Erst umdrehen, dann verschieben oder, mit
/// Warp Markern, beides in einem Gang dehnen.
fn write(source: &Path, variant: &Variant, rate: u32, to: &Path) -> Result<(), String> {
    let mono = stretch_file::wav_format(source).is_some_and(|(_, channels)| channels == 1);
    let audio = rustdaw_io::load_audio(source, rate).map_err(|e| e.to_string())?;
    let (mut left, mut right) = (audio.left, audio.right);
    if variant.reversed {
        left.reverse();
        right.reverse();
    }
    if variant.cents != 0 || variant.warp.is_some() {
        let quality = match variant.quality {
            WarpQuality::Beats => Quality::Beats,
            WarpQuality::Tonal => Quality::Tonal,
        };
        let anchors: Option<Vec<Anchor>> = variant.warp.as_ref().map(|curve| {
            let frames = f64::from(rate) * 1e-6;
            curve
                .points()
                .iter()
                .map(|&(out, input)| Anchor {
                    // `as` sättigt.
                    out: (out as f64 * frames).round() as usize,
                    input: input as f64 * frames,
                })
                .collect()
        });
        let shift = |input: &[f32], channels| match &anchors {
            Some(anchors) => warpstretch::warp(
                input,
                channels,
                rate as f32,
                anchors,
                variant.cents,
                quality,
            ),
            None => pitchshift::shift(input, channels, rate as f32, variant.cents, 1.0, quality),
        };
        if mono {
            left = shift(&left, 1);
        } else {
            let both: Vec<f32> = left
                .iter()
                .zip(&right)
                .flat_map(|(&l, &r)| [l, r])
                .collect();
            let out = shift(&both, 2);
            left = out.iter().step_by(2).copied().collect();
            right = out.iter().skip(1).step_by(2).copied().collect();
        }
    }
    if mono {
        stretch_file::write_mono(to, &left, rate)
    } else {
        let buffer = rustdaw_io::AudioBuffer {
            sample_rate: rate,
            left,
            right,
        };
        rustdaw_io::write_wav(to, &buffer, rustdaw_io::WavFormat::Float32)
            .map_err(|e| e.to_string())
    }
}

/// Buch über die selbst geschriebenen Fassungen, dieselben Regeln wie für gedehnte Dateien.
fn cache() -> &'static StretchCache {
    static CACHE: OnceLock<StretchCache> = OnceLock::new();
    CACHE.get_or_init(|| StretchCache::new(PathBuf::new()))
}

/// Zuletzt benutzte Fassungen, die jüngste am Ende.
static RECENT: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

fn recent() -> MutexGuard<'static, Vec<PathBuf>> {
    RECENT.lock().unwrap_or_else(PoisonError::into_inner)
}

fn remember(path: &Path) {
    let mut list = recent();
    list.retain(|p| p != path);
    list.push(path.to_path_buf());
    let old = list.len().saturating_sub(KEEP);
    list.drain(..old);
}

/// Löscht selbst geschriebene Fassungen, die weder in `needed` stehen noch zuletzt benutzt
/// wurden (Regeln wie [`StretchCache::release_unused`]).
pub fn tidy(needed: impl IntoIterator<Item = PathBuf>) -> usize {
    let mut keep: HashSet<PathBuf> = needed.into_iter().collect();
    keep.extend(recent().iter().cloned());
    cache().release_unused(&keep)
}

/// Vergisst alle Fassungen, ohne eine zu löschen (Wechsel des Projekts).
pub fn forget_all() {
    cache().forget_all();
    recent().clear();
}

#[cfg(test)]
mod tests;
