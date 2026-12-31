use std::path::PathBuf;

use super::*;

/// 2026-03-01 12:00:00 UTC.
const NOON: u64 = 1_772_366_400;

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("arpeo-backup-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn name(path: &std::path::Path) -> String {
    path.file_name().unwrap().to_string_lossy().into_owned()
}

#[test]
fn backups_of_one_second_never_overwrite_each_other() {
    let dir = TempDir::new("collide");
    let first = write(&dir.0, "Song", "arpeo", NOON, b"eins").unwrap();
    let second = write(&dir.0, "Song", "arpeo", NOON, b"zwei").unwrap();
    assert_eq!(name(&first), "Song 2026-03-01 12-00-00.arpeo");
    assert_eq!(name(&second), "Song 2026-03-01 12-00-00-2.arpeo");
    assert_eq!(std::fs::read(&first).unwrap(), b"eins");
    assert_eq!(list(&dir.0, "Song", "arpeo"), vec![second, first]);
    assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 2, "keine Reste");
}

#[test]
fn only_exact_names_count() {
    for good in [
        "Song 2026-03-01 12-00-00.arpeo",
        "Song 2026-03-01 12-00-00-12.arpeo",
    ] {
        assert!(parse(good, "Song").is_some(), "{good}");
    }
    for bad in [
        "Song.arpeo",
        "Song 2026-03-01.arpeo",
        "Song 2026-03-01 12-00-00.json",
        "Song 2026-03-01 12-00-00 alt.arpeo",
        "Song 2026-03-01 12-00-00-1.arpeo",
        "Song 2026-03-01 12-00-00-02.arpeo",
        "Song 2026-03-01_12-00-00.arpeo",
        "Song 2 2026-03-01 12-00-00.arpeo",
        "Anderes 2026-03-01 12-00-00.arpeo",
        "Song 2026-03-01 12-00-0ä.arpeo",
    ] {
        assert_eq!(parse(bad, "Song"), None, "{bad}");
    }
}

#[test]
fn pruning_keeps_the_newest_and_leaves_foreign_files() {
    let dir = TempDir::new("prune");
    let foreign = [
        "Song.arpeo",
        "Song 2000-01-01 00-00-00 behalten.arpeo",
        "Anderes 2000-01-01 00-00-00.arpeo",
        "notiz.txt",
    ];
    for f in foreign {
        std::fs::write(dir.0.join(f), b"x").unwrap();
    }
    // Ein Ordner und ein Link mit passendem Namen sind keine Sicherungen.
    std::fs::create_dir(dir.0.join("Song 2000-01-01 00-00-01.arpeo")).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(
        dir.0.join("notiz.txt"),
        dir.0.join("Song 2000-01-01 00-00-02.arpeo"),
    )
    .unwrap();
    let written: Vec<PathBuf> = (0..KEEP as u64 + 3)
        .map(|i| write(&dir.0, "Song", "arpeo", NOON + i * 60, b"x").unwrap())
        .collect();

    assert_eq!(prune(&dir.0, "Song", "arpeo", KEEP), 3);
    assert_eq!(list(&dir.0, "Song", "arpeo").len(), KEEP);
    assert!(written[..3].iter().all(|p| !p.exists()));
    assert!(written[3..].iter().all(|p| p.exists()));
    for f in foreign {
        assert!(dir.0.join(f).exists(), "{f}");
    }
    assert!(dir.0.join("Song 2000-01-01 00-00-01.arpeo").is_dir());
    #[cfg(unix)]
    assert!(
        dir.0
            .join("Song 2000-01-01 00-00-02.arpeo")
            .symlink_metadata()
            .is_ok()
    );
}

#[test]
fn a_backup_that_cannot_be_written_is_an_error_and_leaves_nothing() {
    let dir = TempDir::new("blocked");
    let file = dir.0.join("Backup");
    std::fs::write(&file, b"kein Ordner").unwrap();
    assert!(write(&file, "Song", "arpeo", NOON, b"x").is_err());
    assert_eq!(std::fs::read(&file).unwrap(), b"kein Ordner");
}

#[test]
fn a_write_never_takes_over_the_side_file_of_another() {
    let dir = TempDir::new("side");
    // Speichern und Autosave laufen im selben Prozess und können sich überschneiden.
    let other = dir.0.join(format!(".backup-{}.part", std::process::id()));
    std::fs::write(&other, b"entsteht gerade").unwrap();
    write(&dir.0, "Song", "arpeo", NOON, b"neu").unwrap();
    assert_eq!(std::fs::read(&other).unwrap(), b"entsteht gerade");
}

/// `x.rustdaw` und `x.arpeo` im selben Ordner sind zwei Projekte: keines räumt die
/// Sicherungen des anderen weg.
#[test]
fn backups_of_both_extensions_are_kept_apart() {
    let dir = TempDir::new("mixed");
    let old: Vec<PathBuf> = (0..3)
        .map(|i| write(&dir.0, "Song", "rustdaw", NOON + i, b"alt").unwrap())
        .collect();
    let new: Vec<PathBuf> = (0..3)
        .map(|i| write(&dir.0, "Song", "arpeo", NOON + i, b"neu").unwrap())
        .collect();
    assert_eq!(name(&old[0]), "Song 2026-03-01 12-00-00.rustdaw");
    assert_eq!(name(&new[0]), "Song 2026-03-01 12-00-00.arpeo");

    assert_eq!(prune(&dir.0, "Song", "arpeo", 1), 2);
    assert!(old.iter().all(|p| p.exists()));
    assert!(new[2].exists() && !new[1].exists() && !new[0].exists());
    assert_eq!(prune(&dir.0, "Song", "rustdaw", 1), 2);
    assert!(new[2].exists() && old[2].exists());
    assert_eq!(list(&dir.0, "Song", "arpeo"), [new[2].clone()]);
    assert_eq!(list(&dir.0, "Song", "rustdaw"), [old[2].clone()]);
}

#[test]
fn the_extension_of_a_backup_is_read_in_any_case() {
    let dir = TempDir::new("case");
    let upper = dir.0.join("Song 2000-01-01 00-00-00.RUSTDAW");
    std::fs::write(&upper, b"x").unwrap();
    assert!(parse("Song 2000-01-01 00-00-00.Arpeo", "Song").is_some());
    assert_eq!(list(&dir.0, "Song", "rustdaw"), [upper]);
    assert!(list(&dir.0, "Song", "arpeo").is_empty());
}
