//! Deutsch: Texte mit Werten der Effekte.

use crate::i18n::{FxMsg as M, plural};

pub(crate) fn msg(msg: M) -> String {
    match msg {
        M::ChainUnknownPlugin { name } => {
            format!("Eine Kette kann nur eingebaute Effekte, nicht {name}")
        }
        M::ChainNeedsSlots { need, free } => {
            format!("Die Kette braucht {need} Plätze, frei sind {free}")
        }
        M::ChainNoEffect { name } => format!("Den Effekt {name} gibt es nicht"),
        M::ChainReplaces { list } => format!("Ersetzt {list}."),
        M::ChainRemovesPlugin { name } => format!("Entfernt das Plugin {name}."),
        M::ChainRemovesPlugins { list } => format!("Entfernt die Plugins {list}."),
        M::ChainAutomationsGone { count } => format!("{count} Automationen entfallen."),
        M::ChainLoad { name, track } => format!("Kette \u{201e}{name}\u{201c} in {track} laden"),
        M::PresetLoad { name } => format!("Preset \u{201e}{name}\u{201c} laden"),
        M::DropUnknown { name } => format!("{name} ist unbekannt und bleibt, wo es ist"),
        M::DropNoRoom { owner } => format!("{owner}: kein Platz frei"),
        M::DropInstrument { name } => {
            format!("{name} ist ein Instrument und geht nur auf eine MIDI Spur")
        }
        M::KnobChange { name, knob } => format!("{name}: {knob} ändern"),
        M::AsInstrument { name } => format!("{name} als Instrument"),
        M::SampleLoad { file } => format!("\u{201e}{file}\u{201c} in den Sampler laden"),
        M::ResetInstrument { name } => format!("{name} zurücksetzen"),
        M::LoudTarget { value } => format!("Ziel {value} LUFS"),
        M::LoudToTarget { value } => format!("{value} dB bis zum Ziel"),
        M::LoudOverTarget { value } => format!("{value} dB über dem Ziel"),
        M::LoudLimit { value } => format!("Grenze {value} dBTP"),
        M::LoudOverLimit { value } => format!("{value} dB über der Grenze"),
        M::LoudHeadroom { value } => format!("{value} dB Platz bis zur Grenze"),
        M::LoudBar { position } => format!("Takt {position}"),
        M::PeakAt { value, place } => format!("{value} dBTP bei {place}"),
        M::InsertPut { plugin, track } => format!("{plugin} in {track} einsetzen"),
        M::InsertRemove { plugin, track } => format!("{plugin} aus {track} entfernen"),
        M::InsertWire { plugin, track } => format!("{plugin} in {track} verkabeln"),
        M::InsertUnbypass { plugin, track } => format!("{plugin} in {track} nicht mehr umgehen"),
        M::InsertBypass { plugin, track } => format!("{plugin} in {track} umgehen"),
        M::InsertOnly { track } => format!("Insert in {track}"),
        M::InsertMove { plugin, track } => format!("{plugin} in {track} verschieben"),
        M::SplitAt { value } => format!("Trennung {value}"),
        M::BandThreshold { band, value } => format!("{band}  Schwelle {value}"),
        M::BandOpen { band } => format!("{band}  Bereich offen"),
        M::BandRange { band, value } => format!("{band}  Bereich {value}"),
        M::Outputs { wired, total } => format!("Ausgänge: {wired} von {total}"),
        M::Output { number, target } => format!("Ausgang {number}: {target}"),
        M::PluginFailed { why } => format!("Startet nicht: {why}"),
        M::Latency { samples } => format!(", Latenz {samples} Samples"),
        M::Misses { count } => format!(", {count} Aussetzer"),
        M::MoreParams { count } => format!("{count} weitere Parameter im Fenster des Plugins"),
        M::TuneFollows { track } => format!("Tune folgt \u{201e}{track}\u{201c}"),
        M::TuneTakeKey { key } => format!("Tonart {key} in Tune übernehmen"),
        M::FromProject { key } => format!("Aus Projekt: {key}"),
        M::OwnUnreadable { error } => format!("Eigene nicht lesbar: {error}"),
        M::FilesSkipped { count } => {
            let noun = plural(count, "Datei", "Dateien");
            format!("{count} {noun} übersprungen:")
        }
        M::AskOverwrite { name } => format!("\u{201e}{name}\u{201c} überschreiben?"),
        M::AskDelete { name } => format!("\u{201e}{name}\u{201c} löschen?"),
        M::EditedInAdvanced { list } => format!("Wirkt in Erweitert: {list}"),
        M::VoiceValues { semitones, formant } => format!("{semitones}, Formant {formant} HT"),
        M::BandUpTo { value } => format!("bis {value}"),
        M::BandFrom { value } => format!("ab {value}"),
        M::ListLast { list, last } => format!("{list} und {last}"),
    }
}
