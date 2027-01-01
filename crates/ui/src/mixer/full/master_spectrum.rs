//! Spektrum und Stereobild in der Master Spalte, beide vom Ausgang des Masters (ADR 0098): das
//! Spektrum hinter Fader und Begrenzer, das Stereobild als Korrelation beider Seiten.
//!
//! Eine eigene Ansicht: ein neues Bild zeichnet nur sie neu, nicht den ganzen Mixer. Achsen,
//! Glättung und Abbildung der Bins kommen aus [`crate::eq_view`].

use crate::i18n::SongKey;
use gpui::{
    Context, Hsla, InteractiveElement, IntoElement, ParentElement, Pixels, Render, Styled, Window,
    canvas, div, fill, point, px, relative,
};

use crate::design::FONT_SMALL;
use crate::eq_view::{SPEC_MIN_DB, SpectrumSmoother, bins_to_columns, y_of_spec};
use crate::link::SpectrumFrame;
use crate::mixer::full::master_panel::title;
use crate::theme::Theme;
use crate::widgets::field_bg;

/// Stützpunkte der Kurve.
const COLUMNS: usize = 140;
/// Ab so vielen Sekunden ohne Bild fällt die Kurve auf den Boden (wie im EQ Fenster).
const IDLE_S: f32 = 0.25;
/// Deckkraft der Fläche unter der Kurve.
const AREA_ALPHA: f32 = 0.35;
/// Abstand zwischen Kurve und Stereobild.
const STEREO_GAP: f32 = 10.0;
/// Höhe des Balkens des Stereobilds.
const BAR_H: f32 = 10.0;
/// Breite der Marke darin.
const MARK_W: f32 = 12.0;
/// Überschrift, Balken und Zahlen darunter.
const TITLE_H: f32 = 18.0;
const SCALE_H: f32 = 14.0;
/// Was das Stereobild samt Abstand zur Höhe der Spalte beiträgt.
pub const STEREO_H: f32 = STEREO_GAP + TITLE_H + BAR_H + SCALE_H;

/// Die Spektrum Kurve des Masters, darunter das Stereobild.
pub struct MasterSpectrum {
    theme: Theme,
    height: f32,
    smoother: SpectrumSmoother,
    columns: Vec<f32>,
    since_frame: f32,
    correlation: Option<f32>,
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
            correlation: None,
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

    /// Das neue Stereobild von -1 bis +1, `None` bei Stille. Kleine Änderungen zeichnen nicht.
    pub fn set_correlation(&mut self, value: Option<f32>, cx: &mut Context<Self>) {
        let moved = match (self.correlation, value) {
            (Some(a), Some(b)) => (a - b).abs() > 0.005,
            (a, b) => a.is_some() != b.is_some(),
        };
        if moved {
            self.correlation = value;
            cx.notify();
        }
    }

    /// Der Balken mit Strich bei 0 und der Marke, darunter -1 und +1.
    fn stereo(&self) -> impl IntoElement {
        let t = self.theme;
        let mark = self.correlation.map(|value| {
            let at = 0.5 * (value.clamp(-1.0, 1.0) + 1.0);
            let color = if value < 0.0 {
                t.meter_warn
            } else {
                t.meter_ok
            };
            div()
                .debug_selector(|| "fm-master-stereo-mark".into())
                .absolute()
                .top(px(0.0))
                .left(relative(at))
                .ml(px(-MARK_W * at))
                .w(px(MARK_W))
                .h(px(BAR_H))
                .rounded_full()
                .bg(Hsla::from(color))
        });
        let number = |text: &'static str| {
            div()
                .text_size(px(FONT_SMALL))
                .text_color(Hsla::from(t.text_dim))
                .child(text)
        };
        div()
            .flex()
            .flex_col()
            .flex_none()
            .mt(px(STEREO_GAP))
            .child(title(SongKey::StereoImage.t(), &t))
            .child(
                div()
                    .debug_selector(|| "fm-master-stereo".into())
                    .relative()
                    .flex_none()
                    .w_full()
                    .h(px(BAR_H))
                    .rounded_full()
                    .bg(field_bg(&t))
                    .child(
                        div()
                            .absolute()
                            .left(relative(0.5))
                            .w(px(1.0))
                            .h(px(BAR_H))
                            .bg(Hsla::from(t.border_strong)),
                    )
                    .children(mark),
            )
            .child(
                div()
                    .flex()
                    .justify_between()
                    .h(px(SCALE_H))
                    .child(number("\u{2212}1"))
                    .child(number("+1")),
            )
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
        let curve = canvas(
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
        .h(px(self.height));
        div()
            .flex()
            .flex_col()
            .w_full()
            .child(
                div()
                    .debug_selector(|| "fm-master-curve".into())
                    .w_full()
                    .child(curve),
            )
            .child(self.stereo())
    }
}
