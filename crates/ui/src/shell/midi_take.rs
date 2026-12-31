//! Die MIDI Aufnahme in der Shell (ADR 0081): Noten und Songposition an
//! [`crate::song::midi_take`] reichen, den wachsenden Clip zeigen und am Ende den einen Schritt
//! für Rückgängig anlegen.

use super::*;
use crate::song::midi_take::{MidiTake, MidiTakeEdit, TrackChange, status_text};
use rustdaw_model::{Rgb, TrackId};

/// Name des wachsenden Clips.
const LIVE_NAME: &str = "Aufnahme…";

impl Shell {
    /// Beginnt die MIDI Aufnahme auf `tracks`.
    pub(super) fn begin_midi_take(&mut self, tracks: Vec<TrackId>, cx: &mut Context<Self>) {
        let punch = self
            .chrome
            .punch
            .then(|| self.song_page.read(cx).loop_range(cx))
            .flatten();
        self.midi_take = Some(MidiTake::new(tracks, punch));
        self.piano.update(cx, |piano, _| piano.set_take(true));
    }

    /// Der Zeitpunkt jetzt. Die Position ist die gehörte (die app zieht die Ausgabe Latenz
    /// ab) und fehlt, solange sie steht.
    fn take_moment(&self, cx: &App) -> Moment {
        let now = Instant::now();
        let page = self.song_page.read(cx);
        let running = self.state.transport.playing && !self.state.position_held();
        let position = running.then(|| page.playhead_at(now, cx));
        let at = position.unwrap_or(Tick::ZERO);
        Moment {
            position,
            wall_us: now.duration_since(self.capture_epoch).as_micros() as u64,
            bpm: page.project().tempo_map.tempo_at(at),
        }
    }

    /// Eine live gespielte Note für die laufende Aufnahme.
    pub(super) fn midi_take_note(
        &mut self,
        pitch: u8,
        velocity: u8,
        struck: Moment,
        cx: &mut Context<Self>,
    ) {
        let looped = self.looped(cx);
        if let Some(take) = &mut self.midi_take {
            take.set_loop(looped);
            take.note(pitch, velocity, struck);
        }
    }

    /// Ein Takt: Schleifensprünge erkennen und den wachsenden Clip nachführen.
    pub(super) fn midi_take_tick(&mut self, cx: &mut Context<Self>) {
        if self.midi_take.is_none() {
            return;
        }
        let now = self.take_moment(cx);
        let looped = self.looped(cx);
        let Some(take) = &mut self.midi_take else {
            return;
        };
        take.set_loop(looped);
        take.frame(now);
        let changes = take.plan(self.song_page.read(cx).project(), now.position);
        let rec = self.theme.rec;
        let shown = changes
            .into_iter()
            .map(|TrackChange { track, added, .. }| {
                let mut clip = added;
                clip.name = LIVE_NAME.to_owned();
                clip.color = Some(Rgb(rec.r, rec.g, rec.b));
                (track, clip)
            })
            .collect();
        self.song_page
            .update(cx, |page, cx| page.set_live_midi(shown, cx));
    }

    /// Ein Sprung: was bis hier gespielt wurde, gehört zur alten Stelle, gehaltene Noten enden
    /// dort.
    pub(super) fn midi_take_seek(&mut self, cx: &mut Context<Self>) {
        self.sync_midi(cx);
        if let Some(take) = &mut self.midi_take {
            take.cut();
        }
        self.trail.clear();
    }

    /// Beendet die MIDI Aufnahme und legt ihre Clips an. Vor dem Stopp des Transports
    /// aufzurufen, solange die Position noch gilt.
    pub(super) fn end_midi_take(&mut self, cx: &mut Context<Self>) {
        if self.midi_take.is_none() {
            return;
        }
        // Was der MIDI Eingang seit dem letzten Takt gespielt hat, gehört noch dazu.
        self.sync_midi(cx);
        let now = self.take_moment(cx);
        let Some(mut take) = self.midi_take.take() else {
            return;
        };
        self.piano.update(cx, |piano, _| piano.set_take(false));
        self.song_page
            .update(cx, |page, cx| page.set_live_midi(Vec::new(), cx));
        take.finish(now);
        let changes = take.plan(self.song_page.read(cx).project(), None);
        let count = take.notes(Tick::ZERO).len();
        let edit = self
            .song_page
            .update(cx, |page, _| MidiTakeEdit::new(page.project_mut(), changes));
        let Some(edit) = edit else {
            return;
        };
        self.song_page.update(cx, |page, cx| {
            page.edit_project(cx, |p| edit.apply_project(p))
        });
        self.state.record(edit);
        // Läuft auch eine Audio Aufnahme, kommen ihre Clips später in denselben Schritt.
        self.take_join = self.capturing.then(|| self.state.history().revision());
        self.status = Some((status_text(count).into(), Instant::now()));
        cx.notify();
    }

    /// Die Clips der Audio Aufnahme liegen: sie gehören in den Schritt der MIDI Aufnahme,
    /// solange seither nichts anderes geschah.
    pub(super) fn join_take(&mut self) {
        if let Some(mark) = self.take_join.take()
            && self.state.history().revision() == mark + 1
        {
            self.state.join_last_steps("Aufnahme");
        }
    }
}

#[cfg(test)]
#[path = "midi_take_tests.rs"]
mod tests;
