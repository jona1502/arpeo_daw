//! Ziehen eines Effekts, das eine Kette allein nicht kennt, ohne gpui: auf eine andere Spur oder
//! den Master (verschieben oder tauschen) und eine Kopie über einen belegten Platz (ADR 0091).
//!
//! Ein Schritt im Verlauf: die Effekte belegen ihre neuen Plätze und die Lanes ihrer Parameter
//! ziehen mit. Innerhalb einer Spur ordnet [`crate::mixer::full::insert_move`] um. Ein Oberflächen
//! Edit über die vorhandenen Modelltypen, `model` bleibt unverändert.

use crate::i18n::effect_label;
use crate::i18n::{SongKey, SongMsg};
use rustdaw_model::{AutoLane, AutoTarget, LaneId, Project, Slot};

use crate::history::{Commands, Edit, InsertState};
use crate::history_size::lane_heap;
use crate::mixer::full::insert_move::SlotOrder;
use crate::mixer::master::MASTER_NAME;
use crate::popup::effect_logic::{InsertOwner, Key};
use crate::song::clip_lanes::{
    SavedLanes, restore_lanes, retarget_slots, saved_bytes, saved_lanes,
};
use crate::song::plugin_choice::{copy_slot, fits};
use crate::timeline::autolane_edit::lanes_mut;
use crate::timeline::lane_target::{LaneOwner, lanes_of};

/// Verschiebt, tauscht oder ersetzt Effekte zweier Plätze samt Automation.
#[derive(Clone, Debug, PartialEq)]
pub struct MoveEffectEdit {
    /// Besitzer und Platz des gezogenen Effekts.
    pub from: Key,
    /// Besitzer und Platz, auf den er fiel.
    pub to: Key,
    /// Ob `from` seinen Effekt behält und `to` eine Kopie bekommt, die den dortigen ersetzt.
    pub copy: bool,
    /// Name des Ziels, nur für das Label.
    name: String,
    /// Der Inhalt von `from` vorher.
    taken: Slot,
    /// Der Inhalt von `to` vorher.
    other: Slot,
    /// Der Inhalt von `to` danach: der gezogene Effekt, bei einer Kopie mit eigener Instanz.
    placed: Slot,
    /// Die Lanes, die mitziehen: ihr alter Platz, ihre Stelle beim alten Besitzer und sie selbst.
    lanes: Vec<(Key, usize, LaneId)>,
    /// Lanes, die weichen: die eines ersetzten Effekts und, auf einem freien Platz, die eines
    /// früheren, die dasselbe Ziel hätten wie eine mitziehende. Zurücknehmen bringt sie wieder.
    displaced: Vec<(InsertOwner, usize, AutoLane)>,
    /// Die Clip Automation, die an einem betroffenen Platz hängt, wie sie vorher war. Die Clips
    /// bleiben auf ihren Spuren, der Effekt nimmt sie nicht mit (ADR 0089).
    clips: SavedLanes,
    /// Reglerwerte am Ziel zum Zurücknehmen und zum Wiederholen, nur bei einer Kopie: ein
    /// ersetzter Effekt derselben Art gäbe seine sonst an die Kopie ab.
    values: [Option<InsertState>; 2],
}

/// Ob der Effekt `slot` bei `owner` spielen darf: ein Instrument nur auf einer MIDI Spur.
pub fn accepts(project: &Project, owner: InsertOwner, slot: &Slot) -> bool {
    match owner {
        // Eine Unterspur hat keine eigenen Effekte (ADR 0096).
        InsertOwner::Track(id) => project
            .track(id)
            .is_some_and(|t| t.parent.is_none() && fits(t, slot)),
        InsertOwner::Master => !slot.external().is_some_and(|p| p.instrument),
    }
}

/// Verschiebt den Effekt aus `from` zu einem anderen Besitzer nach `to`, liegt dort einer, kommt
/// er zurück. `None` bei gleichem Besitzer, leerem Platz `from`, fehlender Spur und wenn einer der
/// beiden am neuen Ort nicht spielen darf.
pub fn move_effect_edit(project: &Project, from: Key, to: Key) -> Option<MoveEffectEdit> {
    if from.0 == to.0 {
        return None;
    }
    let taken = slots(project, from.0)?.get(from.1)?;
    let other = slots(project, to.0)?.get(to.1)?;
    let swaps = *other != Slot::Empty;
    if *taken == Slot::Empty
        || !accepts(project, to.0, taken)
        || (swaps && !accepts(project, from.0, other))
    {
        return None;
    }
    let mut lanes = moving(project, from, to);
    if swaps {
        lanes.extend(moving(project, to, from));
    }
    // Auf einem freien Platz weicht, was dasselbe Ziel hätte.
    let displaced = if swaps {
        Vec::new()
    } else {
        let targets: Vec<AutoTarget> = lanes_of(project, lane_owner(from.0))
            .iter()
            .filter_map(|l| moved_target(l.target, from, to))
            .collect();
        lanes_where(project, to.0, |l| targets.contains(&l.target))
    };
    Some(MoveEffectEdit {
        from,
        to,
        copy: false,
        name: owner_name(project, to.0)?,
        taken: taken.clone(),
        other: other.clone(),
        placed: taken.clone(),
        lanes,
        displaced,
        clips: clips_at(project, &[from, to]),
        values: [None, None],
    })
}

/// Ersetzt den Effekt in `to` durch eine Kopie des Effekts in `from`, ein Plugin bekommt eine
/// eigene Instanz. `None` bei gleichem Platz, leerem Platz und wenn die Kopie dort nicht spielen
/// darf.
pub fn copy_over_edit(project: &Project, from: Key, to: Key) -> Option<MoveEffectEdit> {
    let taken = slots(project, from.0)?.get(from.1)?;
    let other = slots(project, to.0)?.get(to.1)?;
    if from == to
        || *taken == Slot::Empty
        || *other == Slot::Empty
        || !accepts(project, to.0, taken)
    {
        return None;
    }
    Some(MoveEffectEdit {
        from,
        to,
        copy: true,
        name: owner_name(project, to.0)?,
        taken: taken.clone(),
        other: other.clone(),
        placed: copy_slot(taken),
        lanes: Vec::new(),
        displaced: lanes_where(project, to.0, |l| hangs_at(l.target, to)),
        clips: clips_at(project, &[to]),
        values: [None, None],
    })
}

/// Setzt `placed` in den Platz `to`, ein dort liegender Effekt weicht samt seiner Automation
/// (Einfügen und Ersetzen aus dem Menü des Platzes). `None` ohne den Platz und wenn `placed` dort
/// nicht spielen darf.
pub fn paste_edit(project: &Project, to: Key, placed: Slot) -> Option<MoveEffectEdit> {
    let other = slots(project, to.0)?.get(to.1)?;
    if placed == Slot::Empty || !accepts(project, to.0, &placed) {
        return None;
    }
    Some(MoveEffectEdit {
        from: to,
        to,
        copy: true,
        name: owner_name(project, to.0)?,
        taken: placed.clone(),
        other: other.clone(),
        placed,
        lanes: Vec::new(),
        displaced: lanes_where(project, to.0, |l| hangs_at(l.target, to)),
        clips: clips_at(project, &[to]),
        values: [None, None],
    })
}

fn slots(project: &Project, owner: InsertOwner) -> Option<&[Slot]> {
    match owner {
        InsertOwner::Track(id) => project.track(id).map(|t| t.inserts.as_slice()),
        InsertOwner::Master => Some(&project.master_inserts),
    }
}

fn owner_name(project: &Project, owner: InsertOwner) -> Option<String> {
    match owner {
        InsertOwner::Track(id) => project.track(id).map(|t| t.name.clone()),
        InsertOwner::Master => Some(MASTER_NAME.t().to_owned()),
    }
}

fn set_slot(project: &mut Project, (owner, slot): Key, value: &Slot) {
    let slots = match owner {
        InsertOwner::Track(id) => project.track_mut(id).map(|t| &mut t.inserts),
        InsertOwner::Master => Some(&mut project.master_inserts),
    };
    if let Some(slot) = slots.and_then(|s| s.get_mut(slot)) {
        slot.clone_from(value);
    }
}

fn lane_owner(owner: InsertOwner) -> LaneOwner {
    match owner {
        InsertOwner::Track(id) => LaneOwner::Track(id),
        InsertOwner::Master => LaneOwner::Master,
    }
}

/// Die Lanes, die von `from` nach `to` ziehen.
fn moving(project: &Project, from: Key, to: Key) -> Vec<(Key, usize, LaneId)> {
    let lanes = lanes_of(project, lane_owner(from.0)).iter().enumerate();
    lanes
        .filter(|(_, l)| moved_target(l.target, from, to).is_some())
        .map(|(at, l)| (from, at, l.id))
        .collect()
}

fn lanes_where(
    project: &Project,
    owner: InsertOwner,
    wanted: impl Fn(&AutoLane) -> bool,
) -> Vec<(InsertOwner, usize, AutoLane)> {
    let lanes = lanes_of(project, lane_owner(owner)).iter().enumerate();
    lanes
        .filter(|(_, l)| wanted(l))
        .map(|(at, l)| (owner, at, l.clone()))
        .collect()
}

/// Die Clip Automation der Spuren an den Plätzen `keys`.
fn clips_at(project: &Project, keys: &[Key]) -> SavedLanes {
    keys.iter()
        .filter_map(|&(owner, slot)| match owner {
            InsertOwner::Track(id) => Some(saved_lanes(project, id, |s| usize::from(s) == slot)),
            InsertOwner::Master => None,
        })
        .flatten()
        .collect()
}

/// Der Platz und Parameter, auf den `target` zeigt, `None` für jedes andere Ziel.
fn insert_param(target: AutoTarget) -> Option<(Key, rustdaw_model::ParamId)> {
    match target {
        AutoTarget::Insert { track, slot, param } => {
            Some(((InsertOwner::Track(track), usize::from(slot)), param))
        }
        AutoTarget::MasterInsert { slot, param } => {
            Some(((InsertOwner::Master, usize::from(slot)), param))
        }
        _ => None,
    }
}

fn hangs_at(target: AutoTarget, at: Key) -> bool {
    insert_param(target).is_some_and(|(key, _)| key == at)
}

/// Das Ziel eines Parameters im Platz `from`, auf den Platz `to` gelegt. `None` für jedes andere.
fn moved_target(target: AutoTarget, from: Key, to: Key) -> Option<AutoTarget> {
    let (key, param) = insert_param(target)?;
    if key != from {
        return None;
    }
    let slot = u8::try_from(to.1).ok()?;
    Some(match to.0 {
        InsertOwner::Track(track) => AutoTarget::Insert { track, slot, param },
        InsertOwner::Master => AutoTarget::MasterInsert { slot, param },
    })
}

/// Nimmt die Lane beim Besitzer von `from` heraus und legt ihr Ziel auf `to`.
fn take_lane(project: &mut Project, id: LaneId, from: Key, to: Key) -> Option<AutoLane> {
    let lanes = lanes_mut(project, lane_owner(from.0))?;
    let at = lanes.iter().position(|l| l.id == id)?;
    let target = moved_target(lanes.get(at)?.target, from, to)?;
    let mut lane = lanes.remove(at);
    lane.target = target;
    Some(lane)
}

fn put_lane(project: &mut Project, owner: InsertOwner, at: usize, lane: AutoLane) {
    if let Some(lanes) = lanes_mut(project, lane_owner(owner)) {
        lanes.insert(at.min(lanes.len()), lane);
    }
}

impl MoveEffectEdit {
    /// Ob beide Besitzer noch da sind. Sonst ginge ein Effekt verloren.
    fn possible(&self, project: &Project) -> bool {
        slots(project, self.from.0).is_some() && slots(project, self.to.0).is_some()
    }

    /// Wohin eine Lane vom Platz `from` zieht.
    fn destination(&self, from: Key) -> Key {
        if from == self.from {
            self.to
        } else {
            self.from
        }
    }

    /// Die Plätze, deren Clip Automation entfällt.
    fn touched(&self) -> impl Iterator<Item = Key> {
        let from = (!self.copy).then_some(self.from);
        from.into_iter().chain([self.to])
    }

    /// Merkt die Reglerwerte am Ziel, vor und nach einer Kopie.
    pub fn keep_values(&mut self, before: Option<InsertState>, after: Option<InsertState>) {
        self.values = [before, after];
    }
}

impl Edit for MoveEffectEdit {
    fn apply(&self, _out: &mut Commands) {}

    fn revert(&self, _out: &mut Commands) {}

    fn apply_project(&self, project: &mut Project) {
        if !self.possible(project) {
            return;
        }
        if !self.copy {
            set_slot(project, self.from, &self.other);
        }
        set_slot(project, self.to, &self.placed);
        for (owner, _, gone) in &self.displaced {
            if let Some(lanes) = lanes_mut(project, lane_owner(*owner)) {
                lanes.retain(|l| l.id != gone.id);
            }
        }
        for (owner, slot) in self.touched() {
            if let InsertOwner::Track(id) = owner
                && let Some(track) = project.track_mut(id)
            {
                retarget_slots(&mut track.clips, |s| (usize::from(s) != slot).then_some(s));
            }
        }
        for &(from, _, id) in &self.lanes {
            let to = self.destination(from);
            if let Some(lane) = take_lane(project, id, from, to) {
                put_lane(project, to.0, usize::MAX, lane);
            }
        }
    }

    fn revert_project(&self, project: &mut Project) {
        if !self.possible(project) {
            return;
        }
        set_slot(project, self.to, &self.other);
        // Eine Kopie hat `from` nie verändert, beim Einfügen ist es der Platz selbst.
        if !self.copy {
            set_slot(project, self.from, &self.taken);
        }
        let mut back: Vec<(InsertOwner, usize, AutoLane)> = Vec::new();
        for &(from, at, id) in &self.lanes {
            if let Some(lane) = take_lane(project, id, self.destination(from), from) {
                back.push((from.0, at, lane));
            }
        }
        back.extend(self.displaced.iter().cloned());
        // Von vorn nach hinten stimmt jede Stelle wieder.
        back.sort_by_key(|(_, at, _)| *at);
        for (owner, at, lane) in back {
            put_lane(project, owner, at, lane);
        }
        restore_lanes(project, &self.clips);
    }

    fn slot_order(&self, _redo: bool) -> Option<SlotOrder> {
        (!self.copy).then(|| SlotOrder::exchange(self.from, self.to))
    }

    fn insert_values(&self, redo: bool) -> Vec<InsertState> {
        self.values[usize::from(redo)].clone().into_iter().collect()
    }

    fn approx_bytes(&self) -> usize {
        let values = self.values.iter().flatten();
        std::mem::size_of_val(self)
            + self.lanes.len() * std::mem::size_of::<(Key, usize, LaneId)>()
            + saved_bytes(&self.clips)
            + values.fold(0, |sum, v| {
                sum + v.values.len() * std::mem::size_of::<f32>()
            })
            + self.displaced.iter().fold(0, |sum, (_, _, lane)| {
                sum + std::mem::size_of::<(InsertOwner, usize, AutoLane)>() + lane_heap(lane)
            })
    }

    fn label(&self) -> String {
        let name = |slot: &Slot| match slot {
            Slot::Plugin { name, .. } => effect_label(name).to_owned(),
            Slot::Empty => SongKey::Insert.t().to_owned(),
        };
        let (taken, other, at) = (name(&self.taken), name(&self.other), &self.name);
        match (self.copy, &self.other) {
            (true, Slot::Empty) if self.from == self.to => SongMsg::UndoInsertMove {
                taken: &taken.to_string(),
                at: &at.to_string(),
            }
            .text(),
            (true, _) if self.from == self.to => SongMsg::UndoInsertSwapIn {
                other: &other.to_string(),
                at: &at.to_string(),
                taken: &taken.to_string(),
            }
            .text(),
            (true, _) => SongMsg::UndoInsertReplace {
                other: &other.to_string(),
                at: &at.to_string(),
                taken: &taken.to_string(),
            }
            .text(),
            (false, Slot::Empty) => SongMsg::UndoInsertMoveTo {
                taken: &taken.to_string(),
                at: &at.to_string(),
            }
            .text(),
            (false, _) => SongMsg::UndoInsertSwap {
                taken: &taken.to_string(),
                other: &other.to_string(),
                at: &at.to_string(),
            }
            .text(),
        }
    }
}
