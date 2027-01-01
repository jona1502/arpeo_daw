//! Unterspuren sichtbar (ADR 0096), ohne gpui: Reihenfolge, Einklappen, Höhen, Texte, Mixer
//! Züge und Menüs.

use rustdaw_model::{Project, Rgb, Track, TrackId, TrackKind};

use super::*;
use crate::mixer::full::filter::{OutputFilter, visible_strips};
use crate::mixer::strip::{shown_strips, strip_order};
use crate::song::lane_rows::LanesShown;
use crate::song::track_layout::{
    COLLAPSED_ROW_H, Collapsed, LAYER_ROW_H, SlotBase, row_layout, track_blocks,
};
use crate::song::track_list::{ListRow, SlotWindow, list_rows_with};
use crate::song::track_ops::{TrackDrag, TrackMenuItem};
use crate::song::wiring::ordered_project;
use crate::timeline::rows::RowHeights;

const VOCAL: TrackId = TrackId(0);
const TWO: TrackId = TrackId(1);
const THREE: TrackId = TrackId(2);
const DRUMS: TrackId = TrackId(3);

/// Vocal mit den Lagen "Vocal 2" und "Vocal 3", dahinter Drums und die Send Spur Room.
fn family() -> Project {
    let mut p = Project::new("t");
    for (name, kind, parent) in [
        ("Vocal", TrackKind::Audio, None),
        ("Vocal 2", TrackKind::Audio, Some(VOCAL)),
        ("Vocal 3", TrackKind::Audio, Some(VOCAL)),
        ("Drums", TrackKind::Audio, None),
        ("Room", TrackKind::Bus, None),
    ] {
        let id = p.next_track_id();
        let mut track = Track::new(id, name, Rgb(10, 20, 30), kind);
        track.parent = parent;
        p.tracks.push(track);
    }
    p
}

fn rows(p: &Project, shown: &LanesShown) -> Vec<TrackId> {
    list_rows_with(p, shown)
        .into_iter()
        .filter_map(|row| match row {
            ListRow::Track(t) => Some(t.id),
            _ => None,
        })
        .collect()
}

#[test]
fn folding_hides_the_layers_in_list_and_timeline() {
    let p = family();
    let mut shown = LanesShown::default();
    assert_eq!(
        rows(&p, &shown),
        [VOCAL, TWO, THREE, DRUMS, TrackId(4)],
        "Lagen direkt unter ihrer Hauptspur"
    );
    assert!(shown.toggle_layers(VOCAL));
    assert!(shown.layers_folded(VOCAL));
    assert_eq!(rows(&p, &shown), [VOCAL, DRUMS, TrackId(4)]);
    // Die Zeitleiste bekommt dieselben Zeilen.
    let timeline: Vec<TrackId> = ordered_project(&p, &shown)
        .tracks
        .iter()
        .map(|t| t.id)
        .filter(|id| p.track(*id).is_some())
        .collect();
    assert_eq!(timeline, [VOCAL, DRUMS, TrackId(4)]);
    assert!(!shown.toggle_layers(VOCAL));
    assert_eq!(rows(&p, &shown).len(), 5);
}

#[test]
fn a_fold_of_a_vanished_track_is_forgotten() {
    let mut p = family();
    let mut shown = LanesShown::default();
    shown.toggle_layers(VOCAL);
    p.tracks.retain(|t| t.id == DRUMS);
    shown.retain_existing(&p);
    assert!(!shown.layers_folded(VOCAL));
}

#[test]
fn layer_rows_are_lower_and_can_be_dragged_like_any_row() {
    let p = family();
    let mut collapsed = Collapsed::default();
    collapsed.follow_layers(&p);
    assert_eq!(collapsed.row_h(TWO), LAYER_ROW_H);
    assert!(collapsed.row_h(TWO) < collapsed.row_h(VOCAL));
    assert_eq!(collapsed.row_h(DRUMS), collapsed.big_row_h());
    // "A-J" macht nur die anderen Zeilen höher.
    let all = SlotWindow::All;
    collapsed.set_base(SlotBase {
        inserts: all,
        ..SlotBase::default()
    });
    assert_eq!(collapsed.row_h(TWO), LAYER_ROW_H);
    collapsed.set_base(SlotBase::default());
    let heights = row_layout(&p, &collapsed, &LanesShown::default());
    assert_eq!((&heights).height(1), LAYER_ROW_H);
    // Ziehen, die übliche Höhe als Ziel ist wieder keine eigene.
    collapsed.set_height(Some(TWO), Some(120.0));
    assert!(collapsed.is_custom(TWO));
    assert_eq!(collapsed.row_h(TWO), 120.0);
    collapsed.set_height(Some(TWO), Some(LAYER_ROW_H));
    assert!(!collapsed.is_custom(TWO));
    collapsed.toggle(TWO);
    assert_eq!(collapsed.row_h(TWO), COLLAPSED_ROW_H);
}

#[test]
fn the_texts_name_the_main_track() {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let p = family();
    assert_eq!(over_hint(&p, TWO).as_deref(), Some("über Vocal"));
    assert_eq!(over_hint(&p, VOCAL), None);
    assert_eq!(layer_count(&p, VOCAL), 2);
    assert_eq!(layer_count(&p, TWO), 0);
    assert_eq!(fold_label(2, true), "+2");
    assert_eq!(fold_label(2, false), "");
    assert_eq!(
        recording_status(&p, &[TWO]).as_deref(),
        Some("Nimmt auf Vocal 2 auf (Unterspur von Vocal)")
    );
    assert_eq!(
        recording_status(&p, &[TWO, DRUMS]).as_deref(),
        Some("Nimmt auf Vocal 2 auf (Unterspur von Vocal)"),
        "nur Lagen stehen in der Meldung"
    );
    assert_eq!(
        recording_status(&p, &[TWO, THREE]).as_deref(),
        Some("Nimmt auf Vocal 2 und Vocal 3 auf (Unterspuren von Vocal)")
    );
    assert_eq!(recording_status(&p, &[VOCAL]), None);
}

#[test]
fn keys_and_dragging_skip_folded_layers() {
    let p = family();
    let mut shown = LanesShown::default();
    shown.toggle_layers(VOCAL);
    assert_eq!(visible_order(&p, &shown), [VOCAL, DRUMS, TrackId(4)]);
    // Ein Zug zählt trotzdem im ganzen Projekt: die Lücke vor Drums liegt hinter der Familie.
    let collapsed = Collapsed::default();
    let rows = track_blocks(&p, &collapsed, &shown);
    let order = visible_order(&p, &shown);
    let mut drag = TrackDrag::new(DRUMS, 0.0);
    drag.update_in(&p, &order, 500.0, 1.0, &rows);
    assert_eq!(drag.gap(), 0);
    let big = collapsed.big_row_h();
    drag.update_in(&p, &order, 500.0, big + 1.0, &rows);
    assert_eq!(drag.gap(), 3, "vor Drums, hinter den Lagen");
    assert_eq!(drag.marker_line(&p, &order), 1);
}

#[test]
fn mixer_strips_follow_the_fold_and_the_filter() {
    let mut p = family();
    let room = TrackId(4);
    if let Some(t) = p.track_mut(VOCAL) {
        t.output = Some(room);
    }
    let order = strip_order(&p);
    let shown = LanesShown::default();
    assert_eq!(
        shown_strips(&p, order.clone(), shown.folded_layers()),
        order
    );
    let mut folded = LanesShown::default();
    folded.toggle_layers(VOCAL);
    assert_eq!(
        shown_strips(&p, order, folded.folded_layers()),
        [VOCAL, DRUMS, room]
    );
    // Der Ausgangsfilter nimmt die Lagen ihrer Hauptspur mit.
    assert_eq!(
        visible_strips(&p, OutputFilter::Bus(room)),
        [VOCAL, TWO, THREE, room]
    );
}

#[test]
fn the_menu_of_a_layer_offers_only_what_works() {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let items = TrackMenuItem::for_layer(false);
    for wanted in [
        TrackMenuItem::Detach,
        TrackMenuItem::Rename,
        TrackMenuItem::Color,
        TrackMenuItem::Duplicate,
        TrackMenuItem::Delete,
    ] {
        assert!(items.contains(&wanted), "{wanted:?}");
    }
    assert!(!items.contains(&TrackMenuItem::Freeze));
    assert!(!items.contains(&TrackMenuItem::Unfreeze));
    assert_eq!(TrackMenuItem::Detach.label(), "Zur eigenen Spur machen");
    assert_eq!(TrackMenuItem::Delete.text(0), "Löschen");
    assert_eq!(TrackMenuItem::Delete.text(1), "Löschen (mit 1 Unterspur)");
    assert_eq!(TrackMenuItem::Delete.text(2), "Löschen (mit 2 Unterspuren)");
    assert_eq!(TrackMenuItem::Rename.text(2), "Umbenennen");
}

#[test]
fn the_number_of_a_layer_survives_a_short_name() {
    assert_eq!(split_number("Lead Vocal 2"), ("Lead Vocal", " 2"));
    assert_eq!(split_number("Vocal 12"), ("Vocal", " 12"));
    for name in ["Lead Vocal", "808", "Take2", ""] {
        assert_eq!(split_number(name), (name, ""));
    }
}
