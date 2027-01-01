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
            || self.view_menu_open()
    }

    /// Schließt diese Menüs und die Kontextmenüs der Zeitleiste. `true`, wenn eines offen war.
    pub(crate) fn close_dropdowns(&mut self, cx: &mut Context<Self>) -> bool {
        let timeline = self.timeline.update(cx, |view, cx| view.close_menu(cx));
        if !self.has_dropdown() {
            return timeline;
        }
        self.close_menu(cx);
        self.close_lane_menu(cx);
        self.close_master_menu(cx);
        self.close_master_auto_menu(cx);
        self.close_view_menu(cx);
        true
    }
}
