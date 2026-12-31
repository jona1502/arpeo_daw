//! Die Noten eines MIDI Clips so, wie sie klingen: Schleife ausgerollt, an den Rändern gekürzt.

use rustdaw_model::{Clip, ClipContent, Note, Tick};

use crate::timeline::cliploop::passes;

/// Alle klingenden Noten von `clip`, relativ zu seinem Beginn. Noten hinter dem Ende fallen weg,
/// längere werden gekürzt. Mit Schleife (ADR 0080) endet jede Note mit ihrem Durchgang, und was
/// vor dem Clip Beginn anfinge, klingt nicht. [`Clip::muted`] zählt hier nicht.
pub fn sounding_notes(clip: &Clip) -> Vec<Note> {
    let ClipContent::Midi { notes } = &clip.content else {
        return Vec::new();
    };
    let mut out = Vec::new();
    // Höchstens so viele Durchläufe, wie klingen ([`passes`]).
    for pass in passes(clip) {
        let end = pass.from.0.saturating_add(pass.length.0);
        for n in notes {
            if n.start < pass.from || n.start.0 >= end {
                continue;
            }
            let length = n.length.0.min(end - n.start.0);
            if length > 0 {
                out.push(Note {
                    start: Tick(pass.at.0 + (n.start.0 - pass.from.0)),
                    length: Tick(length),
                    ..*n
                });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustdaw_model::ClipId;

    fn clip(length: u64, loop_len: Option<u64>, phase: u64, notes: &[(u64, u64)]) -> Clip {
        Clip {
            id: ClipId(1),
            start: Tick(5_000),
            length: Tick(length),
            offset: Tick::ZERO,
            name: "Clip".to_owned(),
            color: None,
            content: ClipContent::Midi {
                notes: notes
                    .iter()
                    .map(|&(start, length)| Note {
                        start: Tick(start),
                        length: Tick(length),
                        pitch: 60,
                        velocity: 100,
                    })
                    .collect(),
            },
            comp_of: None,
            muted: false,
            loop_len: loop_len.map(Tick),
            loop_phase: Tick(phase),
            lanes: Vec::new(),
        }
    }

    fn times(clip: &Clip) -> Vec<(u64, u64)> {
        let notes = sounding_notes(clip);
        notes.iter().map(|n| (n.start.0, n.length.0)).collect()
    }

    #[test]
    fn without_a_loop_notes_end_with_the_clip() {
        let c = clip(1000, None, 0, &[(0, 100), (900, 500), (1000, 10)]);
        assert_eq!(times(&c), [(0, 100), (900, 100)]);
    }

    #[test]
    fn a_loop_is_rolled_out_up_to_the_end() {
        let c = clip(1000, Some(400), 0, &[(0, 100), (300, 200), (500, 10)]);
        assert_eq!(
            times(&c),
            [(0, 100), (300, 100), (400, 100), (700, 100), (800, 100)]
        );
    }

    #[test]
    fn a_loop_can_start_inside_a_pass() {
        let c = clip(500, Some(400), 200, &[(0, 100), (300, 50)]);
        assert_eq!(times(&c), [(100, 50), (200, 100)]);
    }
}
