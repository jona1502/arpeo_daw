//! Unterspuren bei der Aufnahme in der Shell (ADR 0096): vor dem Start anlegen und als offenen
//! Schritt aufzeichnen, "I" mitnehmen und je Aufnahme merken, was geschah, bis ihre Datei da ist.

use super::*;
use crate::song::layer_view::recording_status;
use crate::song::record_layers::{LayerTake, Spot};

/// Punch und Schleifenbereich einer Aufnahme.
pub(super) type TakeRanges = (Option<(Tick, Tick)>, Option<(Tick, Tick)>);

/// Eine Aufnahme vom Eingang oder vom Master, deren Datei noch aussteht.
pub(super) struct Pending {
    /// Das Projekt, zu dem sie gehört.
    pub(super) epoch: u64,
    /// Kennung aus [`SongPage::open_take`], `None` beim Master.
    pub(super) key: Option<u64>,
    /// Die Aufnahme vom Master (ADR 0030).
    pub(super) master: bool,
    /// Der Nutzer wartet nicht mehr auf die Datei.
    pub(super) abandoned: bool,
    /// Ihre Bereiche, sobald eine neuere Aufnahme die der Shell überschreibt.
    pub(super) ranges: Option<TakeRanges>,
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

    /// Zeichnet auf, was vor dem Start geschah, und merkt sich die Aufnahme, bis die Datei da
    /// ist. `take` ist `None` mit ausgeschalteter Einstellung.
    pub(super) fn keep_layers(&mut self, take: Option<LayerTake>, cx: &mut Context<Self>) {
        let layers = take.is_some();
        let take = take.unwrap_or_else(|| LayerTake::unchanged(self.song_page.read(cx).project()));
        let step = (!take.is_empty()).then(|| self.state.record_open(take.step()));
        let epoch = self.song_page.read(cx).epoch();
        self.show_layers(&take, cx);
        let key = self
            .song_page
            .update(cx, |page, _| page.open_take(take, layers, step));
        self.expect_delivery(epoch, Some(key));
    }

    /// Wie [`Shell::keep_layers`] für eine Aufnahme vom Master.
    pub(super) fn keep_master(&mut self, cx: &mut Context<Self>) {
        let epoch = self.song_page.read(cx).epoch();
        self.expect_delivery(epoch, None);
    }

    fn expect_delivery(&mut self, epoch: u64, key: Option<u64>) {
        self.layer_takes.push_back(Pending {
            epoch,
            key,
            master: key.is_none(),
            abandoned: false,
            ranges: None,
        });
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

    /// Die älteste ausstehende Aufnahme dieser Art, ihre Datei ist jetzt da.
    pub(super) fn delivered(&mut self, master: bool) -> Option<Pending> {
        let at = self.layer_takes.iter().position(|p| p.master == master)?;
        self.layer_takes.remove(at)
    }

    /// Bevor eine neue Aufnahme ihre Bereiche festhält: die der ausstehenden bleiben bei ihr.
    pub(super) fn keep_ranges(&mut self) {
        if let Some(pending) = self.layer_takes.iter_mut().rev().find(|p| !p.master)
            && pending.ranges.is_none()
        {
            pending.ranges = Some((self.punch_take.take(), self.loop_take.take()));
        }
    }

    /// Es gibt keine Datei: nimmt zurück, was vor dem Start geschah.
    pub(super) fn drop_layers(&mut self, key: Option<u64>, cx: &mut Context<Self>) {
        if let Some(key) = key {
            self.song_page
                .update(cx, |page, cx| page.drop_take(key, cx));
        }
    }
}

#[cfg(test)]
#[path = "layer_take_tests.rs"]
mod tests;
