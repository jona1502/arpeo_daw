//! Maße und Reihenfolge der Plugin Reihe unten im Vollbild Mixer, ohne gpui (ADR 0097).

use std::ops::Range;

use rustdaw_model::Slot;

use crate::fx_params::{Control, FxKind};
use crate::mixer::full::filter::{MixerTab, Rows, Sections, sections};
use crate::mixer::full::inspector_state::main_params;
use crate::mixer::full::layout::{FADER_MIN_H, area_height, fixed_height};

/// Höhe des Griffs an der oberen Kante.
pub const HANDLE_H: f32 = 6.0;
/// Höhe der Kopfzeile, zugeklappt ist sie alles, was bleibt.
pub const HEAD_H: f32 = 34.0;
/// Dasselbe in der flachen Reihe.
pub const COMPACT_HEAD_H: f32 = 28.0;
/// Rand neben und unter den Karten.
pub const ROW_PAD: f32 = 8.0;
/// Rand unter den Karten der flachen Reihe.
pub const COMPACT_ROW_PAD: f32 = 4.0;
/// Höhe des offenen Bereichs ohne gemerkte Höhe.
pub const DEFAULT_H: f32 = 250.0;
/// Niedriger ist die Reihe flach: keine Kurven, kleine Regler.
pub const FULL_H: f32 = 170.0;
/// Kleinste Höhe des offenen Bereichs, die flachen Karten passen ganz.
pub const COMPACT_H: f32 = 128.0;
/// So viel Höhe behalten die Kanalzüge, wenn man die Reihe selbst höher zieht.
const DRAGGED_STRIPS_H: f32 = 220.0;
/// So viele Insert Zeilen zeigen die Kanalzüge mindestens, solange man nicht selbst zieht.
const KEPT_ROWS: usize = 3;
/// Abstand zwischen zwei Karten.
pub const CARD_GAP: f32 = 8.0;
/// Innenabstand einer Karte.
pub const CARD_PAD: f32 = 8.0;
/// Breite eines Reglers einer Karte.
pub const KNOB_CELL_W: f32 = 72.0;
/// Breite der Lücke eines freien Platzes.
pub const GAP_W: f32 = 18.0;
/// Breite der "+" Karte.
pub const ADD_W: f32 = 64.0;
/// So viele Regler zeigt eine Karte höchstens.
const CARD_KNOBS: usize = 3;
/// Breite einer Karte mit Kurve oder Absenkung, mindestens.
const CURVE_W: f32 = 196.0;
/// Breite einer Karte ohne Anzeige, mindestens.
const PLAIN_W: f32 = 140.0;
/// Breite der Karte eines Plugins.
const PLUGIN_W: f32 = 160.0;

/// Ein Teil der Reihe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChainItem {
    /// Die Karte des belegten Platzes.
    Card(usize),
    /// Ein freier Platz zwischen belegten.
    Gap(usize),
    /// Die "+" Karte, sie setzt in diesen Platz ein.
    Add(usize),
}

/// Zahl der belegten Plätze.
pub fn plugin_count(slots: &[Slot]) -> usize {
    slots.iter().filter(|s| !matches!(s, Slot::Empty)).count()
}

/// Die Teile der Reihe von links nach rechts: bis zum letzten Effekt Karten und Lücken in der
/// Reihenfolge der Plätze, dann "+" für den nächsten freien Platz (sonst den ersten). Ist alles
/// belegt, fehlt die "+" Karte.
pub fn items(slots: &[Slot]) -> Vec<ChainItem> {
    let empty = |i: usize| matches!(slots.get(i), Some(Slot::Empty));
    let end = slots
        .iter()
        .rposition(|s| !matches!(s, Slot::Empty))
        .map_or(0, |i| i + 1);
    let mut out: Vec<ChainItem> = (0..end)
        .map(|i| match empty(i) {
            true => ChainItem::Gap(i),
            false => ChainItem::Card(i),
        })
        .collect();
    let next = (end..slots.len())
        .find(|&i| empty(i))
        .or_else(|| (0..end).find(|&i| empty(i)));
    out.extend(next.map(ChainItem::Add));
    out
}

/// Die Engine Indizes der Regler einer Karte: die wichtigsten, beim EQ die
/// Gains unten, in der Mitte und oben.
pub fn card_params(kind: FxKind) -> Vec<usize> {
    let knob = |i: &usize| {
        kind.param(*i)
            .is_some_and(|p| matches!(p.control, Control::Knob(_)))
    };
    let main = main_params(kind).filter(knob);
    if kind == FxKind::Eq {
        let all: Vec<usize> = main.collect();
        return [0, 2, 4]
            .iter()
            .filter_map(|&i| all.get(i).copied())
            .collect();
    }
    main.take(CARD_KNOBS).collect()
}

/// Breite der Karte des Platzes: eingebaute Effekte nach Reglern und Anzeige, alles andere wie
/// ein Plugin. `shows` sagt, ob die Art eine Kurve oder Absenkung hat.
pub fn card_width(slot: &Slot, shows: impl FnOnce(FxKind) -> bool) -> f32 {
    let kind = match slot {
        Slot::Plugin {
            name,
            external: None,
            ..
        } => FxKind::from_name(name),
        _ => None,
    };
    let Some(kind) = kind else {
        return PLUGIN_W;
    };
    let base = if shows(kind) { CURVE_W } else { PLAIN_W };
    let knobs = card_params(kind).len() as f32 * KNOB_CELL_W + 2.0 * CARD_PAD;
    base.max(knobs)
}

/// Die Teile mit den Breiten `widths` (mit [`CARD_GAP`] dazwischen), die im Ausschnitt ab
/// `scrolled` (Pixel vom linken Ende) der Breite `view` zu sehen sind.
pub fn visible(widths: &[f32], scrolled: f32, view: f32) -> Range<usize> {
    let mut x = 0.0;
    let (mut first, mut last) = (widths.len(), widths.len());
    for (i, w) in widths.iter().enumerate() {
        if first == widths.len() && x + w > scrolled {
            first = i;
        }
        if x >= scrolled + view {
            last = i;
            break;
        }
        x += w + CARD_GAP;
    }
    first..last.max(first)
}

/// So hoch sind die Kanalzüge mit [`KEPT_ROWS`] Insert Zeilen, einem Send und der kleinsten
/// Fader Bahn.
pub fn strips_need() -> f32 {
    let sections = Sections {
        inserts: Rows::Compact(KEPT_ROWS),
        sends: Rows::Compact(1),
        ..sections(MixerTab::Channels)
    };
    fixed_height(sections) + FADER_MIN_H
}

/// Die Höhe des offenen Bereichs in einem Fenster der Höhe `viewport_h`: die gewünschte, so
/// weit die Kanalzüge darüber ihre Zeilen und den Fader behalten. Wer die Reihe in diesem
/// Fenster selbst gezogen hat (`dragged`), darf sie höher machen.
pub fn clamp_height(wanted: f32, viewport_h: f32, dragged: bool) -> f32 {
    let wanted = if wanted.is_finite() {
        wanted
    } else {
        DEFAULT_H
    };
    let keep = if dragged {
        DRAGGED_STRIPS_H
    } else {
        strips_need()
    };
    let max = area_height(viewport_h, 0.0) - keep;
    wanted.clamp(COMPACT_H, max.max(COMPACT_H))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slots(occupied: &[usize]) -> Vec<Slot> {
        let mut out = vec![Slot::Empty; 10];
        for &i in occupied {
            out[i] = Slot::built_in("Comp");
        }
        out
    }

    #[test]
    fn gaps_stay_between_effects_and_plus_takes_the_next_free_slot() {
        use ChainItem::{Add, Card, Gap};
        assert_eq!(items(&slots(&[])), [Add(0)]);
        assert_eq!(
            items(&slots(&[1, 3])),
            [Gap(0), Card(1), Gap(2), Card(3), Add(4)]
        );
        let end = items(&slots(&[9]));
        assert_eq!(end.last(), Some(&Add(0)), "hinten belegt: der erste freie");
        let all: Vec<usize> = (0..10).collect();
        assert_eq!(items(&slots(&all)).len(), 10);
    }

    #[test]
    fn a_card_shows_at_most_three_knobs_the_eq_low_mid_and_high() {
        assert_eq!(card_params(FxKind::Eq), [2, 8, 14]);
        assert_eq!(card_params(FxKind::Compressor), [0, 1, 2]);
        assert_eq!(card_params(FxKind::Limiter).len(), 2);
    }

    #[test]
    fn a_card_is_wide_enough_for_its_knobs() {
        let eq = card_width(&Slot::built_in("EQ"), |_| true);
        assert!(eq >= 3.0 * KNOB_CELL_W);
        let unknown = card_width(&Slot::built_in("Nichts"), |_| true);
        assert_eq!(unknown, PLUGIN_W);
    }

    #[test]
    fn only_cards_inside_the_view_are_visible() {
        let w = [100.0; 10];
        assert_eq!(visible(&w, 0.0, 300.0), 0..3);
        assert_eq!(visible(&w, 0.0, 325.0), 0..4);
        let x = 5.0 * (100.0 + CARD_GAP);
        assert_eq!(visible(&w, x, 100.0), 5..6);
        assert_eq!(visible(&w, 1_000_000.0, 100.0), 10..10);
        assert_eq!(visible(&[], 0.0, 100.0), 0..0);
    }

    #[test]
    fn the_height_keeps_rows_and_fader_of_the_strips() {
        assert_eq!(clamp_height(250.0, 1000.0, false), 250.0);
        assert_eq!(clamp_height(10.0, 1000.0, false), COMPACT_H);
        let low = clamp_height(250.0, 720.0, false);
        assert!((COMPACT_H..FULL_H).contains(&low), "{low}");
        assert!(area_height(720.0, low) >= strips_need());
        // Selbst gezogen darf sie höher sein.
        assert_eq!(clamp_height(250.0, 720.0, true), 250.0);
        assert!(clamp_height(2000.0, 720.0, true) <= area_height(720.0, DRAGGED_STRIPS_H));
        assert_eq!(clamp_height(250.0, 100.0, false), COMPACT_H);
        assert_eq!(clamp_height(f32::NAN, 1000.0, false), DEFAULT_H);
    }
}
