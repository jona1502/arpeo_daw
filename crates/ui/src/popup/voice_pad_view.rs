//! Das XY Feld im Fenster von "Pitch": Tonhöhe waagerecht, Formant senkrecht.
//!
//! Die Rechnung steht in [`crate::voice_pad`], hier wird nur gezeichnet und die Maus ausgewertet.
//! Wie die Kurve des EQ hält die Ansicht keine eigene Wahrheit: jede Änderung geht als
//! [`VoicePadEvent`] an die Shell, die Regler, Engine und Aufnahme nachzieht, und kommt als
//! [`VoicePad::set_value`] zurück. Cent gehört nicht zum Feld.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    BorderStyle, Bounds, Context, DispatchPhase, EventEmitter, FontWeight, Hsla,
    InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ParentElement, Pixels, Render, Styled, Window, canvas, div, fill, point, px, quad, size,
};

use crate::design::{FIELD_RADIUS, FONT_CHIP};
use crate::fx_look::{CARD_PAD, VOICE_H};
use crate::fx_params::FxKind;
use crate::popup::fx_layout::small;
use crate::theme::Theme;
use crate::voice_pad::{
    CORNERS, Corner, Drag, FORMANT, PITCH, Point, Rule, formant_rules, pitch_rules,
};

/// Zeile unter dem Feld und ihr Abstand.
const ROW_H: f32 = 16.0;
const ROW_GAP: f32 = 6.0;
/// Höhe des Felds: was in der Anzeigefläche neben Rand und Zeile bleibt.
const FIELD_H: f32 = VOICE_H - 2.0 * CARD_PAD - 2.0 - ROW_H - ROW_GAP;
/// Abstand der Fläche, in der der Punkt liegt, vom Rand, damit er ganz zu sehen ist.
const INSET: f32 = 9.0;
/// Radius des Punkts in Ruhe und beim Ziehen.
const DOT_R: f32 = 7.0;
const DOT_R_ACTIVE: f32 = 8.5;
/// Abstand der Eckbeschriftungen vom Rand.
const CORNER_PAD: f32 = 8.0;

/// Was die Ansicht der Shell meldet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum VoicePadEvent {
    /// Ein Regler (Index der Engine) hat einen neuen Wert.
    Param {
        /// Engine Index.
        index: usize,
        /// Der neue Wert in Halbtönen.
        value: f32,
    },
}

impl EventEmitter<VoicePadEvent> for VoicePad {}

/// Das Feld mit seinem Punkt.
pub struct VoicePad {
    theme: Theme,
    /// Engine Index der Regler für die beiden Achsen.
    pitch: usize,
    formant: usize,
    value: Point,
    drag: Option<Drag>,
    /// Die Grenzen des Felds aus dem letzten Zeichnen, für Mauskoordinaten.
    bounds: Rc<Cell<Bounds<Pixels>>>,
}

impl VoicePad {
    /// Ein Feld auf die Werte `values` der Art `kind`, `None`, wenn ihr eine Achse fehlt.
    pub fn new(kind: FxKind, values: &[f32], theme: Theme) -> Option<Self> {
        let find = |name: &str| {
            (0..kind.param_count()).find(|&i| kind.param(i).is_some_and(|p| p.name == name))
        };
        let (pitch, formant) = (find(PITCH)?, find(FORMANT)?);
        let value = |i: usize| values.get(i).copied().unwrap_or(0.0);
        Some(Self {
            theme,
            pitch,
            formant,
            value: Point {
                semitones: value(pitch),
                formant: value(formant),
            },
            drag: None,
            bounds: Rc::new(Cell::new(Bounds::default())),
        })
    }

    /// Wechselt das Theme.
    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        if self.theme != theme {
            self.theme = theme;
            cx.notify();
        }
    }

    /// Ein Wert hat sich geändert (Regler, Controller, Zurücksetzen): der Punkt folgt. Andere
    /// Regler gehen ihn nichts an.
    pub fn set_value(&mut self, index: usize, value: f32, cx: &mut Context<Self>) {
        let slot = if index == self.pitch {
            &mut self.value.semitones
        } else if index == self.formant {
            &mut self.value.formant
        } else {
            return;
        };
        if *slot != value {
            *slot = value;
            cx.notify();
        }
    }

    /// Mausstelle als Anteil der Fläche des Punkts, außerhalb unter 0 oder über 1.
    fn pointer(&self, at: gpui::Point<Pixels>) -> (f32, f32) {
        let b = self.bounds.get();
        let part = |at: Pixels, origin: Pixels, length: Pixels| {
            (f32::from(at - origin) - INSET) / (f32::from(length) - 2.0 * INSET).max(1.0)
        };
        (
            part(at.x, b.origin.x, b.size.width),
            part(at.y, b.origin.y, b.size.height),
        )
    }

    /// Zeigt `to` und meldet, was sich geändert hat.
    fn set_and_emit(&mut self, to: Point, cx: &mut Context<Self>) {
        let changes = [
            (self.pitch, self.value.semitones, to.semitones),
            (self.formant, self.value.formant, to.formant),
        ];
        self.value = to;
        for (index, was, value) in changes {
            if was != value {
                cx.emit(VoicePadEvent::Param { index, value });
            }
        }
    }

    fn on_down(&mut self, e: &MouseDownEvent, cx: &mut Context<Self>) {
        if e.click_count >= 2 {
            self.drag = None;
            self.set_and_emit(Point::default(), cx);
        } else {
            let (at, fine) = (self.pointer(e.position), e.modifiers.shift);
            let mut drag = Drag::begin(at, self.value, fine);
            // Mit Umschalt bleibt der Punkt, wo er ist, bis die Maus sich bewegt.
            if !fine {
                let to = drag.to(at, self.value, fine);
                self.set_and_emit(to, cx);
            }
            self.drag = Some(drag);
        }
        cx.notify();
    }

    fn on_move(&mut self, e: &MouseMoveEvent, cx: &mut Context<Self>) {
        let at = self.pointer(e.position);
        let Some(mut drag) = self.drag else {
            return;
        };
        if e.pressed_button != Some(MouseButton::Left) {
            // Die Taste wurde außerhalb des Fensters losgelassen.
            self.drag = None;
        } else {
            let to = drag.to(at, self.value, e.modifiers.shift);
            self.drag = Some(drag);
            self.set_and_emit(to, cx);
        }
        cx.notify();
    }

    fn on_up(&mut self, cx: &mut Context<Self>) {
        if self.drag.take().is_some() {
            cx.notify();
        }
    }
}

/// Beschriftung in ihrer Ecke.
fn corner_label(corner: Corner, t: &Theme) -> gpui::Div {
    let color = if corner.main {
        t.text_muted
    } else {
        t.text_dim
    };
    let label = div()
        .absolute()
        .child(small(corner.text, t).text_color(Hsla::from(color)));
    let label = if corner.right {
        label.right(px(CORNER_PAD))
    } else {
        label.left(px(CORNER_PAD))
    };
    if corner.top {
        label.top(px(CORNER_PAD))
    } else {
        label.bottom(px(CORNER_PAD))
    }
}

/// Die Fläche, in der der Punkt liegt.
fn inner(bounds: Bounds<Pixels>) -> Bounds<Pixels> {
    Bounds::new(
        point(bounds.origin.x + px(INSET), bounds.origin.y + px(INSET)),
        size(
            bounds.size.width - px(2.0 * INSET),
            bounds.size.height - px(2.0 * INSET),
        ),
    )
}

/// Ein Anteil der Fläche in Pixeln.
fn place(inner: Bounds<Pixels>, (x, y): (f32, f32)) -> gpui::Point<Pixels> {
    point(
        inner.origin.x + inner.size.width * x,
        inner.origin.y + inner.size.height * y,
    )
}

impl Render for VoicePad {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let entity = cx.entity();
        let bounds_cell = Rc::clone(&self.bounds);
        let dragging = self.drag.is_some();
        let value = self.value;
        let (grid, marked, center) = (
            Hsla::from(t.border).opacity(0.45),
            Hsla::from(t.border),
            Hsla::from(t.text_dim),
        );
        let (accent, ring) = (Hsla::from(t.accent), Hsla::from(t.text));
        // Das Raster liegt unter den Beschriftungen, der Punkt darüber.
        let raster = canvas(
            |_, _, _| (),
            move |bounds, (), window: &mut Window, _| {
                bounds_cell.set(bounds);
                let inner = inner(bounds);
                let color = |rule| match rule {
                    Rule::Center => center,
                    Rule::Marked => marked,
                    Rule::Faint => grid,
                };
                for (x, rule) in pitch_rules() {
                    let x = place(inner, (x, 0.0)).x;
                    let line =
                        Bounds::new(point(x, inner.origin.y), size(px(1.0), inner.size.height));
                    window.paint_quad(fill(line, color(rule)));
                }
                for (y, rule) in formant_rules() {
                    let y = place(inner, (0.0, y)).y;
                    let line =
                        Bounds::new(point(inner.origin.x, y), size(inner.size.width, px(1.0)));
                    window.paint_quad(fill(line, color(rule)));
                }
            },
        )
        .absolute()
        .size_full();

        let dot = canvas(
            |_, _, _| (),
            move |bounds, (), window: &mut Window, _| {
                let gpui::Point { x, y } = place(inner(bounds), value.place());
                let cross = accent.opacity(0.55);
                let upright =
                    Bounds::new(point(x, bounds.origin.y), size(px(1.0), bounds.size.height));
                let level =
                    Bounds::new(point(bounds.origin.x, y), size(bounds.size.width, px(1.0)));
                window.paint_quad(fill(upright, cross));
                window.paint_quad(fill(level, cross));
                let r = if dragging { DOT_R_ACTIVE } else { DOT_R };
                let node = Bounds::new(point(x - px(r), y - px(r)), size(px(2.0 * r), px(2.0 * r)));
                window.paint_quad(quad(
                    node,
                    px(r),
                    accent,
                    px(1.5),
                    ring,
                    BorderStyle::default(),
                ));
                if !dragging {
                    return;
                }
                // Beim Ziehen hört das Feld Bewegung und Loslassen im ganzen Fenster ab, damit es
                // auch außerhalb gefasst bleibt.
                let moved = entity.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble {
                        moved.update(cx, |this, cx| this.on_move(event, cx));
                    }
                });
                let released = entity.clone();
                window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble {
                        released.update(cx, |this, cx| this.on_up(cx));
                    }
                });
            },
        )
        .absolute()
        .size_full();

        let field = div()
            .id("voice-pad")
            .debug_selector(|| "voice-pad".into())
            .relative()
            .flex_none()
            .w_full()
            .h(px(FIELD_H))
            .rounded(px(FIELD_RADIUS))
            .border_1()
            .border_color(Hsla::from(t.border))
            .overflow_hidden()
            .cursor_crosshair()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &MouseDownEvent, _, cx| this.on_down(e, cx)),
            )
            .child(raster)
            .children(CORNERS.map(|corner| corner_label(corner, &t)))
            .child(dot);
        let row = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .h(px(ROW_H))
            .child(
                small(
                    "Ziehen: Tonhöhe und Formant · Umschalt: fein · Doppelklick: 0",
                    &t,
                )
                .text_color(Hsla::from(t.text_dim)),
            )
            .child(
                div()
                    .debug_selector(|| "voice-readout".into())
                    .whitespace_nowrap()
                    .text_size(px(FONT_CHIP))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(Hsla::from(t.text))
                    .child(value.readout()),
            );
        div()
            .flex()
            .flex_col()
            .w_full()
            .gap(px(ROW_GAP))
            .child(field)
            .child(row)
    }
}
