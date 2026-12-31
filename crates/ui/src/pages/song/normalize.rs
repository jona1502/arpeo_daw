#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::path::Path;
    use std::rc::Rc;
    use std::sync::Arc;

    use gpui::{Entity, TestAppContext, VisualTestContext};
    use rustdaw_model::{ClipContent, ClipId, Project};

    use super::super::SongEvent;
    use super::*;
    use crate::song::demo::demo_project;
    use crate::song::import::{AssetInfo, AssetTable, AudioInfo, AudioProbe, ProbeError};
    use crate::theme::Theme;
    use crate::timeline::gain::clip_gain_db;

    /// Jede Datei hat die Spitze 0,5.
    struct Half;

    impl AudioProbe for Half {
        fn probe(&self, _path: &Path) -> Result<AudioInfo, ProbeError> {
            Err(ProbeError::Unsupported)
        }

        fn peak(&self, _path: &Path, _from: f64, _to: f64) -> Result<f32, ProbeError> {
            Ok(0.5)
        }
    }

    type Events = Rc<RefCell<Vec<SongEvent>>>;

    /// Seite mit dem Demo Projekt, die ersten beiden Audio Clips haben eine Datei.
    fn page(
        cx: &mut TestAppContext,
    ) -> (
        Entity<SongPage>,
        &mut VisualTestContext,
        Events,
        Vec<ClipId>,
    ) {
        let mut project = demo_project();
        let mut ids = Vec::new();
        for clip in project.tracks.iter_mut().flat_map(|t| &mut t.clips) {
            if ids.len() == 2 {
                break;
            }
            if let ClipContent::Audio { asset, .. } = &mut clip.content {
                asset.0 = 500;
                ids.push(clip.id);
            }
        }
        let events = Events::default();
        let (page, cx) =
            cx.add_window_view(|_, cx| SongPage::with_project(project, Theme::dark(), cx));
        page.update(cx, |page, _| {
            page.set_audio_probe(Arc::new(Half));
            let info = AssetInfo {
                path: "/m/a.wav".into(),
                duration_seconds: 600.0,
                nominal_ticks: rustdaw_model::Tick(1_000_000),
                peaks: Vec::new(),
                detail: None,
            };
            let asset = rustdaw_model::AssetId(500);
            *page.assets.borrow_mut() =
                AssetTable::restore([(asset, info)], rustdaw_model::AssetId(501));
        });
        let sink = events.clone();
        cx.update(|_, cx| {
            cx.subscribe(&page, move |_, event: &SongEvent, _| {
                sink.borrow_mut().push(event.clone())
            })
            .detach();
        });
        (page, cx, events, ids)
    }

    fn gains(project: &Project, ids: &[ClipId]) -> Vec<f32> {
        ids.iter()
            .filter_map(|id| {
                let mut all = project.tracks.iter().flat_map(|t| &t.clips);
                all.find(|c| c.id == *id).and_then(clip_gain_db)
            })
            .collect()
    }

    fn edits(events: &Events) -> usize {
        events
            .borrow()
            .iter()
            .filter(|e| matches!(e, SongEvent::ClipEdit(_) | SongEvent::ClipGroupEdit(_)))
            .count()
    }

    #[gpui::test]
    fn normalizing_two_clips_is_one_undo_step(cx: &mut TestAppContext) {
        let (page, cx, events, ids) = page(cx);
        page.update(cx, |p, cx| p.normalize_clips(&ids, cx));
        cx.run_until_parked();
        let got = page.read_with(cx, |p, _| gains(p.project(), &ids));
        assert!(got.iter().all(|g| (g - 5.0206).abs() < 1e-3), "{got:?}");
        assert_eq!(edits(&events), 1);
        assert!(
            events.borrow().iter().any(
                |e| matches!(e, SongEvent::Status(s) if s == "2 Clips auf -1 dBFS normalisiert")
            )
        );
    }

    #[gpui::test]
    fn a_result_for_another_project_is_dropped(cx: &mut TestAppContext) {
        let (page, cx, events, ids) = page(cx);
        page.update(cx, |p, cx| {
            p.normalize_clips(&ids, cx);
            p.epoch += 1;
        });
        cx.run_until_parked();
        assert_eq!(edits(&events), 0);
    }
}
