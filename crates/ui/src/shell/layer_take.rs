//! Unterspuren bei der Aufnahme in der Shell (ADR 0096): vor dem Start anlegen und als offenen
//! Schritt aufzeichnen, "I" mitnehmen und je Aufnahme merken, was geschah, bis ihre Datei da ist.

use super::*;
use crate::pages::song::Landing as LayerLanding;
use crate::song::layer_view::recording_status;
use crate::song::record_layers::{LayerTake, Spot};

/// Eine Aufnahme, deren Datei noch aussteht.
pub(super) struct Pending {
    /// Das Projekt, zu dem sie gehört.
    epoch: u64,
    /// Was vor dem Start geschah.
    take: LayerTake,
    /// Der offene Schritt dazu.
    step: Option<u64>,
}

impl Shell {
    /// Legt vor dem Start der Aufnahme vom Eingang die Unterspuren an (siehe
    /// [`LayerTake::prepare`]). `None` mit ausgeschalteter Einstellung. Mit scharfen MIDI Spuren
    /// (`midi`) wird die angeklickte Spur nicht zusätzlich scharf.
    pub(super) fn prepare_layers(
        &mut self,
        midi: bool,
        cx: &mut Context<Self>,
    ) -> Option<LayerTake> {
        if !self.prefs.record_layers() {
            return None;
        }
        let page = self.song_page.read(cx);
        let range = page.loop_range(cx);
        let spot = Spot {
            start: page.playhead_at(Instant::now(), cx),
            punch: self.chrome.punch.then_some(range).flatten(),
            looped: self.chrome.looping.then_some(range).flatten(),
        };
        let selected = page.selected_track().filter(|_| !midi);
        let take = self
            .song_page
            .update(cx, |page, cx| page.prepare_layer_take(selected, &spot, cx));
        for &(from, to) in take.moves() {
            self.monitor.follow(from, to);
        }
        Some(take)
    }

    /// Zeichnet auf, was vor dem Start geschah, und merkt es sich, bis die Datei da ist.
    pub(super) fn keep_layers(&mut self, take: Option<LayerTake>, cx: &mut Context<Self>) {
        let epoch = self.song_page.read(cx).epoch();
        if let Some(take) = take {
            self.show_layers(&take, cx);
            let step = (!take.is_empty()).then(|| self.state.record_open(take.step()));
            self.layer_takes.push_back(Pending { epoch, take, step });
        }
    }

    /// Nimmt die Aufnahme auf Unterspuren auf, liegen ihre Zeilen gleich sichtbar da und die
    /// Statuszeile nennt sie.
    fn show_layers(&mut self, take: &LayerTake, cx: &mut Context<Self>) {
        let project = self.song_page.read(cx).project();
        let targets = take.targets(project);
        let Some(text) = recording_status(project, &targets) else {
            return;
        };
        self.song_page
            .update(cx, |page, cx| page.show_layers(&targets, cx));
        self.status = Some((text.into(), Instant::now()));
    }

    /// Die älteste Aufnahme, deren Datei noch ausstand. `None` auch nach einem anderen Projekt.
    pub(super) fn next_layers(&mut self, cx: &App) -> Option<LayerLanding> {
        let Pending { epoch, take, step } = self.layer_takes.pop_front()?;
        if epoch != self.song_page.read(cx).epoch() {
            return None;
        }
        let undone = step.is_some_and(|step| !self.state.history().can_amend(step));
        Some(LayerLanding { take, step, undone })
    }

    /// Es gibt keine Datei: nimmt zurück, was vor dem Start geschah.
    pub(super) fn drop_layers(&mut self, layers: Option<LayerLanding>, cx: &mut Context<Self>) {
        if let Some(LayerLanding {
            take,
            step: Some(step),
            ..
        }) = layers
        {
            self.song_page
                .update(cx, |page, cx| page.abort_layer_take(&take, step, cx));
        }
    }
}

#[cfg(test)]
#[path = "layer_take_tests.rs"]
mod tests;
