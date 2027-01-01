//! Escape schließt die Aufklappmenüs, die den Fokus nicht haben: die der Titelleiste und die
//! Kontextmenüs von Spurliste, Zeitleiste und Mixer. Ein laufender Zug bricht vorher ab. Es kommt
//! ihnen vor allen Elementen zu, der Fokus bleibt, wo er war.

use super::*;

impl Shell {
    /// Hört einmal je Shell auf Escape.
    pub(super) fn watch_menu_escape(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.menu_escape.is_some() {
            return;
        }
        let shell = cx.weak_entity();
        let own = window.window_handle();
        self.menu_escape = Some(cx.intercept_keystrokes(move |event, window, cx| {
            // Bei offener Rückfrage gehören die Tasten ihr.
            if window.window_handle() != own || window.has_active_prompt() {
                return;
            }
            let key = event.keystroke.key.as_str();
            if key != "escape" {
                // Pfeile und Eingabe gehören einem offenen Menü der Titelleiste.
                if !event.keystroke.modifiers.modified()
                    && shell
                        .update(cx, |shell, cx| shell.title_menu_key(key, window, cx))
                        .unwrap_or(false)
                {
                    cx.stop_propagation();
                }
                return;
            }
            if cx.has_active_drag() {
                cx.stop_active_drag(window);
                cx.stop_propagation();
                return;
            }
            // Schlägt das fehl, ist die Shell weg und es ist nichts mehr offen.
            let closed = shell.update(cx, |shell, cx| shell.close_menus(cx));
            if closed.unwrap_or(false) {
                cx.stop_propagation();
            }
        }));
    }

    /// Schließt offene Menüs. `true`, wenn eines offen war.
    fn close_menus(&mut self, cx: &mut Context<Self>) -> bool {
        if self.chrome.open_menu.is_some() {
            // Erst nur das Untermenü.
            if !self.title_menu.nav.close_sub() {
                self.chrome.close_menu();
            }
            cx.notify();
            return true;
        }
        if self.escape_insert_menu(cx) {
            return true;
        }
        let page = self
            .song_page
            .update(cx, |page, cx| page.close_dropdowns(cx));
        let mixer = self.mixer.update(cx, |mixer, cx| mixer.close_menus(cx));
        let strips = self.inspector.update(cx, |mixer, cx| mixer.close_menu(cx));
        page || mixer || strips
    }
}
