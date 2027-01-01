//! Macht Regler von Effekten, Master und Plugins zu Undo Schritten (siehe
//! [`crate::param_undo`]) und setzt ihre Werte nach Undo und Redo.

use crate::i18n::WindowsMsg;
use gpui::{DispatchPhase, canvas};
use rustdaw_model::AutoTarget;

use super::record::{insert_target, plugin_target};
use super::*;
use crate::midi_learn::ControlTarget;
use crate::param_undo::{Names, Outside, RecordedEdit, ValueChange, ValueEdit};
use crate::timeline::autolane_edit::RecordLaneEdit;

impl Shell {
    /// Ein Regler eines Effekts hat den neuen Wert `value`, vorher stand er bei `from`. Merkt
    /// den Schritt, die Aufnahme von Automation und die Engine bekommen den Wert.
    pub(super) fn effect_changed(
        &mut self,
        key: Key,
        kind: FxKind,
        index: usize,
        from: Option<f32>,
        value: f32,
        cx: &mut Context<Self>,
    ) {
        self.meters.note_knob(kind);
        // Zuerst die Aufnahme: danach steht fest, ob sie diesen Regler schreibt.
        self.rec_insert(key, kind, index, value, cx);
        if let Some(from) = from {
            let target = ControlTarget::Effect { key, kind, index };
            let lane = insert_target(key, kind, index);
            self.note_value(target, lane, f64::from(from), f64::from(value), cx);
        }
        self.state.set_insert_param(key, kind, index, value);
    }

    /// Die Master Lautstärke stand bei `from`, jetzt gilt die der Leiste.
    pub(super) fn note_master(&mut self, from: f32, cx: &mut Context<Self>) {
        let to = self.chrome.master_db;
        self.note_value(
            ControlTarget::MasterVolume,
            Some(AutoTarget::MasterVolume),
            f64::from(from),
            f64::from(to),
            cx,
        );
    }

    /// Ein Parameter eines Plugins hat im Fenster der Oberfläche den Wert `to` bekommen.
    pub(super) fn note_plugin(
        &mut self,
        instance: u64,
        param: u32,
        from: Option<f64>,
        to: f64,
        cx: &mut Context<Self>,
    ) {
        let Some(from) = from else {
            return;
        };
        let lane = plugin_target(self.song_page.read(cx).project(), instance, param);
        let target = ControlTarget::Plugin { instance, param };
        self.note_value(target, lane, from, to, cx);
    }

    fn note_value(
        &mut self,
        target: ControlTarget,
        lane: Option<AutoTarget>,
        from: f64,
        to: f64,
        cx: &mut Context<Self>,
    ) {
        if from == to {
            return;
        }
        let change = ValueChange { target, from, to };
        let names = self.value_names(target, cx);
        let project = self.song_page.read(cx).project();
        match lane.filter(|&lane| self.rec.writes(project, lane)) {
            Some(lane) => self.state.values.ride(lane, change, names),
            None => self.state.values.note(change, names, Instant::now()),
        }
    }

    fn value_names(&self, target: ControlTarget, cx: &App) -> Names {
        let window = match target {
            ControlTarget::Effect { key, .. } => Some(key),
            _ => None,
        };
        let title = window
            .and_then(|key| effect_logic::info(self.song_page.read(cx).project(), key))
            .map(|info| info.title);
        let param = self.midi_label(target, cx).unwrap_or_default();
        let window = title.unwrap_or_else(|| param.clone());
        Names {
            param: WindowsMsg::ChangeStep { name: &param }.text(),
            window: WindowsMsg::ChangeStep { name: &window }.text(),
        }
    }

    /// "Zurücksetzen" hat die Regler des Fensters von `before` auf ihre Vorgabe gestellt, ein
    /// Undo Schritt.
    pub(super) fn record_reset(
        &mut self,
        key: Key,
        kind: FxKind,
        before: &[f32],
        cx: &mut Context<Self>,
    ) {
        let after = self.effects.values().values(key, kind);
        let changes: Vec<_> = before
            .iter()
            .zip(after)
            .enumerate()
            .filter(|&(_, (&from, to))| from != to)
            .map(|(index, (&from, to))| ValueChange {
                target: ControlTarget::Effect { key, kind, index },
                from: f64::from(from),
                to: f64::from(to),
            })
            .collect();
        if changes.is_empty() {
            return;
        }
        let project = self.song_page.read(cx).project();
        let title = effect_logic::info(project, key).map_or_else(String::new, |i| i.title);
        self.state.record(ValueEdit {
            label: WindowsMsg::ResetStep { name: &title }.text(),
            changes,
        });
        cx.notify();
    }

    /// Eine aufgenommene Strecke der Automation: ihr Schritt nimmt auch die Regler zurück, die
    /// sie geschrieben haben.
    pub(super) fn record_lane(&mut self, lane: RecordLaneEdit) {
        match self.state.values.take_riding(lane.0.after.target) {
            Some(values) => self.state.record(RecordedEdit { lane, values }),
            None => self.state.record(lane),
        }
    }

    /// Regler, deren Aufnahme ohne Strecke endete, bekommen ihren eigenen Schritt. Aufzurufen,
    /// wenn alle fertigen Strecken angekommen sind.
    pub(super) fn settle_values(&mut self, cx: &mut Context<Self>) {
        let project = self.song_page.read(cx).project();
        let rec = &self.rec;
        let orphans = self
            .state
            .values
            .take_orphans(|lane| rec.writes(project, lane));
        for edit in orphans {
            self.state.record(edit);
            cx.notify();
        }
    }

    /// Setzt nach Undo oder Redo, was außerhalb des Projekts liegt.
    pub(super) fn apply_outside(&mut self, outside: Outside, cx: &mut Context<Self>) {
        if let Some(db) = outside.master_db {
            // Die Engine hat den Befehl schon mit dem Schritt bekommen.
            let _ = self.chrome.set_master_db(db);
            self.show_master(cx);
        }
        for (instance, param, value) in outside.plugins {
            let target = ControlTarget::Plugin { instance, param };
            if target.exists(self.song_page.read(cx).project()) {
                self.plugin_instances.set_param(instance, param, value);
                cx.notify();
            }
        }
    }

    /// Die linke Maustaste wurde gedrückt oder losgelassen. Beides beendet die laufenden
    /// Bewegungen an Effekten, Master und Plugins, nicht die eines Controllers an Fader und Pan.
    fn pointer_held(&mut self, held: bool, cx: &mut Context<Self>) {
        let before = self.state.history().revision();
        self.state.finish_values();
        self.state.values.set_held(held);
        self.rec_pointer(held, cx);
        if self.state.history().revision() != before {
            cx.notify();
        }
    }

    /// Sieht die linke Maustaste im ganzen Fenster, auch über den schwebenden Fenstern, die die
    /// Ereignisse darunter verdecken. Muss vor allen Bedienelementen gezeichnet werden.
    pub(super) fn pointer_watch(cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let shell = cx.entity();
        canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                let pressed = shell.clone();
                window.on_mouse_event(move |e: &MouseDownEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture && e.button == MouseButton::Left {
                        pressed.update(cx, |s, cx| s.pointer_held(true, cx));
                    }
                });
                let released = shell.clone();
                window.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture && e.button == MouseButton::Left {
                        released.update(cx, |s, cx| s.pointer_held(false, cx));
                    }
                });
                let moved = shell.clone();
                window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                    // Die Taste wurde außerhalb des Fensters losgelassen.
                    if phase == DispatchPhase::Capture
                        && e.pressed_button != Some(MouseButton::Left)
                        && moved.read(cx).state.values.held()
                    {
                        moved.update(cx, |s, cx| s.pointer_held(false, cx));
                    }
                });
            },
        )
        .absolute()
        .size_0()
    }
}

#[cfg(test)]
#[path = "param_undo_tests.rs"]
mod tests;
