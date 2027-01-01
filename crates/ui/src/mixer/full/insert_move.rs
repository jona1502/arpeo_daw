//! Umlegen der Insert Plätze, per Ziehen oder aus dem Menü (ADR 0091).
//!
//! Zwei Plätze derselben Spur oder des Masters tauschen, ein freier Platz ist dabei ein Platz
//! wie jeder andere: der Effekt zieht um, die übrigen bleiben stehen. Ein Oberflächen Edit über
//! die vorhandenen Modelltypen, `model` bleibt unverändert.

use crate::i18n::{SongMsg, effect_label};
use rustdaw_model::{AutoTarget, INSERT_SLOTS, Project, Slot};

use crate::history::{Commands, Edit};
use crate::mixer::master::MASTER_NAME;
use crate::popup::effect_logic::{InsertOwner, Key};
use crate::song::clip_lanes::retarget_slots;

/// Eine neue Reihenfolge der Insert Plätze einer Spur oder des Masters, oder der Tausch zweier
/// Plätze verschiedener Besitzer. Reglerwerte, Fenster und Automation hängen am Platz und müssen
/// mit ihrem Effekt umziehen, alle lesen den Umzug hier ab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlotOrder {
    /// Wem die Plätze gehören.
    pub owner: InsertOwner,
    /// Je neuem Platz der alte.
    old: [usize; INSERT_SLOTS],
    /// Zwei Plätze verschiedener Besitzer, die ihren Inhalt tauschen.
    across: Option<(Key, Key)>,
}

impl SlotOrder {
    /// Der Umzug, den `change` an den Plätzen vornimmt.
    pub fn new(owner: InsertOwner, change: impl FnOnce(&mut [usize])) -> Self {
        let mut old = std::array::from_fn(|slot| slot);
        change(&mut old);
        Self {
            owner,
            old,
            across: None,
        }
    }

    /// Die Plätze `a` und `b` tauschen ihren Inhalt, auch über Besitzer hinweg.
    pub fn exchange(a: Key, b: Key) -> Self {
        let mut order = Self::new(a.0, |slots| {
            if a.0 == b.0 && a.1 < slots.len() && b.1 < slots.len() {
                slots.swap(a.1, b.1);
            }
        });
        order.across = (a.0 != b.0).then_some((a, b));
        order
    }

    /// Der neue Platz zum alten, außerhalb unverändert.
    pub fn new_slot(&self, old: usize) -> usize {
        self.old.iter().position(|o| *o == old).unwrap_or(old)
    }

    /// Wohin `key` zieht. Plätze anderer Besitzer bleiben.
    pub fn moved(&self, (owner, slot): Key) -> Key {
        if let Some((a, b)) = self.across {
            match (owner, slot) {
                key if key == a => b,
                key if key == b => a,
                key => key,
            }
        } else if owner == self.owner {
            (owner, self.new_slot(slot))
        } else {
            (owner, slot)
        }
    }

    /// Die Plätze, deren Inhalt sich ändert.
    pub fn changed(&self) -> impl Iterator<Item = Key> + '_ {
        let changed = self.old.iter().enumerate().filter(|(new, old)| new != *old);
        let across = self.across.into_iter().flat_map(|(a, b)| [a, b]);
        changed.map(|(slot, _)| (self.owner, slot)).chain(across)
    }

    /// Ordnet die Plätze eines Besitzers um, ihre Automation zieht mit. Über Besitzer hinweg
    /// tut das der Edit selbst ([`crate::mixer::move_effect`]).
    pub fn apply(&self, project: &mut Project) {
        if self.across.is_some() {
            return;
        }
        let (inserts, lanes) = match self.owner {
            InsertOwner::Track(id) => {
                let Some(track) = project.track_mut(id) else {
                    return;
                };
                (&mut track.inserts, &mut track.lanes)
            }
            InsertOwner::Master => (&mut project.master_inserts, &mut project.master_lanes),
        };
        let before = inserts.clone();
        for (slot, &old) in inserts.iter_mut().zip(&self.old) {
            if let Some(effect) = before.get(old) {
                slot.clone_from(effect);
            }
        }
        for lane in lanes {
            let slot = match (&mut lane.target, self.owner) {
                (AutoTarget::Insert { track, slot, .. }, InsertOwner::Track(id))
                    if *track == id =>
                {
                    slot
                }
                (AutoTarget::MasterInsert { slot, .. }, InsertOwner::Master) => slot,
                _ => continue,
            };
            if let Ok(new) = u8::try_from(self.new_slot(usize::from(*slot))) {
                *slot = new;
            }
        }
        // Die Automation der Clips zieht ebenso mit.
        if let InsertOwner::Track(id) = self.owner
            && let Some(track) = project.track_mut(id)
        {
            retarget_slots(&mut track.clips, |slot| {
                u8::try_from(self.new_slot(usize::from(slot))).ok()
            });
        }
    }
}

/// Legt den Effekt im Platz `from` einer Spur oder des Masters auf den Platz `to`. Liegt dort
/// einer, tauschen beide. Zurücknehmen tauscht noch einmal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReorderSlotEdit {
    /// Wem die Plätze gehören.
    pub owner: InsertOwner,
    /// Name der Spur, nur für das Label.
    pub name: String,
    /// Name des verschobenen Plugins, nur für das Label.
    pub plugin: String,
    /// Name des Effekts, der mit ihm tauscht, `None` bei freiem Zielplatz.
    pub other: Option<String>,
    /// Platz vor dem Verschieben, 0 bis 9.
    pub from: usize,
    /// Platz danach, 0 bis 9.
    pub to: usize,
}

impl ReorderSlotEdit {
    fn order(&self) -> SlotOrder {
        SlotOrder::exchange((self.owner, self.from), (self.owner, self.to))
    }
}

impl Edit for ReorderSlotEdit {
    fn apply(&self, _out: &mut Commands) {}

    fn revert(&self, _out: &mut Commands) {}

    fn apply_project(&self, project: &mut Project) {
        self.order().apply(project);
    }

    fn revert_project(&self, project: &mut Project) {
        self.order().apply(project);
    }

    fn slot_order(&self, _redo: bool) -> Option<SlotOrder> {
        Some(self.order())
    }

    fn label(&self) -> String {
        match &self.other {
            Some(other) => SongMsg::InsertsSwapped {
                plugin: effect_label(&self.plugin),
                other: effect_label(other),
                name: &self.name,
            }
            .text(),
            None => SongMsg::InsertShifted {
                plugin: effect_label(&self.plugin),
                name: &self.name,
            }
            .text(),
        }
    }
}

/// Der Edit, der das Plugin im Platz `from` nach `to` verschiebt. `None` bei fehlender Spur,
/// leerem Platz `from`, Plätzen außerhalb von 0 bis 9 oder `from == to`.
pub fn reorder_edit(
    project: &Project,
    owner: InsertOwner,
    from: usize,
    to: usize,
) -> Option<ReorderSlotEdit> {
    if from == to || to >= INSERT_SLOTS {
        return None;
    }
    let (title, slots) = match owner {
        InsertOwner::Track(id) => {
            let track = project.track(id)?;
            (track.name.as_str(), &track.inserts)
        }
        InsertOwner::Master => (MASTER_NAME.t(), &project.master_inserts),
    };
    let Slot::Plugin { name, .. } = slots.get(from)? else {
        return None;
    };
    let other = match slots.get(to)? {
        Slot::Plugin { name, .. } => Some(name.clone()),
        Slot::Empty => None,
    };
    Some(ReorderSlotEdit {
        owner,
        name: title.to_owned(),
        plugin: name.clone(),
        other,
        from,
        to,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustdaw_model::{Rgb, Track, TrackId, TrackKind};

    const T: InsertOwner = InsertOwner::Track(TrackId(0));

    fn plugin(name: &str) -> Slot {
        Slot::Plugin {
            name: name.into(),
            bypass: false,
            external: None,
            sidechain: None,
        }
    }

    /// Lead mit EQ, Comp, DeEss und Reverb auf A bis D.
    fn lead() -> Project {
        let mut p = Project::new("T");
        let id = p.next_track_id();
        let mut track = Track::new(id, "Lead", Rgb(1, 2, 3), TrackKind::Audio);
        for (i, name) in ["EQ", "Comp", "DeEss", "Reverb"].into_iter().enumerate() {
            track.inserts[i] = plugin(name);
        }
        p.tracks.push(track);
        p
    }

    fn names(p: &Project) -> Vec<String> {
        p.tracks[0]
            .inserts
            .iter()
            .map(|s| match s {
                Slot::Plugin { name, .. } => name.clone(),
                Slot::Empty => "-".into(),
            })
            .take(6)
            .collect()
    }

    #[test]
    fn an_occupied_target_swaps_and_the_others_stay() {
        let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
        let mut p = lead();
        let edit = reorder_edit(&p, T, 0, 2).expect("edit");
        assert_eq!(edit.label(), "EQ und DeEss in Lead tauschen");
        edit.apply_project(&mut p);
        assert_eq!(names(&p), ["DeEss", "Comp", "EQ", "Reverb", "-", "-"]);
        edit.revert_project(&mut p);
        assert_eq!(names(&p), ["EQ", "Comp", "DeEss", "Reverb", "-", "-"]);
    }

    #[test]
    fn moving_onto_a_free_slot_keeps_the_bypass() {
        let mut p = lead();
        p.tracks[0].inserts[1] = Slot::Plugin {
            name: "Comp".into(),
            bypass: true,
            external: None,
            sidechain: None,
        };
        reorder_edit(&p, T, 1, 5)
            .expect("edit")
            .apply_project(&mut p);
        assert_eq!(names(&p), ["EQ", "-", "DeEss", "Reverb", "-", "Comp"]);
        assert_eq!(
            p.tracks[0].inserts[5],
            Slot::Plugin {
                name: "Comp".into(),
                bypass: true,
                external: None,
                sidechain: None,
            }
        );
    }

    #[test]
    fn the_master_moves_its_slots_and_lanes_and_nothing_else() {
        let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
        use rustdaw_model::{AutoLane, ParamId};
        let mut p = lead();
        p.master_inserts[0] = plugin("EQ");
        p.master_inserts[1] = plugin("Limiter");
        let param = ParamId(2);
        let targets = [
            AutoTarget::MasterInsert { slot: 0, param },
            AutoTarget::MasterInsert { slot: 1, param },
            AutoTarget::MasterVolume,
        ];
        p.master_lanes = targets
            .map(|target| AutoLane::new(p.next_lane_id(), target))
            .to_vec();
        let before = p.clone();
        let edit = reorder_edit(&p, InsertOwner::Master, 0, 2).expect("edit");
        assert_eq!(edit.label(), "EQ in Master verschieben");
        edit.apply_project(&mut p);
        assert_eq!(p.master_inserts[0], Slot::Empty);
        assert_eq!(p.master_inserts[1], plugin("Limiter"));
        assert_eq!(p.master_inserts[2], plugin("EQ"));
        let now: Vec<_> = p.master_lanes.iter().map(|l| l.target).collect();
        let want = [
            AutoTarget::MasterInsert { slot: 2, param },
            AutoTarget::MasterInsert { slot: 1, param },
            AutoTarget::MasterVolume,
        ];
        assert_eq!(now, want);
        assert_eq!(p.tracks, before.tracks);
        edit.revert_project(&mut p);
        assert_eq!(p, before);
        assert_eq!(reorder_edit(&p, InsertOwner::Master, 5, 0), None);
    }

    #[test]
    fn impossible_moves_give_no_edit() {
        let p = lead();
        assert_eq!(reorder_edit(&p, T, 1, 1), None);
        assert_eq!(reorder_edit(&p, T, 5, 0), None, "leerer Platz");
        assert_eq!(reorder_edit(&p, T, 0, INSERT_SLOTS), None);
        assert_eq!(reorder_edit(&p, T, INSERT_SLOTS, 0), None);
        assert_eq!(reorder_edit(&p, InsertOwner::Track(TrackId(7)), 0, 1), None);
    }

    #[test]
    fn an_exchange_across_owners_moves_both_keys() {
        let (a, b) = ((T, 1), (InsertOwner::Master, 4));
        let order = SlotOrder::exchange(a, b);
        assert_eq!((order.moved(a), order.moved(b)), (b, a));
        assert_eq!(order.moved((T, 4)), (T, 4));
        assert_eq!(order.changed().collect::<Vec<_>>(), [a, b]);
        let inside = SlotOrder::exchange((T, 1), (T, 3));
        assert_eq!(inside.moved((T, 3)), (T, 1));
        assert_eq!(inside.changed().collect::<Vec<_>>(), [(T, 1), (T, 3)]);
    }
}
