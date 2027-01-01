//! Normalisieren auf der Song Seite: die Spitzen werden im Hintergrund aus den Dateien gelesen,
//! die Regeln stehen in [`crate::timeline::normalize`].

use crate::i18n::SongKey;
use rustdaw_model::ClipId;

use super::*;
use crate::history::Edit;
use crate::song::import::ProbeError;
use crate::timeline::gain::GainEdit;
use crate::timeline::normalize::{jobs, outcome};

impl SongPage {
    /// Setzt den Clip Gain der Audio Clips unter `clips` so, dass ihre Spitze bei -1 dBFS liegt.
    /// Die Dateien werden im Hintergrund gelesen, bei einem anderen Projekt verfällt das
    /// Ergebnis.
    pub fn normalize_clips(&mut self, clips: &[ClipId], cx: &mut Context<Self>) {
        let jobs = jobs(&self.project, &self.assets.borrow(), clips);
        if jobs.is_empty() {
            cx.emit(SongEvent::Status(SongKey::NormalizeNoFile.t().to_owned()));
            return;
        }
        let probe = self.audio_probe();
        let stretcher = self.stretcher.clone();
        let work = async move {
            jobs.into_iter()
                .map(|job| {
                    // Bei Rückwärts oder Tonhöhe zählt, was klingt: die gerechnete Fassung.
                    let peak = match job.variant.clone() {
                        Some(variant) => stretcher
                            .variant(&job.path, variant)
                            .map_err(|_| ProbeError::Unsupported)
                            .and_then(|path| probe.peak(&path, job.from, job.to)),
                        None => probe.peak(&job.path, job.from, job.to),
                    };
                    (job, peak)
                })
                .collect::<Vec<_>>()
        };
        self.background_job(
            work,
            |page, measured, cx| {
                let result = outcome(&page.project, &page.assets.borrow(), measured);
                let message = result.message();
                match result.edit {
                    Some(GainEdit::Single(edit)) => {
                        edit.apply_project(&mut page.project);
                        cx.emit(SongEvent::ClipEdit(edit));
                        page.project_edited(cx);
                    }
                    Some(GainEdit::Group(edit)) => {
                        edit.apply_project(&mut page.project);
                        cx.emit(SongEvent::ClipGroupEdit(Box::new(edit)));
                        page.project_edited(cx);
                    }
                    None => {}
                }
                cx.emit(SongEvent::Status(message));
            },
            cx,
        );
    }
}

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
        let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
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
