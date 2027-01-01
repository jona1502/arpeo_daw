use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use gpui::{Entity, TestAppContext, VisualTestContext};
use rustdaw_model::{AssetId, ClipContent, ClipId, Tick};

use super::super::SongEvent;
use super::*;
use crate::song::demo::demo_project;
use crate::song::import::{AssetInfo, AssetTable, AudioInfo, AudioProbe, ProbeError};
use crate::song::pitch::mark_text;
use crate::song::stretch::{ClipStretcher, StretchAlgo};
use crate::theme::Theme;
use crate::timeline::view::TimelineEvent;

/// Merkt, was verlangt wurde, die Fassung von `a.wav` heißt `v.wav`.
#[derive(Default)]
struct Renderer(Mutex<Vec<Variant>>);

impl ClipStretcher for Renderer {
    fn stretch(&self, _: &Path, _: f64, _: StretchAlgo, _: &str) -> Result<PathBuf, String> {
        Err("nicht gebraucht".to_owned())
    }

    fn variant(&self, _: &Path, variant: Variant) -> Result<PathBuf, String> {
        self.0.lock().unwrap().push(variant);
        Ok("/m/v.wav".into())
    }
}

/// Die Datei selbst hat die Spitze 0,5, jede Fassung 0,25.
struct Peaks;

impl AudioProbe for Peaks {
    fn probe(&self, _: &Path) -> Result<AudioInfo, ProbeError> {
        Err(ProbeError::Unsupported)
    }

    fn peak(&self, path: &Path, _: f64, _: f64) -> Result<f32, ProbeError> {
        Ok(if path.ends_with("v.wav") { 0.25 } else { 0.5 })
    }
}

type Events = Rc<RefCell<Vec<SongEvent>>>;

struct Setup<'a> {
    page: Entity<SongPage>,
    cx: &'a mut VisualTestContext,
    events: Events,
    renderer: Arc<Renderer>,
    ids: Vec<ClipId>,
}

/// Das Demo Projekt, die ersten beiden Audio Clips haben eine Datei.
fn setup(cx: &mut TestAppContext) -> Setup<'_> {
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
    let renderer = Arc::new(Renderer::default());
    let events = Events::default();
    let (page, cx) = cx.add_window_view(|_, cx| SongPage::with_project(project, Theme::dark(), cx));
    page.update(cx, |page, _| {
        page.set_audio_probe(Arc::new(Peaks));
        page.set_clip_stretcher(renderer.clone());
        let info = AssetInfo {
            path: "/m/a.wav".into(),
            duration_seconds: 600.0,
            nominal_ticks: Tick(1_000_000),
            peaks: Vec::new(),
            detail: None,
        };
        *page.assets.borrow_mut() = AssetTable::restore([(AssetId(500), info)], AssetId(501));
    });
    let sink = events.clone();
    cx.update(|_, cx| {
        cx.subscribe(&page, move |_, event: &SongEvent, _| {
            sink.borrow_mut().push(event.clone())
        })
        .detach();
    });
    Setup {
        page,
        cx,
        events,
        renderer,
        ids,
    }
}

fn edits(events: &Events) -> usize {
    events
        .borrow()
        .iter()
        .filter(|e| matches!(e, SongEvent::ClipEdit(_) | SongEvent::ClipGroupEdit(_)))
        .count()
}

fn said(events: &Events, text: &str) -> bool {
    events
        .borrow()
        .iter()
        .any(|e| matches!(e, SongEvent::Status(s) if s == text))
}

fn variants(page: &SongPage, ids: &[ClipId]) -> Vec<Option<(bool, i32)>> {
    ids.iter()
        .map(|id| {
            let mut all = page.project().tracks.iter().flat_map(|t| &t.clips);
            let clip = all.find(|c| c.id == *id).unwrap();
            Variant::of(&clip.content).map(|v| (v.reversed, v.cents))
        })
        .collect()
}

#[gpui::test]
fn reverse_and_pitch_are_one_step_each_and_the_file_is_ordered_once(cx: &mut TestAppContext) {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let s = setup(cx);
    let ids = s.ids.clone();
    s.page.update(s.cx, |p, cx| {
        p.on_timeline(&TimelineEvent::ReverseClips { clips: ids.clone() }, cx)
    });
    assert_eq!(edits(&s.events), 1);
    s.cx.run_until_parked();
    s.page.update(s.cx, |p, _| {
        assert_eq!(variants(p, &ids), [Some((true, 0)); 2]);
    });
    assert!(said(&s.events, "a wird berechnet…"));
    assert!(said(&s.events, "a berechnet"));
    // Beide Clips teilen eine Fassung.
    assert_eq!(s.renderer.0.lock().unwrap().len(), 1);

    s.page.update(s.cx, |p, cx| p.set_transpose(&ids, 300, cx));
    assert_eq!(edits(&s.events), 2);
    s.cx.run_until_parked();
    s.page.update(s.cx, |p, _| {
        assert_eq!(variants(p, &ids), [Some((true, 300)); 2]);
    });
    assert_eq!(s.renderer.0.lock().unwrap().len(), 2);
    // Nichts Neues: kein Schritt.
    s.page.update(s.cx, |p, cx| p.set_transpose(&ids, 300, cx));
    assert_eq!(edits(&s.events), 2);
}

#[gpui::test]
fn the_menu_asks_the_shell_for_the_pitch(cx: &mut TestAppContext) {
    let s = setup(cx);
    let ids = s.ids.clone();
    s.page.update(s.cx, |p, cx| {
        let event = TimelineEvent::TransposeRequest {
            clips: ids.clone(),
            cents: 0,
        };
        p.on_timeline(&event, cx)
    });
    assert!(
        s.events.borrow().iter().any(
            |e| matches!(e, SongEvent::TransposeRequest { clips, cents: 0 } if *clips == s.ids)
        )
    );
    assert_eq!(edits(&s.events), 0);
}

#[gpui::test]
fn normalizing_measures_what_sounds(cx: &mut TestAppContext) {
    let s = setup(cx);
    let ids = s.ids.clone();
    s.page
        .update(s.cx, |p, cx| p.set_transpose(&ids[..1], 700, cx));
    s.cx.run_until_parked();
    s.page.update(s.cx, |p, cx| p.normalize_clips(&ids, cx));
    s.cx.run_until_parked();
    let gains: Vec<f32> = s.page.read_with(s.cx, |p, _| {
        let all: Vec<_> = p.project().tracks.iter().flat_map(|t| &t.clips).collect();
        ids.iter()
            .filter_map(|id| all.iter().find(|c| c.id == *id))
            .filter_map(|c| crate::timeline::gain::clip_gain_db(c))
            .collect()
    });
    // Fassung 0,25 braucht 11 dB, die Datei 0,5 braucht 5 dB.
    assert!((gains[0] - 11.0412).abs() < 1e-3, "{gains:?}");
    assert!((gains[1] - 5.0206).abs() < 1e-3, "{gains:?}");
}

#[test]
fn the_clip_shows_direction_pitch_and_that_it_is_being_computed() {
    let mut content = ClipContent::Audio {
        asset: AssetId(1),
        gain_db: 0.0,
        fades: rustdaw_model::Fades::NONE,
        warp: None,
        reversed: false,
        transpose_cents: 0,
        markers: Vec::new(),
    };
    let mut running = std::collections::HashSet::new();
    assert_eq!(mark_text(&content, &running), None);
    if let ClipContent::Audio {
        reversed,
        transpose_cents,
        ..
    } = &mut content
    {
        *reversed = true;
        *transpose_cents = 300;
    }
    assert_eq!(mark_text(&content, &running).as_deref(), Some("◀ +3"));
    running.insert((AssetId(1), Variant::of(&content).unwrap()));
    assert_eq!(mark_text(&content, &running).as_deref(), Some("◀ +3 …"));
}
