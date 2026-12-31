//! Greifzone an der Unterkante der Spurzeilen (ADR 0094), in Spurliste und Zeitleiste.

use gpui::{
    AnyElement, Context, CursorStyle, DispatchPhase, Div, Entity, Hsla, InteractiveElement,
    IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Stateful, Styled,
    canvas, div, px,
};
use rustdaw_model::TrackId;

use crate::pages::song::SongPage;
use crate::theme::Theme;

/// Höhe der Greifzone.
pub const GRIP_H: f32 = 5.0;
/// So weit ragt sie über die Unterkante nach oben: der Rest liegt in der nächsten Zeile und
/// damit über keinem Clip.
pub const GRIP_ABOVE: f32 = 3.0;
/// Deckkraft unter der Maus.
const HOVER_OPACITY: f32 = 0.5;

/// Die Greifzone der Spur (`None` ist der Master) mit der oberen Kante `top` im Elternelement.
/// Ziehen ändert die Höhe, ein Doppelklick setzt die übliche.
pub(crate) fn grip(
    selector: String,
    owner: Option<TrackId>,
    top: f32,
    dragging: bool,
    t: &Theme,
    cx: &mut Context<SongPage>,
) -> Stateful<Div> {
    let accent = Hsla::from(t.accent);
    let zone = div()
        .id(selector.clone())
        .debug_selector(move || selector.clone())
        .absolute()
        .left_0()
        .right_0()
        .top(px(top))
        .h(px(GRIP_H))
        // Das Rad geht weiter an Liste und Zeitleiste.
        .block_mouse_except_scroll()
        .cursor(CursorStyle::ResizeUpDown)
        .hover(move |s| s.bg(accent.opacity(HOVER_OPACITY)))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |page, event: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                let y = f32::from(event.position.y);
                let all = event.modifiers.shift;
                page.row_grip_down(owner, y, event.click_count, all, cx);
            }),
        );
    if dragging { zone.bg(accent) } else { zone }
}

/// Solange an einer Zeile gezogen wird, folgt sie der Maus im ganzen Fenster.
pub(crate) fn drag_listener(page: Entity<SongPage>) -> AnyElement {
    canvas(
        |_, _, _| {},
        move |_, (), window, _| {
            window.set_window_cursor_style(CursorStyle::ResizeUpDown);
            let moved = page.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                if phase == DispatchPhase::Bubble {
                    let y = f32::from(event.position.y);
                    let pressed = event.pressed_button == Some(MouseButton::Left);
                    moved.update(cx, |page, cx| {
                        page.height_drag_move(y, event.modifiers.shift, pressed, cx);
                    });
                }
            });
            let released = page.clone();
            window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Bubble {
                    released.update(cx, |page, cx| page.height_drag_end(cx));
                }
            });
        },
    )
    .absolute()
    .size_0()
    .into_any_element()
}
