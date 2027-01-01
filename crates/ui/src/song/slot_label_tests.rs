//! Insert Plätze heißen 1 bis 10, Send Plätze A bis J (ADR 0092), an jeder Stelle, die einen
//! Platz benennt.

use rustdaw_model::{AutoTarget, Project, Rgb, Send, Slot, Track, TrackId, TrackKind};

use crate::mixer::layout::slot_rows;
use crate::popup::effect_logic::{self, InsertOwner, effect_place, effect_title};
use crate::popup::send::send_title;
use crate::popup::track_settings_logic;
use crate::settings::slot_choice_label;
use crate::song::slot_choice::{SlotColumn, slot_label};
use crate::song::track_list::SlotWindow;
use crate::timeline::lane_target::describe;
use crate::timeline::plugin_params::PluginParams;

const NUMBERS: [&str; 10] = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "10"];
const LETTERS: [&str; 10] = ["A", "B", "C", "D", "E", "F", "G", "H", "I", "J"];

/// Eine Spur mit einem EQ auf jedem Insert Platz und einem Send auf jedem Send Platz.
fn full() -> (Project, TrackId) {
    let mut p = Project::new("t");
    let bus = p.next_track_id();
    p.tracks
        .push(Track::new(bus, "Hall", Rgb(1, 2, 3), TrackKind::Bus));
    let id = p.next_track_id();
    let mut track = Track::new(id, "Bass", Rgb(1, 2, 3), TrackKind::Audio);
    for slot in &mut track.inserts {
        *slot = Slot::built_in("EQ");
    }
    for send in &mut track.sends {
        *send = Send {
            target: Some(bus),
            ..Send::default()
        };
    }
    p.tracks.push(track);
    (p, id)
}

#[test]
fn one_function_labels_insert_and_send_slots() {
    for slot in 0..10 {
        assert_eq!(slot_label(SlotColumn::Inserts, slot), NUMBERS[slot]);
        assert_eq!(slot_label(SlotColumn::Sends, slot), LETTERS[slot]);
    }
    for column in [SlotColumn::Inserts, SlotColumn::Sends] {
        assert_eq!(slot_label(column, 10), "?");
        assert_eq!(slot_label(column, usize::MAX), "?");
    }
}

#[test]
fn the_windows_name_their_slots() {
    let texts = |column| SlotWindow::ALL.map(|w| w.text(column));
    assert_eq!(texts(SlotColumn::Inserts), ["1-5", "6-10", "1-10"]);
    assert_eq!(texts(SlotColumn::Sends), ["A-E", "F-J", "A-J"]);
    // Die Kennungen bleiben.
    assert_eq!(
        SlotWindow::ALL.map(SlotWindow::label),
        ["A-E", "F-J", "A-J"]
    );
    assert_eq!(slot_choice_label(SlotColumn::Inserts, false), "1-5");
    assert_eq!(slot_choice_label(SlotColumn::Inserts, true), "1-10");
    assert_eq!(slot_choice_label(SlotColumn::Sends, true), "A-J");
}

#[test]
fn no_insert_is_labelled_with_a_letter() {
    let (p, id) = full();
    let track = p.track(id).expect("Spur");
    let settings = track_settings_logic::info(&p, id, false, false).expect("Fenster");
    let rows: Vec<_> = [SlotWindow::AE, SlotWindow::FJ]
        .into_iter()
        .flat_map(|window| slot_rows(track, window))
        .collect();
    let params = PluginParams::default();
    for slot in 0..10 {
        let number = NUMBERS[slot];
        assert_eq!(rows[slot].label, number);
        assert_eq!(settings.inserts[slot].label, number);
        assert_eq!(
            effect_place("Bass", slot),
            format!("Bass \u{b7} Insert {number}")
        );
        assert_eq!(
            effect_title("Bass", slot, "EQ"),
            format!("Bass \u{b7} Insert {number} \u{b7} EQ")
        );
        let info = effect_logic::info(&p, (InsertOwner::Track(id), slot)).expect("Effekt");
        assert_eq!(info.slot, Some(number));
        let insert = AutoTarget::Insert {
            track: id,
            slot: slot as u8,
            param: rustdaw_model::ParamId(0),
        };
        let lane = describe(&p, &params, insert).label;
        assert!(lane.starts_with(&format!("{number} EQ")), "{lane}");
    }
}

#[test]
fn sends_keep_their_letters() {
    let (p, id) = full();
    let settings = track_settings_logic::info(&p, id, false, false).expect("Fenster");
    let params = PluginParams::default();
    for slot in 0..10 {
        let letter = LETTERS[slot];
        assert_eq!(settings.sends[slot].label, letter);
        assert_eq!(
            send_title("Bass", slot),
            format!("Bass \u{b7} Send {letter}")
        );
        let send = AutoTarget::Send {
            track: id,
            slot: slot as u8,
        };
        let lane = describe(&p, &params, send).label;
        assert_eq!(lane, format!("Send {letter} \u{2192} Hall"));
    }
}

#[test]
fn effect_names_in_undo_labels_follow_the_language() {
    use crate::history::Edit;
    use crate::i18n::{Lang, scoped};
    let _lang = scoped(Lang::En);
    let edit = crate::mixer::full::insert_move::ReorderSlotEdit {
        owner: crate::popup::effect_logic::InsertOwner::Master,
        name: "Master".into(),
        plugin: "Kanal E".into(),
        other: Some("X Brumm".into()),
        from: 0,
        to: 1,
    };
    assert_eq!(edit.label(), "Swap Channel E with X Hum in Master");
}
