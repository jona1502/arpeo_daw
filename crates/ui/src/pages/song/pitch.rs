//! Rückwärts und Tonhöhe auf der Song Seite (ADR 0088): die Edits, und was die app dafür im
//! Hintergrund rechnet. Die Regeln stehen in [`crate::song::pitch`].

use crate::i18n::{SongKey, SongMsg};
use std::collections::{HashMap, HashSet};

use rustdaw_model::{AssetId, ClipContent};

use super::*;
use crate::history::Edit;
use crate::song::pitch::{FileLength, Variant, reverse_edit, transpose_edit};
use crate::timeline::group::GroupClipEdit;

/// Die Fassungen, die die Seite schon bestellt hat, je Quelle. `true`, solange gerechnet wird.
pub(super) type VariantJobs = HashMap<(PathBuf, AssetId, Variant), bool>;

impl SongPage {
    /// Menü "Rückwärts": schaltet die Audio Clips um, ein Undo Schritt.
    pub fn reverse_clips(&mut self, clips: &[ClipId], cx: &mut Context<Self>) {
        let edit = reverse_edit(&self.project, &self.assets.borrow(), clips);
        match edit {
            Some(edit) => self.apply_variant_edit(edit, cx),
            None => cx.emit(SongEvent::Status(SongKey::ReverseNoFile.t().to_owned())),
        }
    }

    /// Menü "Tonhöhe…": fragt die Shell nach dem Wert (`SongEvent::TransposeRequest`).
    pub(super) fn request_transpose(
        &mut self,
        clips: &[ClipId],
        cents: i32,
        cx: &mut Context<Self>,
    ) {
        cx.emit(SongEvent::TransposeRequest {
            clips: clips.to_vec(),
            cents,
        });
    }

    /// Setzt die Tonhöhe der Audio Clips, ein Undo Schritt.
    pub fn set_transpose(&mut self, clips: &[ClipId], cents: i32, cx: &mut Context<Self>) {
        if let Some(edit) = transpose_edit(&self.project, clips, cents) {
            self.apply_variant_edit(edit, cx);
        }
    }

    fn apply_variant_edit(&mut self, edit: GroupClipEdit, cx: &mut Context<Self>) {
        edit.apply_project(&mut self.project);
        cx.emit(SongEvent::ClipGroupEdit(Box::new(edit)));
        self.project_edited(cx);
    }

    /// Bestellt im Hintergrund jede Fassung, die ein Clip braucht und die noch nicht bestellt
    /// ist, meldet das in der Statusleiste und markiert die Clips. Die app rechnet jede nur
    /// einmal, auch wenn der Plan sie gleichzeitig verlangt.
    pub(super) fn start_variant_jobs(&mut self, cx: &mut Context<Self>) {
        let wanted: Vec<(PathBuf, AssetId, Variant)> = {
            let assets = self.assets.borrow();
            let clips = self.project.tracks.iter().flat_map(|t| &t.clips);
            clips
                .filter_map(|clip| {
                    let ClipContent::Audio { asset, .. } = clip.content else {
                        return None;
                    };
                    let info = assets.get(asset)?;
                    let map = &self.project.tempo_map;
                    let file = FileLength::new(info.nominal_ticks, info.duration_seconds, map);
                    let variant = Variant::for_clip(clip, file, map)?;
                    Some((info.path.clone(), asset, variant))
                })
                .collect()
        };
        for key in wanted {
            if self.variant_jobs.contains_key(&key) {
                continue;
            }
            // Gewarpte Fassungen nacheinander: ein Zug am Tempo bestellt sonst je Schritt eine,
            // und die meisten sind überholt, bevor sie dran sind.
            let warped = key.2.warp.is_some();
            if warped
                && self
                    .variant_jobs
                    .iter()
                    .any(|((_, _, v), running)| *running && v.warp.is_some())
            {
                continue;
            }
            self.variant_jobs.insert(key.clone(), true);
            let name = crate::song::import::name_from_path(&key.0);
            cx.emit(SongEvent::Status(
                SongMsg::Computing {
                    name: &name.to_string(),
                }
                .text(),
            ));
            let stretcher = self.stretcher.clone();
            let (source, variant) = (key.0.clone(), key.2.clone());
            let work = async move { stretcher.variant(&source, variant) };
            self.background_job(
                work,
                move |page, result, cx| {
                    if let Some(running) = page.variant_jobs.get_mut(&key) {
                        *running = false;
                    }
                    cx.emit(SongEvent::Status(match result {
                        Ok(_) => SongMsg::Computed {
                            name: &name.to_string(),
                        }
                        .text(),
                        Err(e) => SongMsg::ComputeFailed { e: &e.to_string() }.text(),
                    }));
                    // Die nächste gewarpte Fassung, nach dem Stand von jetzt.
                    if warped {
                        page.start_variant_jobs(cx);
                    } else {
                        page.show_rendering(cx);
                    }
                },
                cx,
            );
        }
        self.show_rendering(cx);
    }

    /// Vergisst alle Aufträge (anderes Projekt).
    pub(super) fn drop_variant_jobs(&mut self) {
        self.variant_jobs.clear();
    }

    /// Gibt der Zeitleiste, was noch gerechnet wird.
    fn show_rendering(&mut self, cx: &mut Context<Self>) {
        let rendering: HashSet<(AssetId, Variant)> = self
            .variant_jobs
            .iter()
            .filter(|(_, running)| **running)
            .map(|((_, asset, variant), _)| (*asset, variant.clone()))
            .collect();
        self.timeline.update(cx, |timeline, cx| {
            timeline.set_rendering(Arc::new(rendering), cx)
        });
    }
}

#[cfg(test)]
mod tests;
