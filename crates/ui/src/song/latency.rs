//! Die kleine Zeile mit der Latenz aller Effekte einer Spur unter Vol und Pan (ADR 0086),
//! auch im Kopf der Plugin Reihe des Vollbild Mixers. Die Werte je Platz liefert die Engine so, wie sie sie
//! ausgleicht: auch im Bypass, ohne Effekte in Ausblendung.

use crate::i18n::effect_label;
use crate::i18n::localize;
use crate::i18n::{SongKey, SongMsg};
use std::collections::{HashMap, HashSet};

use gpui::{
    AppContext, Context, Entity, Hsla, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, Styled, Window, div, px,
};
use rustdaw_model::{Project, Slot, TrackId};

use crate::design::FONT_SMALL;
use crate::mixer::view::NameTip;
use crate::popup::effect_logic::{InsertOwner, Key};
use crate::theme::Theme;
use crate::widgets::floating::Floating;

/// Ab so vielen Millisekunden hört man die Verzögerung beim Singen oder Spielen.
pub const WARN_MS: f32 = 10.0;
/// Höhe der Zeile.
pub const LINE_H: f32 = 14.0;
/// Schmaler oder niedriger fällt die Zeile als Erstes weg.
const MIN_COLUMN_W: f32 = 84.0;
const MIN_ROW_H: f32 = 124.0;

/// Ob die Zeile in eine Spalte I/O der Breite `column_w` einer Spurzeile der Höhe `row_h` passt.
pub fn fits(column_w: f32, row_h: f32) -> bool {
    column_w >= MIN_COLUMN_W && row_h >= MIN_ROW_H
}

/// Millisekunden zum Lesen: eine Nachkommastelle unter 100 ms, sonst ganze.
pub fn ms_text(ms: f32) -> String {
    let tenths = (ms * 10.0).round() / 10.0;
    if tenths <= 0.0 {
        "0 ms".to_owned()
    } else if tenths < 100.0 {
        localize(format!("{tenths:.1} ms"))
    } else {
        format!("{:.0} ms", ms.round())
    }
}

/// Die Latenz einer Kette, wie die Zeile und ihr Hinweis sie zeigen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChainLatency {
    /// Je belegtem Platz Name und Millisekunden.
    pub effects: Vec<(SharedString, f32)>,
    /// Um so viel verzögert der Ausgleich das ganze Projekt, `None` ohne Engine.
    pub project_ms: Option<f32>,
    /// Ob die Spur scharf ist oder mitgehört wird.
    pub live: bool,
}

/// Sammelt die belegten Plätze von `slots`, `ms` liefert die Latenz je Platz.
pub fn read(
    slots: &[Slot],
    owner: InsertOwner,
    ms: &dyn Fn(Key) -> f32,
    project_ms: Option<f32>,
    live: bool,
) -> ChainLatency {
    let effects = slots
        .iter()
        .enumerate()
        .filter_map(|(slot, s)| match s {
            Slot::Plugin { name, .. } => {
                Some((effect_label(name).to_owned().into(), ms((owner, slot))))
            }
            Slot::Empty => None,
        })
        .collect();
    ChainLatency {
        effects,
        project_ms,
        live,
    }
}

impl ChainLatency {
    /// Alle Effekte zusammen in Millisekunden.
    pub fn total(&self) -> f32 {
        self.effects.iter().map(|(_, ms)| ms).sum()
    }

    /// Ob die Zahl in der Warnfarbe steht.
    pub fn warns(&self) -> bool {
        self.live && self.total() >= WARN_MS
    }

    /// Text der Zeile, `None` ohne Effekt: leere Spuren bleiben ruhig.
    pub fn label(&self) -> Option<String> {
        (!self.effects.is_empty()).then(|| {
            SongMsg::LatencyShort {
                a0: &(ms_text(self.total())).to_string(),
            }
            .text()
        })
    }

    /// Text des Hinweises beim Darüberfahren.
    pub fn tip(&self) -> String {
        let mut tip = SongKey::LatencyTip.t().to_owned();
        for (name, ms) in &self.effects {
            tip.push_str(&format!("\n{name}: {}", ms_text(*ms)));
        }
        tip.push_str(
            &SongMsg::LatencyTotal {
                a0: &(ms_text(self.total())).to_string(),
            }
            .text(),
        );
        if let Some(ms) = self.project_ms {
            tip.push_str(&SongMsg::ProjectDelayed { ms: &ms_text(ms) }.text());
        }
        if self.warns() {
            tip.push_str(SongKey::LatencyWarning.t());
        }
        tip
    }
}

/// Die Zeile als eigene Ansicht, neu gezeichnet nur, wenn sich etwas ändert.
pub struct LatencyLine {
    theme: Theme,
    /// `latency-<Spur>` oder `latency-master`.
    selector: SharedString,
    data: ChainLatency,
    /// Steht am Anfang der Zeile statt mittig.
    at_start: bool,
}

impl LatencyLine {
    /// Eine noch leere Zeile.
    pub fn new(theme: Theme, selector: SharedString) -> Self {
        Self {
            theme,
            selector,
            data: ChainLatency::default(),
            at_start: false,
        }
    }

    /// Setzt den Text an den Anfang, für eine Zeile neben anderem Text.
    pub fn at_start(mut self) -> Self {
        self.at_start = true;
        self
    }

    /// Was die Zeile gerade zeigt.
    pub fn data(&self) -> &ChainLatency {
        &self.data
    }

    /// Übernimmt neue Werte.
    pub fn set(&mut self, data: ChainLatency, theme: Theme, cx: &mut Context<Self>) {
        if self.data != data || self.theme != theme {
            self.data = data;
            self.theme = theme;
            cx.notify();
        }
    }
}

impl Render for LatencyLine {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        // Die Höhe steht auch leer, so springt nichts, wenn der erste Effekt dazukommt.
        let line = div()
            .flex()
            .flex_none()
            .w_full()
            .h(px(LINE_H))
            .line_height(px(LINE_H));
        let line = if self.at_start {
            line
        } else {
            line.justify_center()
        };
        let Some(label) = self.data.label() else {
            return line;
        };
        let color = if self.data.warns() {
            t.meter_warn
        } else {
            t.text_muted
        };
        let tip = SharedString::from(self.data.tip());
        let selector = self.selector.clone();
        line.child(
            div()
                .id(selector.clone())
                .debug_selector(move || selector.to_string())
                .whitespace_nowrap()
                .text_size(px(FONT_SMALL))
                .text_color(Hsla::from(color))
                .hint(move || NameTip(tip.clone(), t))
                .child(label),
        )
    }
}

/// Die Zeilen aller Spuren und des Masters.
#[derive(Default)]
pub struct LatencyViews {
    tracks: HashMap<TrackId, Entity<LatencyLine>>,
    master: Option<Entity<LatencyLine>>,
}

impl LatencyViews {
    /// Die Zeile der Spur, `None` ist der Master.
    pub fn get(&self, owner: Option<TrackId>) -> Option<&Entity<LatencyLine>> {
        match owner {
            Some(id) => self.tracks.get(&id),
            None => self.master.as_ref(),
        }
    }

    /// Legt fehlende Zeilen an und entfernt die verschwundener Spuren.
    pub fn ensure<V: 'static>(&mut self, project: &Project, theme: Theme, cx: &mut Context<V>) {
        self.tracks.retain(|id, _| project.track(*id).is_some());
        for track in &project.tracks {
            let id = track.id;
            self.tracks.entry(id).or_insert_with(|| {
                cx.new(|_| LatencyLine::new(theme, format!("latency-{}", id.0).into()))
            });
        }
        self.master
            .get_or_insert_with(|| cx.new(|_| LatencyLine::new(theme, "latency-master".into())));
    }

    /// Gibt jeder Zeile die jetzigen Werte.
    pub fn sync<V: 'static>(
        &self,
        project: &Project,
        theme: Theme,
        monitored: &HashSet<TrackId>,
        ms: &dyn Fn(Key) -> f32,
        project_ms: Option<f32>,
        cx: &mut Context<V>,
    ) {
        for track in &project.tracks {
            let Some(view) = self.tracks.get(&track.id) else {
                continue;
            };
            let live = track.rec_arm || monitored.contains(&track.id);
            let owner = InsertOwner::Track(track.id);
            let data = read(&track.inserts, owner, ms, project_ms, live);
            view.update(cx, |line, cx| line.set(data, theme, cx));
        }
        if let Some(view) = &self.master {
            let owner = InsertOwner::Master;
            let data = read(&project.master_inserts, owner, ms, project_ms, false);
            view.update(cx, |line, cx| line.set(data, theme, cx));
        }
    }
}

#[cfg(test)]
#[path = "latency_tests.rs"]
mod tests;
