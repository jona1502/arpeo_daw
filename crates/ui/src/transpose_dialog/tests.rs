use std::cell::RefCell;
use std::rc::Rc;

use gpui::{TestAppContext, VisualTestContext};

use super::*;

type Events = Rc<RefCell<Vec<TransposeDialogEvent>>>;

fn open(cx: &mut TestAppContext, cents: i32) -> (Events, &mut VisualTestContext) {
    let (dialog, cx) = cx.add_window_view(|_, cx| TransposeDialog::new(cents, Theme::dark(), cx));
    let events = Events::default();
    let sink = events.clone();
    cx.update(|window, cx| {
        cx.subscribe(&dialog, move |_, event: &TransposeDialogEvent, _| {
            sink.borrow_mut().push(*event);
        })
        .detach();
        let focus = dialog.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
    });
    cx.run_until_parked();
    (events, cx)
}

#[gpui::test]
fn typing_replaces_the_value_and_enter_accepts(cx: &mut TestAppContext) {
    let (events, cx) = open(cx, 300);
    cx.simulate_keystrokes("- 2 tab - 5 0 enter");
    assert_eq!(*events.borrow(), [TransposeDialogEvent::Accept(-250)]);
}

#[gpui::test]
fn out_of_range_does_not_accept_and_escape_cancels(cx: &mut TestAppContext) {
    let (events, cx) = open(cx, 0);
    cx.simulate_keystrokes("9 9 enter escape");
    assert_eq!(*events.borrow(), [TransposeDialogEvent::Cancel]);
}

#[gpui::test]
fn it_stays_inside_the_smallest_window_and_can_reset(cx: &mut TestAppContext) {
    use crate::layout_tests::{SMALLEST, assert_inside, window};
    let (events, cx) = open(cx, -2400);
    cx.simulate_resize(gpui::size(px(SMALLEST.0), px(SMALLEST.1)));
    cx.run_until_parked();
    let all = window(cx);
    assert_inside(cx, "transpose-dialog", all);
    let reset = cx.debug_bounds("transpose-reset").expect("Zurücksetzen");
    cx.simulate_click(reset.center(), gpui::Modifiers::default());
    assert_eq!(*events.borrow(), [TransposeDialogEvent::Accept(0)]);
}
