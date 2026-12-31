//! `packaging/bundle.sh` und `packaging/manifest.py` passen zum Client: was sie bauen, liest und
//! entpackt er, und was er ablehnt, bauen sie nicht.

use std::ffi::OsStr;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use super::manifest::{Manifest, manifest_name};
use super::testkit::TempDir;
use super::unpack::unpack;

const VERSION: &str = "9.9.9";
const ROOT: &str = "arpeo-9.9.9-x86_64-linux";
const FILES: [&str; 7] = [
    "bin/arpeo",
    "bin/rustdaw-plugin-scan",
    "bin/rustdaw-plugin-host",
    "install.sh",
    "LICENSE",
    "share/icons/hicolor/scalable/mimetypes/application-x-arpeo.svg",
    // Mit dem Ordner davor länger als die 100 Zeichen des Namensfelds von tar.
    "share/arpeo/presets/effekte/ein-ziemlich-langer-ordnername/noch-ein-langer-ordnername/preset.json",
];
/// Wie `bundle.sh` packt.
const TAR: [&str; 4] = ["--zstd", "--format=ustar", "--owner=0", "--group=0"];

fn packaging(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../packaging")
        .join(name)
}

/// `None` ohne `python3`, dann ist hier nichts zu prüfen.
fn manifest_py(args: &[&OsStr]) -> Option<Output> {
    let output = Command::new("python3")
        .arg("-I")
        .arg(packaging("manifest.py"))
        .args(args)
        .output();
    if output.is_err() {
        eprintln!("ohne python3 nicht geprüft");
    }
    output.ok()
}

fn lay(root: &Path, name: &str) {
    let path = root.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, name).unwrap();
    let mode = if name.starts_with("bin/") || name == "install.sh" {
        0o755
    } else {
        0o644
    };
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
}

/// Packt den Ordner `ROOT` in `dir`.
fn pack(dir: &Path) -> PathBuf {
    let archive = dir.join(format!("{ROOT}.tar.zst"));
    let status = Command::new("tar")
        .args(TAR)
        .arg("-C")
        .arg(dir)
        .arg("-cf")
        .arg(&archive)
        .arg(ROOT)
        .status()
        .unwrap();
    assert!(status.success());
    archive
}

fn write(archive: &Path) -> Option<Output> {
    manifest_py(&["write".as_ref(), archive.as_os_str(), VERSION.as_ref()])
}

#[test]
fn what_bundle_sh_builds_is_read_and_unpacked() {
    let script = std::fs::read_to_string(packaging("bundle.sh")).unwrap();
    let line = script.lines().find(|l| l.starts_with("tar ")).unwrap();
    assert!(
        line.starts_with(&format!("tar {} ", TAR.join(" "))),
        "{line}"
    );

    let dir = TempDir::new("bundle");
    for name in FILES {
        lay(&dir.path().join(ROOT), name);
    }
    let archive = pack(dir.path());
    let Some(written) = write(&archive) else {
        return;
    };
    assert!(written.status.success(), "{written:?}");

    let version = VERSION.parse().unwrap();
    let path = dir.path().join(manifest_name(&version));
    let manifest = Manifest::parse(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(manifest.version, version);
    assert_eq!(manifest.project_format, crate::project_file::VERSION);
    let mut listed: Vec<&str> = manifest.files.iter().map(|f| f.path.as_str()).collect();
    listed.sort_unstable();
    let mut expected = FILES.to_vec();
    expected.sort_unstable();
    assert_eq!(listed, expected);
    for file in &manifest.files {
        assert_eq!(file.size, file.path.len() as u64);
        let program = file.path.starts_with("bin/") || file.path == "install.sh";
        assert_eq!(file.executable, program, "{}", file.path);
    }
    let root = unpack(&archive, &dir.path().join("staging"), &manifest).unwrap();
    for name in FILES {
        assert_eq!(std::fs::read_to_string(root.join(name)).unwrap(), name);
    }

    let check = || {
        let args = [
            "check".as_ref(),
            path.as_os_str(),
            archive.as_os_str(),
            VERSION.as_ref(),
        ];
        manifest_py(&args).unwrap().status.success()
    };
    assert!(check());
    // Eine Liste, die nicht zum Archiv passt, fällt auf.
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, text.replace("\"LICENSE\"", "\"README\"")).unwrap();
    assert!(!check());
}

#[test]
fn a_bundle_the_client_would_refuse_gets_no_manifest() {
    for bad in [
        "lib/x.so",
        "setup.sh",
        "share/.versteckt",
        "share/arpeo/a b",
        "bin/Arpeo",
    ] {
        let dir = TempDir::new("badbundle");
        for name in FILES.iter().chain([&bad]) {
            lay(&dir.path().join(ROOT), name);
        }
        let Some(written) = write(&pack(dir.path())) else {
            return;
        };
        assert!(!written.status.success(), "{bad}");
    }

    let dir = TempDir::new("nocore");
    for name in &FILES[1..] {
        lay(&dir.path().join(ROOT), name);
    }
    let Some(written) = write(&pack(dir.path())) else {
        return;
    };
    assert!(!written.status.success(), "ohne bin/arpeo");

    let dir = TempDir::new("linked");
    for name in FILES {
        lay(&dir.path().join(ROOT), name);
    }
    std::os::unix::fs::symlink("arpeo", dir.path().join(ROOT).join("bin/link")).unwrap();
    let written = write(&pack(dir.path())).unwrap();
    assert!(!written.status.success(), "mit Link");
}

#[test]
fn the_difference_to_the_previous_list_is_shown() {
    let dir = TempDir::new("diff");
    let list = |name: &str, files: &str| {
        let path = dir.path().join(name);
        std::fs::write(&path, format!("{{\"files\":[{files}]}}")).unwrap();
        path
    };
    let file = |path: &str, size: u32, sha: &str, executable: bool| {
        format!(
            "{{\"path\":\"{path}\",\"size\":{size},\"sha256\":\"{sha}\",\"executable\":{executable}}}"
        )
    };
    let old = list(
        "alt",
        &[
            file("bin/arpeo", 10, "a", true),
            file("share/weg", 1, "a", false),
            file("LICENSE", 2, "a", false),
        ]
        .join(","),
    );
    let new = list(
        "neu",
        &[
            file("bin/arpeo", 12, "b", true),
            file("share/dazu", 3, "a", true),
            file("LICENSE", 2, "a", false),
        ]
        .join(","),
    );
    let diff = |old: &OsStr| manifest_py(&["diff".as_ref(), old, new.as_os_str()]);
    let Some(output) = diff(old.as_os_str()) else {
        return;
    };
    let text = String::from_utf8(output.stdout).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(
        lines,
        [
            "~ bin/arpeo: 10 -> 12 Byte",
            "+ share/dazu: 3 Byte, ausführbar",
            "- share/weg",
            "1 unverändert",
        ]
    );
    // Ohne vorige Liste ist alles neu.
    let text = String::from_utf8(diff("-".as_ref()).unwrap().stdout).unwrap();
    assert_eq!(text.lines().filter(|l| l.starts_with("+ ")).count(), 3);
}
