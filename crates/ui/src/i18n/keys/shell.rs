//! Schlüssel: Rahmen: Titelleiste, Menüs, Transportleiste, Meldungen der Shell (ADR 0102).

use super::*;

keys! {
    /// Feste Texte: Rahmen: Titelleiste, Menüs, Transportleiste, Meldungen der Shell.
    ShellKey => shell, &'static str;
        MenuFile,
        MenuEdit,
        MenuView,
        MenuTrack,
        MenuTools,
        MenuSettings,
        OpenRecent,
        ClearRecent,
        PlayWaiting,
        Pause,
        RecordTip,
        PunchTip,
        Bpm,
        AutoBpm,
        AutoBpmNote,
        BpmForget,
        RememberedDetect,
        RememberedSkip,
        Grid,
        Snap,
        SnapOnNote,
        SnapOffNote,
        GridFree,
        SnapOff,
        SnapBar,
        SnapBeat,
        ClickVolume,
        ClickAccent,
        CountInHint,
        CountInQuestion,
        CountInPlay,
        CountInOff,
        CountInBeats,
        CountInOneBar,
        CountInTwoBars,
        MeterClipped,
        MeterSilent,
        MeterLevel,
        StatusNoAudioClip,
        StatusTempoChanged,
        StatusNoChords,
        StatusEstimatingTempo,
        StatusFilesToTempo,
        StatusLoopsFit,
        StatusDetectingBar,
        StatusPunchOn,
        StatusPunchOff,
        StatusPianoRollInBeat,
        StatusPadPlaying,
        StatusStillSaving,
        StatusNothingArmed,
        StatusRecordMasterOn,
        StatusRecordMasterOff,
        StatusLoggerOff,
        StatusSavingLog,
        StatusTakeOtherProject,
        StatusTakeNotPlaying,
        Inspector,
        GroupPianoRoll,
        GroupTimeline,
        GroupTrackList,
        GroupBeat,
        GroupBrowser,
        GroupHistory,
        GroupInserts,
        GroupMixer,
        GroupFullMixer,
        GroupMouse,
        GroupEffectWindow,
}

/// Texte mit Werten im Rahmen.
#[derive(Clone, Copy, Debug)]
#[allow(missing_docs)]
pub enum ShellMsg<'a> {
    DetectingTempo { name: &'a str },
    MovedClipsStay { count: usize },
    OwnTempoStays { found: &'a str, own: &'a str },
    StemsStretch { count: usize, bpm: &'a str },
    LogSaved { name: &'a str },
    TimeSignature { signature: &'a str },
    RecordFailed { why: &'a str },
    TempoDetected { bpm: &'a str, name: &'a str },
    NoTempo { names: &'a str },
    MissingRecent { name: &'a str },
}

impl ShellMsg<'_> {
    /// Der Text in `lang`.
    pub fn text_in(self, lang: Lang) -> String {
        match lang {
            Lang::En => en::shell::msg(self),
            Lang::De => de::shell::msg(self),
        }
    }

    /// Der Text in der gewählten Sprache.
    pub fn text(self) -> String {
        self.text_in(current())
    }
}
