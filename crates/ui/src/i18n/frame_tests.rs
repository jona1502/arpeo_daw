//! Befehle, Menüs und Tastennamen in beiden Sprachen.

use super::*;
use crate::chrome::menu::{Menu, MenuItem, shortcut_text};
use crate::commands::{EDIT_UNDO, MARKER_ADD, default_registry, search};
use crate::shortcuts::{all_groups, key_text};

#[test]
fn every_command_has_its_title_in_the_chosen_language() {
    let _lang = scoped(Lang::En);
    let registry = default_registry();
    let undo = registry.get(EDIT_UNDO).expect("Befehl");
    assert_eq!((undo.title(), undo.category()), ("Undo", "Edit"));
    set(Lang::De);
    assert_eq!((undo.title(), undo.category()), ("Rückgängig", "Bearbeiten"));
}

#[test]
fn the_search_finds_commands_in_both_languages() {
    let registry = default_registry();
    for lang in Lang::ALL {
        let _lang = scoped(lang);
        assert_eq!(search(&registry, "rückgängig").first(), Some(&EDIT_UNDO));
        assert!(search(&registry, "undo").contains(&EDIT_UNDO));
        assert!(search(&registry, "marker setzen").contains(&MARKER_ADD));
        assert!(search(&registry, "add marker").contains(&MARKER_ADD));
    }
}

#[test]
fn menus_and_their_entries_switch_the_language_and_keep_their_ids() {
    let _lang = scoped(Lang::En);
    let names = || Menu::ALL.map(Menu::label);
    assert_eq!(
        names(),
        ["File", "Edit", "View", "Track", "Tools", "Settings"]
    );
    set(Lang::De);
    assert_eq!(
        names(),
        [
            "Datei",
            "Bearbeiten",
            "Ansicht",
            "Spur",
            "Werkzeuge",
            "Einstellungen"
        ]
    );
    assert_eq!(
        Menu::ALL.map(Menu::id),
        ["File", "Edit", "View", "Track", "Tools", "Settings"]
    );
    let first = Menu::Settings.items().first().copied();
    let Some(MenuItem::Command(id)) = first else {
        panic!("{first:?}");
    };
    let title = default_registry().get(id).expect("Befehl").title();
    assert_eq!(Menu::Settings.entry_label(id, title), "Allgemein");
}

#[test]
fn keys_are_named_in_the_chosen_language() {
    let _lang = scoped(Lang::En);
    assert_eq!(key_text("ctrl-shift-p"), "Ctrl+Shift+P");
    assert_eq!(key_text("delete"), "Del");
    assert_eq!(key_text("space"), "Space");
    assert_eq!(key_text("up"), "Arrow up");
    assert_eq!(shortcut_text("ctrl-z"), "Ctrl+Z");
    set(Lang::De);
    assert_eq!(key_text("ctrl-shift-p"), "Strg+Umschalt+P");
    assert_eq!(key_text("delete"), "Entf");
    assert_eq!(key_text("space"), "Leertaste");
    assert_eq!(key_text("up"), "Pfeil hoch");
    assert_eq!(shortcut_text("ctrl-z"), "Strg+Z");
}

#[test]
fn the_shortcut_overview_follows_the_language() {
    let _lang = scoped(Lang::En);
    let registry = default_registry();
    let state = crate::shortcuts::ShortcutsState::new(&registry);
    let titles = || -> Vec<String> { state.visible().into_iter().map(|g| g.title).collect() };
    assert!(titles().iter().any(|t| t == "Timeline"), "{:?}", titles());
    set(Lang::De);
    assert!(titles().iter().any(|t| t == "Zeitleiste"), "{:?}", titles());
    assert_eq!(state.visible(), all_groups(&registry));
}
