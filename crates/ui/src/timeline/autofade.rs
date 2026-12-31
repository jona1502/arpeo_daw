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
        assert_eq!(fades(&p, 1).curve, FadeCurve::EqualPower);
        assert_eq!(fades(&p, 2).curve, FadeCurve::EqualPower);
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
        assert_eq!(fades(&p, 1).curve, FadeCurve::Linear);
        assert_eq!(fades(&p, 2).curve, FadeCurve::Linear);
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
        assert!(edit.label().ends_with("(Shuffle)"));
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
        let edit = crate::timeline::edit::rename_edit(&p, ClipId(2), "x").expect("Name");
        assert_eq!(with_autofade(&p, edit).edits.len(), 1);
    }
}
