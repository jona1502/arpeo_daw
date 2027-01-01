//! Die Kanalzüge neben der Spurliste (ADR 0103): eine zweite Ansicht des Vollbild Mixers, die
//! denselben Stand bekommt und deren Ereignisse genauso behandelt werden.

use super::*;

impl Shell {
    /// Beide Ansichten des großen Mixers: Vollbild und Kanalzüge neben der Spurliste.
    pub(super) fn mixer_views(&self) -> [Entity<FullMixerView>; 2] {
        [self.full_mixer.clone(), self.inspector.clone()]
    }

    /// Ob die Kanalzüge neben der Spurliste zu sehen sind und Pegel brauchen.
    pub(super) fn inspector_visible(&self, cx: &Context<Self>) -> bool {
        !self.full_mixer_open && self.page == Page::Song && self.song_page.read(cx).inspector_on()
    }

    /// Gibt den Kanalzügen die gewählte Spur und die Automationsmodi der Zeilen.
    pub(super) fn sync_inspector(&mut self, cx: &mut Context<Self>) {
        let page = self.song_page.read(cx);
        if !page.inspector_on() {
            return;
        }
        let selected = page.selected_track();
        self.inspector
            .update(cx, |mixer, cx| mixer.set_selected(selected, cx));
        let shown = self.inspector.read(cx).shown_track();
        let page = self.song_page.read(cx);
        let track = page.row_automation(shown);
        let master = page.row_automation(None);
        self.inspector
            .update(cx, |mixer, cx| mixer.set_automation(track, master, cx));
    }

    /// Ein Ereignis eines der beiden großen Mixer.
    pub(super) fn on_mixer_view(&mut self, event: &FullMixerEvent, cx: &mut Context<Self>) {
        match event {
            FullMixerEvent::Mixer(event) => self.apply_mixer(event, cx),
            FullMixerEvent::MasterVolume(db) => self.set_master_db(*db, cx),
            FullMixerEvent::ResetLoudness => self.reset_loudness(cx),
            FullMixerEvent::FxParam {
                key,
                kind,
                index,
                value,
            } => self.set_inspector_param(*key, *kind, *index, *value, cx),
            FullMixerEvent::ChainOpen(open) => self.prefs.set_mixer_chain_open(*open),
            FullMixerEvent::ChainHeight(height) => {
                self.prefs.set_mixer_chain_height(height.round() as u32);
            }
            FullMixerEvent::Export => self.request_export(ExportContent::Song, cx),
            FullMixerEvent::ToggleMonitor(track) => self.toggle_monitor(*track, cx),
            FullMixerEvent::CycleAutomation(owner) => {
                let owner = *owner;
                self.song_page
                    .update(cx, |page, cx| page.cycle_row_mode(owner, cx));
            }
        }
    }
}
