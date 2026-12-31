//! Die senkrechten Pegel der großen Spurzeile als eigene gpui Ansicht (ADR 0086).
//!
//! Wie beim Mixer (`mixer::meter_view`) hält jeder Pegel seine Balken in einer eigenen Entity.
//! Sie merkt sich nur ganze Pixel und wird nur benachrichtigt, wenn sich einer ändert.

use std::collections::HashMap;

use gpui::{
    AppContext, Context, Entity, Hsla, IntoElement, ParentElement, Render, Styled, Window, div, px,
};
use rustdaw_model::{Project, TrackId};

use crate::chrome::state::{LevelZone, level_zone};
use crate::mixer::db_to_position;
use crate::mixer::meters::{MixerMeters, StripMeter};
use crate::song::big_cells::send_meter_db;
use crate::song::latency::LatencyViews;
use crate::theme::Theme;

/// Höhe des Pegels im Spurkopf einer großen Zeile der Höhe `row_h`. Niedrige Zeilen lassen
/// weniger Rand.
pub const fn head_meter_h(row_h: f32) -> f32 {
    if row_h >= 64.0 {
        row_h - 16.0
    } else {
        row_h - 8.0
    }
}
/// Breite eines Balkens im Spurkopf.
const HEAD_BAR_W: f32 = 6.0;
/// Höhe des kleinen Pegels eines Sends.
const SEND_METER_H: f32 = 13.0;
/// Breite des kleinen Pegels eines Sends.
const SEND_BAR_W: f32 = 3.0;

/// Die Pegel aller Spurzeilen: Meter des Mixers und je gezeigtem Balken eine Ansicht.
#[derive(Default)]
pub struct MeterViews {
    /// Die Zeilen mit der Latenz je Spur, sie leben wie die Pegel neben der Zeile.
    pub latency: LatencyViews,
    /// Ballistik und Haltezeit, wie im Mixer.
    pub levels: MixerMeters,
    tracks: HashMap<TrackId, Entity<LevelBars>>,
    sends: HashMap<(TrackId, usize), Entity<LevelBars>>,
    master: Option<Entity<LevelBars>>,
}

/// Die Spitzenpegel links und rechts in dB, stumm ohne Meter.
fn peaks(strip: Option<&StripMeter>) -> [f32; 2] {
    strip.map_or([f32::NEG_INFINITY; 2], |s| {
        [s.left.peak_db(), s.right.peak_db()]
    })
}

impl MeterViews {
    /// Die Balken der Spur, `None` vor dem ersten [`MeterViews::ensure`].
    pub fn track(&self, id: TrackId) -> Option<&Entity<LevelBars>> {
        self.tracks.get(&id)
    }

    /// Der kleine Balken des Sends auf `slot`.
    pub fn send(&self, id: TrackId, slot: usize) -> Option<&Entity<LevelBars>> {
        self.sends.get(&(id, slot))
    }

    /// Die Balken des Masters.
    pub fn master(&self) -> Option<&Entity<LevelBars>> {
        self.master.as_ref()
    }

    /// Legt fehlende Balken an (je Spur, je belegtem Send, Master), entfernt die verschwundener
    /// Spuren und führt alle nach. `row_h` gibt die Höhe der Zeile der Spur, `None` des Masters.
    pub fn ensure<V: 'static>(
        &mut self,
        project: &Project,
        theme: Theme,
        row_h: impl Fn(Option<TrackId>) -> f32,
        cx: &mut Context<V>,
    ) {
        let sized = self
            .tracks
            .iter()
            .map(|(id, view)| (Some(*id), view))
            .chain(self.master.iter().map(|view| (None, view)));
        for (id, view) in sized {
            let head_h = head_meter_h(row_h(id));
            if view.read(cx).height != head_h {
                view.update(cx, |bars, cx| {
                    bars.set_height(head_h);
                    cx.notify();
                });
            }
        }
        self.tracks.retain(|id, _| project.track(*id).is_some());
        self.sends.retain(|(id, slot), _| {
            project
                .track(*id)
                .and_then(|t| t.sends.get(*slot))
                .is_some_and(|s| s.target.is_some())
        });
        for track in &project.tracks {
            let head_h = head_meter_h(row_h(Some(track.id)));
            self.tracks
                .entry(track.id)
                .or_insert_with(|| cx.new(|_| LevelBars::new(theme, head_h, HEAD_BAR_W, true)));
            for (slot, send) in track.sends.iter().enumerate() {
                if send.target.is_some() {
                    self.sends.entry((track.id, slot)).or_insert_with(|| {
                        cx.new(|_| LevelBars::new(theme, SEND_METER_H, SEND_BAR_W, false))
                    });
                }
            }
        }
        let head_h = head_meter_h(row_h(None));
        self.master
            .get_or_insert_with(|| cx.new(|_| LevelBars::new(theme, head_h, HEAD_BAR_W, true)));
        self.latency.ensure(project, theme, cx);
        self.refresh(project, theme, cx);
    }

    /// Gibt den Balken die jetzigen Pegel, neu gezeichnet wird nur, was sich sichtbar ändert.
    pub fn refresh<V: 'static>(&self, project: &Project, theme: Theme, cx: &mut Context<V>) {
        let set = |view: &Entity<LevelBars>, db: [f32; 2], cx: &mut Context<V>| {
            view.update(cx, |bars, cx| {
                if bars.set(db, theme) {
                    cx.notify();
                }
            });
        };
        for (id, view) in &self.tracks {
            set(view, peaks(self.levels.track(*id)), cx);
        }
        for ((id, slot), view) in &self.sends {
            let Some(track) = project.track(*id) else {
                continue;
            };
            let Some(send) = track.sends.get(*slot) else {
                continue;
            };
            let [l, r] = peaks(self.levels.track(*id));
            let db = send_meter_db(l.max(r), track.volume_db, send);
            set(view, [db, db], cx);
        }
        if let Some(view) = &self.master {
            set(view, peaks(Some(self.levels.master())), cx);
        }
    }
}

/// Balken eines Pegels: ein oder zwei nebeneinander, von unten gefüllt.
pub struct LevelBars {
    theme: Theme,
    height: f32,
    bar_w: f32,
    stereo: bool,
    fill: [u16; 2],
}

impl LevelBars {
    /// Stille Balken der Höhe `height`, je `bar_w` breit, `stereo` zwei statt einem.
    pub fn new(theme: Theme, height: f32, bar_w: f32, stereo: bool) -> Self {
        Self {
            theme,
            height,
            bar_w,
            stereo,
            fill: [0, 0],
        }
    }

    /// Ändert die Höhe, die Füllung setzt der nächste [`LevelBars::set`].
    fn set_height(&mut self, height: f32) {
        self.height = height;
    }

    /// Übernimmt Pegel in dB und das Farbschema. `true`, wenn neu zu zeichnen ist.
    pub fn set(&mut self, db: [f32; 2], theme: Theme) -> bool {
        let pixels = |db: f32| {
            (db_to_position(db) * self.height)
                .round()
                .clamp(0.0, 1000.0) as u16
        };
        let fill = [pixels(db[0]), if self.stereo { pixels(db[1]) } else { 0 }];
        let changed = self.fill != fill || self.theme != theme;
        self.fill = fill;
        self.theme = theme;
        changed
    }

    /// Ein Balken: grün, darüber gelb und rot in den Zonen des Mixers.
    fn bar(&self, fill: u16) -> impl IntoElement {
        let t = self.theme;
        let fill = f32::from(fill).min(self.height);
        // Die Zonen liegen dort, wo `level_zone` die Farbe wechselt.
        let edge = |zone: LevelZone, fallback: f32| {
            (-240..=0)
                .map(|tenth| tenth as f32 / 10.0)
                .find(|db| level_zone(*db) == zone)
                .map_or(fallback, |db| db_to_position(db) * self.height)
        };
        let clip = edge(LevelZone::Clip, self.height);
        let warn = edge(LevelZone::Warn, clip);
        let part = |from: f32, to: f32, color| {
            div()
                .absolute()
                .left_0()
                .w_full()
                .bottom(px(from))
                .h(px((fill.min(to) - from).max(0.0)))
                .bg(Hsla::from(color))
        };
        div()
            .relative()
            .flex_none()
            .w(px(self.bar_w))
            .h(px(self.height))
            .overflow_hidden()
            .bg(Hsla::from(t.meter_bg))
            .child(part(0.0, warn, t.meter_ok))
            .child(part(warn, clip, t.meter_warn))
            .child(part(clip, self.height, t.meter_clip))
    }
}

impl Render for LevelBars {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let row = div().flex().flex_none().gap(px(2.0));
        let row = row.child(self.bar(self.fill[0]));
        if self.stereo {
            row.child(self.bar(self.fill[1]))
        } else {
            row
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_visible_change_redraws() {
        let t = Theme::dark();
        let mut bars = LevelBars::new(t, 100.0, 6.0, true);
        assert!(!bars.set([f32::NEG_INFINITY; 2], t));
        assert!(bars.set([-9.0, -12.0], t));
        assert!(!bars.set([-9.0, -12.0], t));
        assert!(!bars.set([-9.001, -12.0], t), "unter einem Pixel");
        assert!(bars.set([-9.0, -12.0], Theme::light()));
    }
}
