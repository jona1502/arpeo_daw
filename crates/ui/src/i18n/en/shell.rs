//! English: Rahmen: Titelleiste, Menüs, Transportleiste, Meldungen der Shell.

use crate::i18n::{ShellKey, ShellMsg, plural};

pub(crate) fn text(key: ShellKey) -> &'static str {
    use ShellKey as K;
    match key {
        K::MenuFile => "File",
        K::MenuEdit => "Edit",
        K::MenuView => "View",
        K::MenuTrack => "Track",
        K::MenuTools => "Tools",
        K::MenuSettings => "Settings",
        K::OpenRecent => "Open Recent",
        K::ClearRecent => "Clear list",
        K::PlayWaiting => "Loading…",
        K::Pause => "Pause",
        K::RecordTip => "Record, right click for count-in",
        K::PunchTip => "Only the loop range is recorded, click to switch off",
        K::Bpm => "BPM",
        K::AutoBpm => "Auto BPM",
        K::AutoBpmNote => "Detects the tempo on import. Your own always wins.",
        K::BpmForget => "Reset remembered answer",
        K::RememberedDetect => "Remembered: always detect",
        K::RememberedSkip => "Remembered: never detect",
        K::Grid => "Grid",
        K::Snap => "Snap",
        K::SnapOnNote => "Clips and notes snap to the grid.",
        K::SnapOffNote => "Free: no snapping.",
        K::GridFree => "free",
        K::SnapOff => "Off",
        K::SnapBar => "Bar",
        K::SnapBeat => "Beat",
        K::ClickVolume => "Volume",
        K::ClickAccent => "Accent on beat one",
        K::CountInHint => "Count-in: right click the record button",
        K::CountInQuestion => "Count in before recording?",
        K::CountInPlay => "Also on playback",
        K::CountInOff => "Off",
        K::CountInBeats => "3 2 1",
        K::CountInOneBar => "1 bar",
        K::CountInTwoBars => "2 bars",
        K::MeterClipped => "Input clipping, turn it down on the device (click to reset)",
        K::MeterSilent => "Input level: no signal",
        K::MeterLevel => "Input level",
        K::StatusNoAudioClip => "No audio clip with a file selected",
        K::StatusTempoChanged => "Tempo changed in the meantime, clips stay where they are",
        K::StatusNoChords => "No reliable chords to apply",
        K::StatusEstimatingTempo => "Estimating the clip's tempo…",
        K::StatusFilesToTempo => "Fitting new files to the tempo…",
        K::StatusLoopsFit => "Loops already match the project tempo",
        K::StatusDetectingBar => "Detecting the downbeat…",
        K::StatusPunchOn => {
            "Punch on: recording runs through, the clip only counts inside the loop range"
        }
        K::StatusPunchOff => "Punch off",
        K::StatusPianoRollInBeat => "The piano roll is open in the editor of the Beat page",
        K::StatusPadPlaying => "Recording is not possible while a scratch pad is playing",
        K::StatusStillSaving => "Still saving",
        K::StatusNothingArmed => "No track armed, nothing will be recorded",
        K::StatusRecordMasterOn => "Recording takes the master, clip on a new track \"Resample\"",
        K::StatusRecordMasterOff => "Recording takes the input again",
        K::StatusLoggerOff => "The audio logger is off, switch it on in Settings under Audio",
        K::StatusSavingLog => "Saving the last minutes …",
        K::StatusTakeOtherProject => {
            "Recording without a clip, another project is open. The file is kept"
        }
        K::StatusTakeNotPlaying => {
            "Recording without a clip: playback had not started yet, the file is kept"
        }
        K::Inspector => "Inspector",
        K::GroupPianoRoll => "Piano Roll",
        K::GroupTimeline => "Timeline",
        K::GroupTrackList => "Track list",
        K::GroupBeat => "Beat",
        K::GroupBrowser => "Browser",
        K::GroupHistory => "History",
        K::GroupInserts => "Insert effects",
        K::GroupMixer => "Mixer",
        K::GroupFullMixer => "Full screen mixer",
        K::GroupMouse => "Mouse",
        K::GroupEffectWindow => "Effect window",
    }
}

pub(crate) fn msg(msg: ShellMsg<'_>) -> String {
    match msg {
        ShellMsg::DetectingTempo { name } => format!("Detecting tempo: {name}"),
        ShellMsg::MovedClipsStay { count: 1 } => "One moved clip stays where it is".to_owned(),
        ShellMsg::MovedClipsStay { count } => format!("{count} moved clips stay where they are"),
        ShellMsg::OwnTempoStays { found, own } => format!("{found}, your tempo {own} BPM stays"),
        ShellMsg::StemsStretch { count, bpm } => {
            let stems = plural(count, "stem is", "stems are");
            format!("{count} {stems} stretched together to {bpm} BPM…")
        }
        ShellMsg::LogSaved { name } => format!("Recording saved: {name}"),
        ShellMsg::TimeSignature { signature } => format!("Time signature {signature}"),
        ShellMsg::RecordFailed { why } => format!("Recording failed: {why}"),
        ShellMsg::TempoDetected { bpm, name } => format!("Tempo detected: {bpm} BPM ({name})"),
        ShellMsg::NoTempo { names } => format!("No tempo detected: {names}"),
        ShellMsg::MissingRecent { name } => format!("{name} (missing)"),
    }
}
