//! Welche Insert und Send Plätze die Song Seite zeigt (A-E, F-J oder A-J) und wie hoch die
//! großen Zeilen dafür sind (ADR 0092).
//!
//! A-E oder A-J ist eine Einstellung der Oberfläche und steht in [`TrackView`], F-J gilt nur
//! für die Sitzung.

use super::*;

/// Das Fenster zur gemerkten Wahl.
fn remembered(all: bool) -> SlotWindow {
    if all { SlotWindow::All } else { SlotWindow::AE }
}

/// Die gemerkte Wahl nach einem Klick auf `window`: F-J ändert sie nicht.
fn choice_after(window: SlotWindow, before: bool) -> bool {
    match window {
        SlotWindow::AE => false,
        SlotWindow::All => true,
        SlotWindow::FJ => before,
    }
}

impl SongPage {
    /// Fenster der Insert Spalte.
    pub fn insert_window(&self) -> SlotWindow {
        self.insert_window
    }

    /// Fenster der Send Spalte.
    pub fn send_window(&self) -> SlotWindow {
        self.send_window
    }

    /// Schaltet die Insert Spalte auf ein anderes Fenster um und meldet eine geänderte Wahl.
    pub fn set_insert_window(&mut self, window: SlotWindow, cx: &mut Context<Self>) {
        let inserts_all = choice_after(window, self.view.inserts_all);
        self.change_track_view(
            TrackView {
                inserts_all,
                ..self.view
            },
            cx,
        );
        if self.insert_window != window {
            self.insert_window = window;
            self.sync_row_height(cx);
            cx.notify();
        }
    }

    /// Schaltet die Send Spalte auf ein anderes Fenster um und meldet eine geänderte Wahl.
    pub fn set_send_window(&mut self, window: SlotWindow, cx: &mut Context<Self>) {
        let sends_all = choice_after(window, self.view.sends_all);
        self.change_track_view(
            TrackView {
                sends_all,
                ..self.view
            },
            cx,
        );
        if self.send_window != window {
            self.send_window = window;
            self.sync_row_height(cx);
            cx.notify();
        }
    }

    /// Die Ansicht wechselte von `old`: die Fenster folgen einer geänderten Wahl, sonst bleibt
    /// F-J stehen. Die Zeilenhöhe folgt auch den Schaltern und der Seitenleiste.
    pub(super) fn follow_slot_choice(&mut self, old: TrackView, cx: &mut Context<Self>) {
        if old.inserts_all != self.view.inserts_all {
            self.insert_window = remembered(self.view.inserts_all);
        }
        if old.sends_all != self.view.sends_all {
            self.send_window = remembered(self.view.sends_all);
        }
        self.sync_row_height(cx);
    }

    /// Ein anderes Projekt: F-J verfällt, die gemerkte Wahl gilt. Den Stand der Zeitleiste
    /// gibt der Aufrufer weiter.
    pub(super) fn reset_slot_windows(&mut self) {
        self.insert_window = remembered(self.view.inserts_all);
        self.send_window = remembered(self.view.sends_all);
        self.collapsed.set_tall(self.needs_tall_rows());
    }

    /// Ob eine gezeigte Spalte zehn Plätze untereinander hat. Spalten, die nur aus
    /// Platzmangel zu sind, zählen mit: die Höhe springt beim Ändern der Breite nicht.
    fn needs_tall_rows(&self) -> bool {
        let shown = self.view.shown();
        (shown.inserts && self.insert_window == SlotWindow::All)
            || (shown.sends && self.send_window == SlotWindow::All)
    }

    /// Gibt Spurliste und Zeitleiste die neue Zeilenhöhe, wenn sie sich ändert.
    fn sync_row_height(&mut self, cx: &mut Context<Self>) {
        let tall = self.needs_tall_rows();
        if self.collapsed.set_tall(tall) {
            self.refresh_lane_rows(cx);
        }
    }
}
