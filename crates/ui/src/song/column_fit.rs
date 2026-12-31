//! Wie die Spalten INSERTS und SENDS nachgeben, wenn die Zeitleiste sonst zu schmal wird
//! (reine Logik ohne gpui).
//!
//! Die Zeitleiste behält mindestens die Hälfte der Fensterbreite. Reicht der Platz nicht, werden
//! die Spalten erst schmaler, dann kompakt (nur die Anzahl) und zuletzt ausgeblendet: erst SENDS,
//! dann INSERTS. Das ist nur Darstellung: die Wahl des Nutzers und die gemerkten Breiten bleiben.

use super::track_layout::{
    ColumnWidths, MIN_INSERTS_W, MIN_SENDS_W, MIN_TIMELINE_W, MIN_TRACK_W, Shown,
};

/// Breite einer kompakten Spalte, sie zeigt nur die Anzahl ("0 Inserts").
pub const COMPACT_COL_W: f32 = 76.0;
/// So viel Platz muss zusätzlich frei sein, bevor eine Spalte zurückkommt. Verhindert Flackern
/// an der Grenze.
pub const HYSTERESIS: f32 = 24.0;
/// Anteil der Fensterbreite, den die Zeitleiste behält.
const TIMELINE_SHARE: f32 = 0.5;

/// Breite, die die Spurliste höchstens bekommt: `avail` ist der Platz für Liste und Zeitleiste,
/// `window_w` die Fensterbreite. `None`, solange eins von beiden unbekannt ist.
pub fn list_budget(avail: f32, window_w: f32) -> Option<f32> {
    let known = |w: f32| w.is_finite() && w > 0.0;
    (known(avail) && known(window_w))
        .then(|| avail - (window_w * TIMELINE_SHARE).max(MIN_TIMELINE_W))
}

/// Wie eine Spalte gezeigt wird.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Full,
    Compact,
    Hidden,
}

/// Die Stufen des Nachgebens: (INSERTS, SENDS).
const STEPS: [(Mode, Mode); 5] = [
    (Mode::Full, Mode::Full),
    (Mode::Full, Mode::Compact),
    (Mode::Compact, Mode::Compact),
    (Mode::Compact, Mode::Hidden),
    (Mode::Hidden, Mode::Hidden),
];

/// Ergebnis von [`fit`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    /// Stufe des Nachgebens, 0 heißt beide Spalten voll. Geht als `prev` in den nächsten Aufruf.
    pub step: usize,
    /// Die Breiten zum Zeichnen: ausgeblendet 0, kompakt [`COMPACT_COL_W`].
    pub widths: ColumnWidths,
}

/// Passt die Spalten in `budget`. `wanted` ist die Wahl des Nutzers, `forced` sind Spalten, die
/// ein ausdrücklicher Klick trotz Platzmangel voll zeigt, `prev` die bisherige Stufe.
pub fn fit(
    cols: ColumnWidths,
    wanted: Shown,
    forced: Shown,
    budget: f32,
    prev: Option<usize>,
) -> Fit {
    let at_least = |w: f32, min: f32| if w.is_finite() { w.max(min) } else { min };
    let stored = ColumnWidths {
        track: at_least(cols.track, MIN_TRACK_W),
        inserts: at_least(cols.inserts, MIN_INSERTS_W),
        sends: at_least(cols.sends, MIN_SENDS_W),
        io: cols.io,
    };
    let mode = |step: Mode, wanted: bool, forced: bool| match (wanted, forced) {
        (false, _) => Mode::Hidden,
        (true, true) => Mode::Full,
        (true, false) => step,
    };
    let modes = |step: usize| {
        let (i, s) = STEPS[step];
        (
            mode(i, wanted.inserts, forced.inserts),
            mode(s, wanted.sends, forced.sends),
        )
    };
    let width = |mode: Mode, full: f32| match mode {
        Mode::Full => full,
        Mode::Compact => COMPACT_COL_W,
        Mode::Hidden => 0.0,
    };
    let need = |step: usize| {
        let (i, s) = modes(step);
        stored.track + width(i, MIN_INSERTS_W) + width(s, MIN_SENDS_W)
    };
    let last = STEPS.len() - 1;
    let step = (0..last)
        .find(|&step| {
            let margin = match prev {
                Some(prev) if step < prev => HYSTERESIS,
                _ => 0.0,
            };
            need(step) + margin <= budget
        })
        .unwrap_or(last);
    let (i, s) = modes(step);
    let mut widths = ColumnWidths {
        track: stored.track,
        inserts: width(i, stored.inserts),
        sends: width(s, stored.sends),
        io: stored.io,
    };
    let mut excess = widths.total() - budget;
    for (mode, col, min) in [
        (s, &mut widths.sends, MIN_SENDS_W),
        (i, &mut widths.inserts, MIN_INSERTS_W),
    ] {
        if mode == Mode::Full && excess > 0.0 {
            let cut = excess.min(*col - min);
            *col -= cut;
            excess -= cut;
        }
    }
    // TRACK gibt erst nach, wenn die anderen Spalten schon alles gegeben haben.
    if step == last && excess > 0.0 {
        widths.track = (widths.track - excess).max(MIN_TRACK_W);
    }
    Fit { step, widths }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::{INSERTS_W, IO_W, SENDS_W, TRACK_NAME_W};

    const NONE: Shown = Shown {
        inserts: false,
        sends: false,
    };

    /// Die Wahl der großen Zeile: alle Spalten in ihrer Standardbreite.
    fn big() -> ColumnWidths {
        ColumnWidths {
            io: IO_W,
            ..ColumnWidths::default()
        }
    }

    fn auto(budget: f32, prev: Option<usize>) -> Fit {
        fit(big(), Shown::ALL, NONE, budget, prev)
    }

    /// TRACK, INSERTS, SENDS, I/O.
    fn widths(f: Fit) -> (f32, f32, f32, f32) {
        let w = f.widths;
        (w.track, w.inserts, w.sends, w.io)
    }

    const ALL_W: f32 = TRACK_NAME_W + INSERTS_W + SENDS_W + IO_W;

    #[test]
    fn the_budget_leaves_half_the_window_to_the_timeline() {
        assert_eq!(list_budget(1036.0, 1280.0), Some(396.0));
        assert_eq!(list_budget(0.0, 1280.0), None);
        assert_eq!(list_budget(1036.0, f32::NAN), None);
        // Winzige Fenster: die Zeitleiste behält ihre Mindestbreite.
        assert_eq!(list_budget(500.0, 300.0), Some(300.0));
    }

    #[test]
    fn enough_room_keeps_the_chosen_widths() {
        assert_eq!(
            widths(auto(716.0, None)),
            (TRACK_NAME_W, INSERTS_W, SENDS_W, IO_W)
        );
    }

    #[test]
    fn io_gets_narrower_first_then_sends_then_inserts() {
        let w = |budget| widths(auto(budget, None));
        let io = IO_W - 10.0;
        assert_eq!(w(ALL_W - 10.0), (TRACK_NAME_W, INSERTS_W, SENDS_W, io));
        let sends = SENDS_W - (38.0 - (IO_W - NARROW_IO_W));
        assert_eq!(
            w(ALL_W - 38.0),
            (TRACK_NAME_W, INSERTS_W, sends, NARROW_IO_W)
        );
        let narrow = TRACK_NAME_W + NARROW_INSERTS_W + NARROW_SENDS_W + NARROW_IO_W;
        assert_eq!(
            w(narrow),
            (TRACK_NAME_W, NARROW_INSERTS_W, NARROW_SENDS_W, NARROW_IO_W)
        );
    }

    #[test]
    fn then_io_closes_then_sends_then_inserts() {
        let w = |budget| widths(auto(budget, None));
        // Ohne I/O haben die anderen wieder ihre volle Breite.
        assert_eq!(w(500.0), (TRACK_NAME_W, INSERTS_W, SENDS_W, 0.0));
        // 1280 px mit offenem Browser: die Inserts bleiben.
        assert_eq!(w(396.0), (TRACK_NAME_W, INSERTS_W, 0.0, 0.0));
        assert_eq!(w(340.0), (TRACK_NAME_W, 101.0, 0.0, 0.0));
        assert_eq!(w(300.0), (TRACK_NAME_W, 0.0, 0.0, 0.0));
        assert_eq!(w(100.0), (MIN_TRACK_W, 0.0, 0.0, 0.0));
    }

    #[test]
    fn a_column_comes_back_only_with_some_spare_room() {
        let need = TRACK_NAME_W + NARROW_INSERTS_W + NARROW_SENDS_W;
        let hidden = auto(need - 1.0, None);
        assert_eq!(hidden.widths.sends, 0.0);
        let still = auto(need + 1.0, Some(hidden.step));
        assert_eq!(still.widths.sends, 0.0);
        let back = auto(need + HYSTERESIS, Some(still.step));
        assert!(back.widths.sends >= NARROW_SENDS_W);
        // Und geht erst wieder, wenn es wirklich nicht mehr passt.
        assert_eq!(auto(need, Some(back.step)).step, back.step);
        // Dieselbe Eingabe mit der eigenen Stufe ändert nichts.
        assert_eq!(auto(need + 1.0, Some(still.step)), still);
    }

    #[test]
    fn an_explicit_click_beats_the_automatic() {
        let forced = Shown {
            inserts: false,
            sends: true,
        };
        let f = fit(big(), Shown::ALL, forced, 300.0, None);
        assert_eq!(
            widths(f),
            (300.0 - NARROW_SENDS_W, 0.0, NARROW_SENDS_W, 0.0)
        );
    }

    #[test]
    fn unwanted_columns_stay_hidden() {
        let wanted = Shown {
            inserts: false,
            sends: true,
        };
        let f = fit(big(), wanted, NONE, 2000.0, None);
        assert_eq!(widths(f), (TRACK_NAME_W, 0.0, SENDS_W, IO_W));
        // Ohne I/O (Seitenleiste) bleibt es auch mit viel Platz weg.
        let f = fit(ColumnWidths::default(), Shown::ALL, NONE, 2000.0, None);
        assert_eq!(f.widths.io, 0.0);
    }
}
