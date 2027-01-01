//! Tests der Datei mit den MIDI Zuweisungen.

use super::*;

/// Ein leerer Ordner, der mit dem Test verschwindet.
struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("arpeo-cc-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn cc(number: u8) -> MidiControl {
    MidiControl::new(0, number).unwrap()
}

fn full() -> MidiMap {
    let id = TrackId(3);
    let effect = |owner, name| ControlTarget::Effect {
        key: (owner, 2),
        kind: FxKind::from_name(name).unwrap(),
        index: 1,
    };
    let mut map = MidiMap::default();
    map.assign(cc(1), ControlTarget::TrackVolume(id));
    map.assign(cc(2), ControlTarget::TrackPan(id));
    map.assign(cc(64), ControlTarget::MasterVolume);
    map.assign(cc(4), effect(InsertOwner::Track(id), "EQ"));
    map.assign(cc(5), effect(InsertOwner::Master, "Tune"));
    let plugin = ControlTarget::Plugin {
        instance: u64::MAX,
        param: u32::MAX,
    };
    map.assign(MidiControl::new(15, PITCH).unwrap(), plugin);
    map
}

#[test]
fn every_kind_of_target_round_trips() {
    let dir = Dir::new("round");
    let project = dir.0.join("Mein Song v1.2.rustdaw");
    assert_eq!(load(&project), (MidiMap::default(), None), "ohne Datei");
    assert_eq!(save(&project, &full(), true).unwrap(), None);
    assert!(dir.0.join("Mein Song v1.2.controller.json").is_file());
    assert_eq!(load(&project), (full(), None));
    assert_eq!(save(&project, &MidiMap::default(), true).unwrap(), None);
    assert!(!path_for(&project).exists());
    assert_eq!(save(&project, &MidiMap::default(), true).unwrap(), None);
}

#[test]
fn every_built_in_effect_has_a_name_for_the_file() {
    for effect in &rustdaw_ui::song::inserts::EFFECTS {
        if let Some(kind) = FxKind::from_name(effect.short) {
            assert_eq!(kind.name(), Some(effect.short));
        }
    }
}

#[test]
fn a_broken_file_is_reported_and_gives_no_assignments() {
    let dir = Dir::new("broken");
    let project = dir.0.join("p.rustdaw");
    let deep = "[".repeat(100_000);
    let huge = " ".repeat(MAX_BYTES as usize + 1);
    let broken = [
        "",
        "{",
        "null",
        "[]",
        "{}",
        r#"{"version":2,"controllers":[]}"#,
        r#"{"version":1}"#,
        r#"{"version":1,"controllers":7}"#,
        &deep,
        &huge,
    ];
    for text in broken {
        std::fs::write(path_for(&project), text).unwrap();
        let (map, problem) = load(&project);
        assert!(map.is_empty());
        assert!(problem.unwrap().starts_with("MIDI Zuweisungen nicht"));
    }
    std::fs::write(path_for(&project), [0xFF, 0xFE, 0]).unwrap();
    assert!(load(&project).1.is_some());
}

#[test]
fn unknown_entries_are_skipped_and_counted() {
    let text = r#"{"version":1,"controllers":[
        {"channel":1,"cc":1,"target":"master"},
        {"channel":0,"cc":2,"target":"master"},
        {"channel":17,"cc":2,"target":"master"},
        {"channel":1,"cc":129,"target":"master"},
        {"channel":1,"cc":-1,"target":"master"},
        {"channel":1,"cc":300,"target":"master"},
        {"channel":1,"cc":3,"target":"filter"},
        {"channel":1,"cc":3,"target":"volume"},
        {"channel":1,"cc":3,"target":"volume","track":99999999999},
        {"channel":1,"cc":3,"target":"effect","slot":99,"effect":"EQ","param":0},
        {"channel":1,"cc":3,"target":"effect","slot":0,"effect":"Neu","param":0},
        {"channel":1,"cc":3,"target":"effect","slot":0,"effect":"EQ","param":999},
        7, null
    ]}"#;
    let (map, skipped) = decode(text.as_bytes()).unwrap();
    assert_eq!(map.entries(), [(cc(1), ControlTarget::MasterVolume)]);
    assert_eq!(skipped, 13);
}

/// Eine Datei, die nicht zu diesem Projekt gehört, geht nie verloren und gilt auch nicht für es.
#[test]
fn a_foreign_file_is_set_aside() {
    let dir = Dir::new("foreign");
    let project = dir.0.join("p.rustdaw");
    let path = path_for(&project);
    std::fs::write(&path, "fremd 1").unwrap();
    let text = save(&project, &MidiMap::default(), false).unwrap().unwrap();
    assert!(text.contains("p.controller.alt.json"), "{text}");
    assert!(!path.exists());
    std::fs::write(&path, "fremd 2").unwrap();
    let text = save(&project, &full(), false).unwrap().unwrap();
    assert!(text.contains("p.controller.alt 2.json"), "{text}");
    assert_eq!(load(&project), (full(), None));
    let read = |name: &str| std::fs::read_to_string(dir.0.join(name)).unwrap();
    assert_eq!(read("p.controller.alt.json"), "fremd 1");
    assert_eq!(read("p.controller.alt 2.json"), "fremd 2");
    std::fs::remove_file(&path).unwrap();
    assert_eq!(save(&project, &full(), false).unwrap(), None, "nichts da");
}

/// `x.rustdaw` und `x.arpeo` im selben Ordner sind zwei Projekte mit eigenen Zuweisungen.
#[test]
fn two_projects_of_one_name_do_not_share_the_assignments() {
    let dir = Dir::new("twins");
    let old = dir.0.join("p.rustdaw");
    let new = dir.0.join("p.arpeo");
    std::fs::write(&old, "x").unwrap();
    save(&old, &full(), true).unwrap();
    let kept = std::fs::read(path_for(&old)).unwrap();
    std::fs::write(&new, "x").unwrap();
    assert_ne!(path_for(&new), path_for(&old));
    assert_eq!(
        load(&new),
        (MidiMap::default(), None),
        "nicht die des alten"
    );

    let mut other = MidiMap::default();
    other.assign(cc(1), ControlTarget::MasterVolume);
    assert_eq!(save(&new, &other, false).unwrap(), None);
    assert_eq!(load(&new).0, other);
    save(&new, &MidiMap::default(), true).unwrap();
    assert_eq!(std::fs::read(path_for(&old)).unwrap(), kept);
    assert_eq!(load(&old), (full(), None));
}

#[test]
fn an_arpeo_project_alone_uses_the_plain_name() {
    let dir = Dir::new("alone");
    let new = dir.0.join("p.arpeo");
    std::fs::write(&new, "x").unwrap();
    assert_eq!(path_for(&new), dir.0.join("p.controller.json"));
    // Die alte Datei ist weg: die eigene Liste gilt weiter.
    let own = dir.0.join("p.arpeo.controller.json");
    std::fs::write(&own, "x").unwrap();
    assert_eq!(path_for(&new), own);
}
