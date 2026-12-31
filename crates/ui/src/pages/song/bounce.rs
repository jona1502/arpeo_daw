//! Rendern auf der Song Seite (ADR 0085): "Clips verbinden" im Hintergrund, mit Fortschritt und
//! Abbrechen. Die Rechnung steht in [`crate::song::bounce`].
//!
//! Es läuft höchstens ein Render. Ändert sich, was er ersetzt, wird seine Datei verworfen, nie
//! etwas überschrieben.

use std::time::Duration;

use super::*;
use crate::design::{CHIP_RADIUS, FONT_LABEL};
use crate::song::bounce::{JoinPlan, RenderJoin, plan_join, render_project};
use crate::song::freeze::{BounceRequest, FreezeProgress, FreezeRequest, FrozenFile};
use crate::song::import::{AssetInfo, AudioInfo, name_from_path, probe_files};
use crate::timeline::edit::placement_of;
use crate::timeline::group::GroupClipEdit;

/// Wie oft der Hintergrund Task den Fortschritt neu zeichnet.
const PROGRESS_POLL: Duration = Duration::from_millis(250);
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
            Err(e) => cx.emit(SongEvent::Status(format!("Verbinden nicht möglich: {e}"))),
            Ok(JoinPlan::Merge(edit)) => {
                self.apply_join(edit, cx);
                cx.emit(SongEvent::Status("Clips verbunden".to_owned()));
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
            cx.emit(SongEvent::Status(
                "Verbinden nicht möglich: Ein Clip hat keine Datei".to_owned(),
            ));
            return;
        }
        let request = self.bounce_request(
            &project,
            render.track,
            "verbunden",
            (render.from, false),
            Vec::new(),
        );
        let tempo = self.project.tempo_map.clone();
        self.run_bounce(
            "Clips werden verbunden",
            request,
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
                    return Err("Während des Renderns geändert, Ergebnis verworfen".to_owned());
                }
                let length = Tick(render.until.0.saturating_sub(render.from.0));
                let asset = page.register_rendered(file, info, length);
                let render = RenderJoin {
                    clips: now,
                    ..render
                };
                page.apply_join(render.rendered(asset), cx);
                Ok("Clips verbunden".to_owned())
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
            cx.emit(SongEvent::Status("Es wird schon gerendert".to_owned()));
            return;
        }
        let progress = FreezeProgress::new();
        self.stretch_serial += 1;
        let serial = self.stretch_serial;
        self.bounce = Some(BounceJob {
            progress: progress.clone(),
            title,
            serial,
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
                        "Rendern abgebrochen".to_owned()
                    }
                    Err(e) => format!("Rendern fehlgeschlagen: {e}"),
                    Ok((file, None)) => {
                        discard(file.path, cx);
                        "Rendern fehlgeschlagen: Datei nicht lesbar".to_owned()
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
                    .child("Abbrechen")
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
