//! Automatische Überblendungen, ohne gpui: überlappen nach Verschieben, Trimmen, Löschen,
//! Einfügen oder Duplizieren zwei Audio Clips einer Spur, entstehen die Blenden im selben Undo
//! Schritt.
//!
//! # Regeln
//!
//! * Überlappen heißt: der linke Clip beginnt früher und endet früher als der rechte. Ein ganz
//!   verdeckter (oder deckungsgleicher) Clip bekommt keine Blende.
//! * Klingt irgendwo im Überlapp ein dritter Audio Clip, bleibt die Automatik weg.
//! * Nur Überlappungen, die der Edit neu schafft oder deren Länge er ändert, werden angefasst.
//!   Gemeinsam verschobene Paare und alte Überlappungen bleiben, wie sie sind.
//! * Ohne eigenes Feld im Modell gilt: eine Blende, die genau so lang ist wie der Überlapp (auf
//!   den Platz neben der anderen Blende begrenzt), gehört zum Überlapp. Sie folgt ihm und
//!   verschwindet mit ihm. Jede andere Blende ist von Hand gesetzt und bleibt unberührt, auch
//!   wenn sie im Weg steht. Eine von Hand gesetzte Blende von zufällig genau dieser Länge zählt
//!   als Überblendung.
//! * Kurve: zwei Teile derselben Datei am selben Schnitt (gleiches Material an gleicher Stelle)
//!   linear, sonst gleiche Leistung. Jede Seite hat ihre eigene Kurve, die andere bleibt.
//! * Clips eines Comps werden nie angefasst (ADR 0038).

use rustdaw_model::{Clip, ClipContent, ClipId, FadeCurve, Fades, Project, Tick, TrackId};

use super::edit::{ClipEditKind, ClipPlacement, ReplaceClipEdit, placement_of};
use super::group::GroupClipEdit;
use super::timerange::RangeOp;
use super::warpmarkers::same_warp;
use crate::history::Edit;

/// Ob ein Edit dieser Art Überlappungen ändern kann. Teilen, Gain, Name, Farbe, Blenden und
/// Inhalt verschieben tun das nicht.
pub fn triggers(kind: ClipEditKind) -> bool {
    use ClipEditKind as K;
    matches!(
        kind,
        K::Move
            | K::Resize
            | K::Delete
            | K::Duplicate
            | K::Copy
            | K::Paste
            | K::Shift
            | K::Mute(_)
            | K::Unloop
            | K::Quantize
            | K::Range(
                RangeOp::Delete
                    | RangeOp::Cut
                    | RangeOp::Move
                    | RangeOp::Copy
                    | RangeOp::Duplicate
                    | RangeOp::Paste
            )
    )
}

/// `edit` mit den Überblendungen, die er nach sich zieht. `project` ist der Stand davor.
pub fn with_autofade(project: &Project, edit: ReplaceClipEdit) -> GroupClipEdit {
    with_autofade_group(
        project,
        GroupClipEdit {
            kind: edit.kind,
            edits: vec![edit],
        },
    )
}

/// Wie [`with_autofade`] für mehrere Clips.
pub fn with_autofade_group(project: &Project, mut edit: GroupClipEdit) -> GroupClipEdit {
    if triggers(edit.kind) {
        let mut after = project.clone();
        edit.apply_project(&mut after);
        edit.edits.extend(autofade_edits(project, &after));
    }
    edit
}

/// Zwei überlappende Audio Clips, `left` beginnt und endet früher.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Pair {
    track: TrackId,
    left: ClipId,
    right: ClipId,
    overlap: Tick,
}

/// Ob `clip` in eine Überblendung gehört: Audio, und er klingt.
fn audio(clip: &Clip) -> bool {
    !clip.muted && matches!(clip.content, ClipContent::Audio { .. })
}

fn pairs(project: &Project) -> Vec<Pair> {
    let mut out = Vec::new();
    for track in &project.tracks {
        let mut clips: Vec<&Clip> = track.clips.iter().filter(|c| audio(c)).collect();
        clips.sort_by_key(|c| (c.start, c.id));
        for (i, l) in clips.iter().enumerate() {
            for r in clips[i + 1..].iter().take_while(|r| r.start < l.end()) {
                if l.start < r.start && l.end() < r.end() {
                    out.push(Pair {
                        track: track.id,
                        left: l.id,
                        right: r.id,
                        overlap: Tick(l.end().0 - r.start.0),
                    });
                }
            }
        }
    }
    out
}

/// Ob im Überlapp von `pair` noch ein dritter Audio Clip klingt.
fn crowded(project: &Project, pair: Pair, left: &Clip, right: &Clip) -> bool {
    project.track(pair.track).is_some_and(|t| {
        t.clips.iter().any(|c| {
            audio(c)
                && c.id != pair.left
                && c.id != pair.right
                && c.start < left.end()
                && c.end() > right.start
        })
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    In,
    Out,
}

fn get(fades: Fades, side: Side) -> Tick {
    match side {
        Side::In => fades.fade_in,
        Side::Out => fades.fade_out,
    }
}

fn other(side: Side) -> Side {
    match side {
        Side::In => Side::Out,
        Side::Out => Side::In,
    }
}

fn set(fades: &mut Fades, side: Side, value: Tick) {
    match side {
        Side::In => fades.fade_in = value,
        Side::Out => fades.fade_out = value,
    }
}

/// Wie lang eine Überblendung über `overlap` auf der Seite `side` wäre.
fn fitted(fades: Fades, length: Tick, side: Side, overlap: Tick) -> Tick {
    overlap.min(Tick(length.0.saturating_sub(get(fades, other(side)).0)))
}

/// Ob die Blende auf `side` zu einem Überlapp der Länge `overlap` gehört.
fn belongs(clip: &Clip, side: Side, overlap: Tick) -> bool {
    clip.fades().is_some_and(|f| {
        let value = get(f, side);
        value > Tick::ZERO && value == fitted(f, clip.length, side, overlap)
    })
}

/// Zwei Teile derselben Datei am selben Schnitt: an jeder Stelle der Zeitleiste dasselbe
/// Material.
fn same_cut(left: &Clip, right: &Clip) -> bool {
    let same_source = match (&left.content, &right.content) {
        (
            ClipContent::Audio {
                asset: a,
                warp: wa,
                reversed: ra,
                transpose_cents: ta,
                markers: ma,
                ..
            },
            ClipContent::Audio {
                asset: b,
                warp: wb,
                reversed: rb,
                transpose_cents: tb,
                markers: mb,
                ..
            },
        ) => {
            // Mit Warp Markern zählen diese statt des Versatzes.
            let same = a == b && wa == wb && ra == rb && ta == tb;
            if same && (!ma.is_empty() || !mb.is_empty()) {
                return left.loop_len.is_none()
                    && right.loop_len.is_none()
                    && same_warp(left, right);
            }
            same
        }
        _ => false,
    };
    // Mit Schleife oder Warp Markern sagt der Versatz nichts über die Stelle im Material.
    same_source
        && left.loop_len.is_none()
        && right.loop_len.is_none()
        && i128::from(right.offset.0) - i128::from(left.offset.0)
            == i128::from(right.start.0) - i128::from(left.start.0)
}

fn find(project: &Project, id: ClipId) -> Option<Clip> {
    placement_of(project, id).map(|p| p.clip)
}

/// Die Edits, die `after` (der Stand nach dem Edit) von `before` aus richtig überblenden.
pub fn autofade_edits(before: &Project, after: &Project) -> Vec<ReplaceClipEdit> {
    let old = pairs(before);
    let new = pairs(after);
    let gone: Vec<Pair> = old.iter().copied().filter(|p| !new.contains(p)).collect();
    let added: Vec<Pair> = new.iter().copied().filter(|p| !old.contains(p)).collect();
    let mut draft: Vec<(ClipId, Fades)> = Vec::new();
    fn slot<'a>(
        draft: &'a mut Vec<(ClipId, Fades)>,
        after: &Project,
        id: ClipId,
    ) -> Option<&'a mut Fades> {
        if let Some(i) = draft.iter().position(|(c, _)| *c == id) {
            return draft.get_mut(i).map(|(_, f)| f);
        }
        let clip = find(after, id).filter(|c| c.comp_of.is_none())?;
        draft.push((id, clip.fades()?));
        draft.last_mut().map(|(_, f)| f)
    }

    // Alte Überblendungen lösen. `released` merkt sich die Seiten für neue Kopien.
    let mut released: Vec<(Clip, Side)> = Vec::new();
    for pair in &gone {
        for (id, side) in [(pair.left, Side::Out), (pair.right, Side::In)] {
            let Some(clip) = find(before, id).filter(|c| belongs(c, side, pair.overlap)) else {
                continue;
            };
            released.push((clip, side));
            if let Some(f) = slot(&mut draft, after, id) {
                set(f, side, Tick::ZERO);
            }
        }
    }
    // Duplikate und Kopien bringen die Überblendung ihres Originals mit, die gehört nicht ihnen.
    let mut auto_sides: Vec<(Clip, Side)> = released;
    for pair in &old {
        for (id, side) in [(pair.left, Side::Out), (pair.right, Side::In)] {
            if let Some(clip) = find(before, id).filter(|c| belongs(c, side, pair.overlap)) {
                auto_sides.push((clip, side));
            }
        }
    }
    let new_clips = after
        .tracks
        .iter()
        .flat_map(|t| &t.clips)
        .filter(|c| placement_of(before, c.id).is_none());
    for copy in new_clips {
        for (source, side) in &auto_sides {
            if source.content == copy.content
                && source.length == copy.length
                && source.offset == copy.offset
                && let Some(f) = slot(&mut draft, after, copy.id)
            {
                set(f, *side, Tick::ZERO);
            }
        }
    }

    // Neue Überlappungen überblenden.
    for pair in &added {
        let (Some(left), Some(right)) = (find(after, pair.left), find(after, pair.right)) else {
            continue;
        };
        if left.comp_of.is_some() || right.comp_of.is_some() || crowded(after, *pair, &left, &right)
        {
            continue;
        }
        let curve = if same_cut(&left, &right) {
            FadeCurve::Linear
        } else {
            FadeCurve::EqualPower
        };
        // Ein Paar, das es schon gab, behält die Kurve, die der Nutzer gewählt hat.
        let known = old
            .iter()
            .any(|p| p.left == pair.left && p.right == pair.right);
        for (clip, side) in [(&left, Side::Out), (&right, Side::In)] {
            let Some(f) = slot(&mut draft, after, clip.id) else {
                continue;
            };
            let value = fitted(*f, clip.length, side, pair.overlap);
            if get(*f, side) != Tick::ZERO || value == Tick::ZERO {
                continue;
            }
            if !known {
                match side {
                    Side::In => f.curve_in = curve,
                    Side::Out => f.curve_out = curve,
                }
            }
            set(f, side, value);
        }
    }

    draft
        .into_iter()
        .filter_map(|(id, fades)| {
            let before: ClipPlacement = placement_of(after, id)?;
            let mut clip = before.clip.clone();
            let ClipContent::Audio { fades: f, .. } = &mut clip.content else {
                return None;
            };
            if *f == fades {
                return None;
            }
            *f = fades;
            Some(ReplaceClipEdit {
                kind: ClipEditKind::AutoFade,
                after: Some(ClipPlacement {
                    clip,
                    ..before.clone()
                }),
                before: Some(before),
                also: None,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::Edit;
    use crate::timeline::edit::{delete_edit, duplicate_edit, resize_edit};
    use crate::timeline::group::{GroupClipEdit, group_move_edit};
    use crate::timeline::shuffle::{shuffle_delete_edit, shuffle_duplicate_edit};
    use crate::timeline::spot::spot_edit;
    use rustdaw_model::{AssetId, Rgb, TakeGroupId, Track, TrackId, TrackKind};

    /// Clip: Kennung, Beginn, Länge, Offset, Datei.
    fn clip(id: u32, start: u64, length: u64, offset: u64, asset: u32) -> Clip {
        Clip {
            comp_of: None,
            muted: false,
            loop_len: None,
            loop_phase: Tick::ZERO,
            lanes: Vec::new(),
            id: ClipId(id),
            start: Tick(start),
            length: Tick(length),
            offset: Tick(offset),
            name: String::new(),
            color: None,
            content: ClipContent::Audio {
                asset: AssetId(asset),
                gain_db: 0.0,
                fades: Fades::NONE,
                warp: None,
                reversed: false,
                transpose_cents: 0,
                markers: Vec::new(),
            },
        }
    }

    fn project(clips: Vec<Clip>) -> Project {
        let mut p = Project::default();
        let mut t = Track::new(TrackId(1), "A", Rgb(1, 2, 3), TrackKind::Audio);
        t.clips = clips;
        p.tracks.push(t);
        p
    }

    fn fades(p: &Project, id: u32) -> Fades {
        placement_of(p, ClipId(id))
            .and_then(|c| c.clip.fades())
            .expect("Audio Clip")
    }

    fn pair(p: &Project, id: u32) -> (u64, u64) {
        let f = fades(p, id);
        (f.fade_in.0, f.fade_out.0)
    }

    fn set_fades(p: &mut Project, id: u32, fade_in: u64, fade_out: u64) {
        for c in p.tracks.iter_mut().flat_map(|t| &mut t.clips) {
            if c.id == ClipId(id)
                && let ClipContent::Audio { fades, .. } = &mut c.content
            {
                fades.fade_in = Tick(fade_in);
                fades.fade_out = Tick(fade_out);
            }
        }
    }

    /// Setzt den Clip auf `start`, mit Automatik, wie die Ansicht. Gibt den Edit zurück.
    fn moved(p: &mut Project, id: u32, start: u64) -> GroupClipEdit {
        let edit = spot_edit(p, ClipId(id), Tick(start)).expect("Zug");
        apply(p, edit)
    }

    fn apply(p: &mut Project, edit: ReplaceClipEdit) -> GroupClipEdit {
        let edit = with_autofade(p, edit);
        edit.apply_project(p);
        edit
    }

    #[test]
    fn moving_into_a_neighbour_crossfades_both_in_one_undo_step() {
        let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
        let mut p = project(vec![clip(1, 0, 1000, 0, 1), clip(2, 2000, 1000, 0, 2)]);
        let start = p.clone();
        let edit = moved(&mut p, 2, 800);
        assert_eq!(pair(&p, 1), (0, 200));
        assert_eq!(pair(&p, 2), (200, 0));
        assert_eq!(edit.label(), "Clip verschieben", "wie ohne Automatik");
        edit.revert_project(&mut p);
        assert_eq!(p, start);
    }

    #[test]
    fn different_material_gets_equal_power_the_same_cut_gets_linear() {
        let mut p = project(vec![clip(1, 0, 1000, 0, 1), clip(2, 2000, 1000, 0, 2)]);
        moved(&mut p, 2, 800);
        assert_eq!(fades(&p, 1).curve_out, FadeCurve::EqualPower);
        assert_eq!(fades(&p, 2).curve_in, FadeCurve::EqualPower);
        // Zwei Teile derselben Datei, rechts am selben Schnitt nach vorn gezogen.
        let mut p = project(vec![clip(1, 0, 1000, 0, 1), clip(2, 1000, 1000, 1000, 1)]);
        let mut wider = p.tracks[0].clips[1].clone();
        (wider.start, wider.length, wider.offset) = (Tick(800), Tick(1200), Tick(800));
        let before = placement_of(&p, ClipId(2)).expect("Clip");
        let edit = ReplaceClipEdit {
            kind: ClipEditKind::Resize,
            after: Some(ClipPlacement {
                clip: wider,
                ..before.clone()
            }),
            before: Some(before),
            also: None,
        };
        apply(&mut p, edit);
        assert_eq!(pair(&p, 2), (200, 0));
        assert_eq!(fades(&p, 1).curve_out, FadeCurve::Linear);
        assert_eq!(fades(&p, 2).curve_in, FadeCurve::Linear);
    }

    #[test]
    fn pulling_apart_removes_the_automatic_fades() {
        let mut p = project(vec![clip(1, 0, 1000, 0, 1), clip(2, 2000, 1000, 0, 2)]);
        moved(&mut p, 2, 800);
        moved(&mut p, 2, 600);
        assert_eq!(pair(&p, 1), (0, 400), "folgt dem Überlapp");
        assert_eq!(pair(&p, 2), (400, 0));
        moved(&mut p, 2, 3000);
        assert_eq!(pair(&p, 1), (0, 0));
        assert_eq!(pair(&p, 2), (0, 0));
    }

    #[test]
    fn manual_fades_survive_overlap_and_pulling_apart() {
        let mut p = project(vec![clip(1, 0, 1000, 0, 1), clip(2, 2000, 1000, 0, 2)]);
        set_fades(&mut p, 1, 50, 70);
        set_fades(&mut p, 2, 0, 90);
        moved(&mut p, 2, 800);
        assert_eq!(pair(&p, 1), (50, 70), "eigene Ausblendung bleibt");
        assert_eq!(pair(&p, 2), (200, 90), "die freie Seite bekommt die Blende");
        moved(&mut p, 2, 2000);
        assert_eq!(pair(&p, 1), (50, 70));
        assert_eq!(pair(&p, 2), (0, 90));
    }

    #[test]
    fn a_fully_covered_clip_gets_no_crossfade_and_loses_the_old_one() {
        let mut p = project(vec![clip(1, 0, 2000, 0, 1), clip(2, 3000, 500, 0, 2)]);
        moved(&mut p, 2, 1800);
        assert_eq!(pair(&p, 2), (200, 0));
        moved(&mut p, 2, 500);
        assert_eq!(pair(&p, 1), (0, 0));
        assert_eq!(pair(&p, 2), (0, 0));
        // Deckungsgleich zählt auch als verdeckt.
        let mut p = project(vec![clip(1, 0, 1000, 0, 1), clip(2, 3000, 1000, 0, 2)]);
        moved(&mut p, 2, 0);
        assert_eq!(pair(&p, 1), (0, 0));
        assert_eq!(pair(&p, 2), (0, 0));
    }

    #[test]
    fn three_clips_on_top_of_each_other_get_no_automatic_fade_there() {
        let mut p = project(vec![
            clip(1, 0, 1000, 0, 1),
            clip(2, 500, 1000, 0, 2),
            clip(3, 5000, 1000, 0, 3),
        ]);
        moved(&mut p, 3, 700);
        assert_eq!(pair(&p, 3), (0, 0), "überall liegen drei Clips");
        assert_eq!(pair(&p, 1), (0, 0));
        // Eine Kette ohne gemeinsame Stelle: beide Übergänge.
        let mut p = project(vec![
            clip(1, 0, 1000, 0, 1),
            clip(2, 5000, 1000, 0, 2),
            clip(3, 1600, 1000, 0, 3),
        ]);
        moved(&mut p, 2, 800);
        assert_eq!(pair(&p, 1), (0, 200));
        assert_eq!(pair(&p, 2), (200, 200));
        assert_eq!(pair(&p, 3), (200, 0));
    }

    #[test]
    fn overlaps_between_untouched_clips_stay_as_they_are() {
        let mut p = project(vec![
            clip(1, 0, 1000, 0, 1),
            clip(2, 800, 1000, 0, 2),
            clip(3, 9000, 500, 0, 3),
        ]);
        moved(&mut p, 3, 12_000);
        assert_eq!(pair(&p, 1), (0, 0));
        assert_eq!(pair(&p, 2), (0, 0));
    }

    #[test]
    fn moving_a_pair_together_keeps_removed_and_reshaped_fades() {
        let mut p = project(vec![clip(1, 0, 1000, 0, 1), clip(2, 800, 1000, 0, 2)]);
        let previews = [(1, 500u64, 1000u64), (2, 1300, 1000)].map(|(id, start, length)| {
            crate::timeline::edit::Preview {
                clip: ClipId(id),
                track: TrackId(1),
                start: Tick(start),
                length: Tick(length),
                offset: Tick::ZERO,
                copy: false,
                looping: false,
            }
        });
        let edit = group_move_edit(&p, &previews, false, || ClipId(9)).expect("Zug");
        let edit = with_autofade_group(&p, edit);
        edit.apply_project(&mut p);
        assert_eq!(pair(&p, 1), (0, 0));
        assert_eq!(pair(&p, 2), (0, 0));
    }

    #[test]
    fn trimming_and_deleting_follow_the_overlap() {
        let mut p = project(vec![clip(1, 0, 1000, 0, 1), clip(2, 1000, 1000, 0, 2)]);
        let edit = resize_edit(&p, ClipId(1), Tick(1300)).expect("Kürzen");
        apply(&mut p, edit);
        assert_eq!(pair(&p, 1), (0, 300));
        assert_eq!(pair(&p, 2), (300, 0));
        let edit = resize_edit(&p, ClipId(1), Tick(1100)).expect("Kürzen");
        apply(&mut p, edit);
        assert_eq!(pair(&p, 1), (0, 100));
        assert_eq!(pair(&p, 2), (100, 0));
        let edit = delete_edit(&p, ClipId(2)).expect("Löschen");
        apply(&mut p, edit);
        assert_eq!(pair(&p, 1), (0, 0));
    }

    #[test]
    fn a_duplicate_does_not_inherit_the_automatic_fade() {
        let mut p = project(vec![clip(1, 0, 1000, 0, 1), clip(2, 2000, 1000, 0, 2)]);
        moved(&mut p, 2, 800);
        let edit = duplicate_edit(&p, ClipId(2), ClipId(7)).expect("Duplikat");
        apply(&mut p, edit);
        assert_eq!(pair(&p, 7), (0, 0), "das Duplikat überlappt nichts");
        assert_eq!(pair(&p, 2), (200, 0));
    }

    #[test]
    fn shuffle_keeps_fades_right() {
        let mut p = project(vec![
            clip(1, 0, 1000, 0, 1),
            clip(2, 800, 1000, 0, 2),
            clip(3, 1800, 1000, 0, 3),
        ]);
        set_fades(&mut p, 1, 0, 200);
        set_fades(&mut p, 2, 200, 0);
        let edit = shuffle_delete_edit(&p, &[ClipId(1)]).expect("Löschen");
        let edit = with_autofade_group(&p, edit);
        edit.apply_project(&mut p);
        assert_eq!(pair(&p, 2), (0, 0));
        assert_eq!(pair(&p, 3), (0, 0));
        assert!(edit.label().ends_with("(Ripple)"));
        let edit = shuffle_duplicate_edit(&p, ClipId(2), ClipId(8)).expect("Duplikat");
        let edit = with_autofade_group(&p, edit);
        edit.apply_project(&mut p);
        for id in [2, 3, 8] {
            assert_eq!(pair(&p, id), (0, 0), "Clip {id}");
        }
    }

    #[test]
    fn comp_clips_are_never_touched() {
        let mut comp = clip(1, 0, 1000, 0, 1);
        comp.comp_of = Some(TakeGroupId(1));
        let mut p = project(vec![comp, clip(2, 2000, 1000, 0, 2)]);
        moved(&mut p, 2, 800);
        assert_eq!(pair(&p, 1), (0, 0));
        assert_eq!(pair(&p, 2), (0, 0));
    }

    #[test]
    fn rename_gain_and_split_trigger_nothing() {
        let p = project(vec![clip(1, 0, 1000, 0, 1), clip(2, 800, 1000, 0, 2)]);
        for kind in [
            ClipEditKind::Rename,
            ClipEditKind::Gain,
            ClipEditKind::Fade,
            ClipEditKind::Split,
            ClipEditKind::Slip,
        ] {
            assert!(!triggers(kind), "{kind:?}");
        }
        assert!(!triggers(ClipEditKind::Range(RangeOp::Split)));
        let edit = crate::timeline::edit::rename_edit(&p, ClipId(2), "x").expect("Name");
        assert_eq!(with_autofade(&p, edit).edits.len(), 1);
    }

    #[test]
    fn time_range_steps_follow_the_overlap() {
        for op in [
            RangeOp::Delete,
            RangeOp::Cut,
            RangeOp::Move,
            RangeOp::Copy,
            RangeOp::Duplicate,
            RangeOp::Paste,
        ] {
            assert!(triggers(ClipEditKind::Range(op)), "{op:?}");
        }
        let mut p = project(vec![clip(1, 0, 1000, 0, 1), clip(2, 2000, 1000, 0, 2)]);
        let edit = spot_edit(&p, ClipId(2), Tick(800)).expect("Zug");
        let group = GroupClipEdit {
            kind: ClipEditKind::Range(RangeOp::Move),
            edits: vec![edit],
        };
        with_autofade_group(&p, group).apply_project(&mut p);
        assert_eq!(pair(&p, 1), (0, 200));
        assert_eq!(pair(&p, 2), (200, 0));
    }
}
