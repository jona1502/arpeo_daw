//! Das grafische Fenster der Kompressoren mit mehreren Bändern (ADR 0095).
//!
//! [`BandWindow`] ist eine eigene Ansicht: oben die Bänder als farbige Flächen über den
//! Frequenzen mit Spektrum, Gesamtkurve, Trennlinien, Bereich und Schwelle, darunter je Band ein
//! Feld mit Solo und Bypass, dann die Regler des gewählten Bandes samt Kennlinie und die Regler
//! für alle. Welche Bänder es gibt, sagt die [`BandLayout`], die Rechnung steht in
//! [`crate::band_view`], Achsen, Spektrum und Zeichenhilfen kommen vom EQ Fenster.
//!
//! Die Regler sind die des Effektfensters, damit Ziehen, Doppelklick, Mausrad, MIDI,
//! Automation und Undo wie überall gelten. Die Ansicht hält keine eigene Wahrheit: jede
//! Änderung geht als [`BandEvent`] an die Shell und kommt als [`BandWindow::set_value`] zurück.
//! Neue Messwerte ([`BandWindow::tick`]) zeichnen nur diese Ansicht neu.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, BorderStyle, Bounds, Context, DispatchPhase, Entity, EventEmitter, FontWeight,
    Hsla, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement, Pixels, Point, Render, ScrollDelta,
    StatefulInteractiveElement as _, Styled, Window, canvas, div, fill, point,
    prelude::FluentBuilder as _, px, quad, size,
};

use crate::band_view::{
    BandLayout, Curve, GRIP_H, GRIP_W, Grab, Handle, LEVEL_MAX_DB, LEVEL_MIN_DB, Scene,
    effective_ratio, knob_spec, transfer_db, y_of_level,
};
use crate::design::{FONT_CHIP, FONT_SMALL, FONT_VALUE};
use crate::eq_curve::{CURVE_MAX_HZ, CURVE_MIN_HZ, CURVE_RATE};
use crate::eq_view::{
    FREQ_GRID, GAIN_GRID, SPEC_MIN_DB, SpectrumSmoother, bins_to_columns, q_after_drag,
    q_after_wheel, x_of_freq, y_of_gain, y_of_spec,
};
use crate::fx_look::{CARD_PAD, FOOTER_H, GAP, ITEM_GAP, PAD, TITLE_H};
use crate::fx_params::FxParam;
use crate::link::{BandLevel, BandLevels, SpectrumFrame};
use crate::popup::effect_logic::EFFECT_TITLE_H;
use crate::popup::eq_plot::{area, stroke};
use crate::popup::fx_layout::{CARD_RADIUS, on_accent, small, surface};
use crate::theme::Theme;
use crate::widgets::field_bg;
use crate::widgets::knob::{
    FINE_FACTOR, KNOB_H, KNOB_W, Knob, KnobSpec, Mapping, Unit, WHEEL_STEP,
};

/// Breite des Inhalts in Pixeln, mit ihr passt das Fenster auf 1280 mal 720.
pub const BODY_W: f32 = 920.0;
/// Höhe der großen Anzeige samt Beschriftung.
const GRAPH_H: f32 = 250.0;
/// Höhe der Felder je Band.
const CHIP_H: f32 = 46.0;
/// Höhe der Karten mit Reglern.
const CARD_H: f32 = TITLE_H + KNOB_H + 2.0 * CARD_PAD + 2.0;
/// Ränder der Anzeige: links Gain, rechts Pegel der Schwellen, unten Frequenz.
const MARGIN_L: f32 = 34.0;
const MARGIN_R: f32 = 30.0;
const MARGIN_T: f32 = 8.0;
const MARGIN_B: f32 = 18.0;
/// Innere Fläche der Anzeige.
const PLOT_W: f32 = BODY_W - MARGIN_L - MARGIN_R;
const PLOT_H: f32 = GRAPH_H - MARGIN_T - MARGIN_B;
/// Stützpunkte der Kurven und Spalten des Spektrums.
const COLUMNS: usize = 300;
/// Beschriftete Pegel der Schwellen.
const LEVEL_GRID: [(f32, &str); 3] = [(-10.0, "-10"), (-30.0, "-30"), (-50.0, "-50")];
/// Seite der kleinen Kennlinie in Pixeln.
const CURVE_SIDE: f32 = CARD_H - 2.0 * CARD_PAD - 2.0;
/// Ab so vielen Sekunden ohne Bild fällt das Spektrum auf den Boden.
const IDLE_S: f32 = 0.25;
/// Kleinere Änderungen der Messwerte zeichnen nicht neu.
const LEVEL_STEP_DB: f32 = 0.05;
/// Volle Länge des Balkens der Änderung im Feld eines Bandes und sein Ausschlag.
const BAR_W: f32 = 30.0;
const BAR_DB: f32 = 18.0;
const WHEEL_PIXELS_PER_NOTCH: f32 = 20.0;

/// Breite und Höhe des Effektfensters mit dieser Ansicht.
pub fn window_size() -> (f32, f32) {
    let body = GRAPH_H + GAP + CHIP_H + GAP + CARD_H;
    let height = EFFECT_TITLE_H + 2.0 * PAD + body + GAP + FOOTER_H + 2.0;
    (BODY_W + 2.0 * PAD + 2.0, height)
}

/// Was die Ansicht der Shell meldet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BandEvent {
    /// Ein Parameter (Index der Engine) hat einen neuen Wert.
    Param {
        /// Index der Engine.
        index: usize,
        /// Der neue Wert in der Einheit des Reglers.
        value: f32,
    },
    /// Rechtsklick auf einen Griff oder Regler: "MIDI zuweisen".
    Menu {
        /// Index der Engine.
        index: usize,
        /// Stelle des Klicks.
        at: Point<Pixels>,
    },
}

impl EventEmitter<BandEvent> for BandWindow {}

/// Die Ansicht.
pub struct BandWindow {
    theme: Theme,
    layout: Rc<BandLayout>,
    params: Rc<Vec<FxParam>>,
    values: Vec<f32>,
    /// Je Index ein Regler des Effektfensters, bei Schaltern `None`.
    knobs: Vec<Option<Entity<Knob>>>,
    selected: usize,
    levels: Option<BandLevels>,
    sample_rate: f32,
    spectrum: SpectrumSmoother,
    columns: Vec<f32>,
    since_frame: f32,
    pending_dt: f32,
    grab: Option<Grab>,
    /// Mausstelle und Güte beim Beginn des Alt Ziehens an einem Knoten.
    alt: Option<(f32, f32)>,
    hover: Option<Handle>,
    /// Die Grenzen der Anzeige aus dem letzten Zeichnen, für Mauskoordinaten.
    bounds: Rc<Cell<Bounds<Pixels>>>,
}

impl BandWindow {
    /// Eine Ansicht auf die Werte `values` des Effekts mit den Reglern `params` und `knobs`.
    pub fn new(
        theme: Theme,
        layout: BandLayout,
        params: Vec<FxParam>,
        values: &[f32],
        knobs: Vec<Option<Entity<Knob>>>,
    ) -> Self {
        let mut all: Vec<f32> = params.iter().map(FxParam::default_value).collect();
        for (dst, src) in all.iter_mut().zip(values) {
            *dst = *src;
        }
        Self {
            theme,
            layout: Rc::new(layout),
            params: Rc::new(params),
            values: all,
            knobs,
            selected: 0,
            levels: None,
            sample_rate: CURVE_RATE,
            spectrum: SpectrumSmoother::new(COLUMNS),
            columns: vec![SPEC_MIN_DB; COLUMNS],
            since_frame: 0.0,
            pending_dt: 0.0,
            grab: None,
            alt: None,
            hover: None,
            bounds: Rc::new(Cell::new(Bounds::default())),
        }
    }

    /// Das gewählte Band.
    pub fn selected(&self) -> usize {
        self.selected
    }

    /// Die zuletzt gezeigten Messwerte.
    pub fn levels(&self) -> Option<BandLevels> {
        self.levels
    }

    /// Wählt ein Band.
    pub fn select(&mut self, band: usize, cx: &mut Context<Self>) {
        if band < self.layout.bands.len() && band != self.selected {
            self.selected = band;
            cx.notify();
        }
    }

    /// Wählt das nächste Band, mit `back` das vorige.
    pub fn cycle(&mut self, back: bool, cx: &mut Context<Self>) {
        let n = self.layout.bands.len().max(1);
        let step = if back { n - 1 } else { 1 };
        self.select((self.selected + step) % n, cx);
    }

    /// Wechselt das Theme.
    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        if self.theme != theme {
            self.theme = theme;
            cx.notify();
        }
    }

    /// Ein Wert hat sich geändert (Regler, MIDI, Undo, Preset): die Ansicht folgt.
    pub fn set_value(&mut self, index: usize, value: f32, cx: &mut Context<Self>) {
        if self.store(index, value) {
            cx.notify();
        }
    }

    fn store(&mut self, index: usize, value: f32) -> bool {
        match self.values.get_mut(index) {
            Some(slot) if *slot != value => {
                *slot = value;
                true
            }
            _ => false,
        }
    }

    /// Ein Takt der Shell mit den Messwerten je Band. Zeichnet nur bei sichtbarer Änderung.
    pub fn tick(&mut self, levels: Option<BandLevels>, cx: &mut Context<Self>) {
        let moved = |a: BandLevel, b: BandLevel| {
            (a.change_db - b.change_db).abs() >= LEVEL_STEP_DB
                || (a.level_db - b.level_db).abs() >= LEVEL_STEP_DB
        };
        let changed = match (self.levels, levels) {
            (Some(old), Some(new)) => {
                old.len != new.len
                    || old
                        .bands()
                        .iter()
                        .zip(new.bands())
                        .any(|(&a, &b)| moved(a, b))
            }
            (old, new) => old.is_some() != new.is_some(),
        };
        if changed {
            self.levels = levels;
            cx.notify();
        }
    }

    /// Ein Takt mit dem neuen Bild des Spektrums, oder keinem.
    pub fn tick_spectrum(
        &mut self,
        frame: Option<&SpectrumFrame>,
        dt: f32,
        cx: &mut Context<Self>,
    ) {
        self.pending_dt += dt.max(0.0);
        match frame {
            Some(f) => {
                self.since_frame = 0.0;
                if f.sample_rate.is_finite() && f.sample_rate >= 1000.0 {
                    self.sample_rate = f.sample_rate;
                }
                bins_to_columns(&f.post_db, f.sample_rate, &mut self.columns);
            }
            None => {
                self.since_frame += dt.max(0.0);
                if self.since_frame < IDLE_S || self.spectrum.at_floor() {
                    return;
                }
                self.columns.fill(SPEC_MIN_DB);
            }
        }
        self.spectrum.update(&self.columns, self.pending_dt);
        self.pending_dt = 0.0;
        cx.notify();
    }

    /// Vergisst das Spektrum.
    pub fn clear_spectrum(&mut self, cx: &mut Context<Self>) {
        self.pending_dt = 0.0;
        if !self.spectrum.at_floor() {
            self.spectrum.reset();
            cx.notify();
        }
    }

    /// Wo der Griff im Hauptfenster gezeichnet ist.
    #[cfg(test)]
    pub(crate) fn handle_point(&self, handle: Handle) -> Option<Point<Pixels>> {
        let b = self.bounds.get();
        if b.size.width <= px(0.0) {
            return None;
        }
        let (x, y) = self.scene().handle_pos(handle, PLOT_W, PLOT_H)?;
        Some(b.origin + point(px(MARGIN_L + x), px(MARGIN_T + y)))
    }

    fn scene(&self) -> Scene<'_> {
        Scene::new(&self.layout, &self.values)
    }

    fn value(&self, index: usize) -> f32 {
        self.values.get(index).copied().unwrap_or(0.0)
    }

    fn on(&self, index: usize) -> bool {
        self.value(index) >= 0.5
    }

    fn local(&self, p: Point<Pixels>) -> (f32, f32) {
        let b = self.bounds.get();
        (
            f32::from(p.x - b.origin.x) - MARGIN_L,
            f32::from(p.y - b.origin.y) - MARGIN_T,
        )
    }

    /// Übernimmt den Wert und meldet ihn, wenn er sich geändert hat.
    fn set_and_emit(&mut self, index: usize, value: f32, cx: &mut Context<Self>) {
        if self.store(index, value) {
            cx.emit(BandEvent::Param { index, value });
            cx.notify();
        }
    }

    fn on_down(&mut self, e: &MouseDownEvent, cx: &mut Context<Self>) {
        let pos = self.local(e.position);
        let Some(handle) = self.scene().hit(pos, PLOT_W, PLOT_H) else {
            return;
        };
        if let Some(band) = handle.band() {
            self.select(band, cx);
        }
        if e.click_count >= 2 {
            self.grab = None;
            if let Some(index) = self.scene().main_param(handle)
                && let Some(param) = self.params.get(index)
            {
                let value = param.default_value();
                self.set_and_emit(index, value, cx);
            }
            return;
        }
        // Mit Alt zählt am Knoten eines freien Bandes der Weg ab dem Druck für die Güte.
        let q = handle
            .band()
            .and_then(|b| self.layout.bands.get(b))
            .and_then(|b| b.free)
            .map(|(_, q)| self.value(q));
        self.alt = q
            .filter(|_| e.modifiers.alt && matches!(handle, Handle::Node(_)))
            .map(|q| (pos.1, q));
        if matches!(handle, Handle::Band(_)) {
            return;
        }
        if let Some(start) = self.scene().handle_pos(handle, PLOT_W, PLOT_H) {
            self.grab = Some(Grab::new(handle, start, pos));
            cx.notify();
        }
    }

    fn on_right_down(&mut self, e: &MouseDownEvent, cx: &mut Context<Self>) {
        let scene = self.scene();
        let handle = scene.hit(self.local(e.position), PLOT_W, PLOT_H);
        if let Some(index) = handle.and_then(|h| scene.main_param(h)) {
            cx.stop_propagation();
            cx.emit(BandEvent::Menu {
                index,
                at: e.position,
            });
        }
    }

    fn on_move(&mut self, e: &MouseMoveEvent, cx: &mut Context<Self>) {
        let pos = self.local(e.position);
        let Some(mut grab) = self.grab else {
            let over = self
                .scene()
                .hit(pos, PLOT_W, PLOT_H)
                .filter(|h| !matches!(h, Handle::Band(_)));
            let inside = (0.0..=PLOT_W).contains(&pos.0) && (0.0..=PLOT_H).contains(&pos.1);
            let over = over.filter(|_| inside);
            if over != self.hover {
                self.hover = over;
                cx.notify();
            }
            return;
        };
        if e.pressed_button != Some(MouseButton::Left) {
            self.grab = None;
            cx.notify();
            return;
        }
        // Alt stellt am Knoten eines freien Bandes die Güte, wie beim EQ.
        if e.modifiers.alt
            && let Handle::Node(band) = grab.handle
            && let Some((_, q)) = self.layout.bands.get(band).and_then(|b| b.free)
        {
            let (anchor_y, anchor_q) = *self.alt.get_or_insert((pos.1, self.value(q)));
            let value = self.clamp(q, q_after_drag(anchor_q, pos.1 - anchor_y));
            self.set_and_emit(q, value, cx);
            // Danach zählt der Weg ab hier, der Knoten springt nicht.
            if let Some(start) = self.scene().handle_pos(grab.handle, PLOT_W, PLOT_H) {
                self.grab = Some(Grab::new(grab.handle, start, pos));
            }
            return;
        }
        self.alt = None;
        let target = grab.to(pos, e.modifiers.shift);
        self.grab = Some(grab);
        let changes = self.scene().drag(
            grab.handle,
            grab.origin(),
            target,
            (PLOT_W, PLOT_H),
            &self.params,
        );
        for (index, value) in changes {
            self.set_and_emit(index, value, cx);
        }
    }

    fn on_up(&mut self, cx: &mut Context<Self>) {
        if self.grab.take().is_some() {
            cx.notify();
        }
    }

    fn clamp(&self, index: usize, value: f32) -> f32 {
        knob_spec(&self.params, index).map_or(value, |s| s.clamp(value))
    }

    fn on_scroll(&mut self, e: &gpui::ScrollEvent, cx: &mut Context<Self>) {
        let scene = self.scene();
        let Some(handle) = scene.hit(self.local(e.position), PLOT_W, PLOT_H) else {
            return;
        };
        let notches = match e.delta {
            ScrollDelta::Lines(l) => l.y,
            ScrollDelta::Pixels(p) => f32::from(p.y) / WHEEL_PIXELS_PER_NOTCH,
        };
        if let Handle::Node(band) = handle {
            if let Some((_, q)) = self.layout.bands.get(band).and_then(|b| b.free) {
                let value = self.clamp(q, q_after_wheel(self.value(q), notches));
                self.set_and_emit(q, value, cx);
            }
            return;
        }
        let Some(index) = scene.main_param(handle) else {
            return;
        };
        let Some(spec) = knob_spec(&self.params, index) else {
            return;
        };
        let fine = if e.modifiers.shift { FINE_FACTOR } else { 1.0 };
        let frac = spec.to_frac(self.value(index)) + notches * WHEEL_STEP * fine;
        let mut value = spec.from_frac(frac.clamp(0.0, 1.0));
        if let Handle::Split(i) = handle {
            value = self.scene().clamp_split(i, value, &self.params);
        }
        self.set_and_emit(index, value, cx);
    }

    /// Farbe des Bandes aus der Spurpalette.
    fn color(&self, band: usize) -> Hsla {
        let n = self.theme.track_palette.len().max(1);
        Hsla::from(self.theme.track_palette[band % n])
    }

    /// Ausschnitt des Bandes als Text.
    fn range_text(&self, band: usize) -> String {
        let hz = |v: f32| KnobSpec::new(20.0, 20_000.0, 1000.0, Mapping::Log, Unit::Hz).format(v);
        let scene = self.scene();
        if let Some((freq, q)) = self.layout.bands.get(band).and_then(|b| b.free) {
            let q = KnobSpec::new(0.1, 20.0, 1.0, Mapping::Log, Unit::None).format(self.value(q));
            return format!("{} \u{b7} Q {q}", hz(self.value(freq)));
        }
        let low = band.checked_sub(1).and_then(|i| scene.split_hz(i));
        match (low, scene.split_hz(band)) {
            (None, Some(high)) => format!("bis {}", hz(high)),
            (Some(low), Some(high)) => format!("{} \u{2013} {}", hz(low), hz(high)),
            (Some(low), None) => format!("ab {}", hz(low)),
            (None, None) => "alles".to_owned(),
        }
    }

    fn band_title(&self, band: usize) -> String {
        let name = self.layout.bands.get(band).map_or("", |b| b.name.as_str());
        format!("Band {name} \u{b7} {}", self.range_text(band))
    }

    fn reading(&self, band: usize) -> Option<BandLevel> {
        self.levels?.bands().get(band).copied()
    }
}

/// Text eines Pegels in dB mit Komma und Vorzeichen.
fn db_text(db: f32) -> String {
    KnobSpec::new(-96.0, 96.0, 0.0, Mapping::Linear, Unit::Db).format(db)
}

fn label(text: impl Into<gpui::SharedString>, color: Hsla) -> gpui::Div {
    div()
        .absolute()
        .whitespace_nowrap()
        .text_size(px(FONT_SMALL))
        .text_color(color)
        .child(text.into())
}

/// Was die Anzeige zum Zeichnen braucht.
struct Paint {
    theme: Theme,
    /// Je Band Ausschnitt, Farbe, gehört, gewählt.
    bands: Vec<((f32, f32), Hsla, bool, bool)>,
    set: Vec<f32>,
    range: Option<Vec<f32>>,
    live: Option<Vec<f32>>,
    spectrum: Vec<f32>,
    splits: Vec<(f32, bool)>,
    /// Je Band Schwelle (Griff), gemessener Pegel, Griff des Bereichs, Knoten.
    marks: Vec<Marks>,
}

struct Marks {
    threshold: (f32, f32),
    level: Option<f32>,
    range: (f32, f32),
    open: bool,
    node: Option<(f32, f32)>,
    active: [bool; 3],
}

impl Paint {
    fn draw(&self, bounds: Bounds<Pixels>, window: &mut Window) {
        let t = &self.theme;
        let (ox, oy) = (
            f32::from(bounds.origin.x) + MARGIN_L,
            f32::from(bounds.origin.y) + MARGIN_T,
        );
        let (grid, accent, text) = (
            Hsla::from(t.border),
            Hsla::from(t.accent),
            Hsla::from(t.text),
        );
        let bg = field_bg(t);
        window.paint_quad(fill(bounds, bg).corner_radii(px(4.0)));
        let rect = |window: &mut Window, x: f32, y: f32, w: f32, h: f32, c: Hsla| {
            let r = Bounds::new(point(px(ox + x), px(oy + y)), size(px(w), px(h)));
            window.paint_quad(fill(r, c));
        };
        for &((low, high), color, heard, selected) in &self.bands {
            let alpha = match (heard, selected) {
                (false, _) => 0.02,
                (true, true) => 0.14,
                (true, false) => 0.06,
            };
            rect(window, low, 0.0, high - low, PLOT_H, color.opacity(alpha));
        }
        for (hz, _) in FREQ_GRID {
            rect(
                window,
                x_of_freq(hz, PLOT_W),
                0.0,
                1.0,
                PLOT_H,
                grid.opacity(0.6),
            );
        }
        for (db, _) in GAIN_GRID {
            let c = if db == 0.0 { grid } else { grid.opacity(0.45) };
            rect(window, 0.0, y_of_gain(db, PLOT_H), PLOT_W, 1.0, c);
        }
        let x = |i: usize| ox + PLOT_W * i as f32 / (COLUMNS - 1) as f32;
        let line = |curve: &[f32]| -> Vec<(f32, f32)> {
            let points = curve.iter().enumerate();
            points
                .map(|(i, &db)| (x(i), oy + y_of_gain(db, PLOT_H)))
                .collect()
        };
        let spectrum: Vec<(f32, f32)> = self
            .spectrum
            .iter()
            .enumerate()
            .map(|(i, &db)| (x(i), oy + y_of_spec(db, PLOT_H)))
            .collect();
        area(
            window,
            &spectrum,
            oy + PLOT_H,
            Hsla::from(t.text_muted).opacity(0.14),
        );
        let set = line(&self.set);
        if let Some(range) = &self.range {
            // Die Fläche zwischen Gain und Gain samt Bereich.
            let mut path = gpui::PathBuilder::fill();
            let far = line(range);
            for (i, &(px_, py)) in set.iter().chain(far.iter().rev()).enumerate() {
                let p = point(px(px_), px(py));
                if i == 0 {
                    path.move_to(p);
                } else {
                    path.line_to(p);
                }
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, accent.opacity(0.18));
            }
        }
        stroke(window, 2.0, set.iter().copied(), accent);
        if let Some(live) = &self.live {
            // Gestrichelt: was gerade passiert.
            for dash in line(live).chunks(4) {
                stroke(window, 1.5, dash.iter().take(3).copied(), text);
            }
        }
        for (marks, &((low, high), color, heard, _)) in self.marks.iter().zip(&self.bands) {
            let color = if heard { color } else { color.opacity(0.35) };
            let (tx, ty) = marks.threshold;
            let inset = (low + 3.0, (high - 3.0).max(low + 3.0));
            rect(window, inset.0, ty, inset.1 - inset.0, 1.0, color);
            let h = if marks.active[0] { 8.0 } else { 6.0 };
            rect(window, tx - 7.0, ty - h / 2.0, 14.0, h, color);
            if let Some(level) = marks.level {
                let top = y_of_level(level, PLOT_H);
                rect(window, inset.0, top, 4.0, PLOT_H - top, color.opacity(0.6));
            }
        }
        for &(sx, active) in &self.splits {
            rect(window, sx, 0.0, 1.0, PLOT_H, Hsla::from(t.border_strong));
            let w = if active { 8.0 } else { 6.0 };
            let grip = Bounds::new(
                point(px(ox + sx - w / 2.0), px(oy + PLOT_H / 2.0 - 12.0)),
                size(px(w), px(24.0)),
            );
            window.paint_quad(fill(grip, text).corner_radii(px(w / 2.0)));
        }
        for (marks, &(_, color, heard, _)) in self.marks.iter().zip(&self.bands) {
            let color = if heard { color } else { color.opacity(0.35) };
            let (rx, ry) = marks.range;
            let grip = Bounds::new(
                point(px(ox + rx - GRIP_W / 2.0), px(oy + ry - GRIP_H / 2.0)),
                size(px(GRIP_W), px(GRIP_H)),
            );
            let inside = if marks.open { bg } else { color };
            let ring = if marks.active[1] { text } else { color };
            window.paint_quad(quad(
                grip,
                px(GRIP_H / 2.0),
                inside,
                px(1.5),
                ring,
                BorderStyle::default(),
            ));
            if let Some((nx, ny)) = marks.node {
                let r = if marks.active[2] { 9.0 } else { 7.0 };
                let node = Bounds::new(
                    point(px(ox + nx - r), px(oy + ny - r)),
                    size(px(2.0 * r), px(2.0 * r)),
                );
                window.paint_quad(quad(
                    node,
                    px(r),
                    color,
                    px(1.5),
                    text,
                    BorderStyle::default(),
                ));
            }
        }
    }
}

impl BandWindow {
    fn paint_data(&self) -> Paint {
        let scene = self.scene();
        let span = (CURVE_MAX_HZ / CURVE_MIN_HZ).ln();
        let curve = |gains: Vec<f32>| -> Vec<f32> {
            (0..COLUMNS)
                .map(|i| {
                    let hz = CURVE_MIN_HZ * (span * i as f32 / (COLUMNS - 1) as f32).exp();
                    scene.response_db(&gains, hz, self.sample_rate)
                })
                .collect()
        };
        let count = self.layout.bands.len();
        let any_range = (0..count).any(|b| !scene.open(b) && !scene.bypassed(b));
        let changes: Option<Vec<f32>> = self
            .levels
            .map(|l| l.bands().iter().map(|b| b.change_db).collect());
        let shown = self.grab.map(|g| g.handle).or(self.hover);
        let bands = (0..count)
            .map(|b| {
                (
                    scene.span_x(b, PLOT_W),
                    self.color(b),
                    scene.heard(b) && !scene.bypassed(b),
                    b == self.selected,
                )
            })
            .collect();
        let marks = (0..count)
            .map(|b| {
                let at = |h| scene.handle_pos(h, PLOT_W, PLOT_H);
                Marks {
                    threshold: at(Handle::Threshold(b)).unwrap_or_default(),
                    level: self.reading(b).map(|r| r.level_db),
                    range: at(Handle::Range(b)).unwrap_or_default(),
                    open: scene.open(b),
                    node: at(Handle::Node(b)),
                    active: [
                        shown == Some(Handle::Threshold(b)),
                        shown == Some(Handle::Range(b)),
                        shown == Some(Handle::Node(b)),
                    ],
                }
            })
            .collect();
        Paint {
            theme: self.theme,
            bands,
            set: curve(scene.gains(Curve::Set)),
            range: any_range.then(|| curve(scene.gains(Curve::Range))),
            live: changes.map(|c| curve(scene.gains(Curve::Live(&c)))),
            spectrum: self.spectrum.levels().to_vec(),
            splits: (0..self.layout.splits.len())
                .filter_map(|i| {
                    let x = x_of_freq(scene.split_hz(i)?, PLOT_W);
                    Some((x, shown == Some(Handle::Split(i))))
                })
                .collect(),
            marks,
        }
    }

    /// Der Hinweis am gegriffenen oder überfahrenen Griff.
    fn tip(&self) -> Option<(f32, f32, String)> {
        let handle = self.grab.map(|g| g.handle).or(self.hover)?;
        let scene = self.scene();
        let (x, y) = scene.handle_pos(handle, PLOT_W, PLOT_H)?;
        let band = handle.band().map(|b| self.band_title(b));
        let text = |index: usize| {
            knob_spec(&self.params, index).map_or_else(String::new, |s| s.format(self.value(index)))
        };
        let index = scene.main_param(handle)?;
        let tip = match handle {
            Handle::Split(_) => format!("Trennung {}", text(index)),
            Handle::Threshold(_) => format!("{}  Schwelle {}", band?, text(index)),
            Handle::Range(b) if scene.open(b) => format!("{}  Bereich offen", band?),
            Handle::Range(_) => format!("{}  Bereich {}", band?, text(index)),
            Handle::Node(_) | Handle::Band(_) => format!("{}  Gain {}", band?, text(index)),
        };
        Some((x, y, tip))
    }

    fn graph(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let (muted, dim) = (Hsla::from(t.text_muted), Hsla::from(t.text_dim));
        let paint = self.paint_data();
        let bounds_cell = Rc::clone(&self.bounds);
        let dragging = self.grab.is_some();
        let entity = cx.entity();
        let surface = canvas(
            |_, _, _| (),
            move |bounds, (), window: &mut Window, _| {
                bounds_cell.set(bounds);
                paint.draw(bounds, window);
                if !dragging {
                    return;
                }
                // Beim Ziehen hört die Ansicht Bewegung und Loslassen im ganzen Fenster ab.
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
        let mut root = div()
            .id("band-graph")
            .debug_selector(|| "band-graph".into())
            .relative()
            .flex_none()
            .w(px(BODY_W))
            .h(px(GRAPH_H))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &MouseDownEvent, _, cx| this.on_down(e, cx)),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, e: &MouseDownEvent, _, cx| this.on_right_down(e, cx)),
            )
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| this.on_move(e, cx)))
            .on_scroll(cx.listener(|this, e: &gpui::ScrollEvent, _, cx| this.on_scroll(e, cx)))
            .on_hover(cx.listener(|this, inside: &bool, _, cx| {
                if !inside && this.hover.take().is_some() {
                    cx.notify();
                }
            }))
            .child(surface);
        for (hz, text) in FREQ_GRID {
            root = root.child(
                label(text, muted)
                    .left(px(MARGIN_L + x_of_freq(hz, PLOT_W) - 10.0))
                    .top(px(GRAPH_H - MARGIN_B + 2.0)),
            );
        }
        for (db, text) in GAIN_GRID {
            root = root.child(
                label(text, muted)
                    .left(px(8.0))
                    .top(px(MARGIN_T + y_of_gain(db, PLOT_H) - 7.0)),
            );
        }
        for (db, text) in LEVEL_GRID {
            root = root.child(
                label(text, dim)
                    .left(px(BODY_W - MARGIN_R + 6.0))
                    .top(px(MARGIN_T + y_of_level(db, PLOT_H) - 7.0)),
            );
        }
        for band in 0..=self.layout.splits.len() {
            let (low, high) = self.scene().span_x(band, PLOT_W);
            if high - low < 48.0 || band >= self.layout.bands.len() {
                continue;
            }
            let name = self.layout.bands[band].name.clone();
            root = root.child(
                label(format!("Band {name}"), self.color(band))
                    .left(px(MARGIN_L + low + 8.0))
                    .top(px(MARGIN_T + 2.0)),
            );
        }
        // Freie Bänder tragen ihren Namen neben dem Knoten.
        for (i, band) in self.layout.bands.iter().enumerate() {
            let Some((x, y)) = self.scene().handle_pos(Handle::Node(i), PLOT_W, PLOT_H) else {
                continue;
            };
            root = root.child(
                label(band.name.clone(), self.color(i))
                    .left(px(MARGIN_L + x + 8.0))
                    .top(px(MARGIN_T + y - 20.0)),
            );
        }
        if let Some((x, y, tip)) = self.tip() {
            let chip = div()
                .absolute()
                .top(px((MARGIN_T + y - 30.0).max(2.0)))
                .px(px(6.0))
                .py(px(3.0))
                .rounded(px(4.0))
                .border_1()
                .border_color(Hsla::from(t.border_strong))
                .bg(Hsla::from(t.panel))
                .text_size(px(FONT_CHIP))
                .font_weight(FontWeight::MEDIUM)
                .text_color(Hsla::from(t.text))
                .whitespace_nowrap()
                .child(tip);
            root = root.child(if x < PLOT_W * 0.6 {
                chip.left(px(MARGIN_L + x + 14.0))
            } else {
                chip.right(px(BODY_W - MARGIN_L - x + 14.0))
            });
        }
        root.into_any_element()
    }

    /// Kleiner Schalter "S" oder "B" im Feld eines Bandes.
    fn band_switch(
        &self,
        name: &'static str,
        letter: &'static str,
        band: usize,
        index: usize,
        color: Hsla,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme;
        let on = self.on(index);
        div()
            .id((name, band))
            .debug_selector(move || format!("{name}-{band}"))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w(px(20.0))
            .h(px(17.0))
            .rounded(px(3.0))
            .border_1()
            .border_color(if on { color } else { Hsla::from(t.border) })
            .bg(if on { color } else { Hsla::from(t.control) })
            .text_size(px(FONT_SMALL))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(if on {
                on_accent(&t)
            } else {
                Hsla::from(t.text)
            })
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    let value = f32::from(u8::from(!this.on(index)));
                    this.set_and_emit(index, value, cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |_, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    cx.emit(BandEvent::Menu {
                        index,
                        at: e.position,
                    });
                }),
            )
            .child(letter)
            .into_any_element()
    }

    fn chips(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let count = self.layout.bands.len().max(1);
        let width = (BODY_W - (count - 1) as f32 * GAP) / count as f32;
        let chips: Vec<AnyElement> = (0..self.layout.bands.len())
            .map(|i| {
                let band = self.layout.bands[i].clone();
                let color = self.color(i);
                let chosen = i == self.selected;
                let change = self.reading(i).map(|r| r.change_db);
                let bar = change.map_or(0.0, |c| (c.abs() / BAR_DB).min(1.0) * BAR_W);
                let solo = self.band_switch("band-solo", "S", i, band.solo, color, cx);
                let bypass = self.band_switch("band-bypass", "B", i, band.bypass, color, cx);
                let top = div()
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .overflow_hidden()
                    .child(div().flex_none().size(px(8.0)).rounded_full().bg(color))
                    .child(
                        div()
                            .flex_none()
                            .text_size(px(FONT_VALUE))
                            .font_weight(FontWeight::BOLD)
                            .child(band.name.clone()),
                    )
                    .child(small(self.range_text(i), &t));
                let bottom = div()
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .child(
                        div()
                            .flex_none()
                            .w(px(BAR_W))
                            .h(px(4.0))
                            .rounded_full()
                            .bg(Hsla::from(t.meter_bg))
                            .child(div().w(px(bar)).h_full().rounded_full().bg(color)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .children(change.map(|c| small(db_text(c), &t))),
                    )
                    .child(solo)
                    .child(bypass);
                div()
                    .id(("band-chip", i))
                    .debug_selector(move || format!("band-chip-{i}"))
                    .flex()
                    .flex_none()
                    .flex_col()
                    .justify_between()
                    .w(px(width))
                    .h(px(CHIP_H))
                    .px(px(7.0))
                    .py(px(4.0))
                    .rounded(px(CARD_RADIUS))
                    .border_1()
                    .border_color(if chosen { color } else { Hsla::from(t.border) })
                    .bg(if chosen {
                        color.opacity(0.14)
                    } else {
                        field_bg(&t)
                    })
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _: &MouseDownEvent, _, cx| this.select(i, cx)),
                    )
                    .child(top)
                    .child(bottom)
                    .into_any_element()
            })
            .collect();
        div()
            .flex()
            .flex_none()
            .gap(px(GAP))
            .children(chips)
            .into_any_element()
    }

    /// Ein Regler des Effektfensters, rechts geklickt öffnet er "MIDI zuweisen".
    fn knob(&self, index: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let knob = self.knobs.get(index)?.clone()?;
        Some(
            div()
                .flex_none()
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |_, e: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        cx.emit(BandEvent::Menu {
                            index,
                            at: e.position,
                        });
                    }),
                )
                .child(knob)
                .into_any_element(),
        )
    }

    fn card(&self, name: &'static str, title: String, width: f32) -> gpui::Div {
        let t = self.theme;
        surface(width, CARD_H, &t).p(px(CARD_PAD)).child(
            div()
                .debug_selector(move || name.into())
                .flex_none()
                .h(px(TITLE_H))
                .whitespace_nowrap()
                .text_size(px(FONT_SMALL))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(Hsla::from(t.text_muted))
                .child(title),
        )
    }

    /// Die Karten mit den Reglern des gewählten Bandes und für alle Bänder.
    fn cards(&self, cx: &mut Context<Self>) -> AnyElement {
        let n = self.layout.common.len();
        let common_w = n as f32 * KNOB_W + n.saturating_sub(1) as f32 * ITEM_GAP;
        let common_w = common_w + 2.0 * CARD_PAD + 2.0;
        let band_w = BODY_W - common_w - GAP;
        let row =
            |knobs: Vec<AnyElement>| div().flex().flex_none().gap(px(ITEM_GAP)).children(knobs);
        let indices = self
            .layout
            .bands
            .get(self.selected)
            .map(|b| b.knobs().map(|(index, _)| index));
        let band_knobs: Vec<AnyElement> = indices
            .into_iter()
            .flatten()
            .filter_map(|i| self.knob(i, cx))
            .collect();
        let common: Vec<AnyElement> = self
            .layout
            .common
            .clone()
            .into_iter()
            .filter_map(|i| self.knob(i, cx))
            .collect();
        let inner = band_w - 2.0 * CARD_PAD - 2.0;
        let band = surface(band_w, CARD_H, &self.theme)
            .debug_selector(|| "band-card".into())
            .p(px(CARD_PAD))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .w(px(inner))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_none()
                            .child(
                                div()
                                    .h(px(TITLE_H))
                                    .whitespace_nowrap()
                                    .text_size(px(FONT_SMALL))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(self.color(self.selected))
                                    .child(self.band_title(self.selected)),
                            )
                            .child(row(band_knobs)),
                    )
                    .child(self.transfer()),
            );
        let all = self
            .card("band-common", "Alle Bänder".to_owned(), common_w)
            .child(row(common));
        div()
            .flex()
            .flex_none()
            .gap(px(GAP))
            .child(band)
            .child(all)
            .into_any_element()
    }

    /// Die kleine Kennlinie des gewählten Bandes mit dem laufenden Punkt.
    fn transfer(&self) -> AnyElement {
        let t = self.theme;
        let Some(b) = self.layout.bands.get(self.selected) else {
            return div().into_any_element();
        };
        let color = self.color(self.selected);
        let (threshold, range, knee) = (
            self.value(b.threshold),
            self.value(b.range),
            self.value(b.knee),
        );
        let common = self.layout.ratio.map_or(2.0, |i| self.value(i));
        let ratio = effective_ratio(self.value(b.ratio), common);
        let bypassed = self.on(b.bypass);
        let gain = if bypassed { 0.0 } else { self.value(b.gain) };
        let out = move |level: f32| {
            let change = if bypassed {
                0.0
            } else {
                transfer_db(level, threshold, ratio, knee, range)
            };
            level + change + gain
        };
        let dot = self.reading(self.selected).map(|r| {
            let change = if bypassed { 0.0 } else { r.change_db };
            (r.level_db, r.level_db + change + gain)
        });
        let (bg, grid, text) = (field_bg(&t), Hsla::from(t.border), Hsla::from(t.text));
        canvas(
            |_, _, _| (),
            move |bounds, (), window: &mut Window, _| {
                window.paint_quad(fill(bounds, bg).corner_radii(px(4.0)));
                let (x0, y0) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
                let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                let span = LEVEL_MAX_DB - LEVEL_MIN_DB;
                let share = |db: f32| (db.clamp(LEVEL_MIN_DB, LEVEL_MAX_DB) - LEVEL_MIN_DB) / span;
                let x_of = |db: f32| x0 + w * share(db);
                let y_of = |db: f32| y0 + h * (1.0 - share(db));
                let at = Bounds::new(point(px(x_of(threshold)), px(y0)), size(px(1.0), px(h)));
                window.paint_quad(fill(at, grid));
                let ends = [LEVEL_MIN_DB, LEVEL_MAX_DB];
                stroke(window, 1.0, ends.map(|d| (x_of(d), y_of(d))), grid);
                let curve = (0..=60).map(|i| {
                    let level = LEVEL_MIN_DB + span * i as f32 / 60.0;
                    (x_of(level), y_of(out(level)))
                });
                stroke(window, 1.5, curve, color);
                if let Some((level, result)) = dot {
                    let r = 3.5;
                    let dot = Bounds::new(
                        point(px(x_of(level) - r), px(y_of(result) - r)),
                        size(px(2.0 * r), px(2.0 * r)),
                    );
                    window.paint_quad(fill(dot, text).corner_radii(px(r)));
                }
            },
        )
        .flex_none()
        .size(px(CURVE_SIDE))
        .into_any_element()
    }
}

impl Render for BandWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let graph = self.graph(cx);
        let chips = self.chips(cx);
        let cards = self.cards(cx);
        div()
            .debug_selector(|| "band-window".into())
            .flex()
            .flex_none()
            .flex_col()
            .gap(px(GAP))
            .w(px(BODY_W))
            .when(self.grab.is_some(), |d| d.cursor_grabbing())
            .child(graph)
            .child(chips)
            .child(cards)
    }
}
