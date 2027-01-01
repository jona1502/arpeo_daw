//! Effekte per Drag and Drop auf Spuren, Kanalzüge, den Master und Insert Plätze.
//!
//! Hier steht nur die Logik ohne gpui: was gezogen wird, wohin es fällt und welche Insert
//! Ereignisse daraus werden. Die Ereignisse laufen danach durch die vorhandenen Insert Edits
//! und damit durch das Undo.

use crate::i18n::{FxKey as K, FxMsg, effect_label};
use gpui::{
    App, Context, DragMoveEvent, Global, Hsla, InteractiveElement, IntoElement, ParentElement,
    Pixels, Point, Render, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};
use rustdaw_model::{Project, Slot, TrackId};

use crate::design::{CHIP_RADIUS, FONT_CHIP, FONT_SMALL};
use crate::mixer::InsertChoice;
use crate::mixer::master::MASTER_NAME;
use crate::mixer::move_effect::accepts;
use crate::mixer::view::MixerEvent;
use crate::popup::effect_logic::InsertOwner;
use crate::song::families::{LAYER_NO_EFFECT, is_layer};
#[cfg(test)]
use crate::song::inserts::EFFECTS;
use crate::song::plugin_choice::{choice, fits};
use crate::theme::Theme;
use crate::widgets::floating::Floating;

/// Wem ein gezogener Insert Platz gehört.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FxOwner {
    /// Eine Spur.
    Track(TrackId),
    /// Der Master.
    Master,
}

impl From<FxOwner> for InsertOwner {
    fn from(owner: FxOwner) -> Self {
        match owner {
            FxOwner::Track(track) => Self::Track(track),
            FxOwner::Master => Self::Master,
        }
    }
}

/// Woher der gezogene Effekt kommt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FxSource {
    /// Ein Effekt oder Plugin aus dem Browser, Index in [`crate::song::plugin_choice`].
    Kind(usize),
    /// Ein belegter Insert Platz.
    Slot {
        /// Wem der Platz gehört.
        owner: FxOwner,
        /// Platz, 0 bis 9.
        slot: usize,
    },
}

/// Nutzlast des Ziehens eines Effekts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FxDrag {
    /// Woher der Effekt kommt.
    pub source: FxSource,
    /// Beschriftung der Vorschau am Zeiger.
    pub label: String,
}

/// Wohin ein Effekt fallen kann.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FxTarget {
    /// Kopf oder Kanalzug einer Spur: der erste freie Platz.
    Track(TrackId),
    /// Ein bestimmter Platz einer Spur.
    Slot(TrackId, usize),
    /// Der Master: der erste freie Platz.
    Master,
    /// Ein bestimmter Platz des Masters.
    MasterSlot(usize),
}

impl FxTarget {
    /// Wem das Ziel gehört und welcher Platz, `None` für den ganzen Kanal.
    pub fn place(self) -> (FxOwner, Option<usize>) {
        match self {
            Self::Track(t) => (FxOwner::Track(t), None),
            Self::Slot(t, s) => (FxOwner::Track(t), Some(s)),
            Self::Master => (FxOwner::Master, None),
            Self::MasterSlot(s) => (FxOwner::Master, Some(s)),
        }
    }
}

/// Der erste freie Platz, `None` wenn alle belegt sind.
pub fn first_free_slot(slots: &[Slot]) -> Option<usize> {
    slots.iter().position(|s| matches!(s, Slot::Empty))
}

/// Der belegte Platz `slot` von `owner`, `None` bei leerem Platz.
pub fn slot_of(project: &Project, owner: FxOwner, slot: usize) -> Option<&Slot> {
    let slots = match owner {
        FxOwner::Track(t) => &project.track(t)?.inserts,
        FxOwner::Master => &project.master_inserts,
    };
    slots.get(slot).filter(|s| !matches!(s, Slot::Empty))
}

/// Der Effekt hinter `source` als Index in [`crate::song::plugin_choice`], `None` bei leerem Platz
/// und bei einem Platz mit Plugin.
pub fn effect_index(project: &Project, source: FxSource) -> Option<usize> {
    match source {
        FxSource::Kind(i) => choice(i).map(|_| i),
        FxSource::Slot { owner, slot } => {
            let Slot::Plugin {
                name,
                external: None,
                ..
            } = slot_of(project, owner, slot)?
            else {
                return None;
            };
            crate::song::inserts::EFFECTS
                .iter()
                .position(|e| e.short == name)
        }
    }
}

/// Das Insert Ereignis für einen Drop, `Ok(None)`, wenn nichts zu tun ist. `Err` nennt für die
/// Statuszeile, warum ein gezogener Platz dort nicht hin kann.
///
/// Ein Effekt aus dem Browser wird eingesetzt, ein belegter Zielplatz oder ein Ziel ohne Platz
/// nimmt den ersten freien. Ein gezogener Platz wandert: auf einen freien Platz zieht er um, mit
/// einem belegten tauscht er, und auf den Kopf einer anderen Spur nimmt er ihren ersten freien.
/// Mit `copy` bleibt er stehen und eine Kopie geht ans Ziel, ein belegter Platz wird ersetzt.
/// Der eigene Platz tut nichts. Ein Instrument geht nur auf eine MIDI Spur.
pub fn plan_drop(
    project: &Project,
    drag: &FxDrag,
    target: FxTarget,
    copy: bool,
) -> Result<Option<MixerEvent>, String> {
    let (owner, wanted) = target.place();
    if let FxOwner::Track(track) = owner
        && is_layer(project, track)
    {
        return Err(LAYER_NO_EFFECT.t().to_owned());
    }
    let slots = match owner {
        FxOwner::Track(t) => project.track(t).map(|t| &t.inserts),
        FxOwner::Master => Some(&project.master_inserts),
    };
    let Some(slots) = slots else {
        return Ok(None);
    };
    let (old, at) = match drag.source {
        FxSource::Kind(index) => return Ok(insert_kind(project, index, owner, slots, wanted)),
        FxSource::Slot { owner, slot } => (owner, slot),
    };
    let Some(taken) = slot_of(project, old, at) else {
        return Ok(None);
    };
    // Einen unbekannten Namen kann niemand spielen.
    if taken.external().is_none() && effect_index(project, drag.source).is_none() {
        let name = name(taken).to_owned();
        return Err(FxMsg::DropUnknown { name }.text());
    }
    let same = old == owner;
    let to = match wanted {
        Some(slot) => slot,
        // Auf dem eigenen Kopf ist der Effekt schon.
        None if same && !copy => return Ok(None),
        None => match first_free_slot(slots) {
            Some(slot) => slot,
            None => {
                let owner = owner_name(project, owner).to_string();
                return Err(FxMsg::DropNoRoom { owner }.text());
            }
        },
    };
    let Some(other) = slots.get(to).filter(|_| !(same && at == to)) else {
        return Ok(None);
    };
    if !accepts(project, owner.into(), taken) {
        return Err(only_midi(taken));
    }
    let occupied = *other != Slot::Empty;
    let (from, to_key) = ((old, at), (owner, to));
    if !copy {
        if same {
            return Ok(Some(MixerEvent::MoveInsert {
                owner,
                from: at,
                to,
            }));
        }
        if occupied && !accepts(project, old.into(), other) {
            return Err(only_midi(other));
        }
        return Ok(Some(MixerEvent::MoveEffect { from, to: to_key }));
    }
    if occupied {
        return Ok(Some(MixerEvent::CopyOver { from, to: to_key }));
    }
    let choice = InsertChoice::Copy(old, at);
    Ok(Some(match owner {
        FxOwner::Track(track) => MixerEvent::Insert {
            track,
            slot: to,
            choice,
        },
        FxOwner::Master => MixerEvent::MasterInsert { slot: to, choice },
    }))
}

/// Das Ereignis für einen Effekt aus dem Browser, `None`, wenn er dort nicht hin kann.
fn insert_kind(
    project: &Project,
    index: usize,
    owner: FxOwner,
    slots: &[Slot],
    wanted: Option<usize>,
) -> Option<MixerEvent> {
    let new = choice(index)?.slot();
    let suits = match owner {
        FxOwner::Track(t) => project.track(t).is_some_and(|t| fits(t, &new)),
        FxOwner::Master => !new.external().is_some_and(|p| p.instrument),
    };
    if !suits {
        return None;
    }
    let slot = match wanted {
        Some(s) if matches!(slots.get(s), Some(Slot::Empty)) => s,
        _ => first_free_slot(slots)?,
    };
    let choice = InsertChoice::Effect(index);
    Some(match owner {
        FxOwner::Track(track) => MixerEvent::Insert {
            track,
            slot,
            choice,
        },
        FxOwner::Master => MixerEvent::MasterInsert { slot, choice },
    })
}

fn name(slot: &Slot) -> &str {
    match slot {
        Slot::Plugin { name, .. } => name,
        Slot::Empty => "",
    }
}

fn owner_name(project: &Project, owner: FxOwner) -> String {
    match owner {
        FxOwner::Track(t) => project
            .track(t)
            .map_or_else(String::new, |t| t.name.clone()),
        FxOwner::Master => MASTER_NAME.t().to_owned(),
    }
}

pub(crate) fn only_midi(slot: &Slot) -> String {
    let name = match slot.external() {
        Some(_) => name(slot),
        None => effect_label(name(slot)),
    };
    let name = name.to_owned();
    FxMsg::DropInstrument { name }.text()
}

/// Was ein Loslassen über `target` (mit, ob dort ein Effekt liegt) täte, für die Vorschau.
/// `None` beim Ziehen aus dem Browser und über dem eigenen Platz.
pub fn drag_verb(
    source: FxSource,
    target: Option<(FxTarget, bool)>,
    copy: bool,
) -> Option<&'static str> {
    let FxSource::Slot { owner, slot } = source else {
        return None;
    };
    let mut swaps = false;
    if let Some((target, occupied)) = target {
        let (to, wanted) = target.place();
        if to == owner && (wanted == Some(slot) || (wanted.is_none() && !copy)) {
            return None;
        }
        swaps = occupied && wanted.is_some();
    }
    Some(match (copy, swaps) {
        (true, _) => K::Copy.t(),
        (false, true) => K::Swap.t(),
        (false, false) => K::Move.t(),
    })
}

/// Das Ziel, über dem der Zeiger zuletzt stand, mit der Stelle: es gilt nur, solange er dort ist.
#[derive(Clone, Copy)]
struct Hover {
    at: Point<Pixels>,
    target: FxTarget,
    occupied: bool,
}

impl Global for Hover {}

/// Vorschau unter dem Zeiger beim Ziehen eines Effekts.
pub struct FxPreview {
    source: FxSource,
    label: SharedString,
    theme: Theme,
}

impl Render for FxPreview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let hover = cx.try_global::<Hover>();
        let hover = hover.filter(|h| h.at == window.mouse_position());
        let hover = hover.map(|h| (h.target, h.occupied));
        let verb = drag_verb(self.source, hover, window.modifiers().shift);
        let preview = div()
            .flex()
            .gap(px(6.0))
            .px(px(10.0))
            .py(px(4.0))
            .rounded(px(CHIP_RADIUS))
            .border_1()
            .border_color(Hsla::from(t.accent))
            .bg(Hsla::from(t.panel))
            .text_size(px(FONT_CHIP))
            .text_color(Hsla::from(t.text))
            .child(self.label.clone());
        match verb {
            Some(verb) => preview.child(
                div()
                    .debug_selector(move || format!("fx-preview-{verb}"))
                    .text_color(Hsla::from(t.text_muted))
                    .child(verb),
            ),
            None => preview,
        }
    }
}

/// Der Hinweis am Effekt: sein voller Name und, was Ziehen tut.
pub struct SlotTip(pub SharedString, pub Theme);

impl Render for SlotTip {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.1;
        div()
            .debug_selector(|| "slot-tip".into())
            .flex()
            .flex_col()
            .px(px(6.0))
            .py(px(2.0))
            .rounded(px(CHIP_RADIUS))
            .border_1()
            .border_color(Hsla::from(t.border))
            .bg(Hsla::from(t.surface))
            .text_size(px(FONT_CHIP))
            .text_color(Hsla::from(t.text))
            .child(self.0.clone())
            .child(
                div()
                    .text_size(px(FONT_SMALL))
                    .text_color(Hsla::from(t.text_muted))
                    .child(K::DragHint.t()),
            )
    }
}

/// Macht das Element zur Quelle eines Effekts.
pub fn drag_source<E: StatefulInteractiveElement>(el: E, drag: FxDrag, theme: Theme) -> E {
    el.drag_image(drag, move |drag| FxPreview {
        source: drag.source,
        label: SharedString::from(drag.label.clone()),
        theme,
    })
}

/// Macht das Element zum Ziel für Effekte: es hebt sich beim Darüberziehen ab, `on_drop` bekommt
/// die Nutzlast und ob Umschalt beim Loslassen gedrückt war. `occupied` sagt der Vorschau, ob im
/// Ziel ein Effekt liegt.
pub fn drop_zone<E: InteractiveElement>(
    el: E,
    theme: &Theme,
    target: FxTarget,
    occupied: bool,
    on_drop: impl Fn(&FxDrag, bool, &mut Window, &mut App) + 'static,
) -> E {
    let hot = Hsla::from(theme.accent).opacity(0.3);
    el.drag_over::<FxDrag>(move |s, _, _, _| s.bg(hot))
        // Von außen nach innen: das innerste Ziel schreibt zuletzt.
        .on_drag_move(move |e: &DragMoveEvent<FxDrag>, _, cx| {
            if e.bounds.contains(&e.event.position) {
                cx.set_global(Hover {
                    at: e.event.position,
                    target,
                    occupied,
                });
            }
        })
        .on_drop(move |drag: &FxDrag, window, cx| {
            let copy = window.modifiers().shift;
            on_drop(drag, copy, window, cx);
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mixer::wiring::MixerEdit;
    use crate::plugin_settings::EntryKind;
    use crate::song::plugin_choice::{self, tests::entry};
    use rustdaw_model::{Rgb, Track, TrackKind};

    fn plugin(name: &str) -> Slot {
        Slot::Plugin {
            name: name.to_string(),
            bypass: false,
            external: None,
            sidechain: None,
        }
    }

    fn project() -> Project {
        Project::new("T")
    }

    fn two_tracks() -> (Project, TrackId, TrackId) {
        let mut p = project();
        let mut ids = Vec::new();
        for name in ["Drums", "Bass"] {
            let id = p.next_track_id();
            p.tracks
                .push(Track::new(id, name, Rgb(1, 2, 3), TrackKind::Audio));
            ids.push(id);
        }
        (p, ids[0], ids[1])
    }

    fn kind(i: usize) -> FxDrag {
        FxDrag {
            source: FxSource::Kind(i),
            label: EFFECTS[i].short.to_string(),
        }
    }

    fn from_slot(owner: FxOwner, slot: usize) -> FxDrag {
        FxDrag {
            source: FxSource::Slot { owner, slot },
            label: String::new(),
        }
    }

    fn put(p: &mut Project, t: TrackId, slot: usize, name: &str) {
        p.track_mut(t).unwrap().inserts[slot] = plugin(name);
    }

    /// Ein Plugin aus dem Browser, dessen Index und ein belegter Platz damit.
    fn external(kind: EntryKind) -> (usize, Slot) {
        plugin_choice::set_plugins(&[entry("Fremd", kind)]);
        let slot = choice(EFFECTS.len()).unwrap().slot();
        (EFFECTS.len(), slot)
    }

    /// Plant den Drop und wendet ihn an.
    fn drop(p: &mut Project, drag: &FxDrag, target: FxTarget, copy: bool) {
        let event = plan_drop(p, drag, target, copy).unwrap().expect("Ereignis");
        let edit = MixerEdit::from_event(p, &event).expect("Edit");
        edit.apply_project(p);
    }

    #[test]
    fn a_copied_plugin_gets_an_instance_of_its_own_a_moved_one_keeps_it() {
        let (mut p, a, b) = two_tracks();
        let (_, mut slot) = external(EntryKind::AudioEffect);
        if let Slot::Plugin { bypass, .. } = &mut slot {
            *bypass = true;
        }
        p.track_mut(a).unwrap().inserts[2] = slot.clone();
        let drag = from_slot(FxOwner::Track(a), 2);
        drop(&mut p, &drag, FxTarget::Track(b), true);
        assert_eq!(p.track(a).unwrap().inserts[2], slot);
        let copy = p.track(b).unwrap().inserts[0].clone();
        let (old, new) = (slot.external().unwrap(), copy.external().unwrap());
        assert_eq!((&old.id, &old.path), (&new.id, &new.path));
        assert_ne!(old.instance, new.instance);
        assert!(matches!(copy, Slot::Plugin { bypass: true, .. }));
        assert_eq!(plugin_choice::take_copies(), [(old.instance, new.clone())]);
        // Verschieben: dasselbe Plugin, samt Zustand und Fenster.
        drop(&mut p, &drag, FxTarget::Slot(b, 4), false);
        assert_eq!(p.track(a).unwrap().inserts[2], Slot::Empty);
        assert_eq!(p.track(b).unwrap().inserts[4], slot);
        assert_eq!(plugin_choice::take_copies(), []);
    }

    #[test]
    fn an_instrument_only_drops_on_a_midi_track() {
        let (mut p, a, b) = two_tracks();
        p.track_mut(b).unwrap().kind = TrackKind::Midi;
        let (index, slot) = external(EntryKind::Instrument);
        let drag = FxDrag {
            source: FxSource::Kind(index),
            label: String::new(),
        };
        assert_eq!(plan_drop(&p, &drag, FxTarget::Track(a), false), Ok(None));
        assert_eq!(plan_drop(&p, &drag, FxTarget::Master, false), Ok(None));
        drop(&mut p, &drag, FxTarget::Track(b), false);
        assert!(
            p.track(b).unwrap().inserts[0]
                .external()
                .unwrap()
                .instrument
        );
        // Gezogen sagt die Statuszeile, warum nichts geschieht, auch beim Tauschen.
        let drag = from_slot(FxOwner::Track(b), 0);
        for copy in [false, true] {
            let why = plan_drop(&p, &drag, FxTarget::Track(a), copy).unwrap_err();
            assert!(why.contains("MIDI"), "{why}");
            assert!(plan_drop(&p, &drag, FxTarget::Master, copy).is_err());
        }
        p.track_mut(a).unwrap().inserts[1] = plugin("EQ");
        p.track_mut(b).unwrap().inserts[0] = plugin("Comp");
        p.track_mut(b).unwrap().inserts[2] = slot;
        let drag = from_slot(FxOwner::Track(a), 1);
        let back = plan_drop(&p, &drag, FxTarget::Slot(b, 2), false);
        assert!(back.unwrap_err().contains("MIDI"));
    }

    #[test]
    fn first_free_slot_skips_occupied() {
        let mut slots: [Slot; 3] = std::array::from_fn(|_| Slot::Empty);
        assert_eq!(first_free_slot(&slots), Some(0));
        slots[0] = plugin("EQ");
        slots[1] = plugin("Comp");
        assert_eq!(first_free_slot(&slots), Some(2));
        slots[2] = plugin("Sat");
        assert_eq!(first_free_slot(&slots), None);
    }

    #[test]
    fn effect_index_resolves_kinds_and_slots() {
        let (mut p, a, _) = two_tracks();
        assert_eq!(effect_index(&p, FxSource::Kind(1)), Some(1));
        assert_eq!(effect_index(&p, FxSource::Kind(EFFECTS.len())), None);
        put(&mut p, a, 2, "Reverb");
        let src = FxSource::Slot {
            owner: FxOwner::Track(a),
            slot: 2,
        };
        assert_eq!(effect_index(&p, src), Some(4));
        put(&mut p, a, 3, "Fremd");
        let foreign = FxSource::Slot {
            owner: FxOwner::Track(a),
            slot: 3,
        };
        assert_eq!(effect_index(&p, foreign), None);
        let empty = FxSource::Slot {
            owner: FxOwner::Track(a),
            slot: 9,
        };
        assert_eq!(effect_index(&p, empty), None);
    }

    #[test]
    fn browser_effect_goes_into_first_free_slot_of_track() {
        let (mut p, a, _) = two_tracks();
        put(&mut p, a, 0, "EQ");
        let got = plan_drop(&p, &kind(1), FxTarget::Track(a), false);
        let want = MixerEvent::Insert {
            track: a,
            slot: 1,
            choice: InsertChoice::Effect(1),
        };
        assert_eq!(got, Ok(Some(want)));
    }

    #[test]
    fn full_track_takes_nothing() {
        let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
        let (mut p, a, b) = two_tracks();
        for s in 0..10 {
            put(&mut p, a, s, "EQ");
        }
        assert_eq!(plan_drop(&p, &kind(0), FxTarget::Track(a), false), Ok(None));
        put(&mut p, b, 0, "Comp");
        let drag = from_slot(FxOwner::Track(b), 0);
        let why = plan_drop(&p, &drag, FxTarget::Track(a), false).unwrap_err();
        assert_eq!(why, "Drums: kein Platz frei");
    }

    #[test]
    fn free_target_slot_is_used_occupied_falls_back_to_first_free() {
        let (mut p, a, _) = two_tracks();
        put(&mut p, a, 0, "EQ");
        for (wanted, got) in [(5, 5), (0, 1)] {
            let plan = plan_drop(&p, &kind(2), FxTarget::Slot(a, wanted), false);
            let want = MixerEvent::Insert {
                track: a,
                slot: got,
                choice: InsertChoice::Effect(2),
            };
            assert_eq!(plan, Ok(Some(want)));
        }
    }

    #[test]
    fn master_targets_use_master_events() {
        let mut p = project();
        p.master_inserts[0] = plugin("EQ");
        for (target, slot) in [(FxTarget::Master, 1), (FxTarget::MasterSlot(4), 4)] {
            let want = MixerEvent::MasterInsert {
                slot,
                choice: InsertChoice::Effect(7),
            };
            assert_eq!(plan_drop(&p, &kind(7), target, false), Ok(Some(want)));
        }
    }

    #[test]
    fn a_dragged_slot_moves_or_swaps() {
        let (mut p, a, b) = two_tracks();
        put(&mut p, a, 0, "Comp");
        put(&mut p, b, 3, "EQ");
        let drag = from_slot(FxOwner::Track(a), 0);
        let (from, at) = (FxOwner::Track(a), FxOwner::Track(b));
        for (target, slot) in [(FxTarget::Track(b), 0), (FxTarget::Slot(b, 3), 3)] {
            let want = MixerEvent::MoveEffect {
                from: (from, 0),
                to: (at, slot),
            };
            assert_eq!(plan_drop(&p, &drag, target, false), Ok(Some(want)));
        }
        let want = MixerEvent::MoveEffect {
            from: (from, 0),
            to: (FxOwner::Master, 0),
        };
        assert_eq!(
            plan_drop(&p, &drag, FxTarget::Master, false),
            Ok(Some(want))
        );
    }

    #[test]
    fn inside_a_chain_the_slots_swap_and_the_own_place_does_nothing() {
        let (mut p, a, _) = two_tracks();
        put(&mut p, a, 0, "Comp");
        put(&mut p, a, 1, "EQ");
        p.master_inserts[0] = plugin("Comp");
        for owner in [FxOwner::Track(a), FxOwner::Master] {
            let drag = from_slot(owner, 0);
            let slot = |s| match owner {
                FxOwner::Track(t) => FxTarget::Slot(t, s),
                FxOwner::Master => FxTarget::MasterSlot(s),
            };
            let head = match owner {
                FxOwner::Track(t) => FxTarget::Track(t),
                FxOwner::Master => FxTarget::Master,
            };
            for to in [1, 4] {
                let want = MixerEvent::MoveInsert { owner, from: 0, to };
                assert_eq!(plan_drop(&p, &drag, slot(to), false), Ok(Some(want)));
            }
            assert_eq!(plan_drop(&p, &drag, head, false), Ok(None));
            for copy in [false, true] {
                assert_eq!(plan_drop(&p, &drag, slot(0), copy), Ok(None));
            }
        }
    }

    #[test]
    fn with_shift_a_copy_goes_to_the_target_and_replaces_what_is_there() {
        let (mut p, a, b) = two_tracks();
        put(&mut p, a, 0, "Comp");
        put(&mut p, b, 3, "EQ");
        let drag = from_slot(FxOwner::Track(a), 0);
        let copy = InsertChoice::Copy(FxOwner::Track(a), 0);
        for (target, track, slot) in [
            (FxTarget::Track(b), b, 0),
            (FxTarget::Slot(b, 5), b, 5),
            (FxTarget::Track(a), a, 1),
        ] {
            let want = MixerEvent::Insert {
                track,
                slot,
                choice: copy,
            };
            assert_eq!(plan_drop(&p, &drag, target, true), Ok(Some(want)));
        }
        let want = MixerEvent::CopyOver {
            from: (FxOwner::Track(a), 0),
            to: (FxOwner::Track(b), 3),
        };
        assert_eq!(
            plan_drop(&p, &drag, FxTarget::Slot(b, 3), true),
            Ok(Some(want))
        );
    }

    #[test]
    fn the_preview_says_what_releasing_would_do() {
        let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
        let (a, b) = (TrackId(1), TrackId(2));
        let source = FxSource::Slot {
            owner: FxOwner::Track(a),
            slot: 2,
        };
        let verb = |target, copy| drag_verb(source, target, copy);
        assert_eq!(verb(None, false), Some("Verschieben"));
        assert_eq!(verb(None, true), Some("Kopieren"));
        let free = Some((FxTarget::Slot(b, 0), false));
        assert_eq!(verb(free, false), Some("Verschieben"));
        let taken = Some((FxTarget::Slot(a, 0), true));
        assert_eq!(verb(taken, false), Some("Tauschen"));
        assert_eq!(verb(taken, true), Some("Kopieren"));
        let own = Some((FxTarget::Slot(a, 2), true));
        assert_eq!((verb(own, false), verb(own, true)), (None, None));
        let head = Some((FxTarget::Track(a), false));
        assert_eq!(
            (verb(head, false), verb(head, true)),
            (None, Some("Kopieren"))
        );
        assert_eq!(drag_verb(FxSource::Kind(0), free, true), None);
    }

    #[test]
    fn unknown_track_or_foreign_plugin_gives_nothing() {
        let (mut p, a, _) = two_tracks();
        put(&mut p, a, 0, "Fremd");
        let drag = from_slot(FxOwner::Track(a), 0);
        for copy in [false, true] {
            assert!(plan_drop(&p, &drag, FxTarget::Master, copy).is_err());
        }
        let gone = FxTarget::Track(TrackId(9999));
        assert_eq!(plan_drop(&p, &kind(0), gone, false), Ok(None));
    }
}
