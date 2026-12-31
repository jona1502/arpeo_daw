//! Mixer im Vollbild (Entwurf `docs/design/mixeridee1.png`).
//!
//! Er ersetzt den Hauptbereich unter Titel- und Transportleiste: oben eine Leiste mit den
//! Reitern Channels, Inserts, Sends und Routing samt Filter, darunter ein Kanalzug je Spur,
//! die Bus Spuren, rechts fest die Master Spalte ([`master_panel`]). Die Logik ohne gpui steht
//! in [`filter`], [`layout`] und [`rows`]. Einzige Quelle bleibt das Projekt der Song Seite, Änderungen laufen als
//! [`crate::mixer::view::MixerEvent`] über dieselben Edits wie im unteren Mixer.

pub mod chain_card;
pub mod chain_layout;
pub mod chain_panel;
pub mod eq_plot;
pub mod filter;
pub mod insert_move;
pub mod inspector_state;
pub mod layout;
pub mod master_panel;
pub mod master_spectrum;
pub mod rows;
pub mod send_panel;
pub mod strip_menu;
pub mod view;
