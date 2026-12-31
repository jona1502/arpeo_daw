//! Die Suche nach Dateien über echte Ordner (ADR 0083).

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use rustdaw_ui::relink::{FileSearch, SearchResult};

use super::*;

struct Tmp(PathBuf);

impl Tmp {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("arpeo-search-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn file(&self, path: &str) -> PathBuf {
        let path = self.0.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"x").unwrap();
        path
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(search: &FsFileSearch, root: &Path, names: &[&str]) -> SearchResult {
    let names: Vec<OsString> = names.iter().map(OsString::from).collect();
    search.search(root, &names, &AtomicBool::new(false))
}

#[test]
fn every_file_with_a_wanted_name_is_found() {
    let t = Tmp::new("find");
    let a = t.file("a/kick.wav");
    let b = t.file("b/tief/kick.wav");
    let s = t.file("b/snare.wav");
    t.file("b/other.wav");
    let found = run(
        &FsFileSearch::default(),
        &t.0,
        &["kick.wav", "snare.wav", "weg.wav"],
    );
    assert_eq!(found.of("kick.wav".as_ref()), [a, b]);
    assert_eq!(found.of("snare.wav".as_ref()), [s]);
    assert!(found.of("weg.wav".as_ref()).is_empty());
    assert!(!found.truncated);
}

#[cfg(unix)]
#[test]
fn symlink_loops_end_and_count_a_file_once() {
    let t = Tmp::new("loop");
    let a = t.file("a/kick.wav");
    std::os::unix::fs::symlink(&t.0, t.0.join("a/zurueck")).unwrap();
    std::os::unix::fs::symlink(&a, t.0.join("kick.wav")).unwrap();
    let found = run(&FsFileSearch::default(), &t.0, &["kick.wav"]);
    assert_eq!(found.of("kick.wav".as_ref()).len(), 1);
}

#[test]
fn depth_and_number_of_entries_are_limited() {
    let t = Tmp::new("limit");
    t.file("1/2/3/kick.wav");
    let shallow = FsFileSearch {
        max_depth: 1,
        ..FsFileSearch::default()
    };
    let found = run(&shallow, &t.0, &["kick.wav"]);
    assert!(found.of("kick.wav".as_ref()).is_empty());
    assert!(found.truncated);
    let few = FsFileSearch {
        max_entries: 2,
        ..FsFileSearch::default()
    };
    assert!(run(&few, &t.0, &["kick.wav"]).truncated);
}

#[test]
fn a_cancelled_search_finds_nothing() {
    let t = Tmp::new("cancel");
    t.file("kick.wav");
    let names = [OsString::from("kick.wav")];
    let found = FsFileSearch::default().search(&t.0, &names, &AtomicBool::new(true));
    assert!(found.of("kick.wav".as_ref()).is_empty());
}

#[test]
fn a_folder_is_not_a_file() {
    let t = Tmp::new("isfile");
    let file = t.file("a/kick.wav");
    let search = FsFileSearch::default();
    assert!(search.is_file(&file));
    assert!(!search.is_file(&t.0));
    assert!(!search.is_file(&t.0.join("nichts.wav")));
}
