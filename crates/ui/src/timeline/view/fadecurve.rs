//! Die Wahl der Blendenform: per Rechtsklick auf eine Blende oder aus dem Clip Menü. Die Regeln
//! stehen ohne gpui in [`crate::timeline::fade`].

use super::*;
use crate::i18n::SongKey;
use crate::timeline::fade::{CURVES, curve_edit, curve_gain, curve_label, hit_fade};
use gpui::{PathBuilder, canvas, point};
use rustdaw_model::FadeCurve;

/// Breite und Höhe der kleinen Kurve.
const CURVE_W: f32 = 28.0;
const CURVE_H: f32 = 14.0;
/// Stücke der kleinen Kurve.
const CURVE_STEPS: usize = 14;

impl TimelineView {
    /// Das Menü der Blende an `(x, y)`, `None` wenn dort keine ist.
    pub(super) fn fade_menu_at(&self, clip: ClipId, x: f32, y: f32) -> Option<MenuTarget> {
        let (rect, fades) = self.fade_rect(clip)?;
        let edge = hit_fade(rect, fades, self.viewport.px_per_tick(), x, y)?;
        Some(MenuTarget::FadeCurve { clip, edge })
    }

    /// Öffnet die Wahl der Form bei `at`.
    pub(super) fn open_fade_menu(&mut self, at: Point<Pixels>, clip: ClipId, edge: FadeEdge) {
        self.menu = Some(Menu {
            at,
            target: MenuTarget::FadeCurve { clip, edge },
        });
    }

    /// Setzt die Form für die ganze Auswahl und schließt das Menü.
    fn pick_fade_curve(
        &mut self,
        clip: ClipId,
        edge: FadeEdge,
        curve: FadeCurve,
        cx: &mut Context<Self>,
    ) {
        self.menu = None;
        let clips = self.targets_of(clip);
        if let Some(edit) = curve_edit(&self.project, &clips, edge, curve) {
            self.emit_group_edit(edit, cx);
        }
        cx.notify();
    }

    /// Die Formen mit kleiner Kurve, die des Clips ist markiert.
    pub(super) fn render_fade_menu(
        &self,
        at: Point<Pixels>,
        clip: ClipId,
        edge: FadeEdge,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let t = self.theme;
        let current = self.fade_rect(clip).map(|(_, f)| match edge {
            FadeEdge::In => f.curve_in,
            FadeEdge::Out => f.curve_out,
        });
        let title = match edge {
            FadeEdge::In => SongKey::FadeInShape.t(),
            FadeEdge::Out => SongKey::FadeOutShape.t(),
        };
        let mut panel = div()
            .debug_selector(|| "fade-menu".into())
            .whitespace_nowrap()
            .py(px(4.0))
            .bg(Hsla::from(t.panel))
            .border_1()
            .border_color(Hsla::from(t.border_strong))
            .rounded(px(6.0))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .px(px(10.0))
                    .py(px(2.0))
                    .text_size(px(FONT_SMALL))
                    .text_color(Hsla::from(t.text_muted))
                    .child(title),
            );
        for (ix, curve) in CURVES.into_iter().enumerate() {
            let color = Hsla::from(if current == Some(curve) {
                t.accent
            } else {
                t.text
            });
            panel = panel.child(
                div()
                    .id(("fade-curve", ix))
                    .debug_selector(|| format!("fade-curve-{ix}"))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .h(px(MENU_ROW_H))
                    .px(px(10.0))
                    .text_size(px(FONT_LABEL))
                    .text_color(color)
                    .hover(|s| s.bg(Hsla::from(t.control)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.pick_fade_curve(clip, edge, curve, cx);
                        }),
                    )
                    .child(curve_icon(curve, edge, color))
                    .child(curve_label(curve)),
            );
        }
        menu_at(at, panel)
    }
}

/// Die Form als kleine Linie, bei der Ausblendung gespiegelt wie auf dem Clip.
fn curve_icon(curve: FadeCurve, edge: FadeEdge, color: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let mut line = PathBuilder::stroke(px(1.5));
            for i in 0..=CURVE_STEPS {
                let u = i as f32 / CURVE_STEPS as f32;
                let gain = match edge {
                    FadeEdge::In => curve_gain(curve, u),
                    FadeEdge::Out => curve_gain(curve, 1.0 - u),
                };
                let at = point(
                    bounds.origin.x + bounds.size.width * u,
                    bounds.origin.y + bounds.size.height * (1.0 - gain),
                );
                if i == 0 {
                    line.move_to(at);
                } else {
                    line.line_to(at);
                }
            }
            if let Ok(path) = line.build() {
                window.paint_path(path, color);
            }
        },
    )
    .w(px(CURVE_W))
    .h(px(CURVE_H))
}
