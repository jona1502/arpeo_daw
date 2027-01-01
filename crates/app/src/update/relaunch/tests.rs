//! Die "neuen Versionen" sind Skripte, nichts davon öffnet ein Fenster.

use std::path::PathBuf;
use std::time::Duration;

use super::super::install::tests::{Tmp, bundle, installed, output, v, write};
use super::super::install::{Layout, install};
use super::*;

const WAIT: Duration = Duration::from_secs(20);

/// Installiert 0.2.0 und dann 0.3.0, dessen `arpeo` nach `--version` noch `start` ausführt.
fn updated(t: &Tmp, start: &str) -> Layout {
    installed(t, "0.2.0");
    let new = bundle(t, "0.3.0");
    write(
        &new.join("bin/arpeo"),
        &format!("#!/bin/sh\n[ \"$1\" = --version ] && {{ echo Arpeo 0.3.0; exit; }}\n{start}\n"),
        0o755,
    );
    install(&t.layout(), &new, &v("0.3.0")).unwrap();
    t.layout()
}

/// Schreibt die Argumente neben die Datei für "bereit" und legt sie an.
const READY: &str = "f=${1#--restarted=}; printf '%s\\n' \"$@\" > \"${f%/*}/args\"; : > \"$f\"";

#[test]
fn a_new_version_that_reports_ready_stays() {
    let t = Tmp::new();
    let layout = updated(&t, READY);
    let project = Path::new("/m/Mein Song.arpeo");

    let outcome = watch(&layout, &v("0.2.0"), Some(project), WAIT);

    assert_eq!(outcome, Outcome::Ready);
    assert_eq!(layout.current(), Some(v("0.3.0")));
    assert_eq!(layout.previous(), Some(v("0.2.0")));
    let args = std::fs::read_to_string(layout.root().join("args")).unwrap();
    assert!(args.ends_with("--\n/m/Mein Song.arpeo\n"), "{args}");
    let left = std::fs::read_dir(layout.root()).unwrap().any(|e| {
        e.unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with("ready-")
    });
    assert!(!left);
}

#[test]
fn a_new_version_that_ends_first_is_rolled_back() {
    for start in ["exit 1", "exit 0", "kill -SEGV $$"] {
        let t = Tmp::new();
        let layout = updated(&t, start);

        let outcome = watch(&layout, &v("0.2.0"), None, WAIT);

        assert_eq!(outcome, Outcome::Failed(v("0.3.0")), "{start}");
        assert_eq!(layout.current(), Some(v("0.2.0")), "{start}");
        assert_eq!(layout.previous(), None, "{start}");
        let out = output(&mut Command::new(layout.bin_link()));
        assert_eq!(out.stdout, b"Arpeo 0.2.0\n", "{start}");
    }
}

#[test]
fn a_hanging_new_version_is_stopped_and_rolled_back() {
    let t = Tmp::new();
    let layout = updated(&t, "exec sleep 60");
    let start = Instant::now();

    let outcome = watch(&layout, &v("0.2.0"), None, Duration::from_millis(300));

    assert_eq!(outcome, Outcome::Failed(v("0.3.0")));
    assert!(start.elapsed() < WAIT);
    assert_eq!(layout.current(), Some(v("0.2.0")));
}

#[test]
fn without_a_switch_nothing_is_watched() {
    let t = Tmp::new();
    installed(&t, "0.2.0");
    let outcome = watch(&t.layout(), &v("0.2.0"), None, WAIT);
    assert_eq!(outcome, Outcome::Unchanged);
}

#[test]
fn a_restart_is_asked_for_once_and_carries_the_project() {
    let restart = Restart::default();
    let updater = restart.clone();
    assert_eq!(restart.take(), None);
    updater.request(Some(Path::new("/m/x.arpeo")));
    assert_eq!(restart.take(), Some(Some(PathBuf::from("/m/x.arpeo"))));
    assert_eq!(restart.take(), None);
}

#[test]
fn ready_never_overwrites_a_file() {
    let t = Tmp::new();
    let file = t.0.join("ready-1");
    signal_ready(&file);
    assert!(file.exists());
    std::fs::write(&file, "da").unwrap();
    signal_ready(&file);
    assert_eq!(std::fs::read_to_string(file).unwrap(), "da");
}
