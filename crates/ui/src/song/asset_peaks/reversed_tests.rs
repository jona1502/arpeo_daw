use std::path::PathBuf;

use rustdaw_model::ClipId;

use super::*;

#[test]
fn a_reversed_clip_draws_its_part_of_the_file_backwards() {
    let mut table = AssetTable::new();
    let asset = table.register(AssetInfo {
        path: PathBuf::from("/a/a.wav"),
        duration_seconds: 1.0,
        nominal_ticks: Tick(8),
        peaks: vec![0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8],
        detail: None,
    });
    let source = AssetPeaks::new(Rc::new(RefCell::new(table)));
    let mut clip = Clip {
        comp_of: None,
        id: ClipId(1),
        start: Tick::ZERO,
        length: Tick(4),
        // Im umgedrehten Material ab 2: in der Datei die Werte 3 bis 6.
        offset: Tick(2),
        name: String::new(),
        color: None,
        content: ClipContent::Audio {
            asset,
            gain_db: 0.0,
            fades: rustdaw_model::Fades::NONE,
            warp: None,
            reversed: true,
            transpose_cents: 0,
            markers: Vec::new(),
        },
        muted: false,
        loop_len: None,
        loop_phase: Tick::ZERO,
        lanes: Vec::new(),
    };
    let mut out = Vec::new();
    source.peaks(&clip, 4, &mut out);
    assert_eq!(out, [0.6, 0.5, 0.4, 0.3]);
    clip.offset = Tick::ZERO;
    source.peaks(&clip, 4, &mut out);
    assert_eq!(out, [0.8, 0.7, 0.6, 0.5]);
}
