//! Die Latenzzeile ohne und mit gpui (ADR 0086): Summe, Format, Warnfarbe, Platz.

use rustdaw_model::Slot;

use super::*;
use crate::design::{TRACK_BIG_ROW_H, TRACK_TALL_ROW_H};
use crate::popup::effect_logic::InsertOwner;
use crate::song::column_fit::NARROW_IO_W;

fn chain(effects: &[(&str, f32)], live: bool) -> ChainLatency {
    ChainLatency {
        effects: effects
            .iter()
            .map(|&(n, ms)| (n.to_owned().into(), ms))
            .collect(),
        project_ms: None,
        live,
    }
}

#[test]
fn milliseconds_have_one_decimal_below_a_hundred() {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    for (ms, want) in [
        (0.0, "0 ms"),
        (0.5, "0,5 ms"),
        (22.66, "22,7 ms"),
        (99.94, "99,9 ms"),
        (99.97, "100 ms"),
        (170.6, "171 ms"),
    ] {
        assert_eq!(ms_text(ms), want);
    }
}

#[test]
fn the_sum_counts_every_used_slot_and_an_empty_chain_shows_nothing() {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let mut slots: [Slot; 10] = Default::default();
    assert_eq!(
        read(&slots, InsertOwner::Master, &|_| 5.0, None, false).label(),
        None,
        "ohne Effekt"
    );
    slots[0] = Slot::built_in("Tune");
    slots[3] = Slot::built_in("EQ");
    slots[7] = Slot::built_in("Comp");
    let ms =
        |(_, slot): (InsertOwner, usize)| [20.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 2.7, 0.0, 0.0][slot];
    let got = read(&slots, InsertOwner::Master, &ms, Some(24.7), false);
    assert_eq!(got.total(), 22.7);
    assert_eq!(got.label().as_deref(), Some("Lat 22,7 ms"));
    assert_eq!(
        got.tip(),
        "Latenz der Effekte dieser Spur\nTune: 20,0 ms\nEQ: 0 ms\nComp: 2,7 ms\n\
         Zusammen: 22,7 ms\nDer Ausgleich verzögert das ganze Projekt um 24,7 ms"
    );
}

#[test]
fn ten_milliseconds_warn_only_while_the_input_is_heard_or_armed() {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    assert!(chain(&[("Tune", 20.0)], true).warns());
    assert!(chain(&[("A", 6.0), ("B", 4.0)], true).warns());
    assert!(!chain(&[("A", 9.9)], true).warns());
    assert!(!chain(&[("Tune", 20.0)], false).warns());
    assert!(chain(&[("Tune", 20.0)], true).tip().contains("beim Singen"));
    assert!(
        !chain(&[("Tune", 20.0)], false)
            .tip()
            .contains("beim Singen")
    );
}

#[test]
fn the_line_is_the_first_to_go() {
    assert!(fits(NARROW_IO_W, TRACK_BIG_ROW_H));
    assert!(fits(NARROW_IO_W, TRACK_TALL_ROW_H));
    assert!(!fits(NARROW_IO_W, TRACK_BIG_ROW_H - 8.0), "zu niedrig");
    assert!(!fits(70.0, TRACK_BIG_ROW_H), "zu schmal");
}
