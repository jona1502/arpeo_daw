//! Tests dazu, wie die Spalten der Spurliste bei wenig Platz nachgeben.

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::{INSERTS_W, SENDS_W, TRACK_NAME_W};

    const NONE: Shown = Shown {
        inserts: false,
        sends: false,
    };

    fn auto(budget: f32, prev: Option<usize>) -> Fit {
        fit(ColumnWidths::default(), Shown::ALL, NONE, budget, prev)
    }

    fn widths(f: Fit) -> (f32, f32, f32) {
        (f.widths.track, f.widths.inserts, f.widths.sends)
    }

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
            (TRACK_NAME_W, INSERTS_W, SENDS_W)
        );
    }

    #[test]
    fn sends_get_narrower_before_inserts() {
        let (t, i, s) = widths(auto(596.0, None));
        assert_eq!(
            (t, i, s),
            (TRACK_NAME_W, INSERTS_W, 596.0 - TRACK_NAME_W - INSERTS_W)
        );
        let (t, i, s) = widths(auto(500.0, None));
        assert_eq!((t, i, s), (TRACK_NAME_W, 151.0, MIN_SENDS_W));
    }

    #[test]
    fn then_compact_then_hidden_sends_first() {
        assert_eq!(
            widths(auto(430.0, None)),
            (TRACK_NAME_W, INSERTS_W.min(115.0), COMPACT_COL_W)
        );
        assert_eq!(
            widths(auto(396.0, None)),
            (TRACK_NAME_W, COMPACT_COL_W, COMPACT_COL_W)
        );
        assert_eq!(
            widths(auto(376.0, None)),
            (TRACK_NAME_W, COMPACT_COL_W, 0.0)
        );
        assert_eq!(widths(auto(300.0, None)), (TRACK_NAME_W, 0.0, 0.0));
        assert_eq!(widths(auto(100.0, None)), (MIN_TRACK_W, 0.0, 0.0));
    }

    #[test]
    fn a_column_comes_back_only_with_some_spare_room() {
        let need = TRACK_NAME_W + 2.0 * COMPACT_COL_W;
        let hidden = auto(need - 1.0, None);
        assert_eq!(hidden.widths.sends, 0.0);
        let still = auto(need + 1.0, Some(hidden.step));
        assert_eq!(still.widths.sends, 0.0);
        let back = auto(need + HYSTERESIS, Some(still.step));
        assert_eq!(back.widths.sends, COMPACT_COL_W);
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
        let f = fit(ColumnWidths::default(), Shown::ALL, forced, 300.0, None);
        assert_eq!(widths(f), (300.0 - MIN_SENDS_W, 0.0, MIN_SENDS_W));
    }

    #[test]
    fn unwanted_columns_stay_hidden() {
        let wanted = Shown {
            inserts: false,
            sends: true,
        };
        let f = fit(ColumnWidths::default(), wanted, NONE, 2000.0, None);
        assert_eq!(widths(f), (TRACK_NAME_W, 0.0, SENDS_W));
    }
}
