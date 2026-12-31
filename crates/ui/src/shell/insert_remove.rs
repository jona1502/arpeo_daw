//! Rechtsklick auf einen Insert Platz: der Effekt geht sofort, ohne Menü.

use std::time::Instant;

use gpui::Context;

use super::Shell;
use crate::popup::effect_logic;
use crate::popup::effect_logic::Key;

impl Shell {
    /// Entfernt den Effekt im Platz `key` wie [`Shell::effect_remove`] und meldet ihn in der
    /// Statuszeile. Ein freier Platz bleibt, wie er ist.
    pub(crate) fn remove_insert(&mut self, key: Key, cx: &mut Context<Self>) {
        let info = effect_logic::info(self.song_page.read(cx).project(), key);
        let Some(name) = info.map(|i| i.effect) else {
            return;
        };
        self.effect_remove(key, cx);
        self.status = Some((format!("{name} entfernt").into(), Instant::now()));
        cx.notify();
    }
}
