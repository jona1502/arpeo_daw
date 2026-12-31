//! Undo Schritte für Regler, deren Wert außerhalb des Projekts liegt: eingebaute Effekte, die
//! Master Lautstärke und Plugins. Ohne gpui.
//!
//! Eine Bewegung ist ein Schritt. [`ValueGestures`] sammelt sie, solange die Maustaste gehalten
//! wird, sonst (Mausrad, MIDI) bis sie [`GESTURE_IDLE`] ruht. Schreibt die Aufnahme von
//! Automation gerade denselben Regler, gibt es keinen eigenen Schritt: der alte Wert reist mit
//! der Strecke mit ([`RecordedEdit`]).

use std::collections::BTreeSet;
use std::time::Instant;

use rustdaw_model::{AssetId, AutoTarget, Project};
use rustdaw_protocol::Command;

use crate::chrome::volume::db_to_gain;
use crate::history::{Commands, Edit, InsertState};
use crate::link::MASTER_VOLUME;
use crate::midi_learn::{ControlTarget, GESTURE_IDLE};
use crate::timeline::autolane_edit::RecordLaneEdit;

/// Ein Regler, der sich bewegt hat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ValueChange {
    /// Der Regler: Effekt, Master oder Plugin.
    pub target: ControlTarget,
    /// Wert vorher, in der Einheit des Reglers.
    pub from: f64,
    /// Wert nachher.
    pub to: f64,
}

impl ValueChange {
    /// Ob beide Regler zum selben Fenster gehören.
    fn same_window(&self, other: ControlTarget) -> bool {
        use ControlTarget::{Effect, MasterVolume, Plugin};
        match (self.target, other) {
            (
                Effect { key, kind, .. },
                Effect {
                    key: k, kind: d, ..
                },
            ) => key == k && kind == d,
            (Plugin { instance, .. }, Plugin { instance: i, .. }) => instance == i,
            (MasterVolume, MasterVolume) => true,
            _ => false,
        }
    }
}

/// Was ein Schritt außer den Effekten noch außerhalb des Projekts setzt.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outside {
    /// Master Lautstärke in dB.
    pub master_db: Option<f32>,
    /// Parameter von Plugins: Instanz, Kennung, Wert.
    pub plugins: Vec<(u64, u32, f64)>,
}

/// Ein oder mehrere Regler, gemeinsam zurückzunehmen.
#[derive(Clone, Debug, PartialEq)]
pub struct ValueEdit {
    /// Name im Verlauf.
    pub label: String,
    /// Die Regler.
    pub changes: Vec<ValueChange>,
}

impl ValueEdit {
    fn value(change: &ValueChange, redo: bool) -> f64 {
        if redo { change.to } else { change.from }
    }

    /// Die Engine bekommt die Master Lautstärke als Befehl, Effekte und Plugins gehen über die
    /// Shell.
    fn commands(&self, redo: bool, out: &mut Commands) {
        for change in &self.changes {
            if change.target == ControlTarget::MasterVolume {
                out.push(Command::SetParam {
                    param: MASTER_VOLUME,
                    value: db_to_gain(Self::value(change, redo) as f32),
                });
            }
        }
    }
}

impl Edit for ValueEdit {
    fn apply(&self, out: &mut Commands) {
        self.commands(true, out);
    }

    fn revert(&self, out: &mut Commands) {
        self.commands(false, out);
    }

    /// Je Fenster ein Zustand, unbewegte Regler als NaN.
    fn insert_values(&self, redo: bool) -> Vec<InsertState> {
        let mut states: Vec<InsertState> = Vec::new();
        for change in &self.changes {
            let ControlTarget::Effect { key, kind, index } = change.target else {
                continue;
            };
            let found = states.iter().position(|s| s.key == key && s.kind == kind);
            let at = found.unwrap_or_else(|| {
                states.push(InsertState {
                    key,
                    kind,
                    values: vec![f32::NAN; kind.param_count()],
                });
                states.len() - 1
            });
            if let Some(slot) = states.get_mut(at).and_then(|s| s.values.get_mut(index)) {
                *slot = Self::value(change, redo) as f32;
            }
        }
        states
    }

    fn outside(&self, redo: bool) -> Outside {
        let mut out = Outside::default();
        for change in &self.changes {
            let value = Self::value(change, redo);
            match change.target {
                ControlTarget::MasterVolume => out.master_db = Some(value as f32),
                ControlTarget::Plugin { instance, param } => {
                    out.plugins.push((instance, param, value));
                }
                _ => {}
            }
        }
        out
    }

    fn approx_bytes(&self) -> usize {
        std::mem::size_of_val(self)
            + self.label.len()
            + self.changes.len() * std::mem::size_of::<ValueChange>()
    }

    fn label(&self) -> String {
        self.label.clone()
    }
}

/// Eine aufgenommene Strecke samt den Reglern, die sie geschrieben haben.
#[derive(Clone, Debug, PartialEq)]
pub struct RecordedEdit {
    /// Die Strecke.
    pub lane: RecordLaneEdit,
    /// Die Regler dazu.
    pub values: ValueEdit,
}

impl Edit for RecordedEdit {
    fn apply(&self, out: &mut Commands) {
        self.lane.apply(out);
        self.values.apply(out);
    }

    fn revert(&self, out: &mut Commands) {
        self.values.revert(out);
        self.lane.revert(out);
    }

    fn apply_project(&self, project: &mut Project) {
        self.lane.apply_project(project);
    }

    fn revert_project(&self, project: &mut Project) {
        self.lane.revert_project(project);
    }

    fn insert_values(&self, redo: bool) -> Vec<InsertState> {
        self.values.insert_values(redo)
    }

    fn outside(&self, redo: bool) -> Outside {
        self.values.outside(redo)
    }

    fn assets(&self, out: &mut BTreeSet<AssetId>) {
        self.lane.assets(out);
    }

    fn approx_bytes(&self) -> usize {
        self.lane.approx_bytes() + self.values.approx_bytes()
    }

    fn label(&self) -> String {
        self.lane.label()
    }
}

/// Die Namen für den Verlauf.
#[derive(Clone, Debug)]
pub struct Names {
    /// Ein einzelner Regler.
    pub param: String,
    /// Das ganze Fenster, wenn sich mehrere Regler bewegt haben.
    pub window: String,
}

#[derive(Debug)]
struct Open {
    edit: ValueEdit,
    window: String,
    last: Instant,
}

/// Die laufenden Bewegungen.
#[derive(Debug, Default)]
pub struct ValueGestures {
    held: bool,
    open: Vec<Open>,
    /// Bewegungen, die auf ihre Strecke der Automation warten.
    riding: Vec<(AutoTarget, ValueEdit)>,
}

impl ValueGestures {
    /// Die linke Maustaste wird gehalten oder nicht.
    pub fn set_held(&mut self, held: bool) {
        self.held = held;
    }

    /// Ob die linke Maustaste gehalten wird.
    pub fn held(&self) -> bool {
        self.held
    }

    /// Ein Regler hat sich bewegt. Bei gehaltener Taste gehört alles aus einem Fenster zusammen,
    /// sonst nur derselbe Regler.
    pub fn note(&mut self, change: ValueChange, names: Names, now: Instant) {
        let held = self.held;
        let found = self.open.iter_mut().find(|open| {
            let mut changes = open.edit.changes.iter();
            changes.any(|c| c.target == change.target || (held && c.same_window(change.target)))
        });
        let Some(open) = found else {
            let edit = ValueEdit {
                label: names.param,
                changes: vec![change],
            };
            self.open.push(Open {
                edit,
                window: names.window,
                last: now,
            });
            return;
        };
        open.last = now;
        if extend(&mut open.edit, change) {
            open.edit.label.clone_from(&open.window);
        }
    }

    /// Die Bewegungen, die ruhen. Bei gehaltener Taste keine.
    pub fn take_idle(&mut self, now: Instant) -> Vec<ValueEdit> {
        if self.held {
            return Vec::new();
        }
        self.take(|open| now.saturating_duration_since(open.last) >= GESTURE_IDLE)
    }

    /// Alle Bewegungen.
    pub fn take_all(&mut self) -> Vec<ValueEdit> {
        self.take(|_| true)
    }

    fn take(&mut self, done: impl Fn(&Open) -> bool) -> Vec<ValueEdit> {
        let (out, open) = std::mem::take(&mut self.open)
            .into_iter()
            .partition::<Vec<_>, _>(done);
        self.open = open;
        out.into_iter()
            .filter_map(|open| moved(open.edit))
            .collect()
    }

    /// Wie [`ValueGestures::note`] für einen Regler, den die Aufnahme von Automation in `lane`
    /// schreibt.
    pub fn ride(&mut self, lane: AutoTarget, change: ValueChange, names: Names) {
        match self.riding.iter_mut().find(|(target, _)| *target == lane) {
            Some((_, edit)) => {
                extend(edit, change);
            }
            None => self.riding.push((
                lane,
                ValueEdit {
                    label: names.param,
                    changes: vec![change],
                },
            )),
        }
    }

    /// Die Regler zur fertigen Strecke von `lane`.
    pub fn take_riding(&mut self, lane: AutoTarget) -> Option<ValueEdit> {
        let at = self.riding.iter().position(|(target, _)| *target == lane)?;
        moved(self.riding.remove(at).1)
    }

    /// Regler, deren Aufnahme ohne Strecke endete. Sie werden gewöhnliche Schritte.
    pub fn take_orphans(&mut self, writes: impl Fn(AutoTarget) -> bool) -> Vec<ValueEdit> {
        let (open, done) = std::mem::take(&mut self.riding)
            .into_iter()
            .partition::<Vec<_>, _>(|(lane, _)| writes(*lane));
        self.riding = open;
        done.into_iter()
            .filter_map(|(_, edit)| moved(edit))
            .collect()
    }

    /// Vergisst alle Bewegungen, für ein anderes Projekt.
    pub fn clear(&mut self) {
        self.open.clear();
        self.riding.clear();
    }
}

/// Nimmt `change` in `edit` auf. `true`, wenn ein weiterer Regler dazukam.
fn extend(edit: &mut ValueEdit, change: ValueChange) -> bool {
    match edit.changes.iter_mut().find(|c| c.target == change.target) {
        Some(known) => {
            known.to = change.to;
            false
        }
        None => {
            edit.changes.push(change);
            true
        }
    }
}

/// Der Edit ohne Regler, die wieder am Anfang stehen, `None`, wenn keiner bleibt.
fn moved(mut edit: ValueEdit) -> Option<ValueEdit> {
    edit.changes.retain(|c| c.from != c.to);
    (!edit.changes.is_empty()).then_some(edit)
}
