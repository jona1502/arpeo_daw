//! Welche Insert und Send Plätze die Song Seite zeigt (A-E, F-J oder A-J) und wie hoch die
//! großen Zeilen dafür sind (ADR 0092).
//!
//! A-E oder A-J ist eine Einstellung der Oberfläche und steht in [`TrackView`], F-J gilt nur
//! für die Sitzung. Jede Spur und der Master können davon abweichen, das steht in [`Collapsed`]
//! und wird mit den Zeilenhöhen gemerkt. Der Kopf setzt alle auf einmal.

use super::*;
use crate::song::slot_choice::{SlotColumn, has_slots};
use crate::song::track_layout::SlotBase;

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
    /// Fenster der Insert Spalte laut Kopf.
    pub fn insert_window(&self) -> SlotWindow {
        self.insert_window
    }

    /// Fenster der Send Spalte laut Kopf.
    pub fn send_window(&self) -> SlotWindow {
        self.send_window
    }

    /// Das Fenster, das die Zeile (`None` ist der Master) in der Spalte zeigt.
    pub fn track_window(&self, column: SlotColumn, owner: Option<TrackId>) -> SlotWindow {
        self.collapsed.window(column, owner)
    }

    /// Was der Kopf als gewählt zeigt: das Fenster aller Zeilen, `None` wenn sie sich
    /// unterscheiden.
    pub fn header_window(&self, column: SlotColumn) -> Option<SlotWindow> {
        let base = self.base_window(column);
        self.collapsed
            .choices()
            .uniform(&self.project, column, base)
    }

    fn base_window(&self, column: SlotColumn) -> SlotWindow {
        match column {
            SlotColumn::Inserts => self.insert_window,
            SlotColumn::Sends => self.send_window,
        }
    }

    /// Schaltet die Insert Spalte aller Zeilen auf ein anderes Fenster um und meldet eine
    /// geänderte Wahl.
    pub fn set_insert_window(&mut self, window: SlotWindow, cx: &mut Context<Self>) {
        let inserts_all = choice_after(window, self.view.inserts_all);
        self.change_track_view(
            TrackView {
                inserts_all,
                ..self.view
            },
            cx,
        );
        let changed = self.insert_window != window;
        self.insert_window = window;
        self.reset_column(SlotColumn::Inserts, changed, cx);
    }

    /// Schaltet die Send Spalte aller Zeilen auf ein anderes Fenster um und meldet eine
    /// geänderte Wahl.
    pub fn set_send_window(&mut self, window: SlotWindow, cx: &mut Context<Self>) {
        let sends_all = choice_after(window, self.view.sends_all);
        self.change_track_view(
            TrackView {
                sends_all,
                ..self.view
            },
            cx,
        );
        let changed = self.send_window != window;
        self.send_window = window;
        self.reset_column(SlotColumn::Sends, changed, cx);
    }

    /// Der Kopf hat gewählt: die eigenen Wahlen der Spalte verfallen.
    fn reset_column(&mut self, column: SlotColumn, changed: bool, cx: &mut Context<Self>) {
        let cleared = self.collapsed.clear_choices(column);
        if !changed && !cleared {
            return;
        }
        let base = self.slot_base();
        self.collapsed.set_base(base);
        self.follow_row_heights(cx);
        if cleared {
            cx.emit(SongEvent::RowHeights);
        }
    }

    /// Wählt das Fenster einer Zeile (`None` ist der Master). Kein Undo Schritt.
    pub fn set_track_window(
        &mut self,
        column: SlotColumn,
        owner: Option<TrackId>,
        window: SlotWindow,
        cx: &mut Context<Self>,
    ) {
        if !has_slots(&self.project, column, owner) {
            return;
        }
        // Die Wahl des Kopfs ist keine eigene.
        let own = (window != self.base_window(column)).then_some(window);
        if self.collapsed.choices().get(column, owner) == own {
            return;
        }
        self.cancel_height_drag(cx);
        self.collapsed.set_choice(column, owner, own);
        self.follow_row_heights(cx);
        cx.emit(SongEvent::RowHeights);
    }

    /// Ein Klick in der Zeile oder im Menü: schließt das Menü und wählt.
    pub(crate) fn pick_slot_window(
        &mut self,
        column: SlotColumn,
        owner: Option<TrackId>,
        window: SlotWindow,
        cx: &mut Context<Self>,
    ) {
        if owner.is_some() {
            self.menu.take_track();
        } else {
            self.master.auto_menu = None;
        }
        self.set_track_window(column, owner, window, cx);
        cx.notify();
    }

    /// Eine Kopie zeigt dieselben Plätze wie ihre Vorlage. Gibt zurück, ob es etwas zu merken
    /// gibt.
    pub(super) fn copy_slot_windows(&mut self, from: TrackId, to: TrackId) -> bool {
        self.collapsed.copy_choices(from, to)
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
        let base = self.slot_base();
        if self.collapsed.set_base(base) {
            self.follow_row_heights(cx);
        }
    }

    /// Ein anderes Projekt: F-J verfällt, die gemerkte Wahl gilt. Den Stand der Zeitleiste
    /// gibt der Aufrufer weiter.
    pub(super) fn reset_slot_windows(&mut self) {
        self.insert_window = remembered(self.view.inserts_all);
        self.send_window = remembered(self.view.sends_all);
        let base = self.slot_base();
        self.collapsed.set_base(base);
    }

    /// Was der Kopf vorgibt und welche Spalten zu sehen sind.
    fn slot_base(&self) -> SlotBase {
        SlotBase {
            shown: self.view.shown(),
            inserts: self.insert_window,
            sends: self.send_window,
        }
    }

    /// Gibt Spurliste und Zeitleiste die neuen Zeilenhöhen.
    fn follow_row_heights(&mut self, cx: &mut Context<Self>) {
        self.refresh_lane_rows(cx);
        // Niedrigere Zeilen können die Scroll Position der Zeitleiste verkleinern.
        let y = self.timeline.read(cx).scroll_y();
        self.scroll.from_timeline(y);
        cx.notify();
    }
}
