//! Spaltenbreiten der Spurliste auf der Song Seite: die Wahl des Nutzers, die Automatik bei
//! wenig Platz ([`crate::song::column_fit`]) und was ein Klick oder Ziehen dagegen setzt.

use gpui::{Bounds, Context, Pixels};

use super::SongPage;
use crate::design::IO_W;
use crate::song::column_fit::{Fit, fit, list_budget};
use crate::song::track_layout::{ColumnWidths, Shown};
use crate::song::track_view::{TrackView, TrackViewMode};

const NONE: Shown = Shown {
    inserts: false,
    sends: false,
};

/// Sitzungszustand der Automatik. Nichts davon wird gemerkt.
pub(super) struct AutoColumns {
    /// Stufe des letzten Zeichnens, für die Hysterese.
    step: Option<usize>,
    /// Fensterbreite des letzten Zeichnens, 0 vor dem ersten.
    window_w: f32,
    /// Spalten, die ein Klick trotz Platzmangel zeigt.
    pub(super) forced: Shown,
    /// Nach dem Ziehen einer Grenze: die Spalten, die dabei zu sehen waren. Die gezogenen
    /// Breiten gelten, bis sich Fenster oder Seite ändern.
    pub(super) dragged: Option<Shown>,
}

impl Default for AutoColumns {
    fn default() -> Self {
        Self {
            step: None,
            window_w: 0.0,
            forced: NONE,
            dragged: None,
        }
    }
}

impl SongPage {
    /// Die Spalten nach der Automatik. `None` auf der Beat Seite und vor dem ersten Zeichnen.
    fn auto_fit(&self, forced: Shown, step: Option<usize>) -> Option<Fit> {
        if self.compact {
            return None;
        }
        let budget = list_budget(self.avail_w(), self.auto.window_w)?;
        let wanted = self.shown_view().shown();
        let cols = ColumnWidths {
            io: self.wanted_io(),
            ..self.cols
        };
        Some(fit(cols, wanted, forced, budget, step))
    }

    /// Breite der Spalte I/O, wenn Platz ist: nur neben den Spalten großer Zeilen, nicht in
    /// der Seitenleiste und nicht auf der Beat Seite.
    pub(super) fn wanted_io(&self) -> f32 {
        if !self.compact && self.shown_view().mode == TrackViewMode::Columns {
            IO_W
        } else {
            0.0
        }
    }

    /// Die Spaltenbreiten, wie sie jetzt gezeichnet werden: ausgeblendete Spalten 0 breit.
    /// Die gemerkten Breiten ändert das nicht.
    pub fn column_widths(&self) -> ColumnWidths {
        let wanted = self.shown_view().shown();
        let held = self.auto.dragged.filter(|_| !self.compact);
        let shown = match held {
            Some(held) => Shown {
                inserts: held.inserts && wanted.inserts,
                sends: held.sends && wanted.sends,
            },
            None => match self.auto_fit(self.auto.forced, self.auto.step) {
                Some(fit) => return fit.widths,
                None => wanted,
            },
        };
        // Beim Ziehen bleibt I/O so, wie es beim Greifen war.
        let io = if held.is_some() && self.cols.io <= 0.0 {
            0.0
        } else {
            self.wanted_io()
        };
        ColumnWidths { io, ..self.cols }
            .clamped_shown(shown, self.avail_w())
            .visible(shown)
    }

    /// Welche Spalten gerade zu sehen sind.
    pub(super) fn drawn_columns(&self) -> Shown {
        let w = self.column_widths();
        Shown {
            inserts: w.inserts > 0.0,
            sends: w.sends > 0.0,
        }
    }

    /// Die Ansicht für die Schalter: eine automatisch ausgeblendete Spalte steht auf "aus".
    pub(super) fn toggle_view(&self) -> TrackView {
        let mut view = self.view;
        if view.toggles_active() {
            let drawn = self.drawn_columns();
            view.inserts &= drawn.inserts;
            view.sends &= drawn.sends;
        }
        view
    }

    /// Übernimmt die beim Zeichnen gemessene Seite und Fensterbreite. Gibt zurück, ob sich
    /// dadurch etwas an der Darstellung ändert.
    pub(super) fn measured(&mut self, page: Bounds<Pixels>, window_w: f32) -> bool {
        let before = self.column_widths();
        let resized =
            self.page_bounds.get().size.width != page.size.width || self.auto.window_w != window_w;
        self.page_bounds.set(page);
        self.auto.window_w = window_w;
        if resized {
            self.auto.dragged = None;
        }
        // Reicht der Platz auch ohne Klick, ist der Klick erledigt.
        if let Some(natural) = self.auto_fit(NONE, None) {
            let forced = &mut self.auto.forced;
            let done_i = forced.inserts && natural.widths.inserts > 0.0;
            let done_s = forced.sends && natural.widths.sends > 0.0;
            forced.inserts &= !done_i;
            forced.sends &= !done_s;
            if done_i || done_s {
                self.auto.step = None;
            }
        }
        if let Some(fit) = self.auto_fit(self.auto.forced, self.auto.step) {
            self.auto.step = Some(fit.step);
        }
        resized || before != self.column_widths()
    }

    /// Schaltet die Spalte INSERTS ein oder aus. In der Seitenleiste wirkt der Schalter nicht.
    pub fn toggle_inserts_column(&mut self, cx: &mut Context<Self>) {
        let (view, drawn) = (self.view, self.drawn_columns());
        if !view.toggles_active() {
            return;
        }
        // Automatisch ausgeblendet: der Klick holt die Spalte her, die Wahl bleibt.
        let hidden = view.inserts && !drawn.inserts && !self.compact;
        let on = hidden || !view.inserts;
        self.auto.forced.inserts = on;
        self.auto.dragged = None;
        self.change_track_view(
            TrackView {
                inserts: on,
                ..view
            },
            cx,
        );
        cx.notify();
    }

    /// Schaltet die Spalte SENDS ein oder aus. In der Seitenleiste wirkt der Schalter nicht.
    pub fn toggle_sends_column(&mut self, cx: &mut Context<Self>) {
        let (view, drawn) = (self.view, self.drawn_columns());
        if !view.toggles_active() {
            return;
        }
        let hidden = view.sends && !drawn.sends && !self.compact;
        let on = hidden || !view.sends;
        self.auto.forced.sends = on;
        self.auto.dragged = None;
        self.change_track_view(TrackView { sends: on, ..view }, cx);
        cx.notify();
    }
}
