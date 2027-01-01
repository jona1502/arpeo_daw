use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::*;

/// Ein Ordner, der auf jeder Plattform absolut ist.
fn cwd() -> PathBuf {
    std::env::temp_dir()
}

fn open(args: &[&str]) -> Option<PathBuf> {
    file_to_open(args.iter().map(OsString::from), &cwd())
}

/// Wie ein Pfad aus der Adresse auf dieser Plattform ankommt.
fn from(path: &str) -> Option<PathBuf> {
    Some(cwd().join(Path::new(path)))
}

#[test]
fn without_a_path_nothing_is_opened() {
    assert_eq!(open(&[]), None);
    assert_eq!(open(&["--mock"]), None);
    assert_eq!(open(&["--mock", ""]), None);
}

#[test]
fn the_first_path_wins_and_flags_are_skipped() {
    assert_eq!(open(&["--mock", "a.arpeo", "b.arpeo"]), from("a.arpeo"));
    assert_eq!(
        open(&["Mein Lied.arpeo", "--mock"]),
        from("Mein Lied.arpeo")
    );
    assert_eq!(open(&["--", "-x.arpeo"]), from("-x.arpeo"));
}

#[test]
fn an_absolute_path_stays() {
    let path = cwd().join("x.arpeo");
    assert_eq!(open(&[path.to_str().unwrap()]), Some(path));
}

#[cfg(unix)]
#[test]
fn a_file_url_is_decoded() {
    let expected = Some(PathBuf::from("/m/Mein Lied/Übung #1 100%.arpeo"));
    let encoded = "file:///m/Mein%20Lied/%C3%9Cbung%20%231%20100%25.arpeo";
    assert_eq!(open(&[encoded]), expected);
    assert_eq!(
        open(&[&encoded.replace("file://", "FILE://localhost")]),
        expected
    );
    // Ohne Kodierung, und ein % ohne zwei Ziffern bleibt stehen.
    assert_eq!(
        open(&["file:///m/a b/50%.arpeo"]),
        Some(PathBuf::from("/m/a b/50%.arpeo"))
    );
    assert_eq!(open(&["file:///m/%zz%2"]), Some(PathBuf::from("/m/%zz%2")));
}

#[cfg(windows)]
#[test]
fn a_file_url_with_a_drive_is_decoded() {
    assert_eq!(
        open(&["file:///C:/Mein%20Lied/x.arpeo"]),
        Some(PathBuf::from("C:/Mein Lied/x.arpeo"))
    );
}

#[cfg(unix)]
#[test]
fn a_path_that_is_no_text_is_kept_as_it_is() {
    use std::os::unix::ffi::OsStringExt;
    let raw = OsString::from_vec(b"/m/\xff.arpeo".to_vec());
    assert_eq!(
        file_to_open([raw.clone()], &cwd()),
        Some(PathBuf::from(raw.clone()))
    );
    assert_eq!(open(&["file:///m/%FF.arpeo"]), Some(PathBuf::from(raw)));
}

#[test]
fn a_switch_gives_its_value_only_before_the_separator() {
    let get = |args: &[&str]| {
        let args: Vec<_> = args.iter().map(OsString::from).collect();
        switch(&args, "--restarted")
    };
    assert_eq!(get(&["a.arpeo"]), None);
    assert_eq!(get(&["--restarted-too"]), None);
    assert_eq!(get(&["--restarted"]), Some(OsString::new()));
    assert_eq!(
        get(&["--mock", "--restarted=/a b/=x"]),
        Some(OsString::from("/a b/=x"))
    );
    assert_eq!(get(&["--", "--restarted=/x"]), None);
}
