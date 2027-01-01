//! "Open Recent" im Menü File durch die ganze Shell.

use gpui::{Bounds, Modifiers, Pixels, point, px, size};

use super::*;
use crate::chrome::menu::Menu;
use crate::chrome::submenu::OPEN_DELAY;
use crate::layout_tests::{assert_inside, bounds, window};

const A: &str = "/projects/A/A.arpeo";
const B: &str = "/projects/B/B.arpeo";

fn setup<'a>(
    cx: &'a mut TestAppContext,
    recent: &[&str],
) -> (Entity<Shell>, &'a mut VisualTestContext, Arc<FakeStore>) {
    let (shell, cx, store) = shell(cx);
    cx.simulate_resize(size(px(1280.0), px(720.0)));
    let list: Vec<PathBuf> = recent.iter().map(PathBuf::from).collect();
    for file in recent {
        put(&store, file, stored("/audio/a.wav"), &[]);
    }
    shell.update(cx, |s, cx| {
        s.prefs.set_recent_projects(&list);
        s.chrome.recent = list.clone();
        cx.notify();
    });
    cx.run_until_parked();
    (shell, cx, store)
}

fn open_file_menu(cx: &mut VisualTestContext) {
    let at = bounds(cx, "menu-File").center();
    cx.simulate_click(at, Modifiers::default());
    cx.run_until_parked();
}

fn click(cx: &mut VisualTestContext, id: &str) {
    let at = bounds(cx, id).center();
    cx.simulate_click(at, Modifiers::default());
    cx.run_until_parked();
}

fn hover(cx: &mut VisualTestContext, id: &str) {
    let at = bounds(cx, id).center();
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.run_until_parked();
}

fn keys(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
}

fn shown(cx: &mut VisualTestContext, id: &'static str) -> Option<Bounds<Pixels>> {
    cx.debug_bounds(id)
}

fn menu(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Option<Menu> {
    shell.read_with(cx, |s, _| s.chrome.open_menu)
}

fn recent(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<PathBuf> {
    shell.read_with(cx, |s, _| s.prefs.recent_projects())
}

/// Wählt "Open Recent" mit der Tastatur: erstes Element, dann bis zum Untermenü.
fn select_open_recent(cx: &mut VisualTestContext) {
    // Neues Projekt, Demo, Öffnen, Open Recent.
    keys(cx, "down down down down");
}

#[gpui::test]
fn the_projects_are_only_in_the_submenu_which_opens_on_click(cx: &mut TestAppContext) {
    let (_, cx, _) = setup(cx, &[A, B]);
    open_file_menu(cx);
    assert!(shown(cx, "menu-open-recent").is_some());
    assert!(shown(cx, "menu-submenu").is_none());
    assert!(shown(cx, "submenu-row-0").is_none());
    click(cx, "menu-open-recent");
    let panel = bounds(cx, "menu-dropdown");
    let sub = bounds(cx, "menu-submenu");
    assert!(
        sub.left() >= panel.right() - px(8.0),
        "rechts daneben: {sub:?}"
    );
    let all = window(cx);
    assert_inside(cx, "menu-submenu", all);
    assert!(bounds(cx, "submenu-row-0").top() < bounds(cx, "submenu-row-1").top());
}

#[gpui::test]
fn the_submenu_opens_after_resting_on_the_row(cx: &mut TestAppContext) {
    let (_, cx, _) = setup(cx, &[A]);
    open_file_menu(cx);
    hover(cx, "menu-open-recent");
    assert!(shown(cx, "menu-submenu").is_none());
    cx.executor().advance_clock(OPEN_DELAY);
    cx.run_until_parked();
    assert!(shown(cx, "menu-submenu").is_some());
}

#[gpui::test]
fn without_projects_the_row_does_nothing(cx: &mut TestAppContext) {
    let (shell, cx, _) = setup(cx, &[]);
    open_file_menu(cx);
    click(cx, "menu-open-recent");
    assert!(shown(cx, "menu-submenu").is_none());
    assert_eq!(menu(&shell, cx), Some(Menu::File));
}

#[gpui::test]
fn the_keyboard_opens_walks_and_closes_the_submenu(cx: &mut TestAppContext) {
    let (shell, cx, store) = setup(cx, &[A, B]);
    open_file_menu(cx);
    select_open_recent(cx);
    keys(cx, "right");
    assert!(shown(cx, "menu-submenu").is_some());
    keys(cx, "left");
    assert!(shown(cx, "menu-submenu").is_none());
    assert_eq!(menu(&shell, cx), Some(Menu::File));
    keys(cx, "right escape");
    assert!(shown(cx, "menu-submenu").is_none());
    assert_eq!(menu(&shell, cx), Some(Menu::File));
    keys(cx, "right down enter");
    assert_eq!(menu(&shell, cx), None);
    assert_eq!(store.state().adopted, vec![PathBuf::from(B)]);
    assert_eq!(recent(&shell, cx)[0], PathBuf::from(B));
}

#[gpui::test]
fn opening_a_recent_project_asks_about_unsaved_changes(cx: &mut TestAppContext) {
    let (shell, cx, store) = setup(cx, &[A]);
    add_track(&shell, cx);
    open_file_menu(cx);
    click(cx, "menu-open-recent");
    click(cx, "submenu-row-0");
    assert!(cx.has_pending_prompt());
    assert!(store.state().adopted.is_empty());
}

#[gpui::test]
fn a_missing_file_can_be_removed_from_the_list(cx: &mut TestAppContext) {
    let (shell, cx, store) = setup(cx, &[A, B]);
    store.state().gone.insert(PathBuf::from(A));
    open_file_menu(cx);
    click(cx, "menu-open-recent");
    click(cx, "submenu-row-0");
    assert!(prompt_text(cx).contains(A));
    answer(cx, "Cancel");
    assert_eq!(recent(&shell, cx).len(), 2);

    open_file_menu(cx);
    click(cx, "menu-open-recent");
    click(cx, "submenu-row-0");
    answer(cx, "Remove from list");
    assert_eq!(recent(&shell, cx), vec![PathBuf::from(B)]);
    assert!(store.state().adopted.is_empty());
}

#[gpui::test]
fn a_file_that_vanished_unnoticed_is_offered_for_removal_too(cx: &mut TestAppContext) {
    let (shell, cx, store) = setup(cx, &[A, B]);
    store.state().gone.insert(PathBuf::from(A));
    store.state().projects.remove(Path::new(A));
    command(&shell, cx, FileCommand::Open(Some(PathBuf::from(A))));
    answer(cx, "Remove from list");
    assert_eq!(recent(&shell, cx), vec![PathBuf::from(B)]);
}

#[gpui::test]
fn clear_list_only_empties_the_list(cx: &mut TestAppContext) {
    let (shell, cx, store) = setup(cx, &[A, B]);
    open_file_menu(cx);
    click(cx, "menu-open-recent");
    // Zeilen 0 und 1, dann die Trennlinie.
    click(cx, "submenu-row-3");
    assert!(recent(&shell, cx).is_empty());
    assert!(!cx.has_pending_prompt());
    assert_eq!(store.state().projects.len(), 2);
    open_file_menu(cx);
    click(cx, "menu-open-recent");
    assert!(shown(cx, "menu-submenu").is_none());
}

#[gpui::test]
fn another_row_closes_the_submenu_but_a_diagonal_move_does_not(cx: &mut TestAppContext) {
    let (_, cx, _) = setup(cx, &[A, B]);
    open_file_menu(cx);
    click(cx, "menu-open-recent");
    let row = bounds(cx, "menu-open-recent");
    let sub = bounds(cx, "menu-submenu");
    let from = point(row.left() + px(100.0), row.center().y);
    cx.simulate_mouse_move(from, None, Modifiers::default());
    // Schräg nach unten rechts über die nächste Zeile.
    let over = point(from.x + px(80.0), row.bottom() + px(10.0));
    assert!(over.x < sub.left());
    cx.simulate_mouse_move(over, None, Modifiers::default());
    cx.run_until_parked();
    assert!(shown(cx, "menu-submenu").is_some());
    let target = bounds(cx, "submenu-row-1").center();
    cx.simulate_mouse_move(target, None, Modifiers::default());
    cx.executor().advance_clock(OPEN_DELAY * 10);
    cx.run_until_parked();
    assert!(shown(cx, "menu-submenu").is_some());

    // Senkrecht auf einen anderen Eintrag.
    let other = point(over.x, row.top() - px(15.0));
    cx.simulate_mouse_move(point(over.x, row.center().y), None, Modifiers::default());
    cx.simulate_mouse_move(other, None, Modifiers::default());
    cx.run_until_parked();
    assert!(shown(cx, "menu-submenu").is_none());
}

#[gpui::test]
fn right_enters_a_submenu_the_mouse_has_opened(cx: &mut TestAppContext) {
    let (shell, cx, store) = setup(cx, &[A, B]);
    open_file_menu(cx);
    click(cx, "menu-open-recent");
    keys(cx, "right down enter");
    assert_eq!(menu(&shell, cx), None);
    assert_eq!(store.state().adopted, vec![PathBuf::from(B)]);
}
