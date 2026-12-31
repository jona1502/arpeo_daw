//! Das Entpacken richtet sich nach der Liste im Manifest.

use super::*;

/// Ein Release mit einer Datei mehr, als es heute gibt.
fn newer() -> (Vec<Item>, Vec<FileEntry>) {
    let mut items = release();
    items.push(folder(&format!("{ROOT}/share")));
    items.push(folder(&format!("{ROOT}/share/neu")));
    items.push(file("share/neu/datei"));
    items.push(file("README.md"));
    let files = listed(&items);
    (items, files)
}

fn unpacked(items: &[Item], files: Vec<FileEntry>) -> Result<(), UnpackError> {
    let dir = TempDir::new("list");
    let (archive, mut manifest) = packed(&dir, &tar_bytes(items));
    manifest.files = files;
    let into = dir.path().join("staging");
    let result = unpack(&archive, &into, &manifest);
    assert_eq!(into.exists(), result.is_ok());
    result.map(|_| ())
}

#[test]
fn a_new_file_needs_nothing_but_its_entry() {
    let (items, files) = newer();
    unpacked(&items, files).unwrap();
}

#[test]
fn a_listed_file_that_is_not_there_is_missing() {
    let (items, mut files) = newer();
    files.push(FileEntry {
        path: "share/neu/fehlt".to_owned(),
        ..files[0].clone()
    });
    assert!(matches!(
        unpacked(&items, files),
        Err(UnpackError::Missing(path)) if path == "share/neu/fehlt"
    ));
}

#[test]
fn another_size_or_content_than_listed_is_refused() {
    let (items, mut files) = newer();
    files.last_mut().unwrap().size += 1;
    assert!(matches!(
        unpacked(&items, files),
        Err(UnpackError::Mismatch(path)) if path == "README.md"
    ));

    let (items, mut files) = newer();
    files.last_mut().unwrap().sha256[0] ^= 1;
    assert!(matches!(
        unpacked(&items, files),
        Err(UnpackError::Mismatch(path)) if path == "README.md"
    ));
}

#[test]
fn an_empty_folder_that_no_file_needs_is_refused() {
    let (mut items, files) = newer();
    items.push(folder(&format!("{ROOT}/share/leer")));
    assert!(matches!(
        unpacked(&items, files),
        Err(UnpackError::Unexpected(_))
    ));
}

#[test]
fn a_list_against_the_rules_is_not_even_unpacked() {
    let mut items = release();
    items.push(folder(&format!("{ROOT}/lib")));
    items.push(file("lib/x.so"));
    let files = listed(&items);
    assert!(matches!(
        unpacked(&items, files),
        Err(UnpackError::Unexpected(_))
    ));
}

#[test]
fn the_rights_come_from_the_list() {
    let (items, mut files) = newer();
    files.last_mut().unwrap().executable = true;
    let dir = TempDir::new("rights");
    let (archive, mut manifest) = packed(&dir, &tar_bytes(&items));
    manifest.files = files;
    let root = unpack(&archive, &dir.path().join("staging"), &manifest).unwrap();
    let mode = |name: &str| {
        let meta = std::fs::metadata(root.join(name)).unwrap();
        meta.permissions().mode() & 0o7777
    };
    assert_eq!(mode("README.md"), 0o755);
    assert_eq!(mode("share/neu/datei"), 0o644);
    assert_eq!(mode("bin/arpeo"), 0o755);
}
