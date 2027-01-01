//! Alles in eigenen Ordnern unter dem Temp Ordner. Die Programme sind Skripte, die nur ihre
//! Version nennen.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU32, Ordering};

use super::*;

/// Ein eigener Ordner, der Pfad enthält Leerzeichen.
pub(crate) struct Tmp(pub(crate) PathBuf);

impl Tmp {
    pub(crate) fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "arpeo update {}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir.canonicalize().unwrap())
    }

    pub(crate) fn layout(&self) -> Layout {
        Layout::new(self.0.join("prefix"))
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        // Manche Tests nehmen Schreibrechte weg.
        for dir in ["prefix/lib", "prefix/bin"] {
            let _ =
                std::fs::set_permissions(self.0.join(dir), std::fs::Permissions::from_mode(0o755));
        }
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub(crate) fn v(text: &str) -> Version {
    text.parse().unwrap()
}

pub(crate) fn write(path: &Path, text: &str, mode: u32) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

pub(crate) fn script(version: &str) -> String {
    format!("#!/bin/sh\necho \"Arpeo {version}\"\n")
}

/// Ein entpacktes Archiv der Version `version`.
pub(crate) fn bundle(tmp: &Tmp, version: &str) -> PathBuf {
    let dir = tmp.0.join(format!("arpeo-{version}-x86_64-linux"));
    for name in BINARIES {
        write(&dir.join("bin").join(name), &script(version), 0o755);
    }
    write(
        &dir.join(DESKTOP),
        "[Desktop Entry]\nName=Arpeo\nExec=arpeo %f\n",
        0o644,
    );
    write(&dir.join("install.sh"), "#!/bin/sh\n", 0o755);
    write(&dir.join("share/mime/packages/arpeo.xml"), version, 0o644);
    write(&dir.join("share/licenses/arpeo/LICENSE"), "frei", 0o644);
    dir
}

/// Das Update, wie das Programm es macht: im Hintergrund ablegen, dann umschalten.
fn upgrade(layout: &Layout, bundle: &Path, version: &Version) -> io::Result<()> {
    upgrade_with(layout, bundle, version, &mut |_| Ok(()))
}

fn upgrade_with(
    layout: &Layout,
    bundle: &Path,
    version: &Version,
    step: Hook<'_>,
) -> io::Result<()> {
    let _held = stage_with(layout, bundle, version, step)?;
    activate_with(layout, version, step)
}

/// Alle Einträge unter `dir` mit Inhalt oder Ziel, ohne die Sperren.
fn snapshot(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten() {
        let path = entry.unwrap().path();
        let shown = path.display().to_string();
        let kind = std::fs::symlink_metadata(&path).unwrap().file_type();
        if kind.is_symlink() {
            found.push(format!("{shown} -> {}", link_of(&path)));
        } else if kind.is_dir() {
            found.extend(snapshot(&path));
        } else if !shown.ends_with(".lock") {
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            found.push(format!("{shown}: {text}"));
        }
    }
    found.sort();
    found
}

pub(crate) fn installed(tmp: &Tmp, version: &str) {
    install(&tmp.layout(), &bundle(tmp, version), &v(version)).unwrap();
}

/// Eine Installation, wie `install.sh` sie bis 0.1.2 anlegte.
fn flat(tmp: &Tmp) {
    let prefix = tmp.layout().prefix;
    for name in BINARIES {
        write(&prefix.join("bin").join(name), &script("0.1.2"), 0o755);
    }
    write(
        &prefix.join(DESKTOP),
        "[Desktop Entry]\nExec=alt %f\n",
        0o644,
    );
    write(&prefix.join("share/licenses/arpeo/LICENSE"), "alt", 0o644);
    write(&prefix.join("share/arpeo/projects/a.arpeo"), "meins", 0o600);
}

/// Wie `Command::output`, für eben geschriebene Skripte.
pub(crate) fn output(command: &mut Command) -> std::process::Output {
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    spawn_written(command)
        .unwrap_or_else(|e| panic!("nicht startbar: {e}"))
        .wait_with_output()
        .unwrap()
}

/// Die Version, die der feste Pfad startet, samt Helfern neben dem Programm.
fn starts(layout: &Layout) -> String {
    let out = output(Command::new(layout.bin_link()).arg("--version"));
    assert!(out.status.success(), "{out:?}");
    let real = layout.bin_link().canonicalize().unwrap();
    for name in HELPERS {
        let helper = real.with_file_name(name);
        assert!(helper.is_file(), "{} fehlt", helper.display());
    }
    String::from_utf8_lossy(&out.stdout)
        .split_whitespace()
        .last()
        .unwrap()
        .to_owned()
}

fn link_of(path: &Path) -> String {
    std::fs::read_link(path).unwrap().display().to_string()
}

#[test]
fn a_fresh_install_uses_version_folders_and_stable_links() {
    let t = Tmp::new();
    let layout = t.layout();
    installed(&t, "0.2.0");

    assert_eq!(layout.current(), Some(v("0.2.0")));
    assert_eq!(layout.previous(), None);
    assert_eq!(
        link_of(&layout.bin_link()),
        "../lib/arpeo/current/bin/arpeo"
    );
    assert_eq!(link_of(&layout.root().join("current")), "versions/0.2.0");
    assert_eq!(starts(&layout), "0.2.0");
    let desktop = std::fs::read_to_string(layout.prefix.join(DESKTOP)).unwrap();
    let line = format!("Exec=\"{}\" %f\n", layout.bin_link().display());
    assert!(desktop.contains(&line), "{desktop}");
    assert_eq!(
        link_of(&layout.prefix.join("share/mime/packages/arpeo.xml")),
        "../../../lib/arpeo/current/share/mime/packages/arpeo.xml"
    );
}

#[test]
fn updates_keep_exactly_one_previous_version() {
    let t = Tmp::new();
    let layout = t.layout();
    for version in ["0.2.0", "0.3.0", "0.4.0"] {
        installed(&t, version);
    }

    assert_eq!(layout.current(), Some(v("0.4.0")));
    assert_eq!(layout.previous(), Some(v("0.3.0")));
    assert!(!layout.version_dir(&v("0.2.0")).exists());
    assert_eq!(starts(&layout), "0.4.0");
    let xml = layout.prefix.join("share/mime/packages/arpeo.xml");
    assert_eq!(std::fs::read_to_string(xml).unwrap(), "0.4.0");
}

#[test]
fn a_version_in_use_is_never_removed() {
    let t = Tmp::new();
    let layout = t.layout();
    installed(&t, "0.2.0");
    let running = hold(&layout, &v("0.2.0")).unwrap();
    let second = hold(&layout, &v("0.2.0")).unwrap();
    installed(&t, "0.3.0");
    installed(&t, "0.4.0");
    drop(running);
    installed(&t, "0.5.0");
    assert!(layout.exe_of(&v("0.2.0")).exists(), "die zweite läuft noch");

    drop(second);
    installed(&t, "0.6.0");
    assert!(!layout.version_dir(&v("0.2.0")).exists());
}

#[test]
fn reinstalling_the_same_version_keeps_the_previous_one() {
    let t = Tmp::new();
    let layout = t.layout();
    installed(&t, "0.2.0");
    installed(&t, "0.3.0");
    installed(&t, "0.3.0");

    assert_eq!(layout.current(), Some(v("0.3.0")));
    assert_eq!(layout.previous(), Some(v("0.2.0")));
    assert_eq!(starts(&layout), "0.3.0");
}

#[test]
fn a_flat_install_is_converted_without_touching_user_data() {
    let t = Tmp::new();
    let layout = t.layout();
    flat(&t);
    installed(&t, "0.2.0");

    assert_eq!(starts(&layout), "0.2.0");
    for name in HELPERS {
        assert!(!layout.prefix.join("bin").join(name).exists());
    }
    let license = layout.prefix.join("share/licenses/arpeo/LICENSE");
    assert_eq!(std::fs::read_to_string(license).unwrap(), "frei");
    let project = layout.prefix.join("share/arpeo/projects/a.arpeo");
    assert_eq!(std::fs::read_to_string(project).unwrap(), "meins");
}

#[test]
fn a_running_flat_instance_keeps_its_helpers() {
    let t = Tmp::new();
    let layout = t.layout();
    flat(&t);
    // Eine Shell, die auf ihre Eingabe wartet: läuft so lange, bis sie beendet wird.
    std::fs::copy("/bin/sh", layout.bin_link()).unwrap();
    let mut command = Command::new(layout.bin_link());
    command.args(["-c", "read line"]).stdin(Stdio::piped());
    let mut running = spawn_written(&mut command).unwrap();

    installed(&t, "0.2.0");
    let kept: Vec<_> = HELPERS
        .iter()
        .map(|n| std::fs::read_to_string(layout.prefix.join("bin").join(n)).unwrap())
        .collect();
    // Auch eine weitere Installation sieht den Prozess mit der ersetzten Datei noch.
    installed(&t, "0.3.0");
    let still = HELPERS
        .iter()
        .all(|n| layout.prefix.join("bin").join(n).is_file());
    running.kill().unwrap();
    running.wait().unwrap();

    assert_eq!(kept, [script("0.1.2"), script("0.1.2")]);
    assert!(still);
    installed(&t, "0.4.0");
    assert!(!layout.prefix.join("bin").join(HELPERS[0]).exists());
}

/// Bricht `run` vor dem `n`ten Schritt ab, als Absturz oder als voller Platte. `false`, wenn es
/// nicht so viele Schritte gibt.
fn broken_at(n: usize, crash: bool, run: impl FnOnce(Hook<'_>)) -> bool {
    let mut seen = 0;
    let mut hit = false;
    let mut hook = |step: Step| {
        seen += 1;
        if seen != n + 1 {
            return Ok(());
        }
        hit = true;
        if crash {
            std::panic::resume_unwind(Box::new(step));
        }
        Err(io::Error::new(ErrorKind::StorageFull, "Platte voll"))
    };
    let _ = catch_unwind(AssertUnwindSafe(|| run(&mut hook)));
    hit
}

/// Nach einem Abbruch an jeder Stelle startet der feste Pfad die alte oder die neue Version, und
/// ein neuer Versuch gelingt.
fn survives_every_interruption(prepare: impl Fn(&Tmp), old: &str) {
    for crash in [true, false] {
        for n in 0.. {
            let t = Tmp::new();
            let layout = t.layout();
            prepare(&t);
            let new = bundle(&t, "0.9.0");
            let hit = broken_at(n, crash, |step| {
                let _ = install_with(&layout, &new, &v("0.9.0"), step);
            });
            let now = starts(&layout);
            assert!(now == old || now == "0.9.0", "Schritt {n}: {now}");

            install(&layout, &new, &v("0.9.0")).unwrap();
            assert_eq!(starts(&layout), "0.9.0", "Schritt {n}");
            let left: Vec<_> = std::fs::read_dir(layout.root().join("versions"))
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .filter(|name| name.starts_with('.'))
                .collect();
            assert!(left.is_empty(), "Schritt {n}: {left:?}");
            if !hit {
                assert!(n > 5, "nur {n} Schritte");
                break;
            }
        }
    }
}

#[test]
fn an_interrupted_update_leaves_a_startable_arpeo() {
    survives_every_interruption(
        |t| {
            installed(t, "0.2.0");
            installed(t, "0.3.0");
        },
        "0.3.0",
    );
}

#[test]
fn an_interrupted_conversion_leaves_a_startable_arpeo() {
    survives_every_interruption(flat, "0.1.2");
}

#[test]
fn an_interrupted_rollback_leaves_a_startable_arpeo() {
    for crash in [true, false] {
        for n in 0.. {
            let t = Tmp::new();
            let layout = t.layout();
            installed(&t, "0.2.0");
            installed(&t, "0.3.0");
            let hit = broken_at(n, crash, |step| {
                let _ = rollback_with(&layout, step);
            });
            let now = starts(&layout);
            assert!(now == "0.2.0" || now == "0.3.0", "Schritt {n}: {now}");
            if !hit {
                assert_eq!(now, "0.2.0");
                break;
            }
        }
    }
}

#[test]
fn rollback_returns_to_the_previous_version_once() {
    let t = Tmp::new();
    let layout = t.layout();
    installed(&t, "0.2.0");
    installed(&t, "0.3.0");

    assert_eq!(rollback(&layout).unwrap(), v("0.2.0"));
    assert_eq!(starts(&layout), "0.2.0");
    assert_eq!(rollback(&layout).unwrap_err().kind(), ErrorKind::NotFound);
    assert_eq!(starts(&layout), "0.2.0");
}

#[test]
fn rollback_without_a_previous_version_changes_nothing() {
    let t = Tmp::new();
    let layout = t.layout();
    assert_eq!(rollback(&layout).unwrap_err().kind(), ErrorKind::NotFound);
    assert!(!layout.root().exists());

    installed(&t, "0.2.0");
    assert_eq!(rollback(&layout).unwrap_err().kind(), ErrorKind::NotFound);
    assert_eq!(starts(&layout), "0.2.0");
}

#[test]
fn rollback_refuses_a_broken_previous_version() {
    let t = Tmp::new();
    let layout = t.layout();
    installed(&t, "0.2.0");
    installed(&t, "0.3.0");
    std::fs::remove_file(layout.exe_of(&v("0.2.0"))).unwrap();

    assert!(rollback(&layout).is_err());
    assert_eq!(starts(&layout), "0.3.0");
}

#[test]
fn a_version_that_does_not_start_is_never_activated() {
    let cases = [
        ("#!/bin/sh\nexit 1\n", "does not start"),
        ("#!/bin/sh\necho Arpeo 7.0.0\n", "instead of 0.3.0"),
        ("", "missing"),
    ];
    for (program, why) in cases {
        let t = Tmp::new();
        let layout = t.layout();
        installed(&t, "0.2.0");
        let new = bundle(&t, "0.3.0");
        if program.is_empty() {
            std::fs::remove_file(new.join("bin").join(HELPERS[1])).unwrap();
        } else {
            write(&new.join("bin/arpeo"), program, 0o755);
        }

        let error = install(&layout, &new, &v("0.3.0")).unwrap_err().to_string();
        assert!(error.contains(why) || program.is_empty(), "{error}");
        assert_eq!(starts(&layout), "0.2.0");
        assert!(!layout.version_dir(&v("0.3.0")).exists());
    }
}

/// Root darf trotzdem schreiben, dann sagt der Test nichts.
fn read_only(dir: &Path) -> bool {
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o555)).unwrap();
    File::create(dir.join("probe")).is_err()
}

#[test]
fn missing_write_access_leaves_the_old_install() {
    for locked in ["lib", "bin"] {
        let t = Tmp::new();
        let layout = t.layout();
        flat(&t);
        std::fs::create_dir_all(layout.prefix.join("lib")).unwrap();
        if !read_only(&layout.prefix.join(locked)) {
            return;
        }
        let result = install(&layout, &bundle(&t, "0.2.0"), &v("0.2.0"));
        assert_eq!(
            result.unwrap_err().kind(),
            ErrorKind::PermissionDenied,
            "{locked}"
        );
        assert_eq!(starts(&layout), "0.1.2");
    }
}

#[test]
fn a_second_installer_waits_and_then_gives_up() {
    let t = Tmp::new();
    let layout = t.layout();
    installed(&t, "0.2.0");
    installed(&t, "0.3.0");
    let first = lock_update(&layout, LOCK_WAIT).unwrap();

    let new = bundle(&t, "0.4.0");
    let busy = install(&layout, &new, &v("0.4.0")).unwrap_err();
    assert_eq!(busy.kind(), ErrorKind::WouldBlock);
    assert_eq!(rollback(&layout).unwrap_err().kind(), ErrorKind::WouldBlock);
    assert_eq!(starts(&layout), "0.3.0");
    drop(first);
    install(&layout, &new, &v("0.4.0")).unwrap();
}

#[test]
fn activate_keeps_the_entered_path_and_links() {
    let t = Tmp::new();
    let layout = t.layout();
    installed(&t, "0.2.0");
    // So, wie die laufende Instanz den Prefix sieht, etwa über einen Link eingerichtet.
    let desktop = layout.prefix.join(DESKTOP);
    let text = std::fs::read_to_string(&desktop).unwrap();
    let entered = text.replace(layout.bin_link().to_str().unwrap(), "/eingegeben/arpeo");
    std::fs::write(&desktop, entered).unwrap();

    upgrade(&layout, &bundle(&t, "0.3.0"), &v("0.3.0")).unwrap();

    assert_eq!(starts(&layout), "0.3.0");
    assert_eq!(layout.previous(), Some(v("0.2.0")));
    let text = std::fs::read_to_string(desktop).unwrap();
    assert!(text.contains("Exec=\"/eingegeben/arpeo\" %f"), "{text}");
}

/// Ein Release darf neue Dateien bringen. Sie kommen an und gehen mit der Version wieder.
#[test]
fn every_file_of_the_bundle_arrives_and_leaves_again() {
    for from_the_app in [false, true] {
        let t = Tmp::new();
        let layout = t.layout();
        installed(&t, "0.2.0");
        let new = bundle(&t, "0.3.0");
        write(&new.join("bin/extra-helfer"), "#!/bin/sh\n", 0o755);
        write(&new.join("share/arpeo/neu/preset.json"), "{}", 0o644);
        write(
            &new.join("share/arpeo/neu/werkzeug.sh"),
            "#!/bin/sh\n",
            0o755,
        );
        if from_the_app {
            upgrade(&layout, &new, &v("0.3.0")).unwrap();
        } else {
            install(&layout, &new, &v("0.3.0")).unwrap();
        }

        let dir = layout.version_dir(&v("0.3.0"));
        let mode = |file: &str| {
            std::fs::metadata(dir.join(file))
                .unwrap()
                .permissions()
                .mode()
                & 0o777
        };
        assert_eq!(mode("bin/extra-helfer"), 0o755);
        assert_eq!(mode("share/arpeo/neu/preset.json"), 0o644);
        assert_eq!(mode("share/arpeo/neu/werkzeug.sh"), 0o755);
        let preset = layout.prefix.join("share/arpeo/neu/preset.json");
        assert_eq!(std::fs::read_to_string(&preset).unwrap(), "{}");

        // Zurück: die Vorversion kennt die Dateien nicht.
        rollback(&layout).unwrap();
        assert!(preset.symlink_metadata().is_err(), "kein toter Link");
        assert!(!layout.prefix.join("share/arpeo").exists());
        // Und vorwärts in eine Version ohne sie.
        install(&layout, &new, &v("0.3.0")).unwrap();
        installed(&t, "0.4.0");
        assert!(preset.symlink_metadata().is_err());
    }
}

#[test]
fn going_back_to_a_version_without_share_leaves_no_dead_links() {
    let t = Tmp::new();
    let layout = t.layout();
    installed(&t, "0.2.0");
    installed(&t, "0.3.0");
    std::fs::remove_dir_all(layout.version_dir(&v("0.2.0")).join("share")).unwrap();

    rollback(&layout).unwrap();

    let entry = layout.prefix.join(DESKTOP);
    assert!(entry.symlink_metadata().is_err());
}

#[test]
fn an_upgrade_never_goes_back() {
    let t = Tmp::new();
    let layout = t.layout();
    installed(&t, "0.2.0");
    installed(&t, "0.4.0");

    upgrade(&layout, &bundle(&t, "0.3.0"), &v("0.3.0")).unwrap();

    assert_eq!(layout.current(), Some(v("0.4.0")));
    assert_eq!(layout.previous(), Some(v("0.2.0")));
}

#[test]
fn an_interrupted_upgrade_leaves_a_startable_arpeo() {
    for crash in [true, false] {
        for n in 0.. {
            let t = Tmp::new();
            let layout = t.layout();
            installed(&t, "0.2.0");
            let new = bundle(&t, "0.9.0");
            let hit = broken_at(n, crash, |step| {
                let _ = upgrade_with(&layout, &new, &v("0.9.0"), step);
            });
            let now = starts(&layout);
            assert!(now == "0.2.0" || now == "0.9.0", "Schritt {n}: {now}");
            upgrade(&layout, &new, &v("0.9.0")).unwrap();
            assert_eq!(starts(&layout), "0.9.0", "Schritt {n}");
            if !hit {
                break;
            }
        }
    }
}

#[test]
fn a_linked_bin_folder_gets_an_absolute_link() {
    let t = Tmp::new();
    let layout = t.layout();
    let elsewhere = t.0.join("woanders/tief");
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::fs::create_dir_all(&layout.prefix).unwrap();
    symlink(&elsewhere, layout.prefix.join("bin")).unwrap();
    installed(&t, "0.2.0");

    assert_eq!(starts(&layout), "0.2.0");
    assert!(std::fs::read_link(layout.bin_link()).unwrap().is_absolute());
}

#[test]
fn the_exec_line_escapes_like_the_desktop_specification() {
    assert_eq!(
        exec_line("/a b/$x/100%/\"q\""),
        "Exec=\"/a b/\\\\$x/100%%/\\\\\"q\\\\\"\" %f"
    );
}

#[test]
fn the_kind_of_install_follows_the_path() {
    let t = Tmp::new();
    let layout = t.layout();
    let home = &t.0;
    installed(&t, "0.2.0");
    let exe = layout.exe_of(&v("0.2.0"));
    let managed = InstallKind::Managed {
        layout: layout.clone(),
        version: v("0.2.0"),
    };
    assert_eq!(detect(&exe, home), managed);
    let replaced = PathBuf::from(format!("{} (deleted)", exe.display()));
    assert_eq!(detect(&replaced, home), managed);

    let old = t.0.join("alt");
    std::fs::create_dir_all(old.join("share/licenses/arpeo")).unwrap();
    assert_eq!(
        detect(&old.join("bin/arpeo"), home),
        InstallKind::Flat { prefix: old }
    );
    let check = |path: &str, home: &str, kind| {
        assert_eq!(detect(Path::new(path), Path::new(home)), kind, "{path}");
    };
    check("/usr/bin/arpeo", "/home/x", InstallKind::Pacman);
    check(
        "/home/x/src/target/release/arpeo",
        "/home/x",
        InstallKind::Developer,
    );
    check(
        "/home/target/bin/arpeo",
        "/home/target",
        InstallKind::Unknown,
    );
    check("/opt/arpeo/arpeo", "/home/x", InstallKind::Unknown);
    check(
        "/x/lib/arpeo/versions/nix/bin/arpeo",
        "/home/x",
        InstallKind::Unknown,
    );
}

#[test]
fn only_version_numbers_name_folders() {
    for good in ["0.1.2", "10.0.0-rc.1", "1.2.3-beta-2"] {
        assert_eq!(v(good).to_string(), good);
    }
    for bad in [
        "",
        "1.2",
        "1.2.3.4",
        "a.b.c",
        "1.2.3-",
        "1.2.3-/..",
        "1.2.3/..",
        "..",
    ] {
        assert!(bad.parse::<Version>().is_err(), "{bad}");
    }
}

/// `arpeo --install=<prefix>` aus einer flachen Installation darf nie den ganzen Prefix für ein
/// Archiv halten.
#[test]
fn only_an_unpacked_archive_is_installed() {
    let t = Tmp::new();
    let layout = t.layout();
    flat(&t);
    write(&layout.prefix.join("share/fremd/daten"), "meins", 0o600);
    let good = bundle(&t, "0.2.0");
    let inside = layout.prefix.join("arpeo-0.2.0-x86_64-linux");
    std::fs::create_dir_all(inside.parent().unwrap()).unwrap();
    assert!(
        Command::new("cp")
            .arg("-a")
            .arg(&good)
            .arg(&inside)
            .status()
            .unwrap()
            .success()
    );
    let renamed = t.0.join("arpeo");
    assert!(
        Command::new("cp")
            .arg("-a")
            .arg(&good)
            .arg(&renamed)
            .status()
            .unwrap()
            .success()
    );
    let partial = t.0.join("halb/arpeo-0.2.0-x86_64-linux");
    std::fs::create_dir_all(partial.parent().unwrap()).unwrap();
    assert!(
        Command::new("cp")
            .arg("-a")
            .arg(&good)
            .arg(&partial)
            .status()
            .unwrap()
            .success()
    );
    std::fs::remove_file(partial.join("install.sh")).unwrap();
    let before = snapshot(&layout.prefix);

    for bundle in [&layout.prefix, &inside, &renamed, &partial] {
        let refused = install(&layout, bundle, &v("0.2.0")).unwrap_err();
        assert_eq!(
            refused.kind(),
            ErrorKind::InvalidInput,
            "{}",
            bundle.display()
        );
        assert!(stage(&layout, bundle, &v("0.2.0")).is_err());
    }
    // Auch das Ziel darf nicht im Archiv liegen.
    let within = Layout::new(good.join("prefix"));
    assert!(install(&within, &good, &v("0.2.0")).is_err());
    assert!(!within.prefix.exists());
    assert_eq!(snapshot(&layout.prefix), before);
}

#[test]
fn the_archive_is_never_the_home_folder() {
    let t = Tmp::new();
    let layout = t.layout();
    let good = bundle(&t, "0.2.0");
    check_bundle(&layout, &good, &v("0.2.0"), Some(&t.0)).unwrap();
    assert!(check_bundle(&layout, &good, &v("0.2.0"), Some(&good)).is_err());
}

#[test]
fn foreign_files_in_the_target_stop_the_install() {
    type Put = fn(&Path);
    let cases: [(&str, Put); 7] = [
        ("bin/arpeo", |p| write(p, "fremd", 0o755)),
        ("bin/arpeo", |p| {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            symlink("/usr/bin/true", p).unwrap();
        }),
        (DESKTOP, |p| write(p, "mein Eintrag", 0o644)),
        ("share/mime/packages/arpeo.xml", |p| {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            symlink("/etc/hostname", p).unwrap();
        }),
        ("share/licenses", |p| {
            write(p, "eine Datei, kein Ordner", 0o644)
        }),
        ("lib/arpeo/notizen.txt", |p| write(p, "meins", 0o644)),
        ("lib/arpeo/versions/0.2.0/fremd", |p| {
            write(p, "meins", 0o644)
        }),
    ];
    for (path, put) in cases {
        let t = Tmp::new();
        let layout = t.layout();
        put(&layout.prefix.join(path));
        let before = snapshot(&layout.prefix);

        let refused = install(&layout, &bundle(&t, "0.2.0"), &v("0.2.0")).unwrap_err();

        assert_eq!(
            refused.kind(),
            ErrorKind::AlreadyExists,
            "{path}: {refused}"
        );
        assert!(
            refused.to_string().contains("does not belong to Arpeo"),
            "{refused}"
        );
        assert_eq!(snapshot(&layout.prefix), before, "{path}");
    }
}

/// Auch beim Update aus dem Programm: erst abbrechen, dann gar nichts ändern.
#[test]
fn a_replaced_entry_stops_the_update() {
    let t = Tmp::new();
    let layout = t.layout();
    installed(&t, "0.2.0");
    let entry = layout.prefix.join(DESKTOP);
    let new = bundle(&t, "0.3.0");
    let held = stage(&layout, &new, &v("0.3.0")).unwrap();
    std::fs::remove_file(&entry).unwrap();
    std::fs::write(&entry, "mein Eintrag").unwrap();
    let before = snapshot(&layout.prefix);

    assert!(stage(&layout, &new, &v("0.3.0")).is_err());
    let refused = activate(&layout, &v("0.3.0")).unwrap_err();

    assert_eq!(refused.kind(), ErrorKind::AlreadyExists, "{refused}");
    assert_eq!(snapshot(&layout.prefix), before);
    drop(held);
}

/// Wer `share` nachträglich verschiebt und verlinkt, behält seine Updates: die eigenen Links
/// bleiben erkennbar und werden neu gesetzt.
#[test]
fn a_share_folder_moved_later_still_updates() {
    let t = Tmp::new();
    let layout = t.layout();
    installed(&t, "0.2.0");
    let elsewhere = t.0.join("dotfiles/tief/share");
    std::fs::create_dir_all(elsewhere.parent().unwrap()).unwrap();
    std::fs::rename(layout.prefix.join("share"), &elsewhere).unwrap();
    symlink(&elsewhere, layout.prefix.join("share")).unwrap();

    upgrade(&layout, &bundle(&t, "0.3.0"), &v("0.3.0")).unwrap();

    assert_eq!(starts(&layout), "0.3.0");
    let xml = layout.prefix.join("share/mime/packages/arpeo.xml");
    assert_eq!(std::fs::read_to_string(xml).unwrap(), "0.3.0");
}

#[test]
fn a_foreign_version_folder_is_never_removed() {
    let t = Tmp::new();
    let layout = t.layout();
    let foreign = layout.version_dir(&v("0.0.1")).join("daten");
    installed(&t, "0.2.0");
    write(&foreign, "meins", 0o644);
    installed(&t, "0.3.0");
    installed(&t, "0.4.0");
    assert!(foreign.exists());
}

#[test]
fn a_staged_version_waits_for_the_switch() {
    let t = Tmp::new();
    let layout = t.layout();
    installed(&t, "0.2.0");
    let held = stage(&layout, &bundle(&t, "0.5.0"), &v("0.5.0")).unwrap();
    assert_eq!(starts(&layout), "0.2.0", "Ablegen schaltet nicht um");

    // Andere Installationen räumen sie nicht weg.
    installed(&t, "0.3.0");
    installed(&t, "0.4.0");
    activate(&layout, &v("0.5.0")).unwrap();
    assert_eq!(starts(&layout), "0.5.0");
    drop(held);

    let missing = activate(&layout, &v("0.9.0")).unwrap_err();
    assert_eq!(missing.kind(), ErrorKind::NotFound, "{missing}");
}
