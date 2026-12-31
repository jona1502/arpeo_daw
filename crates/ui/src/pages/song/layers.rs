//! Unterspuren bei der Aufnahme auf der Song Seite (ADR 0096). Die Regeln stehen ohne gpui in
//! [`crate::song::record_layers`].

use std::collections::BTreeSet;

use gpui::Context;
use rustdaw_model::TrackId;

use super::{SongEvent, SongPage};
use crate::history::Edit;
use crate::song::record_layers::{self, LayerTake, Spot, TakeEdit};

/// Eine Aufnahme, deren Datei noch nicht auf der Zeitleiste liegt.
#[derive(Debug)]
pub(crate) struct OpenTake {
    key: u64,
    /// Was vor dem Start geschah.
    pub(super) take: LayerTake,
    /// Mit eingeschalteter Einstellung `record_layers`.
    pub(super) layers: bool,
    /// Der Schritt, der das Anlegen beschreibt, wenn vorher etwas geschah.
    pub(super) step: Option<u64>,
    /// Frühere Aufnahmen ohne Material, an deren Lagen diese noch hängt: sie werden nach ihr
    /// zurückgenommen.
    waiting: Vec<(LayerTake, u64)>,
}

/// Die ausstehenden Aufnahmen eines Projekts.
#[derive(Debug, Default)]
pub(crate) struct OpenTakes {
    takes: Vec<OpenTake>,
    last: u64,
}

impl OpenTakes {
    /// Vergisst alle, für ein anderes Projekt.
    pub(super) fn clear(&mut self) {
        self.takes.clear();
    }

    /// Die Spuren, an denen eine der Aufnahmen hängt.
    fn involved(&self) -> BTreeSet<TrackId> {
        self.takes.iter().flat_map(|t| t.take.involved()).collect()
    }
}

impl SongPage {
    /// Legt vor dem Start einer Aufnahme die Unterspuren an und lässt die Scharfschaltung
    /// wandern, die Zeilen erscheinen sofort. Den Schritt dazu zeichnet die Shell auf.
    pub(crate) fn prepare_layer_take(
        &mut self,
        selected: Option<TrackId>,
        spot: &Spot,
        cx: &mut Context<Self>,
    ) -> LayerTake {
        let take = LayerTake::prepare(&mut self.project, selected, spot);
        if !take.is_empty() {
            self.project_edited(cx);
        }
        take
    }

    /// Zeigt die Unterspuren unter `tracks`: ihre Familien klappen auf, die erste rückt ins
    /// Bild.
    pub(crate) fn show_layers(&mut self, tracks: &[TrackId], cx: &mut Context<Self>) {
        let layers: Vec<(TrackId, TrackId)> = tracks
            .iter()
            .filter_map(|&id| Some((id, self.project.track(id)?.parent?)))
            .collect();
        for &(_, main) in &layers {
            self.unfold_layers(main, cx);
        }
        if let Some(&(first, _)) = layers.first() {
            self.reveal_track(first, cx);
        }
    }

    /// Merkt sich eine beginnende Aufnahme, bis ihre Datei da ist, und gibt ihre Kennung.
    pub(crate) fn open_take(&mut self, take: LayerTake, layers: bool, step: Option<u64>) -> u64 {
        self.open_takes.last += 1;
        let key = self.open_takes.last;
        self.open_takes.takes.push(OpenTake {
            key,
            take,
            layers,
            step,
            waiting: Vec::new(),
        });
        key
    }

    /// Nimmt die Aufnahme aus der Liste, um sie abzuschließen. `None` nach einem anderen Projekt.
    pub(super) fn take_open(&mut self, key: u64) -> Option<OpenTake> {
        let at = self.open_takes.takes.iter().position(|t| t.key == key)?;
        Some(self.open_takes.takes.remove(at))
    }

    /// Die Spuren anderer ausstehender Aufnahmen.
    pub(super) fn open_lanes(&self) -> BTreeSet<TrackId> {
        self.open_takes.involved()
    }

    /// Zu dieser Aufnahme kommt kein Clip: nimmt zurück, was vor ihrem Start geschah.
    pub(crate) fn drop_take(&mut self, key: u64, cx: &mut Context<Self>) {
        if let Some(open) = self.take_open(key) {
            self.abort_open(open, cx);
        }
    }

    /// Wie [`SongPage::drop_take`] für eine schon aus der Liste genommene Aufnahme.
    pub(super) fn abort_open(&mut self, mut open: OpenTake, cx: &mut Context<Self>) {
        if let Some(step) = open.step {
            open.waiting.push((open.take, step));
        }
        self.abort_takes(open.waiting, cx);
    }

    /// Nimmt Aufnahmen ohne Material zurück, die jüngste zuerst. Hängt eine andere ausstehende
    /// Aufnahme an einer ihrer Spuren, warten sie auf diese.
    fn abort_takes(&mut self, mut takes: Vec<(LayerTake, u64)>, cx: &mut Context<Self>) {
        if takes.is_empty() {
            return;
        }
        takes.sort_by_key(|(_, step)| *step);
        let involved: BTreeSet<TrackId> = takes.iter().flat_map(|(t, _)| t.involved()).collect();
        let holder = self
            .open_takes
            .takes
            .iter_mut()
            .find(|open| !open.take.involved().is_disjoint(&involved));
        if let Some(holder) = holder {
            holder.waiting.extend(takes);
            return;
        }
        for (take, step) in takes.into_iter().rev() {
            match take.abort(&mut self.project) {
                Some(edit) => cx.emit(SongEvent::LayerTake(Box::new(edit), Some(step))),
                None => cx.emit(SongEvent::LayerTakeCancelled(step)),
            }
            cx.emit(SongEvent::LayersDropped(take.moves().to_vec()));
        }
        self.project_edited(cx);
    }

    /// Nachdem eine Aufnahme auf den Spuren `recorded` liegt: was auf sie gewartet hat. Ging sie
    /// auf die Lage einer früheren, bleibt deren Anlegen, wie es ist: die Lage wird gebraucht.
    pub(super) fn abort_waiting(
        &mut self,
        open: Option<OpenTake>,
        recorded: &BTreeSet<TrackId>,
        cx: &mut Context<Self>,
    ) {
        if let Some(mut open) = open {
            open.waiting.retain(|(take, _)| !take.records_on(recorded));
            self.abort_takes(open.waiting, cx);
        }
    }

    /// Wendet die fertige Aufnahme an und meldet sie. Gehört zu ihr ein offener Schritt, ergänzt
    /// sie ihn. Mussten Unterspuren wieder angelegt werden (`restored`), ist sie ein eigener
    /// Schritt: was sie entfernt hat, liegt darüber. Gibt ausgewichene Clips als alte und neue
    /// Spur zurück.
    pub(super) fn land_edit(
        &mut self,
        mut edit: TakeEdit,
        open: Option<&OpenTake>,
        restored: &[TrackId],
        cx: &mut Context<Self>,
    ) -> Vec<(TrackId, TrackId)> {
        let mut dodged = Vec::new();
        let mut step = None;
        match open {
            Some(open) if open.layers && !open.take.is_empty() => {
                let keep = self.open_lanes();
                let done = open.take.finish(&mut self.project, edit, &keep);
                if !done.dropped.is_empty() {
                    cx.emit(SongEvent::LayersDropped(done.dropped));
                }
                dodged = done.dodged;
                let mut made = done.step;
                let number = if restored.is_empty() {
                    open.step
                } else {
                    // Nur, was jetzt dazukommt, gehört in den eigenen Schritt.
                    made.layers.retain(|layer| restored.contains(&layer.id));
                    made.layers
                        .iter_mut()
                        .for_each(|layer| layer.rec_arm = false);
                    made.arms.clear();
                    None
                };
                let Some(take) = made.take.clone() else {
                    return dodged;
                };
                edit = take;
                step = Some((made, number));
            }
            Some(open) if open.layers => {
                if let TakeEdit::Clips(clips) = &mut edit {
                    dodged = record_layers::dodge(&mut self.project, clips);
                }
            }
            _ => {}
        }
        // Die neuen Takes liegen aufgeklappt unter ihrer Spur.
        if let TakeEdit::Takes(takes) = &edit {
            for change in &takes.changes {
                self.lanes_shown.show_takes(change.track);
            }
        }
        // Die Unterspuren sind schon da, und die Scharfschaltung bleibt, wie sie jetzt ist.
        match &edit {
            TakeEdit::Clips(edit) => edit.apply_project(&mut self.project),
            TakeEdit::Takes(edit) => edit.apply_project(&mut self.project),
        }
        match (step, edit) {
            (Some((step, number)), _) => cx.emit(SongEvent::LayerTake(Box::new(step), number)),
            (None, TakeEdit::Clips(edit)) => cx.emit(SongEvent::ImportAudio(Box::new(edit))),
            (None, TakeEdit::Takes(edit)) => cx.emit(SongEvent::CompEdit(edit)),
        }
        dodged
    }
}
