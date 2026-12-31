#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::Edit;
    use crate::timeline::edit::delete_edit;
    use crate::timeline::gain::{GAIN_MAX_DB, GainEdit, clip_gain_db, gain_edit};
    use rustdaw_model::{AssetId, Fades, Rgb, Track, TrackId, TrackKind};

    fn audio(id: u32, start: u64, length: u64, offset: u64) -> Clip {
        Clip {
            comp_of: None,
            id: ClipId(id),
            start: Tick(start),
            length: Tick(length),
            offset: Tick(offset),
            name: String::new(),
            color: None,
            content: ClipContent::Audio {
                asset: AssetId(0),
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

    fn assets(p: &Project, seconds: f64) -> AssetTable {
        let mut a = AssetTable::seeded_from(&Project::default());
        let nominal = crate::song::retime::nominal_ticks(&p.tempo_map, seconds);
        a.register(AssetInfo {
            path: "/m/a.wav".into(),
            duration_seconds: seconds,
            nominal_ticks: nominal,
            peaks: Vec::new(),
            detail: None,
        });
        a
    }

    fn db(p: &Project, id: u32) -> f32 {
        placement_of(p, ClipId(id))
            .and_then(|c| clip_gain_db(&c.clip))
            .expect("Gain")
    }

    #[test]
    fn the_gain_brings_the_peak_to_minus_one_dbfs_within_the_limits() {
        let g = normalize_gain(0.5).expect("Pegel");
        assert!((g.db - 5.0206).abs() < 1e-3, "{}", g.db);
        assert!(!g.limited);
        assert!((normalize_gain(1.0).expect("Pegel").db + 1.0).abs() < 1e-4);
        assert!((normalize_gain(2.0).expect("Pegel").db + 7.0206).abs() < 1e-3);
        let quiet = normalize_gain(0.01).expect("leise");
        assert_eq!(quiet.db, GAIN_MAX_DB);
        assert!(quiet.limited);
        for silent in [0.0, 1e-7, f32::NAN, -1.0, f32::INFINITY] {
            assert!(normalize_gain(silent).is_none(), "{silent}");
        }
    }

    #[test]
    fn the_span_is_the_audible_excerpt_of_the_file() {
        // 120 BPM: ein Viertel (960 Ticks) sind 0,5 s.
        let p = project(vec![audio(1, 960, 1920, 960)]);
        let table = assets(&p, 10.0);
        let jobs = jobs(&p, &table, &[ClipId(1), ClipId(9)]);
        assert_eq!(jobs.len(), 1);
        assert!((jobs[0].from - 0.5).abs() < 1e-3, "{}", jobs[0].from);
        assert!((jobs[0].to - 1.5).abs() < 1e-3, "{}", jobs[0].to);
    }

    #[test]
    fn all_clips_change_in_one_step_and_silent_ones_stay() {
        let mut p = project(vec![
            audio(1, 0, 960, 0),
            audio(2, 960, 960, 0),
            audio(3, 1920, 960, 0),
        ]);
        let table = assets(&p, 10.0);
        let jobs = jobs(&p, &table, &[ClipId(1), ClipId(2), ClipId(3)]);
        let measured = vec![
            (jobs[0].clone(), Ok(0.5)),
            (jobs[1].clone(), Ok(0.0)),
            (jobs[2].clone(), Ok(0.25)),
        ];
        let result = outcome(&p, &table, measured);
        assert_eq!((result.changed, result.silent), (2, 1));
        let start = p.clone();
        let Some(GainEdit::Group(edit)) = result.edit else {
            panic!("ein Gruppen Edit");
        };
        edit.apply_project(&mut p);
        assert!((db(&p, 1) - 5.0206).abs() < 1e-3);
        assert_eq!(db(&p, 2), 0.0);
        assert!((db(&p, 3) - 11.0412).abs() < 1e-3);
        edit.revert_project(&mut p);
        assert_eq!(p, start);
    }

    #[test]
    fn deleted_or_changed_clips_are_left_alone() {
        let mut p = project(vec![
            audio(1, 0, 960, 0),
            audio(2, 960, 960, 0),
            audio(3, 1920, 960, 0),
        ]);
        let table = assets(&p, 10.0);
        let jobs = jobs(&p, &table, &[ClipId(1), ClipId(2), ClipId(3)]);
        delete_edit(&p, ClipId(1))
            .expect("weg")
            .apply_project(&mut p);
        gain_edit(&p, ClipId(2), -3.0)
            .expect("Gain")
            .apply_project(&mut p);
        p.tracks[0].clips[1].length = Tick(480);
        let measured = jobs.iter().map(|j| (j.clone(), Ok(0.5))).collect();
        let result = outcome(&p, &table, measured);
        assert_eq!(result.changed, 0);
        assert_eq!(result.skipped, 3);
        assert!(result.edit.is_none());
    }

    #[test]
    fn the_message_names_silent_limited_and_unreadable_clips() {
        let message = |changed, silent, limited, failed| {
            Outcome {
                edit: None,
                changed,
                silent,
                limited,
                failed,
                skipped: 0,
            }
            .message()
        };
        assert_eq!(message(1, 0, 0, 0), "Clip auf -1 dBFS normalisiert");
        assert_eq!(
            message(3, 1, 1, 1),
            "3 Clips auf -1 dBFS normalisiert, 1 an der Grenze +12 dB, 1 still (unverändert), \
             1 nicht lesbar"
        );
        assert_eq!(
            message(0, 1, 0, 0),
            "Nichts normalisiert, 1 still (unverändert)"
        );
    }
}
