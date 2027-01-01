use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{Entity, TestAppContext, VisualTestContext};
use rustdaw_model::{AssetId, ClipContent, ClipId, TempoMap, Tick, TimeSig};

use super::*;
use crate::history::Edit;
use crate::song::demo::demo_project;
use crate::song::import::{AssetInfo, AssetTable};
use crate::song::warp_curve::markers_of;
use crate::theme::Theme;
use crate::timeline::viewport::Snap;
use crate::timeline::warpmarkers::WarpRequest;
use crate::transients::{TransientDetector, TransientSet};

/// Ein Einsatz 30 ms nach dem zweiten Schlag.
struct Onsets;

impl TransientDetector for Onsets {
    fn detect(&self, _: &Path, _: f32) -> Result<TransientSet, String> {
        Ok(TransientSet {
            sample_rate: 1_000,
            frames: vec![530],
        })
    }
}

struct Setup<'a> {
    page: Entity<SongPage>,
    cx: &'a mut VisualTestContext,
    edits: Rc<RefCell<Vec<SongEvent>>>,
    clip: ClipId,
}

impl Setup<'_> {
    fn markers(&mut self) -> Vec<(f64, u64)> {
        let clip = self.clip;
        self.page.read_with(self.cx, |page, _| {
            let found = crate::timeline::edit::placement_of(&page.project, clip).expect("Clip");
            markers_of(&found.clip)
                .unwrap_or_default()
                .iter()
                .map(|m| ((m.source_seconds * 1000.0).round() / 1000.0, m.tick.0))
                .collect()
        })
    }

    fn warp(&mut self, request: WarpRequest) {
        self.page
            .update(self.cx, |page, cx| page.on_warp(&request, cx));
        self.cx.run_until_parked();
    }
}

/// Ein Audio Clip des Demo Projekts bei Tick 0, 2 s lang, mit einer Datei von 4 s.
fn setup(cx: &mut TestAppContext) -> Setup<'_> {
    let mut project = demo_project();
    project.tempo_map = TempoMap::new(120.0, TimeSig::COMMON);
    let track = &mut project.tracks[0];
    track.clips.truncate(1);
    let found = &mut track.clips[0];
    found.start = Tick::ZERO;
    found.length = Tick(3840);
    found.offset = Tick::ZERO;
    if let ClipContent::Audio { asset, .. } = &mut found.content {
        *asset = AssetId(500);
    }
    let clip = found.id;
    let edits = Rc::new(RefCell::new(Vec::new()));
    let (page, cx) = cx.add_window_view(|_, cx| SongPage::with_project(project, Theme::dark(), cx));
    page.update(cx, |page, _| {
        page.set_transient_detector(Arc::new(Onsets));
        let info = AssetInfo {
            path: "/m/a.wav".into(),
            duration_seconds: 4.0,
            nominal_ticks: Tick(7680),
            peaks: Vec::new(),
            detail: None,
        };
        *page.assets.borrow_mut() = AssetTable::restore([(AssetId(500), info)], AssetId(501));
    });
    let sink = edits.clone();
    cx.update(|_, cx| {
        cx.subscribe(&page, move |_, event: &SongEvent, _| {
            if matches!(event, SongEvent::ClipEdit(_)) {
                sink.borrow_mut().push(event.clone());
            }
        })
        .detach();
    });
    Setup {
        page,
        cx,
        edits,
        clip,
    }
}

#[gpui::test]
fn each_request_is_one_undo_step(cx: &mut TestAppContext) {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let mut s = setup(cx);
    let clip = s.clip;
    s.warp(WarpRequest::Add {
        clip,
        tick: Tick(1920),
        source: None,
    });
    assert_eq!(s.markers(), [(0.0, 0), (1.0, 1920), (2.0, 3840)]);
    s.warp(WarpRequest::Delete { clip, index: 1 });
    assert_eq!(s.markers(), [(0.0, 0), (2.0, 3840)]);
    s.warp(WarpRequest::Clear { clip });
    assert_eq!(s.markers(), []);
    let edits = s.edits.borrow();
    assert_eq!(edits.len(), 3);
    let SongEvent::ClipEdit(first) = &edits[0] else {
        panic!();
    };
    assert!(
        first.label().ends_with("Warp Marker ändern"),
        "{}",
        first.label()
    );
}

#[gpui::test]
fn quantizing_detects_the_transients_first(cx: &mut TestAppContext) {
    let mut s = setup(cx);
    let clip = s.clip;
    s.warp(WarpRequest::Quantize {
        clip,
        snap: Snap::Beat,
    });
    // Der Einsatz bei 0,53 s liegt jetzt auf dem zweiten Schlag.
    assert_eq!(s.markers(), [(0.0, 0), (0.53, 960), (2.0, 3840)]);
    assert_eq!(s.edits.borrow().len(), 1);
}

#[gpui::test]
fn warped_clips_show_a_mark(cx: &mut TestAppContext) {
    let mut s = setup(cx);
    let clip = s.clip;
    s.warp(WarpRequest::Add {
        clip,
        tick: Tick(960),
        source: None,
    });
    let text = s.page.read_with(s.cx, |page, _| {
        let found = crate::timeline::edit::placement_of(&page.project, clip).expect("Clip");
        crate::song::pitch::mark_text(&found.clip.content, &Default::default())
    });
    assert_eq!(text.as_deref(), Some("W"));
}
