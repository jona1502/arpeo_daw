//! Texte der app und der unteren Schichten (ADR 0102).
//!
//! Mit `gui` kommen sie aus `rustdaw_ui::i18n` in der gewählten Sprache. Ohne `gui` gibt es nur
//! Entwicklerwerkzeuge: dieselben Schlüssel und die englische Tabelle werden direkt eingebunden,
//! damit die Crate ohne `ui` baut und jeder englische Satz nur einmal dasteht.

#[cfg(feature = "gui")]
pub use rustdaw_ui::i18n::CoreMsg;

#[cfg(not(feature = "gui"))]
#[path = "../../ui/src/i18n/en/core.rs"]
mod en;
#[cfg(not(feature = "gui"))]
#[path = "../../ui/src/i18n/keys/core.rs"]
mod keys;
#[cfg(not(feature = "gui"))]
pub use keys::CoreMsg;

#[cfg(not(feature = "gui"))]
impl CoreMsg<'_> {
    /// Der Text, ohne Oberfläche immer Englisch.
    pub fn text(self) -> String {
        en::msg(self)
    }
}

/// Name eines Eingangs für Meldungen, etwa „Mono input 2“.
pub fn input_label(input: rustdaw_model::InputChannels) -> String {
    use rustdaw_model::InputChannels as C;
    match input {
        C::Mono(c) => CoreMsg::MonoInput {
            channel: &(u32::from(c) + 1).to_string(),
        }
        .text(),
        C::Stereo(c) => CoreMsg::StereoInput {
            left: &(u32::from(c) + 1).to_string(),
            right: &(u32::from(c) + 2).to_string(),
        }
        .text(),
    }
}
