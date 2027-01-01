//! Das Einstellungsfenster in der Shell (ADR 0101): öffnen, Reiter wechseln, Änderungen anwenden
//! und die Inhalte versorgen, die nur die Shell kennt (Audio Ansicht, MIDI Zuweisungen).

use super::*;
use crate::settings_tabs::Tab;
use crate::settings_view::{MidiRow, SettingsEvent, SettingsWindow};

impl Shell {
    /// Strg+Komma: öffnet das Fenster auf dem zuletzt benutzten Reiter oder schließt es.
    pub(super) fn toggle_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.is_some() {
            self.close_settings(window, cx);
        } else {
            self.open_settings(None, window, cx);
        }
    }

    /// F1: die Übersicht der Tastenkürzel, beim zweiten Mal zu.
    pub(super) fn toggle_shortcuts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shown = self
            .settings
            .as_ref()
            .is_some_and(|(view, _)| view.read(cx).tab() == Tab::Shortcuts);
        if shown {
            self.close_settings(window, cx);
        } else {
            self.open_settings(Some(Tab::Shortcuts), window, cx);
        }
    }

    /// Zeigt das Fenster auf `tab`, ohne Angabe auf dem zuletzt benutzten. Ein offenes Fenster
    /// wechselt nur den Reiter.
    pub(super) fn open_settings(
        &mut self,
        tab: Option<Tab>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some((view, _)) = &self.settings {
            if let Some(tab) = tab {
                view.update(cx, |view, cx| view.show_tab(tab, window, cx));
            }
            return;
        }
        // Die Palette bliebe sonst unter dem Fenster offen.
        self.close_palette(window, cx);
        let tab = tab.unwrap_or(self.settings_tab);
        self.settings_tab = tab;
        let (theme, prefs, plugins) = (self.theme, self.prefs.clone(), self.plugin_port.clone());
        let updates = self.update_info();
        let rows = self.midi_rows(cx);
        let view = cx.new(|cx| {
            let mut view = SettingsWindow::new(prefs, plugins, theme, cx)
                .with_updates(updates)
                .with_tab(tab);
            view.set_midi_rows(rows, cx);
            view
        });
        let sub = cx.subscribe_in(
            &view,
            window,
            |shell, view, event: &SettingsEvent, window, cx| match event {
                SettingsEvent::Dismiss => shell.close_settings(window, cx),
                SettingsEvent::Changed(change) => shell.on_setting_changed(change, cx),
                SettingsEvent::ShowTab(tab) => {
                    shell.settings_tab = *tab;
                    shell.feed_audio(view, window, cx);
                }
                SettingsEvent::CheckUpdates => {
                    shell.close_settings(window, cx);
                    shell.run_command(UPDATE_CHECK, cx);
                }
                SettingsEvent::ReleaseMidi(target) => {
                    shell.release_midi(*target, cx);
                    let rows = shell.midi_rows(cx);
                    view.update(cx, |view, cx| view.set_midi_rows(rows, cx));
                }
            },
        );
        self.remember_focus(window, cx);
        view.update(cx, |view, cx| view.focus_start(window, cx));
        self.settings = Some((view.clone(), sub));
        self.feed_audio(&view, window, cx);
        cx.notify();
    }

    /// Gibt dem Fenster auf den Reitern Audio und MIDI die Audio Ansicht. Erst dann fragt die app
    /// die Geräte ab.
    fn feed_audio(
        &mut self,
        view: &Entity<SettingsWindow>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !matches!(view.read(cx).tab(), Tab::Audio | Tab::Midi) {
            return;
        }
        let audio = self.audio_settings.open(self.theme, window, cx);
        let locked = self.audio_locked();
        audio.update(cx, |audio, cx| audio.set_locked(locked, cx));
        view.update(cx, |view, cx| view.set_audio(audio, cx));
    }

    /// Schließt das Fenster und gibt den Fokus an die Shell zurück.
    pub(super) fn close_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((view, _)) = self.settings.take() {
            self.settings_tab = view.read(cx).tab();
            self.audio_settings.close();
            self.restore_focus(window, cx);
            cx.notify();
        }
    }

    /// Während einer Aufnahme wechselt das Audio Gerät nicht.
    pub(crate) fn audio_locked(&self) -> bool {
        self.chrome.recording || self.capturing
    }

    fn midi_rows(&self, cx: &App) -> Vec<MidiRow> {
        self.midi_map(cx)
            .entries()
            .iter()
            .map(|&(control, target)| MidiRow {
                target,
                name: self.midi_label(target, cx).unwrap_or_default(),
                control: control.to_string(),
            })
            .collect()
    }

    /// Wendet einen Wert aus dem Einstellungsfenster sofort an (gespeichert ist er schon).
    pub(super) fn on_setting_changed(&mut self, change: &Change, cx: &mut Context<Self>) {
        match change {
            // Die Ansicht hat die Sprache schon gesetzt und alle Fenster neu zeichnen lassen.
            Change::Language(_) => {
                let rows = self.midi_rows(cx);
                if let Some((view, _)) = &self.settings {
                    view.update(cx, |view, cx| view.set_midi_rows(rows, cx));
                }
            }
            Change::Theme(mode) => self.set_theme_mode(*mode, cx),
            Change::Accent(accent) => {
                self.accent = *accent;
                self.set_theme_mode(self.mode, cx);
            }
            Change::AutoBpm(on) => self.chrome.auto_bpm = *on,
            Change::UpdateCheck(on) => self.update_consent_changed(*on),
            // Die gemerkte Antwort liest die Shell bei jedem Import aus dem Speicher, die
            // Unterspuren bei jeder Aufnahme.
            Change::BpmAnswer(_) | Change::WarpImport(_) | Change::RecordLayers(_) => {}
            Change::AutoCrossfade(on) => {
                let on = *on;
                self.song_page
                    .update(cx, |page, cx| page.set_auto_crossfade(on, cx));
            }
            Change::Grid(grid) => {
                if self.song_page.read(cx).snap(cx) == Snap::Off {
                    self.chrome.remember_grid(*grid);
                } else {
                    self.pick_grid(*grid, cx);
                }
            }
            Change::SnapOn(on) => {
                if *on != (self.song_page.read(cx).snap(cx) != Snap::Off) {
                    self.toggle_snap(cx);
                }
            }
            Change::RemoveFavorite(_) => self
                .browser
                .update(cx, |browser, cx| browser.reload_favorites(cx)),
            Change::AudioLog(minutes) => self.state.set_audio_log(*minutes),
            // Das Fenster scannt selbst neu, die Shell hat nichts anzuwenden.
            Change::AddPluginDir(_) | Change::RemovePluginDir(_) => {}
            Change::InsertSlotsAll(_)
            | Change::SendSlotsAll(_)
            | Change::TrackMode(_)
            | Change::InsertColumn(_)
            | Change::SendColumn(_) => {
                let view = self.prefs.track_view();
                self.song_page
                    .update(cx, |page, cx| page.set_track_view(view, cx));
            }
            Change::CountIn(_)
            | Change::CountInPlay(_)
            | Change::ClickVolume(_)
            | Change::ClickAccent(_) => self.chrome.click = self.prefs.click_settings(),
            Change::AdvancedEffects(on) => self.effects.set_advanced(*on, cx),
            Change::NoteAudition(on) => {
                let on = *on;
                self.piano
                    .update(cx, |piano, cx| piano.set_audition(on, cx));
            }
            Change::OverviewStrip(on) => {
                let on = *on;
                self.song_page
                    .update(cx, |page, cx| page.set_overview(on, cx));
            }
        }
        cx.notify();
    }
}
