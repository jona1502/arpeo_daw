//! Gibt die Latenz der Effekte an die Spurzeilen und die Plugin Reihe des Mixers (ADR 0086).

use super::*;

impl Shell {
    /// Jeder Takt liest die Engine: so folgt die Zahl auch einem Umschalten, das erst im Audio
    /// Thread wirkt. Gezeichnet wird nur bei einer Änderung.
    pub(super) fn sync_latency(&mut self, cx: &mut Context<Self>) {
        let state = &self.state;
        let ms = |key: Key| state.insert_latency_ms(key);
        let project_ms = state.project_latency_ms();
        self.song_page
            .update(cx, |page, cx| page.sync_latency(&ms, project_ms, cx));
        if self.full_mixer_open {
            self.full_mixer
                .update(cx, |mixer, cx| mixer.sync_latency(&ms, project_ms, cx));
        }
    }
}
