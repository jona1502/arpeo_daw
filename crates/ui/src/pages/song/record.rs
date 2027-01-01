//! Fertige Aufnahmen auf der Song Seite (ADR 0027): die Dateien werden zu Clips oder Takes auf
//! ihren Spuren, eine einseitige Stereo Aufnahme auf Wunsch zu Mono.

use crate::i18n::{SongKey, SongMsg};
use std::path::PathBuf;

use gpui::Context;
use rustdaw_model::{Tick, TrackId};

use super::{SongEvent, SongPage};
use crate::history::Edit;
use crate::link::{Heard, TrackFile};
use crate::song::as_mono::{AsMonoEdit, MonoSwap};
use crate::song::import::{
    AssetInfo, AudioInfo, Probed, RecordedFile, plan_recordings, probe_files,
};
use crate::song::loop_takes::LoopTiming;
use crate::song::page_logic::{recording_lost_status, recording_status};
use crate::song::record_layers::TakeEdit;
use crate::song::record_place::{TakeTiming, place};
use crate::song::record_status::{Landed, OneSided, landed_status, one_sided, uses};

/// Eine einseitige Aufnahme und ihre neue Mono Datei.
type MonoMade = (OneSided, Result<(PathBuf, AudioInfo), String>);

/// Welche Dateien eine Aufnahme brachte.
#[derive(Clone, Debug, PartialEq)]
pub enum TakeFiles {
    /// Eine für alle scharfen Audio Spuren.
    Armed(PathBuf),
    /// Je Spur ihre eigene.
    Tracks(Vec<TrackFile>),
}

/// Eine beendete Aufnahme und wo sie hingehört.
#[derive(Clone, Debug, PartialEq)]
pub struct TakeJob {
    /// Die Dateien.
    pub files: TakeFiles,
    /// Wie sie zeitlich zur Wiedergabe lagen.
    pub timing: TakeTiming,
    /// Punch Bereich beim Start der Aufnahme.
    pub punch: Option<(Tick, Tick)>,
    /// Schleifenbereich beim Start der Aufnahme.
    pub looped: Option<(Tick, Tick)>,
    /// Kennung aus `SongPage::open_take`, sie nennt die Ziele und was vor dem Start geschah
    /// (ADR 0096). `None` ohne Anmeldung.
    pub take: Option<u64>,
    /// Hinweis zu den Dateien (verlorene Samples, Fehler des Eingangs).
    pub note: Option<String>,
}

impl SongPage {
    /// Legt eine fertige Aufnahme (ADR 0027) als Clips auf ihre Spuren, ab ihrem Start. Wie bei
    /// einer Ablage ist das ein Undo Schritt, aber ohne Tempo Frage.
    pub fn import_recording(&mut self, job: TakeJob, cx: &mut Context<Self>) {
        let probe = self.probe.clone();
        let paths: Vec<PathBuf> = match &job.files {
            TakeFiles::Armed(path) => vec![path.clone()],
            TakeFiles::Tracks(files) => files.iter().map(|f| f.path.clone()).collect(),
        };
        self.recording_job(
            paths.clone(),
            async move { probe_files(probe.as_ref(), &paths) },
            move |page, probed, cx| page.finish_recording(probed, job, cx),
            cx,
        );
    }

    /// Zweiter Teil von [`SongPage::import_recording`] im UI Thread.
    pub(super) fn finish_recording(
        &mut self,
        probed: Vec<Probed>,
        job: TakeJob,
        cx: &mut Context<Self>,
    ) {
        let open = job.take.and_then(|key| self.take_open(key));
        // Was die Aufnahme angelegt hat, gehört auch dann zu ihr, wenn es inzwischen
        // zurückgenommen oder gelöscht ist: sonst ginge sie verloren. Ob das so ist, zeigt erst
        // der Stand jetzt, nach dem Lesen der Datei.
        let restored = match &open {
            Some(open) if open.layers => open.take.restore(&mut self.project),
            _ => Vec::new(),
        };
        let paths: Vec<PathBuf> = probed.iter().map(|p| p.path.clone()).collect();
        let (files, heard): (Vec<RecordedFile>, Vec<Heard>) = match &job.files {
            TakeFiles::Armed(_) => probed
                .into_iter()
                .map(|p| {
                    let mut file = RecordedFile::for_armed(&self.project, p);
                    // Die Spuren vom Start, auch wenn seither anders scharf geschaltet ist.
                    if let Some(open) = open.as_ref().filter(|open| open.layers) {
                        file.tracks = open.take.targets(&self.project);
                    }
                    (file, Heard::Signal)
                })
                .unzip(),
            TakeFiles::Tracks(tracks) => probed
                .into_iter()
                .zip(tracks)
                .map(|(probed, file)| {
                    let recorded = RecordedFile {
                        probed,
                        tracks: vec![file.track],
                        name: Some(file.name.clone()),
                    };
                    (recorded, file.heard)
                })
                .unzip(),
        };
        let landed: Vec<(Landed, PathBuf)> = files
            .iter()
            .zip(heard)
            .filter(|(f, _)| f.probed.result.is_ok())
            .flat_map(|(f, heard)| {
                f.tracks.iter().map(move |&track| {
                    let name = f.clip_name();
                    (Landed { track, name, heard }, f.probed.path.clone())
                })
            })
            .filter(|(l, _)| self.project.track(l.track).is_some())
            .collect();
        let (edit, extra) = match self.take_recording(files, &job) {
            Ok(made) => made,
            Err(why) => {
                if let Some(open) = open {
                    self.abort_open(open, cx);
                }
                self.clear_live_take(cx);
                cx.emit(SongEvent::RecordingPlaced);
                let lost = recording_lost_status(&why, &paths);
                cx.emit(SongEvent::LostTake { why, paths });
                let text = [Some(lost), job.note].into_iter().flatten();
                let text = text.collect::<Vec<_>>().join(". ");
                cx.emit(SongEvent::Status(text));
                self.project_edited(cx);
                return;
            }
        };
        // Dateien, aus denen nichts wird: unlesbar, oder ihre Spur gibt es nicht mehr.
        let lost = self.unplaced(&paths, &edit);
        let recorded = edit.tracks();
        let dodged = self.land_edit(edit, open.as_ref(), &restored, cx);
        let mut landed = landed;
        for &(from, to) in &dodged {
            for (l, _) in landed.iter_mut().filter(|(l, _)| l.track == from) {
                l.track = to;
            }
        }
        // Der echte Clip steht jetzt am selben Platz: die wachsende Anzeige geht.
        self.clear_live_take(cx);
        cx.emit(SongEvent::RecordingPlaced);
        // Erst danach: ein entfernter Schritt zählte sonst für die MIDI Aufnahme wie ein neuer.
        self.abort_waiting(open, &recorded, cx);
        let mut sided = {
            let assets = self.assets.borrow();
            let list: Vec<Landed> = landed.iter().map(|(l, _)| l.clone()).collect();
            one_sided(&self.project, &list, |l| {
                let (_, path) = landed.iter().find(|(x, _)| x == l)?;
                assets.id_of(path)
            })
        };
        // Wich die Aufnahme aus, soll "Als Mono" auch die scharfe Spur umstellen.
        for one in &mut sided {
            one.armed = dodged
                .iter()
                .find(|&&(_, to)| to == one.track)
                .map(|&(from, _)| from);
        }
        let list: Vec<Landed> = landed.into_iter().map(|(l, _)| l).collect();
        let mut text = landed_status(&list, extra.as_deref(), job.note.as_deref());
        if !lost.is_empty() {
            let why = SongKey::NoClipFileKept.t();
            text = format!("{text}. {}", recording_lost_status(why, &lost));
            cx.emit(SongEvent::LostTake {
                why: why.to_owned(),
                paths: lost,
            });
        }
        cx.emit(SongEvent::Status(text));
        if !sided.is_empty() {
            cx.emit(SongEvent::OneSided(sided));
        }
        self.project_edited(cx);
        // Ausgewichene Aufnahmen liegen auf einer Unterspur, sie soll zu sehen sein.
        let moved: Vec<TrackId> = dodged.iter().map(|&(_, to)| to).collect();
        self.show_layers(&moved, cx);
    }

    /// Die Dateien, aus denen `edit` keinen Clip und keinen Take macht.
    fn unplaced(&self, paths: &[PathBuf], edit: &TakeEdit) -> Vec<PathBuf> {
        let assets = self.assets.borrow();
        let used = edit.assets();
        let placed: Vec<&PathBuf> = used
            .iter()
            .filter_map(|&id| assets.get(id).map(|a| &a.path))
            .collect();
        paths
            .iter()
            .filter(|path| !placed.contains(path))
            .cloned()
            .collect()
    }

    /// Macht aus den Dateien Takes (Loop Aufnahme, ADR 0038) oder Clips. `Ok` mit dem noch nicht
    /// angewendeten Edit und dem, was die Meldung noch sagen soll, `Err` mit dem Grund, wenn
    /// nichts entsteht.
    fn take_recording(
        &mut self,
        files: Vec<RecordedFile>,
        job: &TakeJob,
    ) -> Result<(TakeEdit, Option<String>), String> {
        let timing = job.timing;
        if let Some(range) = job.looped {
            let looped = LoopTiming {
                range,
                start: timing.start,
                lead_seconds: timing.lead_micros as f64 / 1e6,
                wait_seconds: timing.wait_micros as f64 / 1e6,
            };
            if let Some((edit, text)) = self.plan_loop_take(&files, looped, job.punch) {
                return Ok((edit, Some(text)));
            }
        }
        // Latenzausgleich: der Clip beginnt um Ein plus Ausgabe Latenz früher.
        let at = place(&self.project, timing);
        let mut assets = self.assets.borrow_mut();
        let plan = plan_recordings(&mut self.project, &mut assets, files, at, job.punch);
        drop(assets);
        let edit = plan
            .edit
            .ok_or_else(|| recording_status(job.punch.is_some()))?;
        Ok((TakeEdit::Clips(edit), None))
    }

    /// "Als Mono" für einseitige Stereo Aufnahmen: schreibt die belegte Seite als eigene Datei
    /// und tauscht sie ein, ein Undo Schritt. Die Stereo Datei bleibt.
    pub fn record_as_mono(&mut self, found: Vec<OneSided>, cx: &mut Context<Self>) {
        let assets = self.assets.borrow();
        let jobs: Vec<(OneSided, PathBuf)> = found
            .into_iter()
            .filter(|f| uses(&self.project, f.track, f.asset))
            .filter_map(|f| {
                let path = assets.get(f.asset)?.path.clone();
                Some((f, path))
            })
            .collect();
        drop(assets);
        if jobs.is_empty() {
            cx.emit(SongEvent::Status(SongKey::RecordingGone.t().into()));
            return;
        }
        let probe = self.probe.clone();
        self.background_job(
            async move {
                jobs.into_iter()
                    .map(|(found, path)| {
                        let made = probe.mono_copy(&path, found.side).and_then(|mono| {
                            let info = probe.probe(&mono).map_err(|e| format!("{e:?}"))?;
                            Ok((mono, info))
                        });
                        (found, made)
                    })
                    .collect::<Vec<_>>()
            },
            |page, made, cx| page.finish_as_mono(made, cx),
            cx,
        );
    }

    /// Zweiter Teil von [`SongPage::record_as_mono`] im UI Thread.
    fn finish_as_mono(&mut self, made: Vec<MonoMade>, cx: &mut Context<Self>) {
        let mut swaps = Vec::new();
        let mut failed = None;
        for (found, result) in made {
            let (path, info) = match result {
                Ok(made) => made,
                Err(why) => {
                    failed = Some(
                        SongMsg::NotAsMono {
                            a0: &found.name.to_string(),
                            why: &why.to_string(),
                        }
                        .text(),
                    );
                    continue;
                }
            };
            // Inzwischen kann ein Undo die Aufnahme genommen haben.
            let Some(track) = self.project.track(found.track) else {
                continue;
            };
            let from = track.input;
            let mut assets = self.assets.borrow_mut();
            let nominal = assets.get(found.asset).map(|a| a.nominal_ticks);
            let (Some(nominal_ticks), true) =
                (nominal, uses(&self.project, found.track, found.asset))
            else {
                continue;
            };
            let mono = assets.register(AssetInfo {
                path,
                duration_seconds: info.duration_seconds,
                nominal_ticks,
                peaks: info.peaks,
                detail: info.detail,
            });
            let also = found
                .armed
                .filter(|&id| id != found.track)
                .and_then(|id| Some((id, self.project.track(id)?.input)));
            swaps.push(MonoSwap {
                also,
                track: found.track,
                name: found.name,
                stereo: found.asset,
                mono,
                from,
                to: Some(found.input),
            });
        }
        let text = match (failed, swaps.as_slice()) {
            (Some(why), _) => why,
            (None, []) => SongKey::RecordingGone.t().to_owned(),
            (None, [one]) => SongMsg::NowCentredMono {
                a0: &one.name.to_string(),
                a1: &(one.to.map_or_else(String::new, |i| i.label())).to_string(),
            }
            .text(),
            (None, many) => SongMsg::RecordingsCentred {
                a0: &many.len().to_string(),
            }
            .text(),
        };
        if !swaps.is_empty() {
            let edit = AsMonoEdit { swaps };
            edit.apply_project(&mut self.project);
            cx.emit(SongEvent::AsMono(Box::new(edit)));
        }
        cx.emit(SongEvent::Status(text));
        self.project_edited(cx);
    }

    /// Öffnet die Wahl des Eingangs der Spur bei `at`, die Liste zeigt die Shell.
    pub(crate) fn choose_input(
        &mut self,
        track: TrackId,
        at: gpui::Point<gpui::Pixels>,
        cx: &mut Context<Self>,
    ) {
        cx.emit(SongEvent::InputMenu { track, at });
    }
}
