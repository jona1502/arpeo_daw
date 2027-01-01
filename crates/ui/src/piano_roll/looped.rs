//! Ein geloopter Clip in der Piano Roll (ADR 0087): sie zeigt und bearbeitet einen Durchlauf,
//! die Wiederholungen folgen. Ohne gpui.

use crate::i18n::{SongKey, SongMsg};
use rustdaw_model::{Clip, Tick};

/// Lage eines geloopten Clips im Song.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PassView {
    start: Tick,
    length: Tick,
    phase: Tick,
    /// Länge eines Durchlaufs, so lang ist der Clip in der Piano Roll.
    pub pass: Tick,
}

impl PassView {
    /// `None` ohne Schleife.
    pub fn of(clip: &Clip) -> Option<Self> {
        let pass = clip.loop_len.filter(|&l| l > Tick::ZERO)?;
        Some(Self {
            start: clip.start,
            length: clip.length,
            phase: clip.content_position(Tick::ZERO),
            pass,
        })
    }

    /// Wo im Song Tick 0 des gezeigten Durchlaufs liegt, für Takte und Lineal.
    pub fn origin(&self) -> Tick {
        self.start.saturating_sub(self.phase)
    }

    /// Der Abspielkopf, wie die Piano Roll ihn rechnet: im Clip auf die klingende Stelle des
    /// Durchlaufs gefaltet. Davor bei 0, dahinter weit hinter dem Ende, beides nicht im Clip.
    pub fn folded(&self, playhead: Tick) -> Tick {
        match playhead.0.checked_sub(self.start.0) {
            None => Tick::ZERO,
            Some(at) if at >= self.length.0 => Tick(u64::MAX),
            Some(at) => {
                let content = (u128::from(self.phase.0) + u128::from(at)) % u128::from(self.pass.0);
                Tick(self.origin().0.saturating_add(content as u64))
            }
        }
    }

    /// Wohin ein Klick ins Lineal bei `local` (Inhaltszeit) springt: das erste Mal, dass die
    /// Stelle im Clip klingt.
    pub fn seek(&self, local: Tick) -> Tick {
        let pass = self.pass.0;
        let ahead = (local.0 % pass + pass - self.phase.0 % pass) % pass;
        Tick(self.start.0.saturating_add(ahead))
    }

    /// Der Abspielkopf in Ticks ab Beginn des Durchlaufs, `None` außerhalb des Clips.
    pub fn position(&self, playhead: Tick) -> Option<Tick> {
        let inside = playhead >= self.start && playhead.0 - self.start.0 < self.length.0;
        inside.then(|| Tick(self.folded(playhead).0 - self.origin().0))
    }
}

/// Der Hinweis, wenn Noten hinter die Schleife reichen: sie wächst nicht mit.
pub fn loop_hint(count: usize) -> String {
    let notes = if count == 1 {
        SongKey::Note.t()
    } else {
        SongKey::Notes.t()
    };
    SongMsg::OutsideLoop {
        count: &count.to_string(),
        notes: &notes.to_string(),
    }
    .text()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustdaw_model::{ClipContent, ClipId};

    fn view() -> PassView {
        PassView::of(&Clip {
            id: ClipId(1),
            start: Tick(10_000),
            length: Tick(3_000),
            offset: Tick::ZERO,
            name: "c".to_owned(),
            color: None,
            content: ClipContent::Midi { notes: Vec::new() },
            comp_of: None,
            muted: false,
            loop_len: Some(Tick(1_000)),
            loop_phase: Tick(250),
            lanes: Vec::new(),
        })
        .expect("Schleife")
    }

    #[test]
    fn the_playhead_folds_into_the_shown_pass() {
        let v = view();
        assert_eq!(v.origin(), Tick(9_750));
        assert_eq!(v.position(Tick(10_000)), Some(Tick(250)));
        assert_eq!(v.position(Tick(11_000)), Some(Tick(250)));
        assert_eq!(v.position(Tick(10_800)), Some(Tick(50)));
        assert_eq!(v.position(Tick(9_999)), None);
        assert_eq!(v.position(Tick(13_000)), None);
    }

    #[test]
    fn a_click_seeks_to_the_first_time_the_place_sounds() {
        let v = view();
        assert_eq!(v.seek(Tick(250)), Tick(10_000));
        assert_eq!(v.seek(Tick(900)), Tick(10_650));
        assert_eq!(v.seek(Tick(100)), Tick(10_850));
    }
}
