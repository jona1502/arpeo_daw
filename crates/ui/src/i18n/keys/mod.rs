//! Die Schlüssel der Texte, ein Enum je Bereich. Ein Schlüssel ohne Text in einer Sprache, oder
//! ein Text ohne Schlüssel, bricht den Bau: die `match` in `en/` und `de/` sind erschöpfend.

use super::{Lang, current, de, en};

/// Ein Bereich fester Texte: das Enum, alle Schlüssel und der Zugriff.
macro_rules! keys {
    ($(#[$meta:meta])* $name:ident => $area:ident, $value:ty; $($variant:ident,)*) => {
        $(#[$meta])*
        #[allow(missing_docs)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum $name {
            $($variant,)*
        }

        impl $name {
            /// Alle Schlüssel des Bereichs.
            pub const ALL: &'static [Self] = &[$(Self::$variant,)*];

            /// Der Text in `lang`.
            pub fn text(self, lang: Lang) -> $value {
                match lang {
                    Lang::En => en::$area::text(self),
                    Lang::De => de::$area::text(self),
                }
            }

            /// Der Text in der gewählten Sprache. Keine Allokation.
            pub fn t(self) -> $value {
                self.text(current())
            }
        }
    };
}

mod commands;
mod common;
mod core;
mod fx;
mod settings;
mod shell;
mod shortcuts;
mod song;
mod update;
mod windows;

pub use commands::*;
pub use common::*;
pub use core::*;
pub use fx::*;
pub use settings::*;
pub use shell::*;
pub use shortcuts::*;
pub use song::*;
pub use update::*;
pub use windows::*;

impl CoreMsg<'_> {
    /// Der Text in `lang`.
    pub fn text_in(self, lang: Lang) -> String {
        match lang {
            Lang::En => en::core::msg(self),
            Lang::De => de::core::msg(self),
        }
    }

    /// Der Text in der gewählten Sprache.
    pub fn text(self) -> String {
        self.text_in(current())
    }
}
