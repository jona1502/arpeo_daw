//! Schlüssel: Fenster und Dialoge der Shell (ADR 0102).

use super::*;

keys! {
    /// Feste Texte: Fenster und Dialoge der Shell.
    WindowsKey => windows, &'static str;
        Export,
        What,
        Range,
        WholeSong,
        LoopRange,
        SampleRate,
        Format,
        Depth,
        Bitrate,
        Dither,
        EffectTails,
        Folder,
        Choose,
        Name,
        Tracks,
        All,
        None,
        Sound,
        WithEffects,
        WithoutEffects,
        DryNote,
        WetNote,
        Mp3Note,
        SameLengthNote,
        Aborting,
        NeedFolder,
        NeedName,
        NeedStems,
        ChooseTargetFolder,
        ExportBusyFile,
        ExportCancelled,
        NothingExported,
        AutoBpmQuestion,
        RememberAnswer,
        DoNotDetect,
        Detect,
        MissingFilesTitle,
        MissingNote,
        SeveralHits,
        InUse,
        DoesNotFit,
        UseAnyway,
        ChooseFile,
        Searching,
        StopSearch,
        SearchFolder,
        Apply,
        RelinkBusy,
        NoFilesMissing,
        Use,
        Browse,
        RelinkStep,
        TabHistory,
        TabMetering,
        TabChords,
        TabPianoRoll,
        AddFavorite,
        RemoveFavorite,
        OnePlaceAdded,
        Dropped,
        DropHint,
        Places,
        Effects,
        Filter,
        Unreadable,
        RestoreUnavailable,
        StoreUnavailable,
        Level,
        Pan,
        Mute,
        Solo,
        Rec,
        Monitor,
        Bypass,
        AddEffect,
        Color,
        Volume,
        Switches,
        Input,
        Output,
        Instrument,
        Inserts,
        Sends,
        AddSend,
        Freeze,
        Unfreeze,
        FreezeTrack,
        LayerNoFreeze,
        Paste,
        Unbypass,
        Open,
        Copy,
        Replace,
        PickTrackFirst,
        EffectDoesNotFit,
        ChooseSample,
        SamplerOnlyAudio,
        APlugin,
        NotAudio,
        Unsupported,
        EmptyFile,
        RootUnknown,
        FirstMinuteOnly,
        TakeNotArrived,
        TakeNotInProject,
        OpenFolder,
        TakeFinishing,
        StopRecordingFirst,
        TakeNotReady,
        KeepWaiting,
        SongMeasured,
        FileBusy,
        ImportMidi,
        LiveTake,
        TakeStep,
        PickMidiClip,
        BusyImport,
        BusyExport,
        BusyTake,
        ContinueAnyway,
        CloseAnyway,
        ExportRunning,
        ExportRunningDetail,
        CancelAndClose,
        KeepExporting,
        UnsavedLost,
        Save,
        Discard,
        NoFileDialog,
        OpenFailed,
        Repaired,
        RecoverQuestion,
        Recover,
        RecoverFailed,
        CannotSaveThere,
        Overwrite,
        SaveFailed,
        NoOpenWhileRecording,
        AlreadyOpen,
        FileNotFound,
        RemoveFromList,
        InputsUnknown,
        AsMono,
        LeaveAsIs,
        StretchTitle,
        NoPitchDetection,
        NoBarDetection,
        NoTempoDetection,
        NoTransientDetection,
        Play,
        Stop,
        Semitones,
        Cent,
        Reset,
        Pitch,
        PitchNote,
}

/// Texte mit Werten in Fenstern und Dialogen.
#[derive(Clone, Copy, Debug)]
#[allow(missing_docs)]
pub enum WindowsMsg<'a> {
    BpmOne {
        name: &'a str,
    },
    BpmMany {
        count: usize,
    },
    FileLine {
        name: &'a str,
    },
    FolderLine {
        name: &'a str,
    },
    TracksChosen {
        count: usize,
    },
    Exporting {
        percent: u32,
    },
    ExportFailed {
        error: &'a str,
    },
    StemsLowered {
        db: &'a str,
    },
    Exported {
        file: &'a str,
    },
    ExportedWithStems {
        file: &'a str,
        count: usize,
    },
    ExportedStems {
        count: usize,
        folder: &'a str,
    },
    Found {
        count: usize,
    },
    FoundNotAll {
        count: usize,
    },
    NotReadable {
        path: &'a str,
    },
    WasIn {
        folder: &'a str,
    },
    FoundAt {
        path: &'a str,
    },
    LengthDiffers {
        seconds: &'a str,
        known: &'a str,
    },
    TooShort {
        seconds: &'a str,
        needed: &'a str,
    },
    Clips {
        count: usize,
    },
    Takes {
        count: usize,
    },
    Samplers {
        count: usize,
    },
    Relinked {
        count: usize,
    },
    PlacesAdded {
        count: usize,
    },
    FavoriteAdded {
        name: &'a str,
    },
    FavoriteRemoved {
        name: &'a str,
    },
    PlaceMissing {
        name: &'a str,
    },
    MoreEntries {
        count: usize,
    },
    TrackSettingsTitle {
        name: &'a str,
    },
    Via {
        main: &'a str,
    },
    ChainsFor {
        name: &'a str,
    },
    ChainLoaded {
        name: &'a str,
    },
    Without {
        names: &'a str,
    },
    Removed {
        name: &'a str,
    },
    Copied {
        name: &'a str,
    },
    PluginNotStarting {
        effect: &'a str,
        why: &'a str,
    },
    PluginCrashed {
        effect: &'a str,
    },
    NoFilePicker {
        error: &'a str,
    },
    TrackPlaysAlready {
        name: &'a str,
    },
    UnreadableWhy {
        error: &'a str,
    },
    NotLoaded {
        file: &'a str,
        why: &'a str,
    },
    SampleLoaded {
        file: &'a str,
        root: &'a str,
        cut: &'a str,
    },
    RootNote {
        note: &'a str,
    },
    NoRoot {
        why: &'a str,
    },
    NotYetRead {
        paths: &'a str,
    },
    AlreadyExists {
        path: &'a str,
    },
    MidiExportFailed {
        error: &'a str,
    },
    ChangeStep {
        name: &'a str,
    },
    ResetStep {
        name: &'a str,
    },
    PresetSaved {
        name: &'a str,
        note: &'a str,
    },
    NotSaved {
        error: &'a str,
    },
    Deleted {
        name: &'a str,
    },
    NotDeleted {
        error: &'a str,
    },
    NameExists {
        name: &'a str,
    },
    AndMore {
        count: usize,
    },
    AutosaveFailed {
        error: &'a str,
    },
    ProjectSaved {
        name: &'a str,
    },
    SaveChanges {
        name: &'a str,
    },
    MidiMapNotSaved {
        error: &'a str,
    },
    InputOf {
        track: &'a str,
    },
    OriginalTempo {
        name: &'a str,
    },
    TempoRange {
        min: f32,
        max: f32,
    },
    OwnTempoKept {
        bpm: &'a str,
    },
    SystemDefault {
        hardware: &'a str,
    },
    DeviceUnavailable {
        name: &'a str,
    },
}

impl WindowsMsg<'_> {
    /// Der Text in `lang`.
    pub fn text_in(self, lang: Lang) -> String {
        match lang {
            Lang::En => en::windows::msg(self),
            Lang::De => de::windows::msg(self),
        }
    }

    /// Der Text in der gewählten Sprache.
    pub fn text(self) -> String {
        self.text_in(current())
    }
}
