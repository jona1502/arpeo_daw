//! Zeichnet den Frequenzgang von `Telefon` und `Boxig`, die Rechnung steht in
//! [`crate::tone_curve`].

use gpui::{
    AnyElement, Bounds, Hsla, IntoElement, ParentElement, PathBuilder, Styled, Window, canvas, div,
    fill, point, px, size,
};

use crate::design::{FONT_SMALL, POPUP_RADIUS};
use crate::eq_view::x_of_freq;
use crate::fx_look::{CARD_PAD, CURVE_H};
use crate::fx_params::FxKind;
use crate::popup::fx_layout::small;
use crate::theme::Theme;
use crate::tone_curve;

/// Beschriftete Frequenzen des Rasters.
const GRID: [(f32, &str); 3] = [(100.0, "100"), (1000.0, "1k"), (10_000.0, "10k")];
/// Stützpunkte der Kurve.
const POINTS: usize = 241;
/// Höhe innerhalb der Anzeigefläche des Effektfensters.
pub(crate) const VIEW_H: f32 = CURVE_H - 2.0 * CARD_PAD - 2.0;

/// Die Kurve über die ganze Breite der Anzeigefläche der Breite `width`: Raster bei 100 Hz,
/// 1 kHz und 10 kHz, 0 dB Linie, gefüllte Fläche und Linie. Wo `Boxig` nur zähmt, ist die
/// Linie gestrichelt und blasser.
pub fn tone_curve_view(
    kind: FxKind,
    values: &[f32],
    width: f32,
    height: f32,
    theme: &Theme,
) -> AnyElement {
    let view_w = width - 2.0 * CARD_PAD - 2.0;
    let (bottom, top) = tone_curve::view_range(kind);
    let y_at = move |db: f32| height * (top - db.clamp(bottom, top)) / (top - bottom);
    let tames = tone_curve::only_tames(kind, values);
    let points = tone_curve::curve(kind, values, POINTS);
    let grid = Hsla::from(theme.border);
    let accent = Hsla::from(theme.accent);
    let plot = canvas(
        |_, _, _| (),
        move |bounds, (), window: &mut Window, _| {
            let (x0, y0) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
            let w = f32::from(bounds.size.width);
            let at = |x: f32, y: f32| point(px(x0 + x), px(y0 + y));
            for (hz, _) in GRID {
                let line = size(px(1.0), px(height));
                window.paint_quad(fill(Bounds::new(at(x_of_freq(hz, w), 0.0), line), grid));
            }
            let zero = size(px(w), px(1.0));
            window.paint_quad(fill(Bounds::new(at(0.0, y_at(0.0)), zero), grid));
            let line: Vec<_> = points
                .iter()
                .map(|&(hz, db)| at(x_of_freq(hz, w), y_at(db)))
                .collect();
            let mut area = PathBuilder::fill();
            area.move_to(at(0.0, height));
            for &p in &line {
                area.line_to(p);
            }
            area.line_to(at(w, height));
            area.close();
            if let Ok(area) = area.build() {
                window.paint_path(area, accent.opacity(if tames { 0.06 } else { 0.12 }));
            }
            let mut stroke = PathBuilder::stroke(px(1.5));
            if tames {
                stroke = stroke.dash_array(&[px(5.0), px(4.0)]);
            }
            for (i, &p) in line.iter().enumerate() {
                if i == 0 {
                    stroke.move_to(p);
                } else {
                    stroke.line_to(p);
                }
            }
            if let Ok(stroke) = stroke.build() {
                window.paint_path(stroke, accent.opacity(if tames { 0.6 } else { 1.0 }));
            }
        },
    )
    .absolute()
    .size_full();
    let labels = GRID.map(|(hz, label)| {
        small(label, theme)
            .absolute()
            .bottom_0()
            .left(px(x_of_freq(hz, view_w) + 3.0))
    });
    let zero = small("0 dB", theme)
        .absolute()
        .right_0()
        .top(px(y_at(0.0) - FONT_SMALL - 4.0));
    let hint = tames.then(|| {
        small("senkt nur, was heraussticht", theme)
            .absolute()
            .top_0()
            .left_0()
    });
    div()
        .relative()
        .w_full()
        .h(px(height))
        .rounded(px(POPUP_RADIUS / 3.0))
        .child(plot)
        .children(labels)
        .child(zero)
        .children(hint)
        .into_any_element()
}
