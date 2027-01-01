//! Rendern im Hintergrund auf der Song Seite: ein Undo Schritt, Abbruch, Änderungen während des
//! Renderns.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use gpui::{Entity, TestAppContext, VisualTestContext};
use rustdaw_model::{
    AssetId, Clip, ClipContent, ClipId, Fades, Project, Rgb, Tick, Track, TrackKind,
};

use super::super::SongEvent;
use super::*;
use crate::history::Edit;
use crate::song::freeze::{BounceRequest, FreezeProgress, FreezeRequest, FrozenFile, TrackFreezer};
use crate::song::import::{AssetInfo, AssetTable, AudioInfo, AudioProbe, ProbeError};
use crate::theme::Theme;
use crate::timeline::view::TimelineEvent;

type Events = Rc<RefCell<Vec<SongEvent>>>;

/// Rendert nichts, merkt sich die Aufträge und die verworfenen Dateien.
#[derive(Default)]
struct Fake {
    requests: Mutex<Vec<BounceRequest>>,
    discarded: Mutex<Vec<PathBuf>>,
}

impl TrackFreezer for Fake {
    fn freeze(&self, _: &FreezeRequest, _: &FreezeProgress) -> Result<FrozenFile, String> {
        Err("nicht in diesem Test".into())
    }

    fn bounce(
        &self,
        request: &BounceRequest,
        progress: &FreezeProgress,
    ) -> Result<FrozenFile, String> {
        self.requests.lock().unwrap().push(request.clone());
        if progress.cancelled() {
            return Err("Abgebrochen".into());
        }
        Ok(FrozenFile {
            path: "/x/neu.wav".into(),
            frames: 96_000,
            sample_rate: 48_000,
        })
    }

    fn discard(&self, path: &Path) {
        self.discarded.lock().unwrap().push(path.to_path_buf());
    }
}

struct Probe;

impl AudioProbe for Probe {
    fn probe(&self, _: &Path) -> Result<AudioInfo, ProbeError> {
        Ok(AudioInfo {
            duration_seconds: 2.0,
            peaks: vec![0.5; 8],
            detail: None,
        })
    }
}

fn clip(id: u32, start: u64, length: u64, offset: u64) -> Clip {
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
        name: format!("c{id}"),
        color: None,
        content: ClipContent::Audio {
            warp: None,
            reversed: false,
            transpose_cents: 0,
            markers: Vec::new(),
            asset: AssetId(0),
            gain_db: 0.0,
            fades: Fades::NONE,
        },
    }
}

/// Zwei Clips mit Lücke, sie müssen gerendert werden.
fn project() -> Project {
    let mut p = Project::new("t");
    let id = p.next_track_id();
    let mut track = Track::new(id, "Gitarre", Rgb(1, 2, 3), TrackKind::Audio);
    track.volume_db = -6.0;
    track.pan = 0.25;
    let (a, b) = (p.next_clip_id(), p.next_clip_id());
    track.clips = vec![clip(a.0, 0, 960, 0), clip(b.0, 1_920, 960, 0)];
    p.tracks.push(track);
    p
}

fn page_with(
    project: Project,
    cx: &mut TestAppContext,
) -> (Entity<SongPage>, &mut VisualTestContext, Events, Arc<Fake>) {
    let fake = Arc::new(Fake::default());
    let events = Events::default();
    let (page, cx) = cx.add_window_view(|_, cx| SongPage::with_project(project, Theme::dark(), cx));
    let sink = events.clone();
    let freezer = fake.clone();
    cx.update(|_, cx| {
        cx.subscribe(&page, move |_, event: &SongEvent, _| {
            sink.borrow_mut().push(event.clone())
        })
        .detach();
        page.update(cx, |page, _| {
            page.set_track_freezer(freezer);
            page.set_audio_probe(Arc::new(Probe));
            let source = AssetInfo {
                path: "/x/quelle.wav".into(),
                duration_seconds: 2.0,
                nominal_ticks: Tick(3_840),
                peaks: Vec::new(),
                detail: None,
            };
            *page.assets.borrow_mut() = AssetTable::restore([(AssetId(0), source)], AssetId(1));
        });
    });
    (page, cx, events, fake)
}

fn current(page: &Entity<SongPage>, cx: &mut VisualTestContext) -> Project {
    page.read_with(cx, |p, _| p.project().clone())
}

fn join_event(p: &Project) -> TimelineEvent {
    TimelineEvent::JoinClips {
        clips: p.tracks[0].clips.iter().map(|c| c.id).collect(),
    }
}

fn timeline(page: &Entity<SongPage>, cx: &mut VisualTestContext, event: TimelineEvent) {
    let view = page.read_with(cx, |p, _| p.timeline.clone());
    view.update(cx, |_, cx| cx.emit(event));
}

fn group_edits(events: &Events) -> Vec<crate::timeline::group::GroupClipEdit> {
    events
        .borrow()
        .iter()
        .filter_map(|e| match e {
            SongEvent::ClipGroupEdit(edit) => Some((**edit).clone()),
            _ => None,
        })
        .collect()
}

fn status(events: &Events, part: &str) -> bool {
    events
        .borrow()
        .iter()
        .any(|e| matches!(e, SongEvent::Status(s) if s.contains(part)))
}

#[gpui::test]
fn a_gap_is_rendered_dry_and_replaced_in_one_step(cx: &mut TestAppContext) {
    let (page, cx, events, fake) = page_with(project(), cx);
    let before = current(&page, cx);
    timeline(&page, cx, join_event(&before));
    cx.run_until_parked();

    let requests = fake.requests.lock().unwrap().clone();
    assert_eq!(requests.len(), 1);
    let request = &requests[0];
    assert_eq!((request.from, request.tail), (Tick(0), false));
    assert_eq!(request.render.project.tracks[0].clips.len(), 2);

    let edits = group_edits(&events);
    assert_eq!(edits.len(), 1);
    let mut after = current(&page, cx);
    let clips = &after.tracks[0].clips;
    assert_eq!(clips.len(), 1);
    assert_eq!((clips[0].start, clips[0].length), (Tick(0), Tick(2_880)));
    let ClipContent::Audio { asset, .. } = clips[0].content else {
        panic!("Audio erwartet");
    };
    let path = page.read_with(cx, |p, _| {
        p.assets.borrow().get(asset).map(|a| a.path.clone())
    });
    assert_eq!(path, Some(PathBuf::from("/x/neu.wav")));
    edits[0].revert_project(&mut after);
    assert_eq!(after.tracks, before.tracks);
    assert!(fake.discarded.lock().unwrap().is_empty());
}

#[gpui::test]
fn split_parts_merge_without_rendering(cx: &mut TestAppContext) {
    let mut p = project();
    p.tracks[0].clips[1].start = Tick(960);
    p.tracks[0].clips[1].offset = Tick(960);
    let (page, cx, events, fake) = page_with(p, cx);
    let before = current(&page, cx);
    timeline(&page, cx, join_event(&before));
    cx.run_until_parked();
    assert!(fake.requests.lock().unwrap().is_empty(), "nicht gerendert");
    assert_eq!(group_edits(&events).len(), 1);
    assert_eq!(current(&page, cx).tracks[0].clips.len(), 1);
}

#[gpui::test]
fn a_change_during_the_render_discards_the_file(cx: &mut TestAppContext) {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let (page, cx, events, fake) = page_with(project(), cx);
    let before = current(&page, cx);
    timeline(&page, cx, join_event(&before));
    page.update(cx, |page, cx| {
        page.edit_project(cx, |p| p.tracks[0].clips[0].start = Tick(10));
    });
    cx.run_until_parked();
    let after = current(&page, cx);
    assert_eq!(after.tracks[0].clips.len(), 2);
    assert!(group_edits(&events).is_empty());
    assert_eq!(
        *fake.discarded.lock().unwrap(),
        [PathBuf::from("/x/neu.wav")]
    );
    assert!(status(&events, "verworfen"), "{:?}", events.borrow());
}

#[gpui::test]
fn cancelling_changes_nothing(cx: &mut TestAppContext) {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let (page, cx, events, _) = page_with(project(), cx);
    let before = current(&page, cx);
    timeline(&page, cx, join_event(&before));
    cx.update(|_, cx| {
        page.update(cx, |page, cx| {
            assert!(page.bounce_running());
            page.cancel_bounce(cx);
        })
    });
    cx.run_until_parked();
    assert_eq!(current(&page, cx).tracks, before.tracks);
    assert!(group_edits(&events).is_empty());
    assert!(status(&events, "abgebrochen"), "{:?}", events.borrow());
    assert!(!page.read_with(cx, |p, _| p.bounce_running()));
}

fn bounced(events: &Events) -> Vec<crate::song::bounce::BounceTrackEdit> {
    events
        .borrow()
        .iter()
        .filter_map(|e| match e {
            SongEvent::Bounced(edit) => Some((**edit).clone()),
            _ => None,
        })
        .collect()
}

/// Der Menüeintrag "In neue Spur rendern" für den ersten Clip, bis zum Start des Renders.
fn start_bounce(page: &Entity<SongPage>, cx: &mut VisualTestContext, events: &Events) {
    let first = current(page, cx).tracks[0].clips[0].id;
    timeline(page, cx, TimelineEvent::BounceClips { clips: vec![first] });
    cx.run_until_parked();
    let request = events.borrow().iter().find_map(|e| match e {
        SongEvent::BounceRequest { track, clips } => Some((*track, clips.clone())),
        _ => None,
    });
    let (track, clips) = request.expect("Anfrage an die Shell");
    assert_eq!(clips, [first]);
    cx.update(|_, cx| {
        page.update(cx, |page, cx| {
            page.start_bounce(track, &clips, Vec::new(), 120.0, cx);
        })
    });
}

#[gpui::test]
fn a_bounce_adds_a_track_and_mutes_the_source_in_one_step(cx: &mut TestAppContext) {
    let (page, cx, events, fake) = page_with(project(), cx);
    let before = current(&page, cx);
    start_bounce(&page, cx, &events);
    // Der Fader darf sich währenddessen ändern, die neue Spur nimmt den neuen Stand.
    page.update(cx, |page, cx| {
        page.edit_project(cx, |p| p.tracks[0].volume_db = -12.0);
    });
    cx.run_until_parked();

    let requests = fake.requests.lock().unwrap().clone();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].tail);
    assert_eq!(requests[0].render.project.tracks[0].clips.len(), 1);

    let edits = bounced(&events);
    assert_eq!(edits.len(), 1);
    let mut after = current(&page, cx);
    assert_eq!(after.tracks.len(), 2);
    assert!(after.tracks[0].mute);
    assert_eq!(after.tracks[0].clips, before.tracks[0].clips);
    assert_eq!(after.tracks[1].volume_db, -12.0);
    let clip = &after.tracks[1].clips[0];
    // Zwei Sekunden Datei sind 3840 Ticks, der Ausklang zählt mit.
    assert_eq!((clip.start, clip.length), (Tick(0), Tick(3_840)));
    edits[0].revert_project(&mut after);
    assert!(!after.tracks[0].mute);
    assert_eq!(after.tracks.len(), 1);
}

#[gpui::test]
fn a_changed_track_or_effect_value_discards_the_bounce(cx: &mut TestAppContext) {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let (page, cx, events, fake) = page_with(project(), cx);
    start_bounce(&page, cx, &events);
    page.update(cx, |page, cx| {
        page.edit_project(cx, |p| p.tracks[0].clips[1].start = Tick(2_000));
    });
    cx.run_until_parked();
    assert!(bounced(&events).is_empty());
    assert_eq!(current(&page, cx).tracks.len(), 1);
    assert_eq!(fake.discarded.lock().unwrap().len(), 1);

    events.borrow_mut().clear();
    start_bounce(&page, cx, &events);
    let track = current(&page, cx).tracks[0].id;
    page.update(cx, |page, _| {
        assert_eq!(page.bounce_watch(), Some(track));
        page.note_bounce_params(&[crate::song::freeze::SlotValues {
            slot: 0,
            kind: crate::fx_params::FxKind::Delay,
            values: vec![1.0],
        }]);
    });
    cx.run_until_parked();
    assert!(bounced(&events).is_empty());
    assert_eq!(fake.discarded.lock().unwrap().len(), 2);
    assert!(status(&events, "verworfen"), "{:?}", events.borrow());
}

/// Eine Hauptspur, deren Clips alle auf ihrer Unterspur liegen, rendert die Familie (ADR 0096).
#[gpui::test]
fn a_main_track_renders_the_clips_of_its_layers(cx: &mut TestAppContext) {
    let mut p = project();
    let main = p.tracks[0].id;
    let id = p.next_track_id();
    let mut layer = Track::new(id, "Gitarre 2", Rgb(1, 2, 3), TrackKind::Audio);
    layer.parent = Some(main);
    layer.clips = std::mem::take(&mut p.tracks[0].clips);
    layer.clips[0].start = Tick(960);
    p.tracks.push(layer);
    let (page, cx, events, fake) = page_with(p, cx);
    page.update(cx, |page, cx| page.request_bounce_track(main, cx));
    cx.run_until_parked();
    let asked = events
        .borrow()
        .iter()
        .any(|e| matches!(e, SongEvent::BounceRequest { track, .. } if *track == main));
    assert!(asked);
    page.update(cx, |page, cx| {
        page.start_bounce(main, &[], Vec::new(), 120.0, cx);
    });
    cx.run_until_parked();
    let requests = fake.requests.lock().unwrap().clone();
    assert_eq!(requests[0].from, Tick(960));
    assert_eq!(requests[0].render.project.tracks[1].clips.len(), 2);
    let after = current(&page, cx);
    assert_eq!(after.tracks.len(), 3);
    assert_eq!(after.tracks[2].parent, None);
    assert!(after.tracks[0].mute);
}
