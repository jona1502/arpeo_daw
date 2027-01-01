//! Schlüssel: Effekte und Instrumente (ADR 0102).
//!
//! Feste Sätze sind [`FxKey`], Sätze mit Werten [`FxMsg`]. Namen, die gespeichert oder verglichen
//! werden, bleiben deutsch und gehen erst beim Zeichnen durch [`effect_label`], [`knob_label`],
//! [`choice_label`] und ihre Geschwister.

use super::*;

mod ids;

keys! {
    /// Feste Texte: Effekte und Instrumente.
    FxKey => fx, &'static str;
    ChainsEntry,
    TrackGone,
    NothingToSave,
    OneAutomationGone,
    Copy,
    Swap,
    Move,
    DragHint,
    DetectRoot,
    OnTarget,
    OnLimit,
    Loudness,
    ShortTermHistory,
    Channels,
    AllBands,
    EchoTip,
    InTime,
    Reset,
    Remove,
    BandHint,
    ControlsPending,
    Off,
    NoTrack,
    OwnNotes,
    Octave,
    PluginsUnavailable,
    Loading,
    PluginResting,
    PluginCrashed,
    PluginReady,
    CloseWindow,
    OpenWindow,
    Reload,
    Before,
    Peaks,
    EqHint,
    LiveTip,
    ViewSimple,
    ViewAdvanced,
    Reduction,
    HoldValues,
    HoldValuesTip,
    Cancel,
    MeasureSong,
    MeasureTip,
    BeforeLastChange,
    WholeSong,
    WholeSongTitle,
    PlayForHistory,
    ShortTerm,
    Momentary,
    OverLimit,
    Distribution,
    ShortTermLufs,
    MomentaryMax,
    ShortTermMax,
    Range,
    MeasuredOutput,
    MeasuredSlot,
    EnterName,
    FactoryHeading,
    OwnHeading,
    NoneSaved,
    Overwrite,
    Delete,
    Replace,
    Save,
    Name,
    DropSample,
    SampleMissing,
    NoFile,
    ChooseFile,
    OnlyPeaks,
    CreateMelodyTrack,
    MelodyRhythm,
    TrackMissing,
    ChooseTrack,
    TuneTarget,
    TuneOwnNotes,
    Sung,
    Target,
    Deviation,
    Correction,
    NoVoice,
    Detected,
    Apply,
    NoProjectKey,
    MelodyNote,
    AllowedNotes,
    PadHint,
    AutoAdvanced,
    NoMatches,
    Search,
    OwnPlugins,
    NoVendor,
    Control,
    On,
    Frozen,
    BandAll,
}

/// Texte der Effekte mit Werten. Namen und Zahlen kommen schon fertig zur Anzeige.
#[allow(missing_docs)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FxMsg {
    ChainUnknownPlugin { name: String },
    ChainNeedsSlots { need: usize, free: usize },
    ChainNoEffect { name: String },
    ChainReplaces { list: String },
    ChainRemovesPlugin { name: String },
    ChainRemovesPlugins { list: String },
    ChainAutomationsGone { count: usize },
    ChainLoad { name: String, track: String },
    PresetLoad { name: String },
    DropUnknown { name: String },
    DropNoRoom { owner: String },
    DropInstrument { name: String },
    KnobChange { name: String, knob: String },
    AsInstrument { name: String },
    SampleLoad { file: String },
    ResetInstrument { name: String },
    LoudTarget { value: String },
    LoudToTarget { value: String },
    LoudOverTarget { value: String },
    LoudLimit { value: String },
    LoudOverLimit { value: String },
    LoudHeadroom { value: String },
    LoudBar { position: String },
    PeakAt { value: String, place: String },
    InsertPut { plugin: String, track: String },
    InsertRemove { plugin: String, track: String },
    InsertWire { plugin: String, track: String },
    InsertUnbypass { plugin: String, track: String },
    InsertBypass { plugin: String, track: String },
    InsertOnly { track: String },
    InsertMove { plugin: String, track: String },
    SplitAt { value: String },
    BandThreshold { band: String, value: String },
    BandOpen { band: String },
    BandRange { band: String, value: String },
    Outputs { wired: usize, total: usize },
    Output { number: usize, target: String },
    PluginFailed { why: String },
    Latency { samples: u32 },
    Misses { count: u64 },
    MoreParams { count: usize },
    TuneFollows { track: String },
    TuneTakeKey { key: String },
    FromProject { key: String },
    OwnUnreadable { error: String },
    FilesSkipped { count: usize },
    AskOverwrite { name: String },
    AskDelete { name: String },
    EditedInAdvanced { list: String },
    VoiceValues { semitones: String, formant: String },
    BandUpTo { value: String },
    BandFrom { value: String },
    ListLast { list: String, last: String },
}

impl FxMsg {
    /// Der Text in `lang`.
    pub fn text_in(self, lang: Lang) -> String {
        match lang {
            Lang::En => en::fx::msg(self),
            Lang::De => de::fx::msg(self),
        }
    }

    /// Der Text in der gewählten Sprache.
    pub fn text(self) -> String {
        self.text_in(current())
    }
}

/// Die Anzeige von `id` aus der englischen Tabelle, sonst die Kennung selbst.
fn shown<'a>(id: &'a str, english: fn(&str) -> Option<&'static str>) -> &'a str {
    match current() {
        Lang::En => english(id).unwrap_or(id),
        Lang::De => id,
    }
}

/// Anzeige des Kurznamens eines Effekts. `id` steht im Projekt und bleibt, wie er ist.
pub fn effect_label(id: &str) -> &str {
    shown(id, ids::effect)
}

/// Anzeige eines Reglernamens. `id` ist der Schlüssel in Presets und Ketten.
pub fn knob_label(id: &str) -> &str {
    shown(id, ids::knob)
}

/// Anzeige eines Wahlwerts. Verglichen wird weiter auf `id`.
pub fn choice_label(id: &str) -> &str {
    shown(id, ids::choice)
}

/// Anzeige der Überschrift einer Karte.
pub fn title_label(id: &str) -> &str {
    shown(id, ids::title)
}

/// Anzeige einer Beschreibung, eines Ordners oder eines Hinweises aus einer Tabelle.
pub fn text_label(id: &str) -> &str {
    shown(id, ids::text)
}

/// Anzeige eines Werks-Presets oder einer Werkskette. Eigene Namen kommen unverändert zurück.
pub fn preset_label(id: &str) -> &str {
    shown(id, ids::preset)
}

/// [`effect_label`] in `lang`, für Suchen, die beide Sprachen kennen.
pub fn effect_label_in(id: &str, lang: Lang) -> &str {
    match lang {
        Lang::En => ids::effect(id).unwrap_or(id),
        Lang::De => id,
    }
}

/// [`text_label`] in `lang`, für Suchen, die beide Sprachen kennen.
pub fn text_label_in(id: &str, lang: Lang) -> &str {
    match lang {
        Lang::En => ids::text(id).unwrap_or(id),
        Lang::De => id,
    }
}

/// Die Anzeige der Wahlwerte einer Liste, ohne Allokation. Mehr als [`MAX_SEGMENTS`] passen nicht
/// nebeneinander.
pub fn choice_segments(ids: &[&'static str]) -> ([&'static str; MAX_SEGMENTS], usize) {
    let mut out = [""; MAX_SEGMENTS];
    let len = ids.len().min(MAX_SEGMENTS);
    for (slot, &id) in out.iter_mut().zip(ids) {
        *slot = choice_label(id);
    }
    (out, len)
}

/// Höchste Zahl der Segmente eines Umschalters.
pub const MAX_SEGMENTS: usize = 16;

#[cfg(test)]
#[path = "fx/tests.rs"]
mod tests;
