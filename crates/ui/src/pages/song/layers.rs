//! Unterspuren bei der Aufnahme auf der Song Seite (ADR 0096). Die Regeln stehen ohne gpui in
//! [`crate::song::record_layers`].

use gpui::Context;
use rustdaw_model::TrackId;

use super::{SongEvent, SongPage};
use crate::history::Edit;
use crate::song::record_layers::{self, LayerTake, Spot, TakeEdit};

/// Was zu einer Aufnahme gehört, deren Datei da ist.
#[derive(Clone, Debug, PartialEq)]
pub struct Landing {
    /// Was vor dem Start geschah.
    pub take: LayerTake,
    /// Der offene Schritt dazu, wenn es einen gibt und er noch gilt.
    pub step: Option<u64>,
    /// Der Schritt ist inzwischen zurückgenommen.
    pub undone: bool,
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

    /// Es wurde nichts aufgenommen: nimmt zurück, was [`SongPage::prepare_layer_take`] tat. `step`
    /// ist der offene Schritt dazu.
    pub(crate) fn abort_layer_take(&mut self, take: &LayerTake, step: u64, cx: &mut Context<Self>) {
        match take.abort(&mut self.project) {
            Some(edit) => cx.emit(SongEvent::LayerTake(Box::new(edit), step)),
            None => cx.emit(SongEvent::LayerTakeCancelled(step)),
        }
        cx.emit(SongEvent::LayersDropped(take.moves().to_vec()));
        self.project_edited(cx);
    }

    /// Wendet die fertige Aufnahme an und meldet sie. Gehört zu ihr ein offener Schritt, ergänzt
    /// sie ihn, sonst ist sie ein eigener. Gibt ausgewichene Clips als alte und neue Spur zurück.
    pub(super) fn land_edit(
        &mut self,
        mut edit: TakeEdit,
        layers: Option<&Landing>,
        cx: &mut Context<Self>,
    ) -> Vec<(TrackId, TrackId)> {
        let mut dodged = Vec::new();
        let mut open = None;
        match layers {
            Some(Landing {
                take,
                step: Some(number),
                ..
            }) if !take.is_empty() => {
                let done = take.finish(&mut self.project, edit);
                if !done.dropped.is_empty() {
                    cx.emit(SongEvent::LayersDropped(done.dropped));
                }
                dodged = done.dodged;
                let Some(made) = done.step.take.clone() else {
                    return dodged;
                };
                edit = made;
                open = Some((done.step, *number));
            }
            Some(_) => {
                if let TakeEdit::Clips(clips) = &mut edit {
                    dodged = record_layers::dodge(&mut self.project, clips);
                }
            }
            None => {}
        }
        // Die neuen Takes liegen aufgeklappt unter ihrer Spur.
        if let TakeEdit::Takes(takes) = &edit {
            for change in &takes.changes {
                self.lanes_shown.show_takes(change.track);
            }
        }
        if let Some((step, number)) = open {
            step.apply_project(&mut self.project);
            cx.emit(SongEvent::LayerTake(Box::new(step), number));
            return dodged;
        }
        match edit {
            TakeEdit::Clips(edit) => {
                edit.apply_project(&mut self.project);
                cx.emit(SongEvent::ImportAudio(Box::new(edit)));
            }
            TakeEdit::Takes(edit) => {
                edit.apply_project(&mut self.project);
                cx.emit(SongEvent::CompEdit(edit));
            }
        }
        dodged
    }
}
