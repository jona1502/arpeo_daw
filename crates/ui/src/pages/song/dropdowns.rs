//! Die Aufklappmenüs der Seite als Ganzes, für Escape.

use super::*;

impl SongPage {
    /// Ob ein Menü offen ist, das Escape nicht selbst behandelt: Spur Menü, "+ Lane" oder eines
    /// der Master Zeile. Effekt Menü und Farbauswahl haben den Fokus und schließen selbst.
    pub(crate) fn has_dropdown(&self) -> bool {
        matches!(self.menu, OpenMenu::Track(..))
            || self.lane_menu.is_some()
            || self.master.menu.is_some()
            || self.master.auto_menu.is_some()
    }
}
