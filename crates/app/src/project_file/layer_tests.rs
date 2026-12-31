//! Unterspuren in der Projektdatei (ADR 0096).

use super::*;

use rustdaw_model::{Project, Rgb, Track, TrackKind};

fn root() -> PathBuf {
    PathBuf::from("/proj")
}

/// Vocal und eine zweite Spur, mit `layered` als deren Unterspur.
fn document(layered: bool) -> ProjectDocument {
    let mut project = Project::new("x");
    let main = project.next_track_id();
    let second = project.next_track_id();
    for (id, name) in [(main, "Vocal"), (second, "Vocal 2")] {
        let track = Track::new(id, name, Rgb(1, 2, 3), TrackKind::Audio);
        project.tracks.push(track);
    }
    if layered {
        project.tracks[1].parent = Some(main);
    }
    ProjectDocument {
        project,
        ..ProjectDocument::default()
    }
}

#[test]
fn without_a_layer_the_file_stays_at_version_3() {
    let text = encode(&document(false), &root()).expect("encode");
    assert!(text.contains(r#""version": 3"#), "{text}");
    assert!(!text.contains(r#""parent""#), "{text}");
}

#[test]
fn a_layer_is_written_as_version_4_and_read_back() {
    let doc = document(true);
    let text = encode(&doc, &root()).expect("encode");
    assert!(text.contains(r#""version": 4"#), "{text}");
    assert!(text.contains(r#""parent": 0"#), "{text}");
    let loaded = decode(text.as_bytes(), &root()).expect("decode");
    assert_eq!(loaded.repairs, []);
    assert_eq!(loaded.document, doc);
}

#[test]
fn a_broken_link_is_dropped_and_the_file_is_version_3_again() {
    let text = encode(&document(true), &root())
        .expect("encode")
        .replace(r#""parent": 0"#, r#""parent": 77"#);
    let loaded = decode(text.as_bytes(), &root()).expect("decode");
    let second = loaded.document.project.tracks[1].id;
    assert_eq!(loaded.repairs, [Repair::Parent(second)]);
    assert_eq!(loaded.document, {
        let mut plain = document(false);
        plain.project.tracks[1].parent = None;
        plain
    });
    let again = encode(&loaded.document, &root()).expect("encode");
    assert!(again.contains(r#""version": 3"#), "{again}");
}

/// Die Verknüpfung, die erst das Aufräumen löst, zählt für die Version nicht.
#[test]
fn the_version_follows_the_repaired_tracks() {
    let mut doc = document(true);
    doc.project.tracks[1].parent = Some(doc.project.tracks[1].id);
    let text = encode(&doc, &root()).expect("encode");
    assert!(text.contains(r#""version": 3"#), "{text}");
}
