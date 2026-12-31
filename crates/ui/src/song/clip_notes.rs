//! Die Noten eines MIDI Clips so, wie sie klingen: Schleife ausgerollt, an den Rändern gekürzt.

use rustdaw_model::{Clip, ClipContent, Note, Tick};

/// Alle klingenden Noten von `clip`, relativ zu seinem Beginn. Noten hinter dem Ende fallen weg,
/// längere werden gekürzt. Mit Schleife (ADR 0080) endet jede Note mit ihrem Durchgang, und was
/// vor dem Clip Beginn anfinge, klingt nicht. [`Clip::muted`] zählt hier nicht.
pub fn sounding_notes(clip: &Clip) -> Vec<Note> {
    let ClipContent::Midi { notes } = &clip.content else {
        return Vec::new();
    };
    let end = clip.length.0;
    let (pass, phase) = match clip.loop_len {
        Some(len) if len > Tick::ZERO => (len.0, clip.loop_phase.0),
        _ => (end.max(1), 0),
    };
    let mut out = Vec::new();
    let mut begin = 0u64;
    while begin < end.saturating_add(phase) {
        for n in notes.iter().filter(|n| n.start.0 < pass) {
            let Some(at) = (begin + n.start.0)
                .checked_sub(phase)
                .filter(|&at| at < end)
            else {
                continue;
            };
            let length = n.length.0.min(pass - n.start.0).min(end - at);
            if length > 0 {
                out.push(Note {
                    start: Tick(at),
                    length: Tick(length),
                    ..*n
                });
            }
        }
        begin = begin.saturating_add(pass);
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
