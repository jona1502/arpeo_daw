//! `packaging/install.sh` mit dem echten `arpeo` in einem eigenen Ordner. HOME, XDG und die
//! Anzeige sind umgebogen, kein Aufruf hier öffnet ein Fenster.

#![cfg(all(feature = "gui", target_os = "linux"))]

use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

const ARPEO: &str = env!("CARGO_BIN_EXE_arpeo");
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Solange ein anderer Test startet, kann ein eben geschriebenes Skript noch als offen gelten.
fn spawn(command: &mut Command) -> std::process::Child {
    loop {
        match command.spawn() {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(Duration::from_millis(20));
            }
            other => return other.unwrap(),
        }
    }
}

struct Tmp(PathBuf);

impl Tmp {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        // Neben dem Binary, nicht in /tmp: es ist im Debug Bau über ein Gigabyte groß, und
        // /tmp liegt oft im Arbeitsspeicher.
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
            "arpeo install sh {}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir.canonicalize().unwrap())
    }

    fn prefix(&self) -> PathBuf {
        self.0.join("mein home/.local")
    }

    fn command(&self, program: impl AsRef<std::ffi::OsStr>) -> Command {
        let mut command = Command::new(program);
        command
            .env("HOME", &self.0)
            .env("XDG_CONFIG_HOME", self.0.join("config"))
            .env("XDG_DATA_HOME", self.0.join("data"))
            .env("XDG_CACHE_HOME", self.0.join("cache"))
            .env("XDG_RUNTIME_DIR", self.0.join("run"))
            .env("RUSTDAW_MOCK", "1")
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_DISPLAY");
        command
    }

    fn run(&self, command: &mut Command) -> Output {
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = spawn(command);
        let start = Instant::now();
        while child.try_wait().unwrap().is_none() {
            if start.elapsed() > Duration::from_secs(60) {
                child.kill().unwrap();
                panic!("hängt: {command:?}");
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        child.wait_with_output().unwrap()
    }

    fn install_sh(&self, bundle: &Path, args: &[&str]) -> Output {
        let mut command = self.command("sh");
        command
            .arg(bundle.join("install.sh"))
            .args(args)
            .env("PREFIX", self.prefix());
        let out = self.run(&mut command);
        assert!(out.status.success(), "{out:?}");
        out
    }

    /// Die erste Zeile von `bin/arpeo --version` über den festen Pfad.
    fn version(&self) -> String {
        let out = self.run(
            self.command(self.prefix().join("bin/arpeo"))
                .arg("--version"),
        );
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn write(path: &Path, text: &str, mode: u32) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

/// Ein Archiv wie aus `bundle.sh`. Ohne `program` das echte `arpeo`, sonst dieses Skript.
fn bundle(tmp: &Tmp, version: &str, program: Option<&str>) -> PathBuf {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = tmp
        .0
        .join(format!("Downloads/arpeo-{version}-x86_64-linux"));
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    match program {
        Some(program) => write(&dir.join("bin/arpeo"), program, 0o755),
        None => symlink(ARPEO, dir.join("bin/arpeo")).unwrap(),
    }
    for helper in ["rustdaw-plugin-scan", "rustdaw-plugin-host"] {
        write(&dir.join("bin").join(helper), "#!/bin/sh\n", 0o755);
    }
    for (from, to) in [
        (
            "packaging/arpeo.desktop",
            "share/applications/arpeo.desktop",
        ),
        (
            "packaging/arpeo.svg",
            "share/icons/hicolor/scalable/apps/arpeo.svg",
        ),
        (
            "packaging/arpeo.svg",
            "share/icons/hicolor/scalable/mimetypes/application-x-arpeo.svg",
        ),
        ("packaging/arpeo-mime.xml", "share/mime/packages/arpeo.xml"),
        ("LICENSE", "share/licenses/arpeo/LICENSE"),
        ("LICENSE", "share/licenses/arpeo/THIRD-PARTY.txt"),
        ("packaging/install.sh", "install.sh"),
    ] {
        let to = dir.join(to);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(repo.join(from), to).unwrap();
    }
    dir
}

/// Das echte Archiv. Ohne Link auf das Programm: `current_exe` soll im Archiv liegen.
fn real_bundle(tmp: &Tmp) -> PathBuf {
    let dir = bundle(tmp, VERSION, None);
    let program = dir.join("bin/arpeo");
    std::fs::remove_file(&program).unwrap();
    if std::fs::hard_link(ARPEO, &program).is_err() {
        std::fs::copy(ARPEO, &program).unwrap();
    }
    dir
}

fn script(version: &str, rest: &str) -> String {
    format!("#!/bin/sh\n[ \"$1\" = --version ] && {{ echo Arpeo {version}; exit; }}\n{rest}\n")
}

#[test]
fn install_and_remove_with_spaces_in_the_prefix() {
    let tmp = Tmp::new();
    let prefix = tmp.prefix();
    let project = prefix.join("share/arpeo/projects/a.arpeo");
    write(&project, "meins", 0o600);
    let bundle = real_bundle(&tmp);
    // Ein späteres Release darf neue Dateien bringen, ohne dass install.sh sie kennt.
    write(&bundle.join("bin/neuer-helfer"), "#!/bin/sh\n", 0o755);
    write(&bundle.join("share/arpeo/neu/preset.json"), "{}", 0o644);

    tmp.install_sh(&bundle, &[]);
    let version = prefix.join("lib/arpeo/current");
    assert!(version.join("bin/neuer-helfer").is_file());
    let preset = prefix.join("share/arpeo/neu/preset.json");
    assert_eq!(std::fs::read_to_string(&preset).unwrap(), "{}");

    assert_eq!(tmp.version(), format!("Arpeo {VERSION}"));
    assert_eq!(
        std::fs::read_link(prefix.join("bin/arpeo")).unwrap(),
        Path::new("../lib/arpeo/current/bin/arpeo")
    );
    let desktop = std::fs::read_to_string(prefix.join("share/applications/arpeo.desktop")).unwrap();
    let exec = format!("Exec=\"{}\" %f", prefix.join("bin/arpeo").display());
    assert!(desktop.lines().any(|l| l == exec), "{desktop}");
    assert!(prefix.join("share/mime/packages/arpeo.xml").is_file());

    tmp.install_sh(&bundle, &["--remove"]);

    for gone in [
        "bin/arpeo",
        "lib/arpeo",
        "share/applications/arpeo.desktop",
        "share/mime/packages/arpeo.xml",
        "share/licenses/arpeo/LICENSE",
        "share/icons/hicolor/scalable/apps/arpeo.svg",
        "share/arpeo/neu",
    ] {
        assert!(prefix.join(gone).symlink_metadata().is_err(), "{gone}");
    }
    assert_eq!(std::fs::read_to_string(project).unwrap(), "meins");
}

#[test]
fn a_flat_install_becomes_versioned_and_rollback_works() {
    let tmp = Tmp::new();
    let prefix = tmp.prefix();
    for file in [
        "bin/arpeo",
        "bin/rustdaw-plugin-scan",
        "bin/rustdaw-plugin-host",
    ] {
        write(&prefix.join(file), "#!/bin/sh\necho alt\n", 0o755);
    }
    write(&prefix.join("share/licenses/arpeo/LICENSE"), "alt", 0o644);
    // Ohne Vorversion sagt es das und ändert nichts.
    let bundle_new = real_bundle(&tmp);
    tmp.install_sh(&bundle_new, &[]);
    assert!(!prefix.join("bin/rustdaw-plugin-host").exists());
    let exe = prefix.join("bin/arpeo");
    let out = tmp.run(tmp.command(&exe).arg("--rollback"));
    assert!(!out.status.success(), "{out:?}");
    assert!(String::from_utf8_lossy(&out.stderr).contains("no previous version"));
    assert_eq!(tmp.version(), format!("Arpeo {VERSION}"));

    // Zweiter Anlauf mit einer Vorversion darunter.
    tmp.install_sh(&bundle_new, &["--remove"]);
    let older = bundle(&tmp, "0.0.1", Some(&script("0.0.1", "")));
    let layout = rustdaw_app::update::install::Layout::new(&prefix);
    rustdaw_app::update::install::install(&layout, &older, &"0.0.1".parse().unwrap()).unwrap();
    tmp.install_sh(&bundle_new, &[]);
    let out = tmp.run(tmp.command(&exe).arg("--rollback"));
    assert!(out.status.success(), "{out:?}");
    assert_eq!(tmp.version(), "Arpeo 0.0.1");
}

#[test]
fn the_watcher_of_the_old_version_waits_for_the_new_one() {
    let tmp = Tmp::new();
    let prefix = tmp.prefix();
    tmp.install_sh(&real_bundle(&tmp), &[]);
    let ready = "for a; do case $a in --restarted=*) : >\"${a#*=}\";; *) echo \"$a\" >>\"$HOME/args\";; esac; done";
    let newer = bundle(&tmp, "99.0.0", Some(&script("99.0.0", ready)));
    let layout = rustdaw_app::update::install::Layout::new(&prefix);
    rustdaw_app::update::install::install(&layout, &newer, &"99.0.0".parse().unwrap()).unwrap();

    let old = layout.exe_of(&VERSION.parse().unwrap());
    let out = tmp.run(
        tmp.command(old)
            .args(["--watch-restart", "--", "/m/Mein Song.arpeo"]),
    );

    assert!(out.status.success(), "{out:?}");
    assert_eq!(tmp.version(), "Arpeo 99.0.0");
    let args = std::fs::read_to_string(tmp.0.join("args")).unwrap();
    assert_eq!(args, "--\n/m/Mein Song.arpeo\n");
    // Der Aufpasser hat keine Daten angelegt.
    assert!(!tmp.0.join("data").exists() && !tmp.0.join("config").exists());
}

/// Aus einer flachen Installation darf `--install` nie den Prefix selbst für ein Archiv halten.
#[test]
fn the_installed_program_does_not_take_its_prefix_for_an_archive() {
    let tmp = Tmp::new();
    let prefix = tmp.prefix();
    let program = prefix.join("bin/arpeo");
    std::fs::create_dir_all(prefix.join("bin")).unwrap();
    if std::fs::hard_link(ARPEO, &program).is_err() {
        std::fs::copy(ARPEO, &program).unwrap();
    }
    write(&prefix.join("share/licenses/arpeo/LICENSE"), "alt", 0o644);
    write(&prefix.join("share/fremd/daten"), "meins", 0o600);

    let argument = format!("--install={}", prefix.display());
    let out = tmp.run(tmp.command(&program).arg(argument));

    assert!(!out.status.success(), "{out:?}");
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.contains("will not be installed"), "{said}");
    assert!(!prefix.join("lib").exists());
    assert!(
        prefix
            .join("share/fremd/daten")
            .symlink_metadata()
            .unwrap()
            .is_file()
    );
}

#[test]
fn remove_refuses_while_arpeo_runs() {
    let tmp = Tmp::new();
    let prefix = tmp.prefix();
    let bundle = real_bundle(&tmp);
    tmp.install_sh(&bundle, &[]);
    // Ein Programm aus dem Versionsordner, das auf seine Eingabe wartet.
    let running = prefix.join(format!("lib/arpeo/versions/{VERSION}/bin/wartet"));
    std::fs::copy("/bin/sh", &running).unwrap();
    let mut child = spawn(
        Command::new(&running)
            .args(["-c", "read line"])
            .stdin(Stdio::piped()),
    );

    let mut command = tmp.command("sh");
    command
        .arg(bundle.join("install.sh"))
        .arg("--remove")
        .env("PREFIX", &prefix);
    let out = tmp.run(&mut command);
    child.kill().unwrap();
    child.wait().unwrap();

    assert!(!out.status.success(), "{out:?}");
    assert!(String::from_utf8_lossy(&out.stderr).contains("still running"));
    assert_eq!(tmp.version(), format!("Arpeo {VERSION}"));
    tmp.install_sh(&bundle, &["--remove"]);
    assert!(!prefix.join("lib/arpeo").exists());
}

#[test]
fn remove_waits_for_a_running_installation() {
    let tmp = Tmp::new();
    let prefix = tmp.prefix();
    let bundle = real_bundle(&tmp);
    tmp.install_sh(&bundle, &[]);
    let lock = std::fs::File::options()
        .append(true)
        .open(prefix.join("lib/arpeo/update.lock"))
        .unwrap();
    lock.lock().unwrap();

    let mut command = tmp.command("sh");
    command
        .arg(bundle.join("install.sh"))
        .arg("--remove")
        .env("PREFIX", &prefix)
        .stdout(Stdio::null());
    let mut child = command.spawn().unwrap();
    std::thread::sleep(Duration::from_secs(1));
    assert!(child.try_wait().unwrap().is_none(), "sollte warten");
    assert!(prefix.join("bin/arpeo").exists());
    drop(lock);

    assert!(child.wait().unwrap().success());
    assert!(!prefix.join("lib/arpeo").exists());
}

#[test]
fn remove_leaves_what_is_not_arpeos() {
    let tmp = Tmp::new();
    let prefix = tmp.prefix();
    let bundle = real_bundle(&tmp);
    tmp.install_sh(&bundle, &[]);
    let desktop = prefix.join("share/applications/arpeo.desktop");
    std::fs::remove_file(&desktop).unwrap();
    write(&desktop, "mein Eintrag", 0o644);
    let mime = prefix.join("share/mime/packages/arpeo.xml");
    std::fs::remove_file(&mime).unwrap();
    // Zeigt in ein anderes Arpeo, nicht in dieses.
    symlink(
        "/anderswo/lib/arpeo/current/share/mime/packages/arpeo.xml",
        &mime,
    )
    .unwrap();
    let helper = prefix.join("bin/rustdaw-plugin-host");
    write(&helper, "meins", 0o755);
    let foreign = prefix.join("lib/arpeo/versions/0.0.1/daten");
    write(&foreign, "meins", 0o644);

    tmp.install_sh(&bundle, &["--remove"]);

    assert_eq!(std::fs::read_to_string(&desktop).unwrap(), "mein Eintrag");
    assert!(mime.symlink_metadata().is_ok());
    assert!(helper.exists() && foreign.exists());
    assert!(prefix.join("bin/arpeo").symlink_metadata().is_err());
    assert!(
        !prefix
            .join(format!("lib/arpeo/versions/{VERSION}"))
            .exists()
    );
    let license = prefix.join("share/licenses/arpeo/LICENSE");
    assert!(license.symlink_metadata().is_err());
}
