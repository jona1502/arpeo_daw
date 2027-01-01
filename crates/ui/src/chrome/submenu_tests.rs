use super::*;

const SUB: Rect = Rect {
    left: 300.0,
    top: 100.0,
    right: 600.0,
    bottom: 400.0,
};

#[test]
fn the_submenu_goes_right_and_flips_left_without_room() {
    let panel = Rect {
        left: 400.0,
        top: 40.0,
        right: 660.0,
        bottom: 500.0,
    };
    let (x, side) = place(panel, 340.0, 1280.0);
    assert_eq!(side, Side::Right);
    assert!(x >= panel.right - 8.0 && x <= panel.right);
    let (x, side) = place(panel, 340.0, 800.0);
    assert_eq!(side, Side::Left);
    assert!(x + 340.0 <= panel.left + 8.0);
}

#[test]
fn a_diagonal_move_towards_the_submenu_is_recognised_on_both_sides() {
    assert!(heading_to((200.0, 120.0), (220.0, 140.0), SUB));
    assert!(
        !heading_to((200.0, 120.0), (200.0, 150.0), SUB),
        "senkrecht"
    );
    assert!(!heading_to((200.0, 120.0), (180.0, 130.0), SUB), "weg");
    assert!(
        heading_to((700.0, 120.0), (660.0, 150.0), SUB),
        "links aufgeklappt"
    );
}

#[test]
fn a_submenu_row_opens_after_the_delay_and_at_once_on_click() {
    let mut nav = MenuNav::default();
    let (token, delay) = nav.pointer(3, true, (100.0, 100.0), None).expect("Wecker");
    assert_eq!(delay, OPEN_DELAY);
    assert_eq!(nav.open, None);
    assert_eq!(nav.selected, Some(3));
    assert!(
        nav.pointer(3, true, (101.0, 100.0), None).is_none(),
        "ein Wecker reicht"
    );
    assert!(nav.expire(token));
    assert_eq!(nav.open, Some(3));

    let mut nav = MenuNav::default();
    nav.click_submenu(3);
    assert_eq!(nav.open, Some(3));
}

#[test]
fn another_row_closes_the_submenu() {
    let mut nav = MenuNav::default();
    nav.click_submenu(3);
    nav.pointer(3, true, (100.0, 100.0), Some(SUB));
    nav.pointer(4, false, (100.0, 130.0), Some(SUB));
    assert_eq!(nav.open, None);
    assert_eq!(nav.selected, Some(4));
}

#[test]
fn a_stale_timer_does_nothing() {
    let mut nav = MenuNav::default();
    let (token, _) = nav.pointer(3, true, (100.0, 100.0), None).unwrap();
    nav.pointer(4, false, (100.0, 130.0), None);
    assert!(!nav.expire(token));
    assert_eq!(nav.open, None);
}

#[test]
fn crossing_other_rows_towards_the_submenu_keeps_it_open() {
    let mut nav = MenuNav::default();
    nav.click_submenu(3);
    nav.pointer(3, true, (150.0, 110.0), Some(SUB));
    let (token, delay) = nav
        .pointer(4, false, (180.0, 130.0), Some(SUB))
        .expect("Gnadenfrist");
    assert_eq!(delay, AIM_GRACE);
    assert_eq!(nav.open, Some(3));
    nav.enter_submenu(Some(0));
    assert!(!nav.expire(token), "in der Untermenü Fläche angekommen");
    assert_eq!(nav.open, Some(3));
    assert_eq!(nav.selected, Some(3));
}

#[test]
fn resting_on_another_row_after_a_diagonal_move_closes_it() {
    let mut nav = MenuNav::default();
    nav.click_submenu(3);
    nav.pointer(3, true, (150.0, 110.0), Some(SUB));
    let (token, _) = nav.pointer(4, false, (180.0, 130.0), Some(SUB)).unwrap();
    assert!(nav.expire(token));
    assert_eq!(nav.open, None);
    assert_eq!(nav.selected, Some(4));
}

#[test]
fn the_keyboard_walks_the_rows_and_wraps() {
    let rows = [0, 1, 3];
    assert_eq!(step(None, &rows, true), Some(0));
    assert_eq!(step(None, &rows, false), Some(3));
    assert_eq!(step(Some(1), &rows, true), Some(3));
    assert_eq!(step(Some(3), &rows, true), Some(0));
    assert_eq!(step(Some(0), &rows, false), Some(3));
    assert_eq!(step(Some(0), &[], true), None);
}

#[test]
fn left_closes_only_an_open_submenu() {
    let mut nav = MenuNav::default();
    assert!(!nav.close_sub());
    nav.open_by_key(3, Some(0));
    assert_eq!((nav.open, nav.sub_selected), (Some(3), Some(0)));
    assert!(nav.close_sub());
    assert_eq!(
        (nav.open, nav.sub_selected, nav.selected),
        (None, None, Some(3))
    );
}
