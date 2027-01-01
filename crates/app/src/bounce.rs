//! Einen Bereich einer Spur in eine neue Datei rendern (ADR 0085): für "Clips verbinden" und
//! "In neue Spur rendern".
//!
//! Gerechnet wird wie beim Einfrieren ([`crate::freeze`]): vom Songanfang an, damit Effekte und
//! Modulationen stehen wie beim Abspielen, nach den Inserts, vor Fader und Pan, Latenz
//! ausgeglichen. Vorn abgeschnitten wird genau am Sample, an dem `from` liegt. Der Ausklang
//! endet nach der Stille des Exports ([`crate::export::render`]). Der Aufrufer gibt ein Projekt,
//! dessen Spur nur die Clips trägt, die hinein sollen.

use crate::i18n::CoreMsg;
use rustdaw_io::AudioBuffer;
use rustdaw_model::{AssetId, Project, Tick, TrackId};

use crate::clip_loader::Source;
use crate::export::render::SILENCE_SECONDS;
use crate::freeze::{InsertSetting, render_track_with};
use crate::plan_build::{AssetTiming, tempo_table};
use crate::plugin_rack::PluginRack;

/// Meldung eines abgebrochenen Renders.
pub fn cancelled_message() -> String {
    CoreMsg::Cancelled.text()
}

/// Rendert die Spur `track` ab `from`. Ohne `tail` endet die Datei mit dem letzten Clip, mit ihm
/// läuft sie bis zum Ende des Ausklangs. `progress` liefert `false`, um abzubrechen.
#[allow(clippy::too_many_arguments)]
pub fn render_span(
    project: &Project,
    track: TrackId,
    sample_rate: u32,
    assets: &[AssetTiming],
    effects: (&[InsertSetting], Option<&PluginRack>),
    audio: impl FnMut(AssetId) -> Option<Source>,
    (from, tail): (Tick, bool),
    progress: &dyn Fn(f32) -> bool,
) -> Result<AudioBuffer, String> {
    // Die Unterspuren einer Hauptspur gehen mit in die Datei.
    let family = project
        .track(track)
        .into_iter()
        .chain(project.layers(track));
    let end = family
        .flat_map(|t| &t.clips)
        .map(|c| c.end())
        .max()
        .ok_or_else(|| CoreMsg::NothingToRender.text())?;
    let tempo = tempo_table(sample_rate, project);
    let sample = |tick: Tick| usize::try_from(tempo.tick_to_sample(tick.0)).ok();
    let (Some(start), Some(end)) = (sample(from), sample(end)) else {
        return Err(CoreMsg::RangeTooLong.text());
    };
    if end <= start {
        return Err(CoreMsg::RangeEmpty.text());
    }
    let mut buffer = render_track_with(
        project,
        track,
        sample_rate,
        assets,
        effects,
        audio,
        SILENCE_SECONDS,
        progress,
    )?;
    for side in [&mut buffer.left, &mut buffer.right] {
        side.drain(..start.min(side.len()));
        if !tail {
            side.resize(end - start, 0.0);
        }
    }
    Ok(buffer)
}

#[cfg(test)]
#[path = "bounce_tests.rs"]
mod tests;
