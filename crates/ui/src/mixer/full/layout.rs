//! Maße des Vollbild Mixers ohne gpui: Kanalzug, Abschnitte, Fader Höhe und dB Skala.
//!
//! Die Werte folgen dem Entwurf. Die Breite eines Kanalzugs ist fest, die Höhe füllt den Platz
//! über dem unteren Bereich: erst mehr Insert und Send Zeilen (bis alle belegten Plätze zu sehen
//! sind), dann eine längere Fader Bahn. Die Rechnung dafür ist [`fit`].

use crate::design::{TITLEBAR_H, TRANSPORT_H};
use crate::mixer::db_to_position;
use crate::mixer::full::filter::{Rows, Sections};
use rustdaw_model::{Project, SEND_SLOTS, Slot, TrackId};

/// Breite eines Kanalzugs.
pub const STRIP_W: f32 = 122.0;
/// Abstand zwischen zwei Kanalzügen.
pub const STRIP_GAP: f32 = 4.0;
/// Höhe der oberen Leiste mit Reitern und Filtern.
pub const SUBBAR_H: f32 = 48.0;
/// Rand um die Kanalzüge.
pub const AREA_PAD: f32 = 10.0;
/// Innenabstand oben und unten im Kanalzug.
pub const STRIP_PAD: f32 = 8.0;
/// Abstand zwischen den Abschnitten eines Kanalzugs.
pub const SECTION_GAP: f32 = 6.0;
/// Kopfzeile mit Farbe und Name.
pub const HEADER_H: f32 = 28.0;
/// Feld für Eingang oder Ausgang.
pub const IO_H: f32 = 22.0;
/// Zeile der Insert Liste.
pub const INSERT_ROW_H: f32 = 20.0;
/// Zeile der Send Liste.
pub const SEND_ROW_H: f32 = 20.0;
/// Abstand zwischen zwei Zeilen einer Liste.
pub const ROW_GAP: f32 = 3.0;
/// Beschriftung "Sends" über der Send Liste.
pub const SECTION_LABEL_H: f32 = 14.0;
/// Pan Regler mit Beschriftung darunter.
pub const PAN_BLOCK_H: f32 = 46.0;
/// Durchmesser des Pan Reglers.
pub const PAN_KNOB: f32 = 28.0;
/// Feld mit dem Pegel in dB.
pub const READOUT_H: f32 = 22.0;
/// Zeile mit M, S und R.
pub const BUTTONS_H: f32 = 24.0;
/// Kleinste Fader Bahn, darunter scrollt der Bereich senkrecht.
pub const FADER_MIN_H: f32 = 90.0;
/// So viele Insert Plätze hat eine Spur.
pub const INSERT_SLOTS: usize = 10;
/// So viele Insert Zeilen und Send Zeilen kommen vor allen weiteren, damit keine der beiden
/// Listen verschwindet.
const INSERTS_FIRST: usize = 3;
const SENDS_FIRST: usize = 2;
/// Kleinster Abstand zweier Beschriftungen der dB Skala.
pub const MIN_TICK_GAP: f32 = 11.0;
/// Die Marken der Skala neben dem Fader von oben nach unten, wie im Entwurf.
pub const FADER_TICKS_DB: [f32; 10] = [
    6.0,
    0.0,
    -6.0,
    -12.0,
    -18.0,
    -24.0,
    -30.0,
    -36.0,
    -48.0,
    f32::NEG_INFINITY,
];

/// Höhe einer Liste mit `rows` Zeilen der Höhe `row_h`, fehlende Liste 0.
pub fn list_height(rows: Rows, row_h: f32) -> f32 {
    let n = match rows {
        Rows::Hidden => 0,
        Rows::Compact(n) => n,
        Rows::All => INSERT_SLOTS,
    };
    if n == 0 {
        return 0.0;
    }
    n as f32 * row_h + (n - 1) as f32 * ROW_GAP
}

/// Höhe aller festen Teile eines Kanalzugs ohne Fader Bahn.
pub fn fixed_height(sections: Sections) -> f32 {
    // Kopf, Eingang und Ausgang, Pan, Pegelfeld, Fader und Knöpfe gibt es immer.
    let mut parts = 6;
    let mut h = HEADER_H + 2.0 * IO_H + ROW_GAP + PAN_BLOCK_H + READOUT_H + BUTTONS_H;
    if sections.inserts != Rows::Hidden {
        parts += 1;
        h += list_height(sections.inserts, INSERT_ROW_H);
    }
    if sections.sends != Rows::Hidden {
        parts += 1;
        h += SECTION_LABEL_H + list_height(sections.sends, SEND_ROW_H);
    }
    h + 2.0 * STRIP_PAD + (parts - 1) as f32 * SECTION_GAP
}

/// Höhe für die Kanalzüge bei einem Fenster der Höhe `viewport_h` und einem unteren Bereich der
/// Höhe `lower_h`: ohne Titel- und Transportleiste, obere Leiste und Rand. Nie negativ.
pub fn area_height(viewport_h: f32, lower_h: f32) -> f32 {
    let h = viewport_h - TITLEBAR_H - TRANSPORT_H - SUBBAR_H - 2.0 * AREA_PAD - lower_h;
    if h.is_finite() { h.max(0.0) } else { 0.0 }
}

/// Wie viele Zeilen die Kanalzüge gern zeigen würden. Alle Züge bekommen dieselbe Aufteilung,
/// damit Sends und Fader auf einer Linie liegen, es zählt der Zug mit den meisten Zeilen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Demand {
    /// Belegte Insert Plätze und "+", höchstens [`INSERT_SLOTS`].
    pub inserts: usize,
    /// Sends und "+", höchstens [`SEND_SLOTS`].
    pub sends: usize,
}

/// Der Bedarf der Spuren `visible`. `can_add` sagt, ob eine Spur ein "+" für Sends zeigt.
pub fn demand(
    project: &Project,
    visible: &[TrackId],
    can_add: impl Fn(&rustdaw_model::Track) -> bool,
) -> Demand {
    let mut d = Demand::default();
    for track in visible.iter().filter_map(|&id| project.track(id)) {
        let filled = track.inserts.iter().filter(|s| **s != Slot::Empty).count();
        let inserts = filled + usize::from(filled < track.inserts.len());
        let sends = track.sends.iter().filter(|s| s.target.is_some()).count();
        let sends = sends + usize::from(can_add(track));
        d.inserts = d.inserts.max(inserts.min(INSERT_SLOTS));
        d.sends = d.sends.max(sends.min(SEND_SLOTS));
    }
    d
}

/// Aufteilung der Höhe `area_h` auf die Abschnitte `base` eines Reiters: die Zeilenzahlen der
/// Listen und die Länge der Fader Bahn.
///
/// Kompakte Listen wachsen Zeile für Zeile bis zu ihrem Bedarf: erst drei Inserts, dann zwei
/// Sends, dann die übrigen Inserts und Sends. Was bleibt, bekommt der Fader, mindestens
/// [`FADER_MIN_H`] (dann scrollt der Bereich).
pub fn fit(area_h: f32, base: Sections, demand: Demand) -> (Sections, f32) {
    let area_h = if area_h.is_finite() { area_h } else { 0.0 };
    let mut out = base;
    // Reiter Sends und Routing: alle Sends, ohne Kürzen.
    if base.sends == Rows::All {
        out.sends = Rows::Compact(demand.sends.max(1));
    }
    if let (Rows::Compact(max_i), Rows::Compact(max_s)) = (base.inserts, base.sends) {
        let want_i = demand.inserts.clamp(1, max_i.max(1));
        let want_s = demand.sends.min(max_s);
        let (mut i, mut s) = (1, want_s.min(1));
        let fits = |i: usize, s: usize| {
            let sections = Sections {
                inserts: Rows::Compact(i),
                sends: Rows::Compact(s),
                ..base
            };
            fixed_height(sections) + FADER_MIN_H <= area_h
        };
        while i < want_i.min(INSERTS_FIRST) && fits(i + 1, s) {
            i += 1;
        }
        while s < want_s.min(SENDS_FIRST) && fits(i, s + 1) {
            s += 1;
        }
        while i < want_i && fits(i + 1, s) {
            i += 1;
        }
        while s < want_s && fits(i, s + 1) {
            s += 1;
        }
        out.inserts = Rows::Compact(i);
        out.sends = Rows::Compact(s);
    }
    let fader = (area_h - fixed_height(out)).max(FADER_MIN_H);
    (out, fader)
}

/// Eine Marke der dB Skala.
#[derive(Clone, Debug, PartialEq)]
pub struct FaderTick {
    /// Pegel der Marke, die unterste ist minus unendlich.
    pub db: f32,
    /// Abstand von der Oberkante der Bahn.
    pub y: f32,
    /// Beschriftung: "6", "0", "-12", "-∞".
    pub label: String,
}

/// Beschriftung einer Marke: ganze dB ohne Plus, minus unendlich als "-∞".
pub fn tick_label(db: f32) -> String {
    if db.is_finite() {
        // Als ganze Zahl gibt es kein -0.
        format!("{}", db.round() as i32)
    } else {
        "-∞".to_string()
    }
}

/// Die Marken für eine Bahn der Höhe `height` auf der Kennlinie des Faders. Von oben nach
/// unten fällt jede Marke weg, die näher als `min_gap` an der vorigen liegt. "-∞" bleibt
/// immer und verdrängt bei Bedarf die Marke darüber.
pub fn fader_ticks(height: f32, min_gap: f32) -> Vec<FaderTick> {
    if !(height.is_finite() && height > 0.0) {
        return Vec::new();
    }
    let tick = |db: f32| FaderTick {
        db,
        y: (1.0 - db_to_position(db)) * height,
        label: tick_label(db),
    };
    let Some((&last, rest)) = FADER_TICKS_DB.split_last() else {
        return Vec::new();
    };
    let mut kept: Vec<FaderTick> = Vec::new();
    for &db in rest {
        let t = tick(db);
        if kept.last().is_none_or(|k| t.y - k.y >= min_gap) {
            kept.push(t);
        }
    }
    let bottom = tick(last);
    // "-∞" bleibt, die Marken darüber weichen, nur die oberste nie.
    while kept.len() > 1 && kept.last().is_some_and(|k| bottom.y - k.y < min_gap) {
        kept.pop();
    }
    kept.push(bottom);
    kept
}

/// Breite von `count` Kanalzügen samt Abständen.
pub fn strips_width(count: usize) -> f32 {
    if count == 0 {
        return 0.0;
    }
    count as f32 * STRIP_W + (count - 1) as f32 * STRIP_GAP
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mixer::full::filter::{MixerTab, sections};

    #[test]
    fn lists_grow_with_rows_and_vanish_when_hidden() {
        assert_eq!(list_height(Rows::Hidden, 20.0), 0.0);
        assert_eq!(list_height(Rows::Compact(1), 20.0), 20.0);
        assert_eq!(
            list_height(Rows::Compact(3), 20.0),
            3.0 * 20.0 + 2.0 * ROW_GAP
        );
        assert_eq!(
            list_height(Rows::All, 20.0),
            list_height(Rows::Compact(INSERT_SLOTS), 20.0)
        );
        assert_eq!(list_height(Rows::Compact(0), 20.0), 0.0);
    }

    #[test]
    fn fixed_height_counts_every_part() {
        let c = sections(MixerTab::Channels);
        let expected = 2.0 * STRIP_PAD
            + HEADER_H
            + 2.0 * IO_H
            + ROW_GAP
            + list_height(c.inserts, INSERT_ROW_H)
            + SECTION_LABEL_H
            + list_height(c.sends, SEND_ROW_H)
            + PAN_BLOCK_H
            + READOUT_H
            + BUTTONS_H
            + 7.0 * SECTION_GAP;
        assert!((fixed_height(c) - expected).abs() < 1e-3);
    }

    #[test]
    fn area_is_the_window_minus_bars_and_lower_area_and_never_negative() {
        let bars = TITLEBAR_H + TRANSPORT_H + SUBBAR_H + 2.0 * AREA_PAD;
        assert!((area_height(941.0, 0.0) - (941.0 - bars)).abs() < 1e-3);
        assert!((area_height(941.0, 200.0) - (741.0 - bars)).abs() < 1e-3);
        assert_eq!(area_height(10.0, 0.0), 0.0);
        assert_eq!(area_height(f32::NAN, 0.0), 0.0);
    }

    const FULL: Demand = Demand {
        inserts: 10,
        sends: 3,
    };

    /// Zeilen der Listen und Fader Bahn im Reiter Channels bei Fenster und unterem Bereich.
    fn channels(viewport: f32, lower: f32) -> (usize, usize, f32) {
        let (s, fader) = fit(
            area_height(viewport, lower),
            sections(MixerTab::Channels),
            FULL,
        );
        match (s.inserts, s.sends) {
            (Rows::Compact(i), Rows::Compact(n)) => (i, n, fader),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn rows_come_first_then_the_fader_at_every_height() {
        for lower in [0.0, 160.0] {
            let (i720, s720, f720) = channels(720.0, lower);
            let (i1000, s1000, f1000) = channels(1000.0, lower);
            let (i1400, s1400, f1400) = channels(1400.0, lower);
            assert_eq!((i1000, s1000), (10, 3), "{lower}");
            assert_eq!((i1400, s1400), (10, 3), "{lower}");
            assert!(i720 <= i1000 && s720 <= s1000);
            assert!(f1400 > f1000, "{lower}");
            assert!(f720 >= FADER_MIN_H && f1000 >= FADER_MIN_H);
        }
        let (i, s, fader) = channels(720.0, 0.0);
        assert!((2..10).contains(&i) && s >= 2, "{i} {s}");
        // Gekürzt wird nur, wenn keine weitere Zeile passt.
        assert!(fader - FADER_MIN_H < INSERT_ROW_H + ROW_GAP, "{fader}");
    }

    #[test]
    fn strip_and_fader_fill_the_area_exactly() {
        let area = area_height(1000.0, 0.0);
        let (s, fader) = fit(area, sections(MixerTab::Channels), FULL);
        assert!((fixed_height(s) + fader - area).abs() < 1e-3);
    }

    #[test]
    fn a_tiny_area_keeps_one_row_and_the_smallest_fader() {
        let (s, fader) = fit(0.0, sections(MixerTab::Channels), FULL);
        assert_eq!((s.inserts, s.sends), (Rows::Compact(1), Rows::Compact(1)));
        assert_eq!(fader, FADER_MIN_H);
        assert_eq!(
            fit(f32::NAN, sections(MixerTab::Inserts), FULL).1,
            FADER_MIN_H
        );
    }

    #[test]
    fn the_other_tabs_show_every_row() {
        let area = area_height(1000.0, 0.0);
        let (inserts, _) = fit(area, sections(MixerTab::Inserts), FULL);
        assert_eq!(inserts.inserts, Rows::All);
        for tab in [MixerTab::Sends, MixerTab::Routing] {
            let (s, fader) = fit(area, sections(tab), FULL);
            assert_eq!((s.inserts, s.sends), (Rows::Hidden, Rows::Compact(3)));
            assert!((fixed_height(s) + fader - area).abs() < 1e-3);
        }
    }

    #[test]
    fn demand_takes_the_busiest_strip() {
        use rustdaw_model::{Rgb, Track, TrackKind};
        let mut p = Project::new("T");
        let mut ids = Vec::new();
        for (filled, sends) in [(3, 0), (7, 2), (10, 1)] {
            let id = p.next_track_id();
            let mut t = Track::new(id, "T", Rgb(1, 2, 3), TrackKind::Audio);
            for slot in t.inserts.iter_mut().take(filled) {
                *slot = Slot::built_in("EQ");
            }
            for send in t.sends.iter_mut().take(sends) {
                send.target = Some(TrackId(99));
            }
            p.tracks.push(t);
            ids.push(id);
        }
        let d = demand(&p, &ids[..2], |_| true);
        assert_eq!(
            d,
            Demand {
                inserts: 8,
                sends: 3
            }
        );
        assert_eq!(demand(&p, &ids, |_| false).inserts, 10);
        assert_eq!(demand(&p, &[], |_| true), Demand::default());
    }

    #[test]
    fn tick_labels_match_the_design() {
        assert_eq!(tick_label(6.0), "6");
        assert_eq!(tick_label(0.0), "0");
        assert_eq!(tick_label(-0.0), "0");
        assert_eq!(tick_label(-48.0), "-48");
        assert_eq!(tick_label(f32::NEG_INFINITY), "-∞");
        assert_eq!(tick_label(f32::NAN), "-∞");
    }

    #[test]
    fn tall_fader_shows_every_tick_on_the_fader_curve() {
        let ticks = fader_ticks(400.0, MIN_TICK_GAP);
        let labels: Vec<_> = ticks.iter().map(|t| t.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "6", "0", "-6", "-12", "-18", "-24", "-30", "-36", "-48", "-∞"
            ]
        );
        assert_eq!(ticks[0].y, 0.0);
        assert!((ticks[1].y - 100.0).abs() < 1e-3, "0 dB bei drei Vierteln");
        assert_eq!(ticks[9].y, 400.0);
        for t in &ticks[..9] {
            assert!((t.y - (1.0 - db_to_position(t.db)) * 400.0).abs() < 1e-3);
        }
    }

    #[test]
    fn short_fader_drops_crowded_ticks_but_keeps_minus_infinity() {
        let labels: Vec<_> = fader_ticks(120.0, 11.0)
            .into_iter()
            .map(|t| t.label)
            .collect();
        assert_eq!(labels, ["6", "0", "-6", "-12", "-24", "-36", "-∞"]);
        // Ganz eng: "-∞" verdrängt die Marke darüber.
        let tight: Vec<_> = fader_ticks(20.0, 11.0)
            .into_iter()
            .map(|t| t.label)
            .collect();
        assert_eq!(tight.first().map(String::as_str), Some("6"));
        assert_eq!(tight.last().map(String::as_str), Some("-∞"));
        assert!(tight.len() <= 2);
    }

    #[test]
    fn odd_heights_give_no_ticks() {
        assert!(fader_ticks(0.0, 11.0).is_empty());
        assert!(fader_ticks(f32::NAN, 11.0).is_empty());
        assert!(fader_ticks(-5.0, 11.0).is_empty());
    }

    #[test]
    fn strips_width_counts_gaps_between() {
        assert_eq!(strips_width(0), 0.0);
        assert_eq!(strips_width(1), STRIP_W);
        assert_eq!(strips_width(3), 3.0 * STRIP_W + 2.0 * STRIP_GAP);
    }
}
