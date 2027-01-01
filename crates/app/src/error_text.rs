//! Die Fehlerarten der unteren Schichten als Text in der gewählten Sprache (ADR 0102).
//!
//! Die unteren Crates schreiben ihr `Display` auf Englisch für Logs. Was der Nutzer liest,
//! entsteht hier aus der Art des Fehlers. Angaben des Betriebssystems und Details aus den
//! Plugin Prozessen bleiben, wie sie sind, feste Gründe aus [`reason`] werden übersetzt.

use rustdaw_io::{LoadError, MidiError, WriteError};
use rustdaw_model::{ProjectError, Repair};
use rustdaw_plugins::client::HostError;
use rustdaw_plugins::reason;

use crate::i18n::CoreMsg;

/// Warum eine Audiodatei nicht gelesen werden konnte.
pub fn load(error: &LoadError) -> String {
    use LoadError as E;
    match error {
        E::Io(e) => CoreMsg::IoNotReadable {
            why: &e.to_string(),
        }
        .text(),
        E::Unsupported => CoreMsg::IoUnsupported.text(),
        E::Decode(e) => CoreMsg::IoDecode { why: &detail(e) }.text(),
        E::InvalidRate => CoreMsg::IoRate {
            min: &rustdaw_io::MIN_SAMPLE_RATE.to_string(),
            max: &rustdaw_io::MAX_SAMPLE_RATE.to_string(),
        }
        .text(),
        E::Resample(e) => CoreMsg::IoResample {
            why: &e.to_string(),
        }
        .text(),
        E::TooLong { max_frames } => CoreMsg::IoTooLong {
            frames: &max_frames.to_string(),
        }
        .text(),
        E::OutOfMemory => CoreMsg::IoOutOfMemory.text(),
    }
}

/// Der eine feste Grund, den `io` selbst als Text meldet.
fn detail(decode: &str) -> String {
    match decode {
        "no audio" => CoreMsg::NoAudio.text(),
        other => other.to_owned(),
    }
}

/// Warum eine Audiodatei nicht geschrieben werden konnte.
pub fn write(error: &WriteError) -> String {
    use WriteError as E;
    match error {
        E::Io(e) => CoreMsg::NotWritableFile {
            why: &e.to_string(),
        }
        .text(),
        E::Encode(e) => CoreMsg::EncodingFailed {
            why: &e.to_string(),
        }
        .text(),
        E::LengthMismatch => CoreMsg::ChannelLengths.text(),
        E::InvalidRate => CoreMsg::InvalidRate.text(),
    }
}

/// Warum eine MIDI Datei nicht gelesen oder geschrieben werden konnte.
pub fn midi(error: &MidiError) -> String {
    use MidiError as E;
    use rustdaw_io::broken;
    let text = |msg: CoreMsg<'_>| msg.text();
    match error {
        E::Io(e) => e.to_string(),
        E::NotMidi => text(CoreMsg::MidiNot),
        E::Truncated => text(CoreMsg::MidiTruncated),
        E::Broken(what) => {
            let what = match *what {
                broken::ZERO_TICKS => text(CoreMsg::MidiZeroTicks),
                broken::LONG_NUMBER => text(CoreMsg::MidiLongNumber),
                broken::STATUS_BYTE => text(CoreMsg::MidiStatusByte),
                broken::NO_STATUS => text(CoreMsg::MidiNoStatus),
                other => other.to_owned(),
            };
            text(CoreMsg::MidiBroken { what: &what })
        }
        E::Format(2) => text(CoreMsg::MidiFormat2),
        E::Format(n) => text(CoreMsg::MidiFormatUnknown {
            format: &n.to_string(),
        }),
        E::Smpte => text(CoreMsg::MidiSmpte),
        E::TooLarge => text(CoreMsg::MidiTooLarge {
            megabytes: &(rustdaw_io::MAX_MIDI_BYTES / (1024 * 1024)).to_string(),
        }),
        E::TooManyNotes => text(CoreMsg::MidiTooManyNotes {
            max: &rustdaw_io::MAX_MIDI_NOTES.to_string(),
        }),
        E::TooManyTracks => text(CoreMsg::MidiTooManyTracks {
            max: &rustdaw_io::MAX_MIDI_TRACKS.to_string(),
        }),
        E::TooManyChanges => text(CoreMsg::MidiTooManyChanges {
            max: &rustdaw_io::MAX_MIDI_CHANGES.to_string(),
        }),
        E::TooLong => text(CoreMsg::MidiTooLong {
            max: &rustdaw_io::MAX_MIDI_QUARTERS.to_string(),
        }),
        E::Resolution(n) => text(CoreMsg::MidiResolution {
            ticks: &n.to_string(),
        }),
    }
}

/// Warum ein Projekt nicht geladen oder gespeichert werden kann.
pub fn project(error: &ProjectError) -> String {
    use ProjectError as E;
    let id = |n: u32, make: fn(&str) -> CoreMsg<'_>| make(&n.to_string()).text();
    match error {
        E::DuplicateTrack(i) => id(i.0, |id| CoreMsg::DuplicateTrack { id }),
        E::DuplicateClip(i) => id(i.0, |id| CoreMsg::DuplicateClip { id }),
        E::DuplicateSection(i) => id(i.0, |id| CoreMsg::DuplicateSection { id }),
        E::DuplicateLane(i) => id(i.0, |id| CoreMsg::DuplicateLane { id }),
        E::DuplicateAsset(i) => id(i.0, |id| CoreMsg::DuplicateAsset { id }),
        E::DuplicateMarker(i) => id(i.0, |id| CoreMsg::DuplicateMarker { id }),
        E::DuplicateChord(i) => id(i.0, |id| CoreMsg::DuplicateChord { id }),
        E::DuplicatePad(i) => id(i.0, |id| CoreMsg::DuplicatePad { id }),
        E::DuplicateTake(i) => id(i.0, |id| CoreMsg::DuplicateTake { id }),
        E::DuplicateTakeGroup(i) => id(i.0, |id| CoreMsg::DuplicateTakeGroup { id }),
        E::RoutingCycle(i) => id(i.0, |id| CoreMsg::RoutingCycle { id }),
        E::IdTooLarge(i) => id(*i, |id| CoreMsg::IdTooLarge { id }),
        E::NotFinite(what) => CoreMsg::NotFinite { what }.text(),
        E::OutOfRange(what) => CoreMsg::OutOfRange { what }.text(),
    }
}

/// Was beim Lesen eines Projekts aufgeräumt wurde.
pub fn repair(repair: &Repair) -> String {
    use Repair as R;
    let id = |n: u32, make: fn(&str) -> CoreMsg<'_>| make(&n.to_string()).text();
    match repair {
        R::Output(t) => id(t.0, |track| CoreMsg::RepairOutput { track }),
        R::Parent(t) => id(t.0, |track| CoreMsg::RepairParent { track }),
        R::Send { track, slot } => CoreMsg::RepairSend {
            slot: &slot.to_string(),
            track: &track.0.to_string(),
        }
        .text(),
        R::Lane(i) => id(i.0, |id| CoreMsg::RepairLane { id }),
        R::Note(i) => id(i.0, |id| CoreMsg::RepairNote { id }),
        R::Chord(i) => id(i.0, |id| CoreMsg::RepairChord { id }),
        R::Chords => CoreMsg::RepairChords.text(),
        R::Keys => CoreMsg::RepairKeys.text(),
        R::ChordName(at) => CoreMsg::RepairChordName {
            tick: &at.0.to_string(),
        }
        .text(),
        R::Pad(i) => id(i.0, |id| CoreMsg::RepairPad { id }),
        R::ActivePad => CoreMsg::RepairActivePad.text(),
        R::Warp(i) => id(i.0, |id| CoreMsg::RepairWarp { id }),
        R::ClipLoop(i) => id(i.0, |id| CoreMsg::RepairClipLoop { id }),
        R::Transpose(i) => id(i.0, |id| CoreMsg::RepairTranspose { id }),
        R::WarpMarkers(i) => id(i.0, |id| CoreMsg::RepairWarpMarkers { id }),
        R::ClipLane(i) => id(i.0, |id| CoreMsg::RepairClipLane { id }),
        R::Comp(i) => id(i.0, |id| CoreMsg::RepairComp { id }),
        R::CompOf(i) => id(i.0, |id| CoreMsg::RepairCompOf { id }),
        R::Marker(i) => id(i.0, |id| CoreMsg::RepairMarker { id }),
        R::Frozen(t) => id(t.0, |track| CoreMsg::RepairFrozen { track }),
        R::Instrument(t) => id(t.0, |track| CoreMsg::RepairInstrument { track }),
        R::LoopRange => CoreMsg::RepairLoopRange.text(),
        R::InsertValues { .. } => CoreMsg::RepairInsertValues.text(),
    }
}

/// Warum ein fremdes Plugin nicht startet oder nicht antwortet.
pub fn host(error: &HostError) -> String {
    use HostError as E;
    match error {
        E::Invalid(e) => CoreMsg::HostInvalid {
            why: &plugin_detail(e),
        }
        .text(),
        E::Spawn(e) => CoreMsg::HostSpawn {
            why: &plugin_detail(e),
        }
        .text(),
        E::Unsupported(e) => CoreMsg::HostUnsupported {
            why: &plugin_detail(e),
        }
        .text(),
        E::Failed(e) => CoreMsg::HostFailed {
            why: &plugin_detail(e),
        }
        .text(),
        E::Exited => CoreMsg::HostExited.text(),
        E::Timeout => CoreMsg::HostTimeout.text(),
        E::Protocol(e) => CoreMsg::HostProtocol {
            why: &plugin_detail(e),
        }
        .text(),
    }
}

/// Ein Text, den ein Plugin Prozess gemeldet hat: feste Gründe übersetzt, der Rest unverändert.
pub fn plugin_detail(text: &str) -> String {
    let msg = match text {
        reason::NO_STATE_SAVE => CoreMsg::PluginNoStateSave,
        reason::NO_STATE_LOAD => CoreMsg::PluginNoStateLoad,
        reason::NO_SUCH_PRESET => CoreMsg::PluginNoSuchPreset,
        reason::NO_PRESET_LOAD => CoreMsg::PluginNoPresetLoad,
        reason::NO_PRESETS => CoreMsg::PluginNoPresets,
        reason::PRESET_REJECTED => CoreMsg::PluginPresetRejected,
        reason::PRESET_FOREIGN => CoreMsg::PluginPresetForeign,
        reason::PRESET_DAMAGED => CoreMsg::PluginPresetDamaged,
        reason::UNNAMED_PRESET => CoreMsg::PluginUnnamedPreset,
        reason::NO_WINDOW => CoreMsg::PluginNoWindow,
        reason::NEEDS_X11 => CoreMsg::PluginNeedsX11,
        reason::WINDOW_REFUSED => CoreMsg::PluginWindowRefused,
        reason::DIALOG_OPEN => CoreMsg::PluginDialogOpen,
        reason::NO_AUDIO_OUTPUT => CoreMsg::PluginNoAudioOutput,
        reason::STATE_TOO_LARGE => CoreMsg::PluginStateTooLarge,
        reason::STATE_UNREADABLE => CoreMsg::PluginStateUnreadable,
        reason::STATE_DAMAGED => CoreMsg::PluginStateDamaged,
        reason::LV2_FEATURES => CoreMsg::PluginLv2Features,
        reason::LINUX_ONLY => CoreMsg::PluginLinuxOnly,
        reason::ON => CoreMsg::PluginOn,
        reason::OFF => CoreMsg::PluginOff,
        other => return other.to_owned(),
    };
    msg.text()
}

#[cfg(test)]
mod tests;
