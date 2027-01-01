//! Normalisieren, ohne gpui: der Clip Gain, der die Spitze des hörbaren Ausschnitts auf
//! [`TARGET_DBFS`] bringt.
//!
//! # Regeln
//!
//! * Die Spitze ist der größte Betrag der Samples, die der Clip aus seiner Datei spielt, ohne
//!   Blenden, Spurpegel und Effekte. Die app liest sie ([`AudioProbe::peak`]).
//! * Der Gain bleibt in den Grenzen des Clip Gains. Stille Clips bleiben, wie sie sind.
//! * Wird gemessen, während der Nutzer weiterarbeitet: ein Clip, der inzwischen fehlt oder
//!   einen anderen Ausschnitt, eine andere Datei oder einen anderen Gain hat, bleibt.
//! * Alle Clips ändern sich in einem Undo Schritt.
//!
//! [`AudioProbe::peak`]: crate::song::import::AudioProbe::peak

use crate::i18n::{SongKey, SongMsg};
use std::path::PathBuf;

use rustdaw_model::{Clip, ClipContent, ClipId, Project, Tick};

use super::edit::placement_of;
use super::gain::{GAIN_MAX_DB, GAIN_MIN_DB, GainEdit, gain_edits};
use crate::song::import::{AssetInfo, AssetTable, ProbeError};
use crate::song::pitch::{FileLength, Variant};
use crate::song::warp_curve::source_of;

/// Ziel der Spitze in dBFS.
pub const TARGET_DBFS: f32 = -1.0;
/// Bis hierhin gilt ein Ausschnitt als still (-100 dBFS).
const SILENT_PEAK: f32 = 1e-5;

/// Der neue Clip Gain.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Normalized {
    /// Wert in dB.
    pub db: f32,
    /// Ob die Grenze des Clip Gains das Ziel verhindert.
    pub limited: bool,
}

/// Der Gain für die Spitze `peak` (linear), `None` bei Stille oder unbrauchbarem Wert.
pub fn normalize_gain(peak: f32) -> Option<Normalized> {
    if !peak.is_finite() || peak <= SILENT_PEAK {
        return None;
    }
    let wanted = TARGET_DBFS - 20.0 * peak.log10();
    let db = wanted.clamp(GAIN_MIN_DB, GAIN_MAX_DB);
    Some(Normalized {
        db,
        limited: db != wanted,
    })
}

/// Was für einen Clip zu messen ist.
#[derive(Clone, Debug, PartialEq)]
pub struct Job {
    /// Der Clip.
    pub clip: ClipId,
    /// Seine Datei.
    pub path: PathBuf,
    /// Die Fassung, deren Spitze zählt, `None` für die Datei selbst. Der Ausschnitt gilt in ihr.
    pub variant: Option<Variant>,
    /// Beginn des Ausschnitts in Sekunden der Datei.
    pub from: f64,
    /// Ende des Ausschnitts in Sekunden der Datei, darf hinter ihrem Ende liegen.
    pub to: f64,
    gain_db: f32,
}

/// Der Ausschnitt der Datei, den `clip` spielt, gerechnet wie im Plan der Engine.
fn span(project: &Project, info: &AssetInfo, clip: &Clip) -> (f64, f64) {
    let map = &project.tempo_map;
    let from = if clip.offset == Tick::ZERO {
        0.0
    } else if info.nominal_ticks.0 > 0 && info.duration_seconds > 0.0 {
        clip.offset.0 as f64 / info.nominal_ticks.0 as f64 * info.duration_seconds
    } else {
        map.tick_to_seconds(clip.offset)
    };
    // Eine Schleife spielt nie mehr als einen Durchlauf ab `offset`, mit Phase auch den ganzen.
    let played = match clip.loop_len {
        Some(pass) if pass < clip.length || clip.loop_phase > Tick::ZERO => pass,
        _ => clip.length,
    };
    let end = clip.start.saturating_add(played);
    let length = map.tick_to_seconds(end) - map.tick_to_seconds(clip.start);
    (from, from + length)
}

fn job(project: &Project, assets: &AssetTable, id: ClipId) -> Option<Job> {
    let clip = placement_of(project, id)?.clip;
    let ClipContent::Audio { asset, gain_db, .. } = clip.content else {
        return None;
    };
    let info = assets.get(asset)?;
    let map = &project.tempo_map;
    let file = FileLength::new(info.nominal_ticks, info.duration_seconds, map);
    let variant = Variant::for_clip(&clip, file, map);
    let (mut from, mut to) = span(project, info, &clip);
    // Eine gewarpte Fassung hat ihre eigene Zeit.
    if let Some(curve) = variant.as_ref().and_then(|v| v.warp.as_ref()) {
        let offset = curve.offset_for(source_of(&clip, file, map, 0.0));
        let at = curve.duration_seconds() / curve.ticks().0 as f64 * offset.0 as f64;
        (from, to) = (at, at + (to - from));
    }
    Some(Job {
        clip: id,
        path: info.path.clone(),
        variant,
        from,
        to,
        gain_db,
    })
}

/// Die Aufträge für die Audio Clips unter `clips`, die eine Datei haben.
pub fn jobs(project: &Project, assets: &AssetTable, clips: &[ClipId]) -> Vec<Job> {
    clips
        .iter()
        .filter_map(|id| job(project, assets, *id))
        .collect()
}

/// Was aus den Messungen wird.
#[derive(Debug)]
pub struct Outcome {
    /// Die Änderung, `None` wenn sich nichts ändert.
    pub edit: Option<GainEdit>,
    /// Clips mit bestimmtem Pegel, auch wenn sie schon richtig standen.
    pub changed: usize,
    /// Stille Clips.
    pub silent: usize,
    /// Clips an der Grenze des Clip Gains.
    pub limited: usize,
    /// Clips, deren Datei nicht lesbar ist.
    pub failed: usize,
    /// Clips, die sich während der Messung geändert haben.
    pub skipped: usize,
}

impl Outcome {
    /// Der Text für die Statusleiste.
    pub fn message(&self) -> String {
        let mut text = match self.changed {
            0 => SongKey::NothingNormalized.t().to_owned(),
            1 => SongKey::ClipNormalized.t().to_owned(),
            n => SongMsg::ClipsNormalized { n: &n.to_string() }.text(),
        };
        let extras = [
            (self.limited, SongKey::AtGainLimit.t()),
            (self.silent, SongKey::Silent.t()),
            (self.failed, SongKey::Unreadable.t()),
            (self.skipped, SongKey::ChangedMeanwhile.t()),
        ];
        for (count, what) in extras {
            if count > 0 {
                text.push_str(&format!(", {count} {what}"));
            }
        }
        text
    }
}

/// Wertet die Messungen gegen den Stand `project` aus.
pub fn outcome(
    project: &Project,
    assets: &AssetTable,
    measured: Vec<(Job, Result<f32, ProbeError>)>,
) -> Outcome {
    let mut out = Outcome {
        edit: None,
        changed: 0,
        silent: 0,
        limited: 0,
        failed: 0,
        skipped: 0,
    };
    let mut targets = Vec::new();
    for (asked, result) in measured {
        if job(project, assets, asked.clip).as_ref() != Some(&asked) {
            out.skipped += 1;
            continue;
        }
        let Ok(peak) = result else {
            out.failed += 1;
            continue;
        };
        let Some(gain) = normalize_gain(peak) else {
            out.silent += 1;
            continue;
        };
        out.changed += 1;
        out.limited += usize::from(gain.limited);
        targets.push((asked.clip, gain.db));
    }
    out.edit = gain_edits(project, &targets);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::Edit;
    use crate::timeline::edit::delete_edit;
    use crate::timeline::gain::{GAIN_MAX_DB, GainEdit, clip_gain_db, gain_edit};
    use rustdaw_model::{AssetId, Fades, Rgb, Track, TrackId, TrackKind};

    fn audio(id: u32, start: u64, length: u64, offset: u64) -> Clip {
        Clip {
            comp_of: None,
            muted: false,
            loop_len: None,
            loop_phase: Tick::ZERO,
            lanes: Vec::new(),
            id: ClipId(id),
            start: Tick(start),
            length: Tick(length),
            offset: Tick(offset),
            name: String::new(),
            color: None,
            content: ClipContent::Audio {
                asset: AssetId(0),
                gain_db: 0.0,
                fades: Fades::NONE,
                warp: None,
                reversed: false,
                transpose_cents: 0,
                markers: Vec::new(),
            },
        }
    }

    fn project(clips: Vec<Clip>) -> Project {
        let mut p = Project::default();
        let mut t = Track::new(TrackId(1), "A", Rgb(1, 2, 3), TrackKind::Audio);
        t.clips = clips;
        p.tracks.push(t);
        p
    }

    fn assets(p: &Project, seconds: f64) -> AssetTable {
        let mut a = AssetTable::seeded_from(&Project::default());
        let nominal = crate::song::retime::nominal_ticks(&p.tempo_map, seconds);
        a.register(AssetInfo {
            path: "/m/a.wav".into(),
            duration_seconds: seconds,
            nominal_ticks: nominal,
            peaks: Vec::new(),
            detail: None,
        });
        a
    }

    fn db(p: &Project, id: u32) -> f32 {
        placement_of(p, ClipId(id))
            .and_then(|c| clip_gain_db(&c.clip))
            .expect("Gain")
    }

    #[test]
    fn the_gain_brings_the_peak_to_minus_one_dbfs_within_the_limits() {
        let g = normalize_gain(0.5).expect("Pegel");
        assert!((g.db - 5.0206).abs() < 1e-3, "{}", g.db);
        assert!(!g.limited);
        assert!((normalize_gain(1.0).expect("Pegel").db + 1.0).abs() < 1e-4);
        assert!((normalize_gain(2.0).expect("Pegel").db + 7.0206).abs() < 1e-3);
        let quiet = normalize_gain(0.01).expect("leise");
        assert_eq!(quiet.db, GAIN_MAX_DB);
        assert!(quiet.limited);
        for silent in [0.0, 1e-7, f32::NAN, -1.0, f32::INFINITY] {
            assert!(normalize_gain(silent).is_none(), "{silent}");
        }
    }

    #[test]
    fn the_span_is_the_audible_excerpt_of_the_file() {
        // 120 BPM: ein Viertel (960 Ticks) sind 0,5 s.
        let p = project(vec![audio(1, 960, 1920, 960)]);
        let table = assets(&p, 10.0);
        let jobs = jobs(&p, &table, &[ClipId(1), ClipId(9)]);
        assert_eq!(jobs.len(), 1);
        assert!((jobs[0].from - 0.5).abs() < 1e-3, "{}", jobs[0].from);
        assert!((jobs[0].to - 1.5).abs() < 1e-3, "{}", jobs[0].to);
    }

    #[test]
    fn all_clips_change_in_one_step_and_silent_ones_stay() {
        let mut p = project(vec![
            audio(1, 0, 960, 0),
            audio(2, 960, 960, 0),
            audio(3, 1920, 960, 0),
        ]);
        let table = assets(&p, 10.0);
        let jobs = jobs(&p, &table, &[ClipId(1), ClipId(2), ClipId(3)]);
        let measured = vec![
            (jobs[0].clone(), Ok(0.5)),
            (jobs[1].clone(), Ok(0.0)),
            (jobs[2].clone(), Ok(0.25)),
        ];
        let result = outcome(&p, &table, measured);
        assert_eq!((result.changed, result.silent), (2, 1));
        let start = p.clone();
        let Some(GainEdit::Group(edit)) = result.edit else {
            panic!("ein Gruppen Edit");
        };
        edit.apply_project(&mut p);
        assert!((db(&p, 1) - 5.0206).abs() < 1e-3);
        assert_eq!(db(&p, 2), 0.0);
        assert!((db(&p, 3) - 11.0412).abs() < 1e-3);
        edit.revert_project(&mut p);
        assert_eq!(p, start);
    }

    #[test]
    fn deleted_or_changed_clips_are_left_alone() {
        let mut p = project(vec![
            audio(1, 0, 960, 0),
            audio(2, 960, 960, 0),
            audio(3, 1920, 960, 0),
        ]);
        let table = assets(&p, 10.0);
        let jobs = jobs(&p, &table, &[ClipId(1), ClipId(2), ClipId(3)]);
        delete_edit(&p, ClipId(1))
            .expect("weg")
            .apply_project(&mut p);
        gain_edit(&p, ClipId(2), -3.0)
            .expect("Gain")
            .apply_project(&mut p);
        p.tracks[0].clips[1].length = Tick(480);
        let measured = jobs.iter().map(|j| (j.clone(), Ok(0.5))).collect();
        let result = outcome(&p, &table, measured);
        assert_eq!(result.changed, 0);
        assert_eq!(result.skipped, 3);
        assert!(result.edit.is_none());
    }

    #[test]
    fn the_message_names_silent_limited_and_unreadable_clips() {
        let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
        let message = |changed, silent, limited, failed| {
            Outcome {
                edit: None,
                changed,
                silent,
                limited,
                failed,
                skipped: 0,
            }
            .message()
        };
        assert_eq!(message(1, 0, 0, 0), "Clip auf -1 dBFS normalisiert");
        assert_eq!(
            message(3, 1, 1, 1),
            "3 Clips auf -1 dBFS normalisiert, 1 an der Grenze +12 dB, 1 still (unverändert), \
             1 nicht lesbar"
        );
        assert_eq!(
            message(0, 1, 0, 0),
            "Nichts normalisiert, 1 still (unverändert)"
        );
    }
}
