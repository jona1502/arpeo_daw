use std::collections::HashSet;
use std::path::PathBuf;

use super::*;

fn paths(list: &[&str]) -> Vec<PathBuf> {
    list.iter().map(PathBuf::from).collect()
}

fn rows(entries: &[SubEntry]) -> Vec<&SubRow> {
    entries
        .iter()
        .filter_map(|e| match e {
            SubEntry::Row(r) => Some(r),
            SubEntry::Separator => None,
        })
        .collect()
}

#[test]
fn projects_are_listed_newest_first_with_a_clear_entry_below_a_line() {
    let list = paths(&["/m/Neu/Neu.arpeo", "/m/Alt/Alt.rustdaw"]);
    let entries = entries(&list, &HashSet::new());
    let r = rows(&entries);
    assert_eq!(r[0].label, "Neu.arpeo");
    assert_eq!(r[1].label, "Alt.rustdaw");
    assert_eq!(r[0].action, SubAction::OpenRecent(list[0].clone()));
    assert_eq!(r[0].hint.as_deref(), Some("/m/Neu/Neu.arpeo"));
    assert_eq!(r[2].label, "Clear list");
    assert_eq!(r[2].action, SubAction::ClearRecent);
    assert_eq!(entries[2], SubEntry::Separator);
}

#[test]
fn a_missing_file_is_dimmed_and_says_so() {
    let list = paths(&["/m/a/a.arpeo"]);
    let missing: HashSet<PathBuf> = list.iter().cloned().collect();
    let entries = entries(&list, &missing);
    let row = rows(&entries)[0];
    assert_eq!(row.label, "a.arpeo (missing)");
    assert!(row.dimmed);
    assert_eq!(row.action, SubAction::MissingRecent(list[0].clone()));
}

#[test]
fn equal_names_show_different_folders() {
    let list = paths(&[
        "/home/u/eins/Musik/Song/Song.arpeo",
        "/home/u/zwei/Musik/Song/Song.arpeo",
    ]);
    let details = details(&list);
    assert_ne!(details[0], details[1]);
    assert!(details[0].contains("eins"), "{}", details[0]);
    assert!(details[1].contains("zwei"), "{}", details[1]);
}

#[test]
fn long_folders_are_shortened_at_the_front() {
    let long = "x".repeat(120);
    let details = details(&paths(&[&format!("/m/{long}/Song/Song.arpeo")]));
    assert!(details[0].chars().count() <= MAX_DETAIL);
    assert!(details[0].starts_with('…'));
    assert!(details[0].ends_with("/Song"));
}

#[test]
fn an_empty_list_gives_no_entries() {
    assert!(entries(&[], &HashSet::new()).is_empty());
}
