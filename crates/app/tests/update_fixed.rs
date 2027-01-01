//! Die Bibliothek, wie sie im Programm steckt (ohne `cfg(test)`): keine Umgebungsvariable ändert,
//! wo nach Updates gefragt wird oder welchen Schlüsseln geglaubt wird.

#![cfg(all(feature = "gui", target_os = "linux"))]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use rustdaw_app::update::install::{InstallKind, Layout};
use rustdaw_app::update::port::AppUpdater;
use rustdaw_app::update::relaunch::Restart;
use rustdaw_app::update::{self, Version, releases};
use rustdaw_ui::update::{Mode, Updater};

/// Läuft nur als Kind von [`the_environment_changes_nothing`].
#[test]
#[ignore = "Kind Prozess"]
fn child() {
    let Some(dir) = std::env::var_os("ARPEO_TEST_DIR").map(PathBuf::from) else {
        return;
    };
    let kind = InstallKind::Managed {
        layout: Layout::new(dir.join("prefix")),
        version: Version::current(),
    };
    let updater = AppUpdater::new(&kind, Restart::default());
    let expected = if update::enabled() {
        Mode::Active
    } else {
        Mode::Off
    };
    assert_eq!(updater.mode(), expected);
    let _ = updater.remembered();
    // Das falsche `curl` meldet "keine Verbindung".
    assert!(updater.check().is_err());
    let asked = std::fs::read_to_string(dir.join("asked")).unwrap_or_default();
    if update::enabled() {
        assert!(asked.contains(releases::RELEASES_URL), "{asked}");
        assert!(!asked.contains("example.org"), "{asked}");
    } else {
        assert!(asked.is_empty(), "ohne Schlüssel keine Anfrage: {asked}");
    }
    std::fs::write(dir.join("done"), "ok").unwrap();
}

#[test]
fn the_environment_changes_nothing() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("fest-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("tools")).unwrap();
    let curl = dir.join("tools/curl");
    std::fs::write(
        &curl,
        "#!/bin/sh\necho \"$@\" >>\"$ARPEO_TEST_DIR/asked\"\nexit 6\n",
    )
    .unwrap();
    std::fs::set_permissions(&curl, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut tools = dir.join("tools").into_os_string();
    tools.push(":");
    tools.push(path);

    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", "child", "--ignored"])
        .env("PATH", tools)
        .env("HOME", &dir)
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("ARPEO_TEST_DIR", &dir);
    for name in ["ARPEO", "RUSTDAW"] {
        for (what, value) in [
            ("UPDATE_URL", "https://example.org/releases"),
            ("RELEASES_URL", "https://example.org/releases"),
            (
                "UPDATE_KEY",
                "RWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3",
            ),
            ("UPDATE_KEYS", "/tmp"),
            ("UPDATE", "1"),
        ] {
            command.env(format!("{name}_{what}"), value);
        }
    }
    let out = command.output().unwrap();

    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    assert!(dir.join("done").exists(), "das Kind lief nicht");
    let _ = std::fs::remove_dir_all(dir);
}
