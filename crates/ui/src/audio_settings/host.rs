//! Die Verbindung der Audio Ansicht zur Shell: öffnen, schließen, Antworten der app verteilen.
//!
//! Die Shell hält einen [`AudioHost`] und tut sonst fast nichts: sie fragt ihn bei jedem Takt
//! ([`AudioHost::poll`]) und übernimmt, was er an Titelleiste und Statusleiste zu melden hat. Die
//! Ansicht zeigt das Einstellungsfenster, solange es offen ist.

use std::rc::Rc;

use gpui::{AppContext, Context, Entity, Subscription, Window};

use super::devices::{AudioDevices, AudioEvent, NoDevices};
use super::view::{AudioSettings, AudioSettingsEvent};
use crate::chrome::AudioInfo;
use crate::shell::Shell;
use crate::theme::Theme;

/// Was die Shell nach einem Takt zu übernehmen hat.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HostUpdate {
    /// Neue Angaben für die Titelleiste (Host, Rate, Puffer), nach einem Anwenden.
    pub info: Option<AudioInfo>,
    /// Meldungen für die Statusleiste, älteste zuerst.
    pub notices: Vec<String>,
}

/// Besitzt die Verbindung zum Audio System und die Ansicht, solange das Fenster offen ist.
pub struct AudioHost {
    devices: Rc<dyn AudioDevices>,
    window: Option<(Entity<AudioSettings>, Subscription)>,
}

impl Default for AudioHost {
    fn default() -> Self {
        Self::new(Rc::new(NoDevices::new()))
    }
}

impl AudioHost {
    /// Neuer Host über der Verbindung zum Audio System.
    pub fn new(devices: Rc<dyn AudioDevices>) -> Self {
        Self {
            devices,
            window: None,
        }
    }

    /// Tauscht die Verbindung zum Audio System.
    pub fn set_devices(&mut self, devices: Rc<dyn AudioDevices>) {
        self.devices = devices;
    }

    /// Name des laufenden Ausgabegeräts, `None` für den Standard des Systems.
    pub fn output_name(&self) -> Option<String> {
        self.devices.current().output
    }

    /// Die offene Ansicht, `None` wenn das Fenster zu ist oder noch keine braucht.
    pub fn view(&self) -> Option<Entity<AudioSettings>> {
        self.window.as_ref().map(|(view, _)| view.clone())
    }

    /// Legt die Ansicht an und fragt die Geräte ab. Gibt es sie schon, bleibt sie.
    pub fn open(
        &mut self,
        theme: Theme,
        window: &mut Window,
        cx: &mut Context<Shell>,
    ) -> Entity<AudioSettings> {
        if let Some(view) = self.view() {
            return view;
        }
        let current = self.devices.current();
        let dropouts = self.devices.dropouts();
        let timing = self.devices.timing();
        let view = cx.new(|cx| {
            let mut view = AudioSettings::new(current, dropouts, theme, cx);
            view.set_timing(timing, cx);
            view
        });
        let sub = cx.subscribe_in(
            &view,
            window,
            |shell, _view, event: &AudioSettingsEvent, _window, cx| match event {
                // Die Ansicht sperrt den Knopf selbst, das Gerät wechselt trotzdem nie
                // während einer Aufnahme.
                AudioSettingsEvent::Apply(selection) => {
                    if !shell.audio_locked() {
                        shell.audio_settings.devices.apply(selection);
                    }
                    cx.notify();
                }
                AudioSettingsEvent::Refresh => shell.audio_settings.devices.request_devices(),
            },
        );
        self.window = Some((view.clone(), sub));
        self.devices.request_devices();
        cx.notify();
        view
    }

    /// Verwirft die Ansicht mit dem Schließen des Fensters.
    pub fn close(&mut self) {
        self.window = None;
    }

    /// Wechselt das Theme des offenen Fensters.
    pub fn set_theme(&self, theme: Theme, cx: &mut Context<Shell>) {
        if let Some((view, _)) = &self.window {
            view.update(cx, |w, cx| w.set_theme(theme, cx));
        }
    }

    /// Fragt die app ab und verteilt die Antworten: ins offene Fenster, und was die Shell
    /// übernehmen muss, in den Rückgabewert. Frischt auch den Zähler der Aussetzer und die
    /// Messung des Streams auf.
    pub fn poll(&mut self, cx: &mut Context<Shell>) -> HostUpdate {
        let mut update = HostUpdate::default();
        let view = self.view();
        self.devices.poll(&mut |event| match event {
            AudioEvent::Devices(result) => {
                if let Some(view) = &view {
                    view.update(cx, |w, cx| w.set_devices(result, cx));
                }
            }
            AudioEvent::Applied { selection, info } => {
                update.info = Some(info);
                if let Some(view) = &view {
                    view.update(cx, |w, cx| w.applied(selection, cx));
                }
            }
            AudioEvent::Failed(text) => {
                if let Some(view) = &view {
                    view.update(cx, |w, cx| w.failed(text, cx));
                } else {
                    update.notices.push(text);
                }
            }
            AudioEvent::Notice(text) => update.notices.push(text),
        });
        if let Some(view) = &view {
            let dropouts = self.devices.dropouts();
            let timing = self.devices.timing();
            view.update(cx, |w, cx| {
                w.set_dropouts(dropouts, cx);
                w.set_timing(timing, cx);
            });
        }
        update
    }
}
