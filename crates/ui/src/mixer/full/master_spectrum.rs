//! Das Spektrum in der Master Spalte, gespeist vom Abgriff der Engine (ADR 0050) hinter dem
//! letzten Master Effekt, also vor Master Lautstärke und Begrenzer.
//!
//! Eine eigene Ansicht: ein neues Bild zeichnet nur sie neu, nicht den ganzen Mixer. Achsen,
//! Glättung und Abbildung der Bins kommen aus [`crate::eq_view`].

use gpui::{Context, Hsla, IntoElement, Pixels, Render, Styled, Window, canvas, fill, point, px};

use crate::eq_view::{SPEC_MIN_DB, SpectrumSmoother, bins_to_columns, y_of_spec};
use crate::link::SpectrumFrame;
use crate::theme::Theme;
use crate::widgets::field_bg;

/// Stützpunkte der Kurve.
const COLUMNS: usize = 140;
/// Ab so vielen Sekunden ohne Bild fällt die Kurve auf den Boden (wie im EQ Fenster).
const IDLE_S: f32 = 0.25;
/// Deckkraft der Fläche unter der Kurve.
const AREA_ALPHA: f32 = 0.35;

/// Die Spektrum Kurve des Masters.
pub struct MasterSpectrum {
    theme: Theme,
    height: f32,
    smoother: SpectrumSmoother,
    columns: Vec<f32>,
    since_frame: f32,
}

impl MasterSpectrum {
    /// Leere Kurve am Boden.
    pub fn new(theme: Theme, height: f32) -> Self {
        Self {
            theme,
            height,
            smoother: SpectrumSmoother::new(COLUMNS),
            columns: vec![SPEC_MIN_DB; COLUMNS],
            since_frame: 0.0,
        }
    }

    /// Farbschema und Höhe aus dem aktuellen Bild des Mixers.
    pub fn set_look(&mut self, theme: Theme, height: f32, cx: &mut Context<Self>) {
        if self.theme != theme || self.height != height {
            self.theme = theme;
            self.height = height;
            cx.notify();
        }
    }

    /// Ein Takt nach `dt` Sekunden, mit einem neuen Bild oder ohne. Gezeichnet wird nur, wenn
    /// sich etwas bewegt.
    pub fn tick(&mut self, frame: Option<&SpectrumFrame>, dt: f32, cx: &mut Context<Self>) {
        match frame {
            Some(f) => {
                self.since_frame = 0.0;
                bins_to_columns(&f.post_db, f.sample_rate, &mut self.columns);
                // Stille bei schon leerer Kurve ändert nichts und zeichnet nicht neu.
                if self.smoother.at_floor() && self.columns.iter().all(|&db| db <= SPEC_MIN_DB) {
                    return;
                }
            }
            None => {
                self.since_frame += dt.max(0.0);
                if self.since_frame < IDLE_S || self.smoother.at_floor() {
                    return;
                }
                self.columns.fill(SPEC_MIN_DB);
            }
        }
        self.smoother.update(&self.columns, dt);
        cx.notify();
    }
}

impl Render for MasterSpectrum {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let levels = self.smoother.levels().to_vec();
        let bg = field_bg(&self.theme);
        let line = Hsla::from(self.theme.meter_ok);
        canvas(
            |_, _, _| (),
            move |bounds: gpui::Bounds<Pixels>, (), window: &mut Window, _| {
                window.paint_quad(fill(bounds, bg));
                let (x0, y0) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
                let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                let step = w / (levels.len().max(2) - 1) as f32;
                let at =
                    |i: usize, db: f32| point(px(x0 + i as f32 * step), px(y0 + y_of_spec(db, h)));
                let mut area = gpui::PathBuilder::fill();
                let mut stroke = gpui::PathBuilder::stroke(px(1.0));
                area.move_to(point(px(x0), px(y0 + h)));
                for (i, &db) in levels.iter().enumerate() {
                    area.line_to(at(i, db));
                    if i == 0 {
                        stroke.move_to(at(i, db));
                    } else {
                        stroke.line_to(at(i, db));
                    }
                }
                area.line_to(point(px(x0 + w), px(y0 + h)));
                area.line_to(point(px(x0), px(y0 + h)));
                if let Ok(area) = area.build() {
                    let mut color = line;
                    color.a = AREA_ALPHA;
                    window.paint_path(area, color);
                }
                if let Ok(stroke) = stroke.build() {
                    window.paint_path(stroke, line);
                }
            },
        )
        .w_full()
        .h(px(self.height))
    }
}
