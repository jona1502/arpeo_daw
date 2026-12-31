//! Ein geloopter Clip öffnet sich als ein Durchlauf (ADR 0087).

use gpui::{AppContext as _, TestAppContext};
use rustdaw_model::{Clip, ClipContent, ClipId, Note, PPQ, Tick, TrackId};

use super::*;
use crate::theme::Theme;

#[gpui::test]
fn a_looped_clip_opens_as_one_pass_that_does_not_grow(cx: &mut TestAppContext) {
    let view = cx.new(|_| PianoRollView::new(Theme::dark()));
    view.update(cx, |view, cx| {
        let note = Note {
            start: Tick(0),
            length: Tick(100),
            pitch: 60,
            velocity: 100,
        };
        let clip = Clip {
            id: ClipId(1),
            start: Tick(4 * PPQ),
            length: Tick(16 * PPQ),
            offset: Tick::ZERO,
            name: String::new(),
            color: None,
            content: ClipContent::Midi { notes: vec![note] },
            comp_of: None,
            muted: false,
            loop_len: Some(Tick(4 * PPQ)),
            loop_phase: Tick(PPQ),
            lanes: Vec::new(),
        };
        view.set_clip(Some((TrackId(1), clip)), cx);
        // Die Grenze durch den nächsten Clip ändert nichts.
        view.set_limit(Some(Tick(64 * PPQ)));
        let open = view.open.as_ref().expect("offen");
        assert_eq!(
            (open.start, open.length, open.room()),
            (Tick(3 * PPQ), Tick(4 * PPQ), Tick(4 * PPQ))
        );
        assert_eq!(open.position(Tick(9 * PPQ)), Some(Tick(2 * PPQ)));
    });
}
