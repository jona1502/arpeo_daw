//! English: Texte mit Werten der Effekte.

use crate::i18n::{FxMsg as M, plural};

pub(crate) fn msg(msg: M) -> String {
    match msg {
        M::ChainUnknownPlugin { name } => {
            format!("A chain can only hold built-in effects, not {name}")
        }
        M::ChainNeedsSlots { need, free } => {
            format!("The chain needs {need} slots, {free} are free")
        }
        M::ChainNoEffect { name } => format!("There is no effect {name}"),
        M::ChainReplaces { list } => format!("Replaces {list}."),
        M::ChainRemovesPlugin { name } => format!("Removes the plugin {name}."),
        M::ChainRemovesPlugins { list } => format!("Removes the plugins {list}."),
        M::ChainAutomationsGone { count } => format!("{count} automations are lost."),
        M::ChainLoad { name, track } => format!("Load chain \u{201c}{name}\u{201d} into {track}"),
        M::PresetLoad { name } => format!("Load preset \u{201c}{name}\u{201d}"),
        M::DropUnknown { name } => format!("{name} is unknown and stays where it is"),
        M::DropNoRoom { owner } => format!("{owner}: no free slot"),
        M::DropInstrument { name } => {
            format!("{name} is an instrument and only goes on a MIDI track")
        }
        M::KnobChange { name, knob } => format!("{name}: change {knob}"),
        M::AsInstrument { name } => format!("{name} as instrument"),
        M::SampleLoad { file } => format!("Load \u{201c}{file}\u{201d} into the Sampler"),
        M::ResetInstrument { name } => format!("Reset {name}"),
        M::LoudTarget { value } => format!("Target {value} LUFS"),
        M::LoudToTarget { value } => format!("{value} dB below target"),
        M::LoudOverTarget { value } => format!("{value} dB above target"),
        M::LoudLimit { value } => format!("Ceiling {value} dBTP"),
        M::LoudOverLimit { value } => format!("{value} dB over the ceiling"),
        M::LoudHeadroom { value } => format!("{value} dB below the ceiling"),
        M::LoudBar { position } => format!("Bar {position}"),
        M::PeakAt { value, place } => format!("{value} dBTP at {place}"),
        M::InsertPut { plugin, track } => format!("Insert {plugin} in {track}"),
        M::InsertRemove { plugin, track } => format!("Remove {plugin} from {track}"),
        M::InsertWire { plugin, track } => format!("Route {plugin} in {track}"),
        M::InsertUnbypass { plugin, track } => format!("Enable {plugin} in {track}"),
        M::InsertBypass { plugin, track } => format!("Bypass {plugin} in {track}"),
        M::InsertOnly { track } => format!("Insert in {track}"),
        M::InsertMove { plugin, track } => format!("Move {plugin} in {track}"),
        M::SplitAt { value } => format!("Split {value}"),
        M::BandThreshold { band, value } => format!("{band}  Threshold {value}"),
        M::BandOpen { band } => format!("{band}  Range open"),
        M::BandRange { band, value } => format!("{band}  Range {value}"),
        M::Outputs { wired, total } => format!("Outputs: {wired} of {total}"),
        M::Output { number, target } => format!("Output {number}: {target}"),
        M::PluginFailed { why } => format!("Does not start: {why}"),
        M::Latency { samples } => format!(", latency {samples} samples"),
        M::Misses { count } => format!(", {count} dropouts"),
        M::MoreParams { count } => format!("{count} more parameters in the plugin window"),
        M::TuneFollows { track } => format!("Tune follows \u{201c}{track}\u{201d}"),
        M::TuneTakeKey { key } => format!("Use key {key} in Tune"),
        M::FromProject { key } => format!("From project: {key}"),
        M::OwnUnreadable { error } => format!("Cannot read your own: {error}"),
        M::FilesSkipped { count } => {
            let noun = plural(count, "file", "files");
            format!("{count} {noun} skipped:")
        }
        M::AskOverwrite { name } => format!("Overwrite \u{201c}{name}\u{201d}?"),
        M::AskDelete { name } => format!("Delete \u{201c}{name}\u{201d}?"),
        M::EditedInAdvanced { list } => format!("Active in Advanced: {list}"),
        M::VoiceValues { semitones, formant } => format!("{semitones}, formant {formant} st"),
        M::BandUpTo { value } => format!("up to {value}"),
        M::BandFrom { value } => format!("from {value}"),
        M::ListLast { list, last } => format!("{list} and {last}"),
    }
}
