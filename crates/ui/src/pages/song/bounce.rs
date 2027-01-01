//! Rendern auf der Song Seite (ADR 0085): "Clips verbinden" und "In neue Spur rendern" im
//! Hintergrund, mit Fortschritt und Abbrechen. Die Rechnung steht in [`crate::song::bounce`].
//!
//! Es läuft höchstens ein Render. Ändert sich, was er ersetzt, wird seine Datei verworfen, nie
//! etwas überschrieben.

use crate::i18n::{SongKey, SongMsg};
use std::time::Duration;

use super::*;
use crate::design::{CHIP_RADIUS, FONT_LABEL};
use crate::song::bounce::{
    JoinPlan, RenderJoin, bounced_track, layer_state, mixer_lanes, plan_join, render_project,
    render_start,
};
use crate::song::freeze::{
    BounceRequest, FreezeProgress, FreezeRequest, FrozenFile, SlotValues, render_blocker,
};
use crate::song::import::{AssetInfo, AudioInfo, name_from_path, probe_files};
use crate::timeline::edit::placement_of;
use crate::timeline::group::GroupClipEdit;

/// Wie oft der Hintergrund Task den Fortschritt neu zeichnet.
const PROGRESS_POLL: Duration = Duration::from_millis(250);
/// Meldung, wenn sich währenddessen etwas geändert hat.
const CHANGED: SongKey = SongKey::RenderDiscarded;
/// Längster Teil des Spurnamens im Dateinamen.
const NAME_CHARS: usize = 40;

/// Ein laufender Render.
pub(super) struct BounceJob {
    /// Fortschritt und Abbruch.
    progress: FreezeProgress,
    /// Was läuft, für die Anzeige.
    title: &'static str,
    /// Unterscheidet ihn von späteren.
    serial: u64,
    /// Die Reglerwerte der Inserts, die in die Datei gehen.
    watch: Option<(TrackId, Vec<SlotValues>)>,
    /// Ein Regler wurde währenddessen bewegt.
    stale: bool,
}

/// Dateiname der gerenderten Datei: `<Spur>-<Art>-<eindeutig>.wav`.
fn file_name(track: &str, kind: &str, unique: u64) -> String {
    let stem: String = track
        .chars()
        .take(NAME_CHARS)
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("{stem}-{kind}-{unique:x}.wav")
}

impl SongPage {
    /// Ob gerade gerendert wird.
    pub fn bounce_running(&self) -> bool {
        self.bounce.is_some()
    }

    /// Bricht den laufenden Render ab. Nichts ändert sich, keine Datei bleibt.
    pub fn cancel_bounce(&mut self, cx: &mut Context<Self>) {
        if let Some(job) = &self.bounce {
            job.progress.cancel();
            cx.notify();
        }
    }

    /// Die Spur, deren Reglerwerte im laufenden Render stecken.
    pub(crate) fn bounce_watch(&self) -> Option<TrackId> {
        self.bounce
            .as_ref()?
            .watch
            .as_ref()
            .map(|(track, _)| *track)
    }

    /// Die Reglerwerte dieser Spur, wie sie jetzt stehen. Weichen sie ab, wird die Datei
    /// verworfen.
    pub(crate) fn note_bounce_params(&mut self, now: &[SlotValues]) {
        if let Some(job) = &mut self.bounce
            && let Some((_, used)) = &job.watch
            && used.as_slice() != now
        {
            job.stale = true;
        }
    }

    /// Die Spur, deren Clips gemeint sind.
    fn track_of(&self, clips: &[ClipId]) -> Option<TrackId> {
        let mut tracks = clips
            .iter()
            .filter_map(|id| placement_of(&self.project, *id))
            .map(|p| p.track);
        let first = tracks.next()?;
        tracks.all(|t| t == first).then_some(first)
    }

    /// Warum die Clips `clips` der Spur sich nicht rendern lassen.
    fn bounce_blocker(&self, track: TrackId, clips: &[ClipId]) -> Option<String> {
        if self.bounce.is_some() {
            return Some(SongKey::AlreadyRendering.t().to_owned());
        }
        if mixer_lanes(&self.project, clips).is_none() {
            return Some(SongKey::ClipsHaveAutomation.t().to_owned());
        }
        let project = render_project(&self.project, track, clips, false);
        let assets = self.assets.borrow();
        render_blocker(&project, track, |a| assets.get(a).is_some()).map(|why| {
            why.replace(SongKey::FreezeVerb.t(), SongKey::RenderVerb.t())
                .replace(SongKey::FreezableWord.t(), SongKey::RenderableWord.t())
        })
    }

    /// Menü "In neue Spur rendern" für Clips: prüft, ob es geht, und fragt die Shell nach den
    /// Reglerwerten der Inserts (`SongEvent::BounceRequest`).
    pub(super) fn request_bounce(&mut self, clips: &[ClipId], cx: &mut Context<Self>) {
        match self.track_of(clips) {
            None => cx.emit(SongEvent::Status(
                SongKey::RenderOneTrackOnly.t().to_owned(),
            )),
            Some(track) => self.ask_bounce(track, clips, cx),
        }
    }

    /// Fragt die Shell nach den Reglerwerten, wenn sich die Clips der Spur rendern lassen.
    fn ask_bounce(&mut self, track: TrackId, clips: &[ClipId], cx: &mut Context<Self>) {
        match self.bounce_blocker(track, clips) {
            None => cx.emit(SongEvent::BounceRequest {
                track,
                clips: clips.to_vec(),
            }),
            Some(why) => cx.emit(SongEvent::Status(
                SongMsg::RenderImpossible {
                    why: &why.to_string(),
                }
                .text(),
            )),
        }
    }

    /// Dasselbe für alle Clips der Spur (Menü des Spurkopfs).
    pub fn request_bounce_track(&mut self, track: TrackId, cx: &mut Context<Self>) {
        let clips: Vec<ClipId> = self
            .project
            .track(track)
            .map_or_else(Vec::new, |t| t.clips.iter().map(|c| c.id).collect());
        // Auch ohne eigene Clips zählen die der Unterspuren.
        self.ask_bounce(track, &clips, cx);
    }

    /// Rendert die Clips mit den Effekten der Spur. `params` sind die Reglerwerte der Inserts,
    /// `bpm` das Tempo der Transportleiste.
    pub fn start_bounce(
        &mut self,
        track: TrackId,
        clips: &[ClipId],
        params: Vec<SlotValues>,
        bpm: f32,
        cx: &mut Context<Self>,
    ) {
        if let Some(why) = self.bounce_blocker(track, clips) {
            cx.emit(SongEvent::Status(
                SongMsg::RenderImpossible {
                    why: &why.to_string(),
                }
                .text(),
            ));
            return;
        }
        self.tempo_bpm = bpm;
        let project = render_project(&self.project, track, clips, false);
        let Some(from) = render_start(&project, track) else {
            return;
        };
        // Alles, was in die Datei geht, ohne die Regler des Mixers.
        let Some(hash) = self.frozen.hash_of(&self.project, track) else {
            return;
        };
        let layers = layer_state(&self.project, track);
        let tempo = self.project.tempo_map.clone();
        let request = self.bounce_request(
            &project,
            track,
            SongKey::PastRendered.t(),
            (from, true),
            params.clone(),
        );
        let ids = clips.to_vec();
        self.run_bounce(
            SongKey::RenderingTrack.t(),
            request,
            Some((track, params)),
            move |page, file, info, cx| {
                if page.frozen.hash_of(&page.project, track) != Some(hash)
                    || layer_state(&page.project, track) != layers
                    || page.project.tempo_map != tempo
                {
                    return Err(CHANGED.t().to_owned());
                }
                let seconds = info.duration_seconds;
                let start = page.project.tempo_map.tick_to_seconds(from);
                let end = page.project.tempo_map.seconds_to_tick(start + seconds);
                let length = Tick(end.0.saturating_sub(from.0).max(1));
                let asset = page.register_rendered(file, info, length);
                let color = next_free_color(&page.project, &page.theme.track_palette);
                let lanes = mixer_lanes(&page.project, &ids).ok_or(CHANGED.t())?;
                let mut edit =
                    bounced_track(&mut page.project, track, color, asset, (from, length))
                        .ok_or(SongKey::TrackNotFound.t())?;
                if let Some(clip) = edit.track.clips.first_mut() {
                    clip.lanes = lanes;
                }
                edit.apply_project(&mut page.project);
                let name = edit.track.name.clone();
                page.track_sel = Some(edit.track.id);
                cx.emit(SongEvent::Bounced(Box::new(edit)));
                page.project_edited(cx);
                Ok(SongMsg::BounceDone {
                    name: &name.to_string(),
                }
                .text())
            },
            cx,
        );
    }

    /// Vergisst den laufenden Render ohne Meldung (anderes Projekt).
    pub(super) fn drop_bounce(&mut self) {
        if let Some(job) = self.bounce.take() {
            job.progress.cancel();
        }
    }

    /// "Clips verbinden": ohne Rendern, wenn das verlustfrei geht, sonst trocken gerendert.
    pub(super) fn join_clips(&mut self, clips: &[ClipId], cx: &mut Context<Self>) {
        if self.refuse_comp_clips(clips, cx) {
            return;
        }
        let plan = plan_join(&self.project, &self.assets.borrow(), clips);
        match plan {
            Err(e) => cx.emit(SongEvent::Status(
                SongMsg::JoinImpossible { e: &e.to_string() }.text(),
            )),
            Ok(JoinPlan::Merge(edit)) => {
                self.apply_join(edit, cx);
                cx.emit(SongEvent::Status(SongKey::ClipsJoined.t().to_owned()));
            }
            Ok(JoinPlan::Render(render)) => self.render_join(render, cx),
        }
    }

    /// Wendet das Verbinden an (ein Schritt) und wählt den neuen Clip.
    fn apply_join(&mut self, edit: GroupClipEdit, cx: &mut Context<Self>) {
        edit.apply_project(&mut self.project);
        let target = edit
            .edits
            .first()
            .and_then(|e| e.after.as_ref())
            .map(|a| (a.track, a.clip.id));
        cx.emit(SongEvent::ClipGroupEdit(Box::new(edit)));
        self.project_edited(cx);
        if let Some((track, clip)) = target {
            self.select_clip(track, clip, cx);
        }
    }

    fn render_join(&mut self, render: RenderJoin, cx: &mut Context<Self>) {
        let project = render_project(&self.project, render.track, &render.ids(), true);
        let missing = {
            let assets = self.assets.borrow();
            project.track(render.track).is_some_and(|t| {
                t.clips.iter().any(|c| {
                    matches!(c.content, rustdaw_model::ClipContent::Audio { asset, .. }
                        if assets.get(asset).is_none())
                })
            })
        };
        if missing {
            cx.emit(SongEvent::Status(SongKey::JoinNoFile.t().to_owned()));
            return;
        }
        let request = self.bounce_request(
            &project,
            render.track,
            SongKey::PastJoined.t(),
            (render.from, false),
            Vec::new(),
        );
        let tempo = self.project.tempo_map.clone();
        self.run_bounce(
            SongKey::JoiningClips.t(),
            request,
            None,
            move |page, file, info, cx| {
                // Die Clips müssen noch sein, was gerendert wurde.
                let now: Vec<_> = render
                    .clips
                    .iter()
                    .filter_map(|c| {
                        placement_of(&page.project, c.clip.id)
                            .filter(|p| p.track == c.track && p.clip == c.clip)
                    })
                    .collect();
                if now.len() != render.clips.len() || page.project.tempo_map != tempo {
                    return Err(CHANGED.t().to_owned());
                }
                let length = Tick(render.until.0.saturating_sub(render.from.0));
                let asset = page.register_rendered(file, info, length);
                let render = RenderJoin {
                    clips: now,
                    ..render
                };
                page.apply_join(render.rendered(asset), cx);
                Ok(SongKey::ClipsJoined.t().to_owned())
            },
            cx,
        );
    }

    /// Trägt die gerenderte Datei ein. `length`: so viele Ticks füllt sie ab ihrem Beginn.
    fn register_rendered(
        &mut self,
        file: FrozenFile,
        info: AudioInfo,
        length: Tick,
    ) -> rustdaw_model::AssetId {
        self.assets.borrow_mut().register(AssetInfo {
            path: file.path,
            duration_seconds: info.duration_seconds,
            nominal_ticks: length,
            peaks: info.peaks,
            detail: info.detail,
        })
    }

    /// Der Auftrag für `project` (nur die Clips, die hinein sollen).
    fn bounce_request(
        &mut self,
        project: &Project,
        track: TrackId,
        kind: &str,
        (from, tail): (Tick, bool),
        params: Vec<crate::song::freeze::SlotValues>,
    ) -> BounceRequest {
        let snapshot = build_snapshot(0, project, &self.assets.borrow(), self.tempo_bpm, None);
        self.stretch_serial += 1;
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos() as u64)
            .wrapping_add(self.stretch_serial);
        let name = project
            .track(track)
            .map_or_else(String::new, |t| name_from_path(t.name.as_ref()));
        BounceRequest {
            render: FreezeRequest {
                project: snapshot.project,
                assets: snapshot.assets,
                track,
                params,
                file_name: file_name(&name, kind, unique),
            },
            from,
            tail,
        }
    }

    /// Rendert im Hintergrund. `done` übernimmt die Datei oder liefert, warum nicht, dann wird
    /// sie verworfen.
    fn run_bounce(
        &mut self,
        title: &'static str,
        request: BounceRequest,
        watch: Option<(TrackId, Vec<SlotValues>)>,
        done: impl FnOnce(
            &mut Self,
            FrozenFile,
            AudioInfo,
            &mut Context<Self>,
        ) -> Result<String, String>
        + 'static,
        cx: &mut Context<Self>,
    ) {
        if self.bounce.is_some() {
            cx.emit(SongEvent::Status(SongKey::AlreadyRendering.t().to_owned()));
            return;
        }
        let progress = FreezeProgress::new();
        self.stretch_serial += 1;
        let serial = self.stretch_serial;
        self.bounce = Some(BounceJob {
            progress: progress.clone(),
            title,
            serial,
            watch,
            stale: false,
        });
        cx.emit(SongEvent::Status(format!("{title}…")));
        cx.notify();
        let freezer = self.freezer.clone();
        let cleanup = self.freezer.clone();
        let probe = self.probe.clone();
        let work = cx.background_spawn(async move {
            let file = freezer.bounce(&request, &progress)?;
            let probed = probe_files(probe.as_ref(), std::slice::from_ref(&file.path));
            let info = probed.into_iter().next().and_then(|p| p.result.ok());
            Ok::<_, String>((file, info))
        });
        // Zeichnet den Fortschritt neu, bis der Render fertig ist.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(PROGRESS_POLL).await;
                let alive = this.update(cx, |page, cx| {
                    cx.notify();
                    page.bounce.as_ref().is_some_and(|j| j.serial == serial)
                });
                if !alive.unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
        self.jobs += 1;
        cx.spawn(async move |this, cx| {
            let result = work.await;
            // Schlägt das fehl, ist die Seite weg.
            this.update(cx, |page, cx| {
                page.jobs = page.jobs.saturating_sub(1);
                let job = page.bounce.take_if(|j| j.serial == serial);
                let discard = |path: PathBuf, cx: &mut Context<Self>| {
                    let freezer = cleanup.clone();
                    cx.background_spawn(async move { freezer.discard(&path) })
                        .detach();
                };
                let Some(job) = job else {
                    // Ein anderes Projekt: die Datei braucht niemand.
                    if let Ok((file, _)) = result {
                        discard(file.path, cx);
                    }
                    return;
                };
                let text = match result {
                    _ if job.progress.cancelled() => {
                        if let Ok((file, _)) = result {
                            discard(file.path, cx);
                        }
                        SongKey::RenderCancelled.t().to_owned()
                    }
                    Err(e) => SongMsg::RenderFailed { e: &e.to_string() }.text(),
                    Ok((file, None)) => {
                        discard(file.path, cx);
                        SongKey::RenderUnreadable.t().to_owned()
                    }
                    Ok((file, _)) if job.stale => {
                        discard(file.path, cx);
                        CHANGED.t().to_owned()
                    }
                    Ok((file, Some(info))) => {
                        let path = file.path.clone();
                        done(page, file, info, cx).unwrap_or_else(|why| {
                            discard(path, cx);
                            why
                        })
                    }
                };
                cx.emit(SongEvent::Status(text));
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Fortschritt und "Abbrechen" unten in der Mitte, solange gerendert wird.
    pub(super) fn bounce_overlay(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let job = self.bounce.as_ref()?;
        let t = self.theme;
        let percent = (job.progress.get() * 100.0).round() as u32;
        let text = format!("{}… {percent} %", job.title);
        let panel = div()
            .debug_selector(|| "bounce-progress".into())
            .flex()
            .items_center()
            .gap_3()
            .px_3()
            .py_2()
            .occlude()
            .rounded(px(CHIP_RADIUS))
            .border_1()
            .border_color(Hsla::from(t.border_strong))
            .bg(Hsla::from(t.panel))
            .text_size(px(FONT_LABEL))
            .text_color(Hsla::from(t.text))
            .child(text)
            .child(
                div()
                    .id("bounce-cancel")
                    .debug_selector(|| "bounce-cancel".into())
                    .px_2()
                    .rounded(px(CHIP_RADIUS))
                    .bg(Hsla::from(t.control))
                    .cursor_pointer()
                    .child(SongKey::Cancel.t())
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|page, _, _, cx| {
                            cx.stop_propagation();
                            page.cancel_bounce(cx);
                        }),
                    ),
            );
        Some(
            div()
                .absolute()
                .bottom_4()
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(panel),
        )
    }
}

#[cfg(test)]
#[path = "bounce_tests.rs"]
mod tests;
