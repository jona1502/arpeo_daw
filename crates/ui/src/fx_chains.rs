//! Effektketten: alle Plätze einer Spur auf einmal belegen (ADR 0073), ohne gpui.
//!
//! Eine Kette nennt ihre Effekte der Reihe nach, mit Reglerwerten nach Namen wie ein Preset
//! ([`crate::fx_presets`]). Laden belegt die Plätze ab A und ist mit allen Werten ein einziger
//! Undo Schritt ([`LoadChainEdit`]). Tonart und Stimmlage gehören zum Song, keine Kette setzt sie.

use crate::i18n::{FxKey, FxMsg, effect_label, preset_label};
use rustdaw_model::{AutoLane, AutoTarget, INSERT_SLOTS, Project, Slot};

use crate::fx_params::FxKind;
use crate::fx_presets::{PresetEntry, named_values, of_the_song, resolve};
use crate::fx_values::FxValues;
use crate::history::{Commands, Edit, InsertState};
use crate::history_size as size;
use crate::popup::effect_logic::InsertOwner;
use crate::song::clip_lanes::{
    SavedLanes, restore_lanes, retarget_slots, saved_bytes, saved_lanes,
};
use crate::song::families::{LAYER_NO_EFFECT, is_layer};

/// Die Zeile in den Menüs der Plätze.
pub const CHAINS_ENTRY: FxKey = FxKey::ChainsEntry;

/// Die Menüs geben die Zeile direkt als Kind aus, aufgelöst wird beim Zeichnen.
impl gpui::IntoElement for FxKey {
    type Element = &'static str;

    fn into_element(self) -> Self::Element {
        self.t()
    }
}

mod factory;

pub use factory::{FactoryChain, factory};

/// Ein Effekt einer Kette.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChainEffect {
    /// Kurzname des eingebauten Effekts.
    pub effect: String,
    /// Ob er umgangen wird.
    pub bypass: bool,
    /// Reglername und Wert in der Einheit des Reglers. Was fehlt, steht auf seiner Vorgabe,
    /// unbekannte Namen zählen nicht.
    pub values: Vec<(String, f32)>,
}

/// Eine Kette.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chain {
    /// Der Name, wie [`crate::fx_presets::clean_name`] ihn liefert.
    pub name: String,
    /// Die Effekte ab Platz A.
    pub effects: Vec<ChainEffect>,
}

impl PresetEntry for Chain {
    fn name(&self) -> &str {
        &self.name
    }
}

/// Name und Insert Plätze des Besitzers, `None` ohne die Spur.
fn owner_slots(project: &Project, owner: InsertOwner) -> Option<(&str, &[Slot])> {
    Some(match owner {
        InsertOwner::Track(id) => {
            let track = project.track(id)?;
            (&track.name, &track.inserts)
        }
        InsertOwner::Master => (
            crate::mixer::master::MASTER_NAME.t(),
            &project.master_inserts,
        ),
    })
}

/// Name des Besitzers, `None` ohne die Spur.
pub fn owner_name(project: &Project, owner: InsertOwner) -> Option<&str> {
    owner_slots(project, owner).map(|(name, _)| name)
}

/// Art des eingebauten Effekts im Platz.
fn kind_of(slot: &Slot) -> Option<FxKind> {
    match slot {
        Slot::Plugin {
            name,
            external: None,
            ..
        } => FxKind::from_name(name),
        _ => None,
    }
}

fn name_of(slot: &Slot) -> Option<&str> {
    match slot {
        Slot::Plugin { name, .. } => Some(name),
        Slot::Empty => None,
    }
}

/// Die Kette der Spur zum Speichern unter `name` und die Namen der Plugins, die darin fehlen, weil
/// nur eingebaute Effekte hineinpassen. Der Fehler sagt, warum es nichts zu speichern gibt.
pub fn capture(
    project: &Project,
    values: &FxValues,
    owner: InsertOwner,
    name: &str,
) -> Result<(Chain, Vec<String>), String> {
    let (_, slots) = owner_slots(project, owner).ok_or_else(|| FxKey::TrackGone.t())?;
    let mut chain = Chain {
        name: name.to_owned(),
        effects: Vec::new(),
    };
    let mut missing = Vec::new();
    for (index, slot) in slots.iter().enumerate() {
        let Slot::Plugin { name, bypass, .. } = slot else {
            continue;
        };
        let Some(kind) = kind_of(slot) else {
            missing.push(name.clone());
            continue;
        };
        let mut values = named_values(kind, &values.values((owner, index), kind));
        values.retain(|(name, _)| !of_the_song(name));
        chain.effects.push(ChainEffect {
            effect: name.clone(),
            bypass: *bypass,
            values,
        });
    }
    match (chain.effects.is_empty(), missing.is_empty()) {
        (false, _) => Ok((chain, missing)),
        (true, true) => Err(FxKey::NothingToSave.t().into()),
        (true, false) => Err(FxMsg::ChainUnknownPlugin {
            name: listed(&missing).to_string(),
        }
        .text()),
    }
}

/// "A", "A und B", "A, B und C".
pub(crate) fn listed<S: AsRef<str>>(names: &[S]) -> String {
    let names: Vec<&str> = names.iter().map(AsRef::as_ref).collect();
    match names.as_slice() {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [first @ .., last] => FxMsg::ListLast {
            list: first.join(", "),
            last: (*last).to_owned(),
        }
        .text(),
    }
}

/// Das Laden einer Kette als ein Undo Schritt: Plätze, Reglerwerte und Automation.
///
/// Zurücknehmen stellt alles auf den Stand vor dem Laden, Wiederholen auf den der Kette. Was
/// dazwischen von Hand gedreht wurde, steht nicht im Verlauf (wie bei den Presets, ADR 0068).
#[derive(Clone, Debug, PartialEq)]
pub struct LoadChainEdit {
    /// Wem die Plätze gehören.
    pub owner: InsertOwner,
    /// Name der Spur, nur für das Label.
    pub track: String,
    /// Name der Kette.
    pub name: String,
    /// Erster Platz der Kette. Davor bleibt alles stehen.
    start: usize,
    /// Alle Plätze vorher.
    old: Vec<Slot>,
    /// Alle Plätze danach.
    new: Vec<Slot>,
    /// Lanes, die entfallen, mit ihrer Stelle in der Liste.
    lanes: Vec<(usize, AutoLane)>,
    /// Plätze, die einen anderen Effekt bekommen: ihre Clip Automation entfällt mit.
    replaced: Vec<u8>,
    /// Die betroffene Clip Automation, wie sie vorher war.
    clips: SavedLanes,
    /// Reglerwerte vorher.
    from: Vec<InsertState>,
    /// Reglerwerte der Kette.
    to: Vec<InsertState>,
}

impl LoadChainEdit {
    /// Plant das Laden von `chain`, ohne etwas zu ändern. Der Fehler sagt, warum es nicht geht.
    ///
    /// Die Kette ersetzt alles, was in den Plätzen liegt. Nur ein Instrument bleibt mit allem davor
    /// stehen, ohne es wäre die Spur stumm: die Kette beginnt dann dahinter. Trägt die Spur schon
    /// denselben Effekt, übernimmt die Kette daraus Tonart und Stimmlage.
    ///
    /// Lanes auf einem Platz, der jetzt einen anderen Effekt trägt, entfallen, sie zögen sonst an
    /// einem fremden Regler. Trägt er dieselbe Art, bleiben sie. Auf einem leer gewordenen Platz
    /// bleiben sie ohne Ziel stehen, wie beim Entfernen eines Effekts.
    pub fn plan(
        project: &Project,
        values: &FxValues,
        owner: InsertOwner,
        chain: &Chain,
    ) -> Result<Self, String> {
        if let InsertOwner::Track(id) = owner
            && is_layer(project, id)
        {
            return Err(LAYER_NO_EFFECT.t().to_owned());
        }
        let (track, slots) = owner_slots(project, owner).ok_or_else(|| FxKey::TrackGone.t())?;
        let instrument = |s: &Slot| s.external().is_some_and(|p| p.instrument);
        let start = slots.iter().rposition(instrument).map_or(0, |i| i + 1);
        if start + chain.effects.len() > INSERT_SLOTS {
            return Err(FxMsg::ChainNeedsSlots {
                need: chain.effects.len(),
                free: INSERT_SLOTS - start,
            }
            .text());
        }
        let from: Vec<InsertState> = slots
            .iter()
            .enumerate()
            .skip(start)
            .filter_map(|(slot, s)| {
                let (key, kind) = ((owner, slot), kind_of(s)?);
                let values = values.values(key, kind);
                Some(InsertState { key, kind, values })
            })
            .collect();
        let mut new = slots.to_vec();
        new[start..].fill(Slot::Empty);
        let mut to = Vec::new();
        for (slot, effect) in (start..).zip(&chain.effects) {
            let kind = FxKind::from_name(&effect.effect).ok_or_else(|| {
                let name = effect_label(&effect.effect).to_owned();
                FxMsg::ChainNoEffect { name }.text()
            })?;
            new[slot] = Slot::Plugin {
                name: effect.effect.clone(),
                bypass: effect.bypass,
                external: None,
                sidechain: None,
            };
            let before = from.iter().find(|s| s.kind == kind);
            to.push(InsertState {
                key: (owner, slot),
                kind,
                values: resolve(kind, &effect.values, before.map(|s| s.values.as_slice())),
            });
        }
        let changed = |slot: u8| {
            let slot = usize::from(slot);
            let after = new.get(slot).and_then(kind_of);
            slot >= start && after.is_some() && slots.get(slot).and_then(kind_of) != after
        };
        let lanes = lanes_of(project, owner)
            .iter()
            .enumerate()
            .filter(|(_, lane)| match lane.target {
                AutoTarget::Insert { slot, .. } | AutoTarget::MasterInsert { slot, .. } => {
                    changed(slot)
                }
                _ => false,
            })
            .map(|(at, lane)| (at, lane.clone()))
            .collect();
        let replaced: Vec<u8> = (0..INSERT_SLOTS)
            .filter_map(|s| u8::try_from(s).ok())
            .filter(|&s| changed(s))
            .collect();
        let clips = match owner {
            InsertOwner::Track(id) => saved_lanes(project, id, |s| replaced.contains(&s)),
            InsertOwner::Master => Vec::new(),
        };
        Ok(Self {
            replaced,
            clips,
            owner,
            track: track.to_owned(),
            name: chain.name.clone(),
            start,
            old: slots.to_vec(),
            new,
            lanes,
            from,
            to,
        })
    }

    /// Die Frage vor dem Ersetzen, sie nennt alles, was verschwindet. `None`, wenn die Plätze frei
    /// sind und nichts verloren geht.
    pub fn question(&self) -> Option<String> {
        let replaced = &self.old[self.start..];
        let names = |external: bool| -> Vec<&str> {
            let wanted = |s: &&Slot| s.external().is_some() == external;
            replaced.iter().filter(wanted).filter_map(name_of).collect()
        };
        let (own, plugins) = (names(false), names(true));
        let mut text = Vec::new();
        if !own.is_empty() {
            let own: Vec<&str> = own.iter().map(|n| effect_label(n)).collect();
            let list = listed(&own);
            text.push(FxMsg::ChainReplaces { list }.text());
        }
        match plugins.len() {
            0 => {}
            1 => {
                let name = plugins[0].to_owned();
                text.push(FxMsg::ChainRemovesPlugin { name }.text());
            }
            _ => {
                let list = listed(&plugins);
                text.push(FxMsg::ChainRemovesPlugins { list }.text());
            }
        }
        let in_clips = (self.clips.iter().flat_map(|(_, l)| l))
            .filter(|l| matches!(l.target, AutoTarget::Insert { slot, .. } if self.replaced.contains(&slot)))
            .count();
        match self.lanes.len() + in_clips {
            0 => {}
            1 => text.push(FxKey::OneAutomationGone.t().to_owned()),
            count => text.push(FxMsg::ChainAutomationsGone { count }.text()),
        }
        (!text.is_empty()).then(|| text.join(" "))
    }

    /// Reglerwerte nach dem Laden.
    pub fn states(&self) -> &[InsertState] {
        &self.to
    }

    fn set(&self, project: &mut Project, slots: &[Slot]) {
        let target = match self.owner {
            InsertOwner::Track(id) => match project.track_mut(id) {
                Some(track) => &mut track.inserts,
                None => return,
            },
            InsertOwner::Master => &mut project.master_inserts,
        };
        for (to, from) in target.iter_mut().zip(slots) {
            to.clone_from(from);
        }
    }
}

fn lanes_of(project: &Project, owner: InsertOwner) -> &[AutoLane] {
    match owner {
        InsertOwner::Track(id) => project.track(id).map_or(&[], |t| &t.lanes),
        InsertOwner::Master => &project.master_lanes,
    }
}

fn lanes_mut(project: &mut Project, owner: InsertOwner) -> Option<&mut Vec<AutoLane>> {
    match owner {
        InsertOwner::Track(id) => project.track_mut(id).map(|t| &mut t.lanes),
        InsertOwner::Master => Some(&mut project.master_lanes),
    }
}

impl Edit for LoadChainEdit {
    fn apply(&self, _out: &mut Commands) {}

    fn revert(&self, _out: &mut Commands) {}

    fn apply_project(&self, project: &mut Project) {
        self.set(project, &self.new);
        if let Some(lanes) = lanes_mut(project, self.owner) {
            lanes.retain(|lane| self.lanes.iter().all(|(_, gone)| gone.id != lane.id));
        }
        if let InsertOwner::Track(id) = self.owner
            && let Some(track) = project.track_mut(id)
        {
            retarget_slots(&mut track.clips, |s| {
                (!self.replaced.contains(&s)).then_some(s)
            });
        }
    }

    fn revert_project(&self, project: &mut Project) {
        self.set(project, &self.old);
        restore_lanes(project, &self.clips);
        if let Some(lanes) = lanes_mut(project, self.owner) {
            for (at, lane) in &self.lanes {
                lanes.insert((*at).min(lanes.len()), lane.clone());
            }
        }
    }

    fn insert_values(&self, redo: bool) -> Vec<InsertState> {
        if redo { &self.to } else { &self.from }.clone()
    }

    fn approx_bytes(&self) -> usize {
        let slots =
            |s: &[Slot]| std::mem::size_of_val(s) + s.iter().map(size::slot_heap).sum::<usize>();
        let states = |s: &[InsertState]| {
            let values: usize = s.iter().map(|s| s.values.len()).sum();
            std::mem::size_of_val(s) + values * std::mem::size_of::<f32>()
        };
        let lanes: usize = self.lanes.iter().map(|(_, l)| size::lane_heap(l)).sum();
        std::mem::size_of_val(self)
            + saved_bytes(&self.clips)
            + self.track.len()
            + self.name.len()
            + slots(&self.old)
            + slots(&self.new)
            + std::mem::size_of_val(self.lanes.as_slice())
            + lanes
            + states(&self.from)
            + states(&self.to)
    }

    fn label(&self) -> String {
        FxMsg::ChainLoad {
            name: preset_label(&self.name).to_owned(),
            track: self.track.clone(),
        }
        .text()
    }
}

#[cfg(test)]
mod tests;
