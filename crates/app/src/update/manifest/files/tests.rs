use super::*;

fn entry(path: &str) -> FileEntry {
    FileEntry {
        path: path.to_owned(),
        size: 1,
        sha256: [0; 32],
        executable: path.starts_with("bin/") || path == "install.sh",
    }
}

/// Der Kern und dazu `more`.
fn with(more: &[&str]) -> Vec<FileEntry> {
    CORE.iter().chain(more).map(|path| entry(path)).collect()
}

#[test]
fn a_release_may_bring_new_files() {
    let files = with(&[
        "bin/arpeo-neuer-helfer",
        "share/applications/arpeo.desktop",
        "share/arpeo/presets/neu+1.json",
        "share/icons/hicolor/48x48@2/apps/arpeo.png",
        "LICENSE",
        "THIRD-PARTY.txt",
        "README.md",
        "NOTICE",
        "CHANGELOG.md",
    ]);
    assert_eq!(check_files(&files), Ok(()));
}

#[test]
fn paths_outside_of_the_allowed_places_are_refused() {
    for path in [
        "lib/arpeo.so",
        "etc/passwd",
        "bin",
        "share",
        "arpeo",
        "setup.sh",
        "LICENSE.sh",
        "README.md.exe",
        "/bin/arpeo2",
        "../datei",
        "bin/../datei",
        "share/./x",
        "share//x",
        "share/x/",
        "share/.versteckt",
        "share/-rf",
        "share/a b",
        "share/a\\b",
        "share/ä",
        "share/a\nb",
        "",
    ] {
        assert!(check_files(&with(&[path])).is_err(), "{path:?}");
    }
}

#[test]
fn long_names_are_refused() {
    let component = format!("share/{}", "a".repeat(65));
    let path = format!("share/{}x", "abcdefgh/".repeat(17));
    for path in [component, path] {
        assert!(check_files(&with(&[&path])).is_err(), "{path}");
    }
}

#[test]
fn names_must_differ_by_more_than_case() {
    for pair in [
        ["share/a", "share/a"],
        ["share/a", "share/A"],
        ["share/x/a", "share/X/b"],
        // Datei und Ordner zugleich.
        ["share/x", "share/x/a"],
        ["share/x/a", "share/X"],
    ] {
        assert!(check_files(&with(&pair)).is_err(), "{pair:?}");
    }
    assert!(check_files(&with(&["bin/Arpeo"])).is_err());
}

#[test]
fn the_core_must_be_there_and_executable() {
    for missing in CORE {
        let mut files = with(&[]);
        files.retain(|f| f.path != missing);
        assert!(check_files(&files).is_err(), "{missing}");

        let mut files = with(&[]);
        for file in &mut files {
            file.executable &= file.path != missing;
        }
        assert!(check_files(&files).is_err(), "{missing} ohne Recht");
    }
    assert!(check_files(&[]).is_err());
}

#[test]
fn number_and_total_size_are_limited() {
    let many: Vec<String> = (0..MAX_FILES).map(|i| format!("share/{i}")).collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    assert!(check_files(&with(&many)).is_err());
    assert_eq!(check_files(&with(&many[CORE.len()..])), Ok(()));

    let mut files = with(&["share/gross"]);
    files[CORE.len()].size = MAX_UNPACKED;
    assert!(check_files(&files).is_err());
    // Auch ohne Überlauf beim Zusammenzählen.
    files[0].size = u64::MAX;
    assert!(check_files(&files).is_err());
}
