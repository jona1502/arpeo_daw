//! Feste Gründe, die ein Plugin Prozess oder Scanner als Text meldet (ADR 0102).
//!
//! Über die Leitung gehen Sätze, keine Codes. Diese Sätze sind Englisch und stehen hier einmal,
//! damit die Oberfläche genau sie erkennen und übersetzen kann. Gründe mit Werten bleiben in
//! beiden Sprachen Englisch.

/// Das Plugin kann seinen Zustand nicht sichern.
pub const NO_STATE_SAVE: &str = "plugin saves no state";
/// Das Plugin nimmt keinen Zustand an.
pub const NO_STATE_LOAD: &str = "plugin loads no state";
/// Das Preset an dieser Stelle gibt es nicht.
pub const NO_SUCH_PRESET: &str = "preset does not exist";
/// Das Plugin lädt keine Presets.
pub const NO_PRESET_LOAD: &str = "plugin loads no presets";
/// Das Plugin bietet keine Presets.
pub const NO_PRESETS: &str = "plugin has no presets";
/// Das Plugin nimmt das Preset nicht an.
pub const PRESET_REJECTED: &str = "plugin rejects the preset";
/// Die Preset Datei gehört zu einem anderen Plugin.
pub const PRESET_FOREIGN: &str = "preset is not for this plugin";
/// Die Preset Datei ist kaputt.
pub const PRESET_DAMAGED: &str = "preset is damaged";
/// Ein Preset ohne eigenen Namen.
pub const UNNAMED_PRESET: &str = "Unnamed";
/// Das Plugin hat keine Oberfläche.
pub const NO_WINDOW: &str = "plugin has no window";
/// Ohne X11 oder XWayland gibt es kein Fenster.
pub const NEEDS_X11: &str = "plugin windows need X11 or XWayland";
/// Das Plugin öffnet sein Fenster nicht.
pub const WINDOW_REFUSED: &str = "plugin will not open its window";
/// Im Plugin steht noch ein Dialog offen.
pub const DIALOG_OPEN: &str = "a dialog is still open in the plugin";
/// Das Plugin hat keinen Audio Ausgang.
pub const NO_AUDIO_OUTPUT: &str = "no audio output";
/// Der Zustand ist größer als erlaubt.
pub const STATE_TOO_LARGE: &str = "state too large";
/// Der Zustand ist nicht lesbar.
pub const STATE_UNREADABLE: &str = "state not readable";
/// Der Zustand ist kaputt.
pub const STATE_DAMAGED: &str = "state is damaged";
/// Das Plugin verlangt LV2 Erweiterungen, die fehlen.
pub const LV2_FEATURES: &str = "needs LV2 features that Arpeo does not know";
/// Auf diesem System laufen keine fremden Plugins.
pub const LINUX_ONLY: &str = "external plugins only run on Linux so far";
/// Ein Schalter eines Plugins steht an.
pub const ON: &str = "On";
/// Ein Schalter eines Plugins steht aus.
pub const OFF: &str = "Off";
