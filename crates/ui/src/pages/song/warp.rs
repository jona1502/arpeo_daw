//! Warp Marker auf der Song Seite (ADR 0090): aus dem Wunsch der Zeitleiste wird mit den Angaben
//! zur Datei ein Edit, die Regeln stehen in [`crate::timeline::warpmarkers`].

use rustdaw_model::{ClipContent, ClipId};

use super::*;
use crate::song::pitch::FileLength;
use crate::timeline::edit::{ReplaceClipEdit, placement_of};
use crate::timeline::viewport::Snap;
use crate::timeline::warpmarkers::{
    WarpRequest, add_marker, delete_marker, quantize_markers, set_markers,
};
use crate::transients::{TransientKey, TransientSet};

impl SongPage {
    /// Die Zeitleiste will etwas an den Warp Markern ändern.
    pub(super) fn on_warp(&mut self, request: &WarpRequest, cx: &mut Context<Self>) {
        let clip = request.clip();
        if self.refuse_comp_clips(&[clip], cx) {
            return;
        }
        let Some((path, file, reversed)) = self.warp_file(clip) else {
            cx.emit(SongEvent::Status(
                "Warp Marker brauchen einen Clip mit Datei".to_owned(),
            ));
            return;
        };
        let project = &self.project;
        let edit = match request {
            WarpRequest::Add { tick, source, .. } => {
                add_marker(project, file, clip, *tick, *source)
            }
            WarpRequest::Move { markers, .. } => set_markers(project, file, clip, markers.clone()),
            WarpRequest::Delete { index, .. } => delete_marker(project, file, clip, *index),
            WarpRequest::Clear { .. } => set_markers(project, file, clip, Vec::new()),
            WarpRequest::Quantize { snap, .. } => {
                self.quantize_warp(clip, *snap, path, file, reversed, cx);
                return;
            }
        };
        self.apply_warp(edit, cx);
    }

    /// Datei, Länge und Laufrichtung eines Audio Clips.
    fn warp_file(&self, clip: ClipId) -> Option<(PathBuf, FileLength, bool)> {
        let ClipContent::Audio {
            asset, reversed, ..
        } = placement_of(&self.project, clip)?.clip.content
        else {
            return None;
        };
        let assets = self.assets.borrow();
        let info = assets.get(asset)?;
        let file = FileLength::new(
            info.nominal_ticks,
            info.duration_seconds,
            &self.project.tempo_map,
        );
        Some((info.path.clone(), file, reversed))
    }

    fn apply_warp(&mut self, edit: Option<ReplaceClipEdit>, cx: &mut Context<Self>) {
        if let Some(edit) = edit {
            self.on_timeline(&TimelineEvent::Edit(Box::new(edit)), cx);
        }
    }

    /// "Transienten auf Raster legen": mit den erkannten Einsätzen, fehlen sie noch, erst
    /// erkennen.
    fn quantize_warp(
        &mut self,
        clip: ClipId,
        snap: Snap,
        path: PathBuf,
        file: FileLength,
        reversed: bool,
        cx: &mut Context<Self>,
    ) {
        if snap == Snap::Off {
            cx.emit(SongEvent::Status(
                "Transienten auf Raster legen: erst ein Raster wählen".to_owned(),
            ));
            return;
        }
        let key = TransientKey::new(&path, self.transient_sensitivity);
        let cached = self.transient_cache.borrow().get(&key);
        if let Some(set) = cached {
            self.apply_quantized(clip, snap, &set, file, reversed, cx);
            return;
        }
        cx.emit(SongEvent::Status("Transienten werden erkannt…".to_owned()));
        let detector = self.transient_detector.clone();
        let sensitivity = self.transient_sensitivity;
        let work = async move { detector.detect(&path, sensitivity) };
        self.background_job(
            work,
            move |page, result, cx| match result {
                Ok(set) => page.apply_quantized(clip, snap, &set, file, reversed, cx),
                Err(e) => cx.emit(SongEvent::Status(format!("Transienten nicht erkannt: {e}"))),
            },
            cx,
        );
    }

    fn apply_quantized(
        &mut self,
        clip: ClipId,
        snap: Snap,
        set: &TransientSet,
        file: FileLength,
        reversed: bool,
        cx: &mut Context<Self>,
    ) {
        let rate = f64::from(set.sample_rate.max(1));
        let seconds: Vec<f64> = set
            .frames
            .iter()
            .map(|&f| {
                let at = f as f64 / rate;
                // Rückwärts liegen die Einsätze vom Ende der Datei her.
                if reversed { file.seconds - at } else { at }
            })
            .collect();
        let edit = quantize_markers(&self.project, file, clip, &seconds, snap);
        let text = if edit.is_some() {
            "Transienten auf das Raster gelegt"
        } else {
            "Kein Transient passt auf das Raster"
        };
        cx.emit(SongEvent::Status(text.to_owned()));
        self.apply_warp(edit, cx);
    }

    /// Ob die Zeitleiste irgendwo Warp Marker zeigt: dann braucht sie die Einsätze, um neue
    /// Marker darauf zu setzen.
    pub(super) fn set_warp_shown(&mut self, shown: bool, cx: &mut Context<Self>) {
        self.warp_shown = shown;
        self.start_transient_jobs(cx);
        self.refresh_transient_map(cx);
    }
}
