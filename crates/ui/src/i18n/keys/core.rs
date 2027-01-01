//! Schlüssel: Texte der app und der unteren Schichten (ADR 0102).
//!
//! Die Datei hängt von nichts ab: die app bindet sie ohne `gui` samt `en/core.rs` direkt ein,
//! damit jeder englische Satz nur einmal dasteht.

/// Meldungen und Texte der app und der unteren Schichten.
#[derive(Clone, Copy, Debug)]
#[allow(missing_docs)]
pub enum CoreMsg<'a> {
    AudioConfNotKeyValue {
        line: &'a str,
    },
    AudioConfNeedsNumber {
        line: &'a str,
        key: &'a str,
    },
    AudioConfUnknownChannels {
        line: &'a str,
        value: &'a str,
    },
    AudioConfUnreadable {
        path: &'a str,
        why: &'a str,
    },
    PipeWireUnavailable {
        reason: &'a str,
    },
    SystemDefault,
    SystemDefaultNamed {
        name: &'a str,
    },
    InputNotFound {
        wanted: &'a str,
        chosen: &'a str,
    },
    OutputRestarted {
        device: &'a str,
    },
    ChoiceNotSaved {
        why: &'a str,
    },
    PreviousChangeRunning,
    AudioThreadUnreachable,
    OutputStuck {
        device: &'a str,
        why: &'a str,
    },
    BufferFallback {
        failed: &'a str,
        next: &'a str,
    },
    NoF32Format,
    RateUnsupported {
        rate: &'a str,
    },
    BufferUnsupported {
        buffer: &'a str,
        rate: &'a str,
        lo: &'a str,
        hi: &'a str,
    },
    NoMatchingConfig,
    NodeNotFound {
        node: &'a str,
    },
    NoOutputDevice,
    NoInputDevice,
    DevicesUnavailable {
        why: &'a str,
    },
    DeviceNotFound {
        name: &'a str,
    },
    DeviceNotAvailable,
    ConfigUnsupported,
    ConfigsUnavailable {
        why: &'a str,
    },
    StreamNotStarted {
        why: &'a str,
    },
    NoInputChannels,
    NoAttempts,
    DefaultDevice,
    OutputNotPossible {
        what: &'a str,
        why: &'a str,
    },
    PipeWireNoList,
    ToolNotFound {
        program: &'a str,
    },
    ToolNoAnswer {
        program: &'a str,
    },
    ToolNotStarted {
        program: &'a str,
        why: &'a str,
    },
    ToolOutputUnreadable {
        program: &'a str,
    },
    ToolExited {
        program: &'a str,
        status: &'a str,
    },
    ToolNotUtf8 {
        program: &'a str,
    },
    LatencyAfterRecording,
    NoRecordFolder,
    CaptureThreadFailed,
    MasterRecordingRunning,
    NoMasterTap,
    AudioLoggerOff,
    AudioLoggerEmpty,
    NoMasterRecording,
    WriterNotStarted {
        why: &'a str,
    },
    WriterCrashed,
    SamplesLost {
        dropped: &'a str,
    },
    InputStreamError,
    RecordingWarning {
        what: &'a str,
    },
    TrackName,
    ChannelMissing {
        track: &'a str,
        input: &'a str,
        other: &'a str,
    },
    DeviceLacksInput {
        input: &'a str,
    },
    TrackFileFailed {
        track: &'a str,
        why: &'a str,
    },
    TrackRecordFailed {
        track: &'a str,
        why: &'a str,
    },
    MonoInput {
        channel: &'a str,
    },
    StereoInput {
        left: &'a str,
        right: &'a str,
    },
    NoMidiSystem,
    MidiInputOff,
    MidiInputLost {
        name: &'a str,
    },
    MidiInputNotFound {
        name: &'a str,
    },
    MidiInputConnected {
        name: &'a str,
    },
    MidiInputNotOpened {
        name: &'a str,
        why: &'a str,
    },
    PortNotFound,
    NoInstrumentTrack,
    MidiChannelTrack {
        stem: &'a str,
        channel: &'a str,
    },
    ForeignControllerFile {
        name: &'a str,
    },
    TooManyOldFiles,
    ControllerNotRead {
        why: &'a str,
    },
    FileTooLarge,
    ControllerSkipped {
        count: &'a str,
    },
    FromNewerVersion,
    VersionMissing,
    ListMissing,
    ChainNoun,
    EffectPresetNoun,
    EffectsMissing,
    EffectCount {
        count: &'a str,
        max: &'a str,
    },
    EffectWithoutName,
    UnknownEffect {
        name: &'a str,
    },
    BypassNotSwitch {
        name: &'a str,
    },
    EffectMissing,
    BelongsTo {
        name: &'a str,
    },
    BadFileName {
        name: &'a str,
    },
    FilesTooMany {
        count: &'a str,
    },
    NameNotAllowed,
    NotAFile,
    NotText,
    TooLarge,
    Damaged {
        why: &'a str,
    },
    NotSavedAs {
        what: &'a str,
    },
    FromNewerArpeo,
    PresetVersionMissing,
    ValuesMissing,
    NotANumber {
        name: &'a str,
    },
    Cancelled,
    NothingToRender,
    RangeTooLong,
    RangeEmpty,
    NoLoopRange,
    SongEmpty,
    TooManyStemTracks,
    CommandQueueFull,
    PlanQueueFull,
    TrackNotFound,
    PluginNotOffline {
        name: &'a str,
    },
    ClipNoFile {
        name: &'a str,
    },
    SamplerNoFile,
    FileUnreadable {
        path: &'a str,
        why: &'a str,
    },
    FilesLoadTooLong,
    NoRenderFolder,
    NoComputedFolder,
    NoStretchFolder,
    InvalidStretchRatio,
    ClipNotComputed {
        name: &'a str,
        why: &'a str,
    },
    NoFreeFileName,
    NoSuchChannelPage {
        channel: &'a str,
    },
    ZeroRate,
    NoAudio,
    NoAudioInRange,
    NoClearTone,
    NoTempo,
    NoBeats,
    NoLoaderThread,
    DecoderAborted,
    ProgramNotStarted {
        program: &'a str,
        why: &'a str,
    },
    FileIncomplete,
    DiskFull,
    FailedSilently,
    Mp3NeedsLame,
    RateNotOffered {
        rate: &'a str,
    },
    WritingStep {
        step: &'a str,
    },
    RateUnmeasurable,
    NoStemTrack,
    StemStep {
        number: &'a str,
        count: &'a str,
        name: &'a str,
    },
    NotWritable {
        path: &'a str,
        why: &'a str,
    },
    FlacNoFloat,
    NoFreeBackupName,
    SidechainNotConnected {
        why: &'a str,
    },
    PluginNotBound {
        name: &'a str,
    },
    PluginCrashedRendering {
        name: &'a str,
    },
    PluginHungRendering {
        name: &'a str,
    },
    PluginNotStarted {
        name: &'a str,
        why: &'a str,
    },
    PluginStateRejected {
        name: &'a str,
        why: &'a str,
    },
    PluginFailed {
        name: &'a str,
        why: &'a str,
    },
    LoadingState {
        why: &'a str,
    },
    StateNotApplied {
        why: &'a str,
    },
    PresetNotLoaded {
        why: &'a str,
    },
    WindowNotOpened {
        why: &'a str,
    },
    ScanUnfinished,
    HostInvalid {
        why: &'a str,
    },
    HostSpawn {
        why: &'a str,
    },
    HostUnsupported {
        why: &'a str,
    },
    HostFailed {
        why: &'a str,
    },
    HostExited,
    HostTimeout,
    HostProtocol {
        why: &'a str,
    },
    PluginNoStateSave,
    PluginNoStateLoad,
    PluginNoSuchPreset,
    PluginNoPresetLoad,
    PluginNoPresets,
    PluginPresetRejected,
    PluginPresetForeign,
    PluginPresetDamaged,
    PluginUnnamedPreset,
    PluginNoWindow,
    PluginNeedsX11,
    PluginWindowRefused,
    PluginDialogOpen,
    PluginNoAudioOutput,
    PluginStateTooLarge,
    PluginStateUnreadable,
    PluginStateDamaged,
    PluginLv2Features,
    PluginLinuxOnly,
    PluginOn,
    PluginOff,
    NotWritableFile {
        why: &'a str,
    },
    EncodingFailed {
        why: &'a str,
    },
    ChannelLengths,
    InvalidRate,
    IoNotReadable {
        why: &'a str,
    },
    IoUnsupported,
    IoDecode {
        why: &'a str,
    },
    IoRate {
        min: &'a str,
        max: &'a str,
    },
    IoResample {
        why: &'a str,
    },
    IoTooLong {
        frames: &'a str,
    },
    IoOutOfMemory,
    MidiNot,
    MidiTruncated,
    MidiBroken {
        what: &'a str,
    },
    MidiZeroTicks,
    MidiLongNumber,
    MidiStatusByte,
    MidiNoStatus,
    MidiFormat2,
    MidiFormatUnknown {
        format: &'a str,
    },
    MidiSmpte,
    MidiTooLarge {
        megabytes: &'a str,
    },
    MidiTooManyNotes {
        max: &'a str,
    },
    MidiTooManyTracks {
        max: &'a str,
    },
    MidiTooManyChanges {
        max: &'a str,
    },
    MidiTooLong {
        max: &'a str,
    },
    MidiResolution {
        ticks: &'a str,
    },
    RouteTrackMissing,
    RouteTargetMissing,
    RouteOwnTrack,
    RouteNotBus,
    RouteNoAudio,
    RouteCycle,
    RouteSubTrack,
    Untitled,
    ProjectFileIo {
        why: &'a str,
    },
    ProjectFileTooLarge,
    NotAProject,
    ProjectNewer {
        found: &'a str,
        supported: &'a str,
    },
    ProjectDamaged {
        why: &'a str,
    },
    ProjectInvalid {
        why: &'a str,
    },
    PathLeavesFolder {
        path: &'a str,
    },
    ChordsNotList,
    DuplicateTrack {
        id: &'a str,
    },
    DuplicateClip {
        id: &'a str,
    },
    DuplicateSection {
        id: &'a str,
    },
    DuplicateLane {
        id: &'a str,
    },
    DuplicateAsset {
        id: &'a str,
    },
    DuplicateMarker {
        id: &'a str,
    },
    DuplicateChord {
        id: &'a str,
    },
    DuplicatePad {
        id: &'a str,
    },
    DuplicateTake {
        id: &'a str,
    },
    DuplicateTakeGroup {
        id: &'a str,
    },
    RoutingCycle {
        id: &'a str,
    },
    IdTooLarge {
        id: &'a str,
    },
    NotFinite {
        what: &'a str,
    },
    OutOfRange {
        what: &'a str,
    },
    RepairOutput {
        track: &'a str,
    },
    RepairParent {
        track: &'a str,
    },
    RepairSend {
        slot: &'a str,
        track: &'a str,
    },
    RepairLane {
        id: &'a str,
    },
    RepairNote {
        id: &'a str,
    },
    RepairChord {
        id: &'a str,
    },
    RepairChords,
    RepairKeys,
    RepairChordName {
        tick: &'a str,
    },
    RepairPad {
        id: &'a str,
    },
    RepairActivePad,
    RepairWarp {
        id: &'a str,
    },
    RepairClipLoop {
        id: &'a str,
    },
    RepairTranspose {
        id: &'a str,
    },
    RepairWarpMarkers {
        id: &'a str,
    },
    RepairClipLane {
        id: &'a str,
    },
    RepairComp {
        id: &'a str,
    },
    RepairCompOf {
        id: &'a str,
    },
    RepairMarker {
        id: &'a str,
    },
    RepairFrozen {
        track: &'a str,
    },
    RepairInstrument {
        track: &'a str,
    },
    RepairLoopRange,
    RepairInsertValues,
    AudioNotAdopted {
        why: &'a str,
    },
    FolderInSession,
    BackupFailed {
        why: &'a str,
    },
    BackupHasNoFolder,
    ChooseProjectName,
    IsFileNotFolder {
        path: &'a str,
    },
    IsFolder {
        path: &'a str,
    },
    OverwriteQuestion {
        folder: &'a str,
        name: &'a str,
    },
    FolderHasProject {
        folder: &'a str,
        name: &'a str,
    },
    ProjectFolderGone {
        folder: &'a str,
    },
    ProjectFolderNotCreated {
        why: &'a str,
    },
    NotYetSafe {
        why: &'a str,
    },
    DoesNotExist {
        path: &'a str,
    },
    NotExactlyOneProject {
        folder: &'a str,
    },
    NoLongerThere {
        path: &'a str,
    },
    BackupTooLarge,
    IsNotAFile {
        path: &'a str,
    },
    FileWithoutName,
    NoFreeNameIn {
        name: &'a str,
        folder: &'a str,
    },
    CopyDiffers {
        path: &'a str,
    },
    IsNotAFolder {
        path: &'a str,
    },
    UpdateCancelled,
    ProgramMissing {
        name: &'a str,
    },
    AddressNotAllowed {
        url: &'a str,
    },
    TooManyRedirects,
    ResponseTooLarge,
    GithubRateLimited,
    GithubStatus {
        code: &'a str,
    },
    NoConnection {
        why: &'a str,
    },
    OtherInstallRunning,
    PreparedMissing,
    NoPreviousVersion,
    NotInstalled {
        path: &'a str,
        why: &'a str,
    },
    NotAnArchive {
        name: &'a str,
    },
    FolderNotArchive,
    ArchiveInsideTarget,
    NotPartOfArpeo {
        path: &'a str,
    },
    MissingOrNotExecutable {
        path: &'a str,
    },
    MissingLibraries {
        list: &'a str,
    },
    WrongVersionName {
        said: &'a str,
        version: &'a str,
    },
    NewVersionFails {
        why: &'a str,
    },
    NoAnswer,
    PathNotUtf8,
    BadVersion,
    ManifestFileName,
    ImpossibleSize,
    ManifestVersionField,
    Checksum,
    TooManyFiles,
    PathNotAllowed {
        path: &'a str,
    },
    TotalTooLarge,
    UpdatesOff,
    FolderNotDirectory,
    FolderOtherOwner,
    FolderOthersWrite,
    UpdateFolderUnused {
        folder: &'a str,
        why: &'a str,
    },
    OfferOutdated,
    OtherDownloading,
    DownloadAborted,
    NoUpdatePrepared,
    NewVersionDidNotStart {
        failed: &'a str,
        current: &'a str,
    },
    UpdatesNotSetUp,
    VersionListUnreadable {
        why: &'a str,
    },
    TagMismatch,
    UnpackFolderNotEmpty,
    UnpackFailed {
        why: &'a str,
    },
    UnpackedTooLarge,
    UnexpectedContent {
        what: &'a str,
    },
    MissingInUpdate {
        what: &'a str,
    },
    UpdateMismatch {
        what: &'a str,
    },
    ZstdNoOutput,
    ZstdBroken,
    BadHeaderChecksum,
    UnknownArchiveFormat,
    NameNotUtf8,
    EntryNotAFile {
        name: &'a str,
    },
    UnreadableSize,
    TruncatedArchive,
    DataAfterEnd,
    AFile,
    NoUpdateKey,
    ManifestTooLarge,
    BadSignature,
    InvalidManifest {
        why: &'a str,
    },
    ManualInstall {
        version: &'a str,
    },
    NotNewer {
        found: &'a str,
        current: &'a str,
    },
    ArchiveWrongSize,
    ArchiveWrongChecksum,
    NotARegularFile,
    ArchiveFolderUnknown,
    InstallNeedsAbsolute,
    RollbackNeedsInstall,
    VersionActiveAgain {
        version: &'a str,
    },
    OwnPathUnknown,
    RestartFailed {
        why: &'a str,
    },
}
