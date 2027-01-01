//! `.arpeo` für Neues, `.rustdaw` bleibt lesbar und wird weiter geschrieben, wo es liegt. Beide
//! im selben Ordner sind zwei Projekte.

use super::*;
use crate::{backup, running};

/// Eine Prozess Nummer, die es nicht gibt.
const DEAD: u32 = u32::MAX - 1;

fn backups(folder: &Path, name: &str, ext: &str) -> Vec<PathBuf> {
    backup::list(&folder.join(BACKUP), name, ext)
}

/// Legt eine Sicherung an, die neuer als alles Gespeicherte ist.
fn backup_of(folder: &Path, name: &str, ext: &str, document: &ProjectDocument) -> PathBuf {
    let text = crate::project_file::encode(document, folder).unwrap();
    backup::write(
        &folder.join(BACKUP),
        name,
        ext,
        4_000_000_000,
        text.as_bytes(),
    )
    .unwrap()
}

/// Setzt die Änderungszeit von `file` eine Stunde zurück.
fn aged(file: &Path) {
    let hour_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    fs::File::options()
        .write(true)
        .open(file)
        .unwrap()
        .set_modified(hour_ago)
        .unwrap();
}

/// Ein gespeichertes Projekt `Song/Song.rustdaw`, wie eine ältere Version es hinterließ.
fn legacy(t: &Tmp) -> (FileStore, PathBuf) {
    let (store, _, take) = session(t);
    let file = t.path("Song/Song.rustdaw");
    store.save(&request(&file, None, &[&take])).unwrap();
    (store, file)
}

#[test]
fn every_way_of_choosing_a_name_ends_in_arpeo() {
    let t = Tmp::new("ext-target");
    let store = FileStore::new(CurrentProject::default());
    for chosen in [
        "Song",
        "Song.arpeo",
        "Song.ARPEO",
        "Song.RustDaw",
        "Song/Song.rustdaw",
    ] {
        let target = store.target(&t.path(chosen), None).unwrap();
        assert_eq!(target.file, t.path("Song/Song.arpeo"), "{chosen}");
    }
    assert_eq!(store.suggested_name("Song"), "Song.arpeo");
}

#[test]
fn saving_an_old_project_keeps_its_file_and_backs_it_up_as_before() {
    let t = Tmp::new("ext-legacy");
    let (store, file) = legacy(&t);
    let first = fs::read(&file).unwrap();
    let take = t.path("Song/Audio Files/rec-1.wav");
    let mut again = request(&file, Some(&file), &[&take]);
    again.document.master_volume_db = -6.0;
    store.save(&again).unwrap();
    assert!(!t.path("Song/Song.arpeo").exists());
    assert_ne!(fs::read(&file).unwrap(), first);
    let kept = backups(&t.path("Song"), "Song", "rustdaw");
    assert_eq!(kept.len(), 1);
    assert_eq!(fs::read(&kept[0]).unwrap(), first);
    assert!(backups(&t.path("Song"), "Song", "arpeo").is_empty());
}

#[test]
fn saving_as_arpeo_beside_the_old_file_makes_a_second_project() {
    let t = Tmp::new("ext-second");
    let (store, old) = legacy(&t);
    let first = fs::read(&old).unwrap();
    let target = store.target(&t.path("Song"), Some(&old)).unwrap();
    assert_eq!(target.file, t.path("Song/Song.arpeo"));
    assert_eq!(target.question, None);
    let take = t.path("Song/Audio Files/rec-1.wav");
    let mut copy = request(&target.file, Some(&old), &[&take]);
    copy.document.master_volume_db = -3.0;
    store.save(&copy).unwrap();
    assert_eq!(fs::read(&old).unwrap(), first, "die alte Datei bleibt");
    assert_ne!(fs::read(&target.file).unwrap(), first);
    assert!(take.exists());
    // Ohne laufendes Projekt ist die alte Datei fremd und die neue schon da.
    assert!(
        store
            .target(&t.path("Song"), None)
            .unwrap()
            .question
            .is_some()
    );
}

#[test]
fn a_foreign_project_of_either_extension_is_asked_about() {
    let t = Tmp::new("ext-foreign");
    let store = FileStore::new(CurrentProject::default());
    fs::create_dir_all(t.path("Song")).unwrap();
    fs::write(t.path("Song/Anderes.RUSTDAW"), b"fremd").unwrap();
    let target = store.target(&t.path("Song"), None).unwrap();
    assert!(target.question.unwrap().contains("Anderes"));
}

#[test]
fn each_project_prunes_only_its_own_backups() {
    let t = Tmp::new("ext-prune");
    let (store, old) = legacy(&t);
    let new = t.path("Song/Song.arpeo");
    fs::copy(&old, &new).unwrap();
    for _ in 0..3 {
        store.autosave(Some(&old), document(&[])).unwrap()().unwrap();
    }
    for _ in 0..backup::KEEP + 2 {
        store.autosave(Some(&new), document(&[])).unwrap()().unwrap();
    }
    let root = t.path("Song");
    assert_eq!(backups(&root, "Song", "rustdaw").len(), 3);
    assert_eq!(backups(&root, "Song", "arpeo").len(), backup::KEEP);
}

#[test]
fn a_new_session_is_autosaved_as_arpeo() {
    let t = Tmp::new("ext-session");
    let (store, current, take) = session(&t);
    store.autosave(None, document(&[&take])).unwrap()().unwrap();
    let root = current.unsaved_session().unwrap().root().to_path_buf();
    assert_eq!(backups(&root, "Unbenannt", "arpeo").len(), 1);
}

#[test]
fn a_crashed_session_of_an_old_version_is_still_offered() {
    let t = Tmp::new("ext-old-session");
    let (_, current, take) = session(&t);
    let root = current.unsaved_session().unwrap().root().to_path_buf();
    let kept = backup_of(&root, "Unbenannt", "rustdaw", &document(&[&take]));
    running::set(&t.path("running"), DEAD, &root, None);
    let store = FileStore::new(CurrentProject::default()).with_recovery(t.path("running"));
    let recovery = store.recovery().expect("ein Angebot");
    assert_eq!(recovery.backup, kept);
    assert!(recovery.label.starts_with("Untitled"));
    assert_eq!(
        store.restore(&recovery).unwrap().document.assets,
        document(&[&take]).assets
    );
}

#[test]
fn recovery_offers_only_the_backups_of_the_own_extension() {
    for (own, other) in [("rustdaw", "arpeo"), ("arpeo", "rustdaw")] {
        let t = Tmp::new(&format!("ext-recover-{own}"));
        let root = t.path("Song");
        fs::create_dir_all(root.join(BACKUP)).unwrap();
        let file = root.join(format!("Song.{own}"));
        fs::write(&file, b"stand").unwrap();
        aged(&file);
        backup_of(&root, "Song", other, &document(&[]));
        running::set(&t.path("running"), DEAD, &root, Some(&file));
        let store = FileStore::new(CurrentProject::default()).with_recovery(t.path("running"));
        assert_eq!(store.recovery(), None, "{own}: fremde Sicherung");

        let kept = backup_of(&root, "Song", own, &document(&[]));
        running::set(&t.path("running"), DEAD, &root, Some(&file));
        let store = FileStore::new(CurrentProject::default()).with_recovery(t.path("running"));
        assert_eq!(store.recovery().expect("ein Angebot").backup, kept);
    }
}

#[test]
fn a_folder_opens_with_either_extension_and_prefers_arpeo() {
    let t = Tmp::new("ext-folder");
    let (store, old) = legacy(&t);
    assert_eq!(store.load(&t.path("Song")).unwrap().file, old);
    let new = t.path("Song/Song.ARPEO");
    fs::copy(&old, &new).unwrap();
    assert_eq!(store.load(&t.path("Song")).unwrap().file, new);
    assert_eq!(store.load(&old).unwrap().file, old);
}

#[test]
fn a_file_that_cannot_be_opened_is_named_in_the_message() {
    let t = Tmp::new("ext-missing");
    let store = FileStore::new(CurrentProject::default());
    let gone = t.path("Weg mit Ümlaut.arpeo");
    let message = store.load(&gone).unwrap_err();
    assert!(message.contains("Weg mit Ümlaut.arpeo"), "{message}");
    assert!(message.contains("does not exist"), "{message}");
    fs::write(&gone, b"kaputt").unwrap();
    let message = store.load(&gone).unwrap_err();
    assert!(message.contains("Weg mit Ümlaut.arpeo"), "{message}");
    assert!(message.contains("not an Arpeo project"), "{message}");
}
