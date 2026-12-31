//! Schleife eines Clips beim Bau des Plans (ADR 0087): der Clip wird in seine Durchläufe
//! zerlegt, jeder wird ein eigener Audio Bereich, die Noten werden ausgerollt. Die Engine weiß von
//! Schleifen nichts.
//!
//! An den Nähten zwischen zwei Durchläufen bekommt Audio eine kurze Entklickung
//! ([`in_pass`]), an den Rändern des Clips nicht, dort gelten nur seine Blenden.

use rustdaw_engine::RegionFade;
use rustdaw_model::{Clip, Note, Tick};

/// Höchstzahl der Durchläufe eines Clips. Eine winzige Schleife über einen sehr langen Clip
/// würde den Plan sonst sprengen, dahinter bleibt der Clip still.
pub const MAX_PASSES: usize = 4096;

/// Länge der Entklickung an einer Naht in Millisekunden, wie die Blende an einer Schnittkante.
const SEAM_MS: u64 = 5;

/// Ein Durchlauf eines Clips auf der Zeitleiste. Ohne Schleife ist es genau einer, der ganze Clip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Pass {
    /// Beginn ab dem Clip Anfang.
    pub at: Tick,
    /// Länge auf der Zeitleiste.
    pub length: Tick,
    /// Inhaltszeit am Beginn (bei Audio kommt `offset` dazu).
    pub from: Tick,
    /// Davor liegt im Clip ein weiterer Durchlauf.
    pub seam_in: bool,
    /// Dahinter liegt im Clip ein weiterer Durchlauf.
    pub seam_out: bool,
}

/// Die Durchläufe von `clip` von links nach rechts, lückenlos, höchstens [`MAX_PASSES`].
pub(crate) fn passes(clip: &Clip) -> impl Iterator<Item = Pass> {
    let total = clip.length.0;
    let pass = clip.loop_len.map(|l| l.0).filter(|&l| l > 0);
    let (pass, phase) = match pass {
        Some(len) => (len, clip.content_position(Tick::ZERO).0),
        None => (total, 0),
    };
    let mut at = 0u64;
    std::iter::from_fn(move || {
        if at >= total {
            return None;
        }
        let from = if at == 0 { phase } else { 0 };
        let length = (pass - from).min(total - at);
        let out = Pass {
            at: Tick(at),
            length: Tick(length),
            from: Tick(from),
            seam_in: at > 0,
            seam_out: at + length < total,
        };
        at += length;
        Some(out)
    })
    .take(MAX_PASSES)
}

/// Die Blenden des Bereichs eines Durchlaufs: die des Clips (`clip`, gerechnet ab seinem Beginn),
/// ab `skip` Samples dahinter, und die Entklickung an den Nähten, höchstens je die halbe
/// Bereichslänge `len`.
pub(crate) fn in_pass(
    clip: RegionFade,
    pass: &Pass,
    sample_rate: u32,
    skip: u64,
    len: u64,
) -> RegionFade {
    let seam = (u64::from(sample_rate) * SEAM_MS / 1000).min(len / 2);
    RegionFade {
        skip,
        seam_in: if pass.seam_in { seam } else { 0 },
        seam_out: if pass.seam_out { seam } else { 0 },
        seam_end: len,
        ..clip
    }
}

/// Die Noten von `clip`, wie sie klingen, relativ zu seinem Beginn: je Durchlauf wiederholt, am
/// Ende ihres Durchlaufs abgeschnitten. Was vor dem Beginn eines Durchlaufs anfinge, klingt
/// darin nicht. Noten ohne Länge oder hinter dem Ende fallen weg. [`Clip::muted`] zählt hier
/// nicht.
pub(crate) fn notes(clip: &Clip, notes: &[Note]) -> Vec<Note> {
    let mut out = Vec::new();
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
    use rustdaw_model::{ClipContent, ClipId};

    fn clip(length: u64, loop_len: Option<u64>, phase: u64) -> Clip {
        Clip {
            id: ClipId(1),
            start: Tick(5_000),
            length: Tick(length),
            offset: Tick::ZERO,
            name: "c".to_owned(),
            color: None,
            content: ClipContent::Midi { notes: Vec::new() },
            comp_of: None,
            muted: false,
            loop_len: loop_len.map(Tick),
            loop_phase: Tick(phase),
            lanes: Vec::new(),
        }
    }

    fn spans(c: &Clip) -> Vec<(u64, u64, u64, bool, bool)> {
        passes(c)
            .map(|p| (p.at.0, p.length.0, p.from.0, p.seam_in, p.seam_out))
            .collect()
    }

    #[test]
    fn a_clip_without_a_loop_is_one_pass() {
        assert_eq!(spans(&clip(1000, None, 0)), [(0, 1000, 0, false, false)]);
        assert!(spans(&clip(0, None, 0)).is_empty());
    }

    #[test]
    fn passes_cover_the_clip_from_the_phase() {
        assert_eq!(
            spans(&clip(900, Some(400), 300)),
            [
                (0, 100, 300, false, true),
                (100, 400, 0, true, true),
                (500, 400, 0, true, false),
            ]
        );
    }

    #[test]
    fn passes_are_limited() {
        assert_eq!(passes(&clip(u64::MAX, Some(1), 0)).count(), MAX_PASSES);
    }
}
