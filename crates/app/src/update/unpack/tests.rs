use std::process::Command;

mod list;

use sha2::{Digest, Sha256};

use super::*;
use crate::update::manifest::{CORE, FileEntry};
use crate::update::testkit::{TempDir, core_files};

const ROOT: &str = "arpeo-0.2.0-x86_64-linux";

/// Ein Eintrag für ein selbst gebautes Archiv.
struct Item {
    name: String,
    kind: u8,
    data: Vec<u8>,
    link: &'static str,
}

fn item(name: &str, kind: u8, data: &[u8]) -> Item {
    Item {
        name: name.to_owned(),
        kind,
        data: data.to_vec(),
        link: "",
    }
}

fn file(name: &str) -> Item {
    item(&format!("{ROOT}/{name}"), b'0', name.as_bytes())
}

fn folder(name: &str) -> Item {
    item(&format!("{name}/"), b'5', b"")
}

/// Ein kleines, richtiges Release.
fn release() -> Vec<Item> {
    let mut items = vec![folder(ROOT)];
    items.push(folder(&format!("{ROOT}/bin")));
    items.extend(CORE.map(file));
    items
}

/// Die Liste zu den Dateien unter dem obersten Ordner.
fn listed(items: &[Item]) -> Vec<FileEntry> {
    let prefix = format!("{ROOT}/");
    items
        .iter()
        .filter(|item| item.kind == b'0')
        .filter_map(|item| {
            let path = item.name.strip_prefix(&prefix)?;
            Some(FileEntry {
                path: path.to_owned(),
                size: item.data.len() as u64,
                sha256: Sha256::digest(&item.data).into(),
                executable: path.starts_with("bin/") || path == "install.sh",
            })
        })
        .collect()
}

/// Köpfe im Format von GNU tar.
fn tar_bytes(items: &[Item]) -> Vec<u8> {
    let mut out = Vec::new();
    for item in items {
        let mut head = [0u8; 512];
        head[..item.name.len()].copy_from_slice(item.name.as_bytes());
        head[100..108].copy_from_slice(b"0000755\0");
        head[108..116].copy_from_slice(b"0000000\0");
        head[116..124].copy_from_slice(b"0000000\0");
        head[124..136].copy_from_slice(format!("{:011o}\0", item.data.len()).as_bytes());
        head[136..148].copy_from_slice(b"00000000000\0");
        head[148..156].fill(b' ');
        head[156] = item.kind;
        head[157..157 + item.link.len()].copy_from_slice(item.link.as_bytes());
        head[257..265].copy_from_slice(b"ustar  \0");
        let sum: u32 = head.iter().map(|&b| u32::from(b)).sum();
        head[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
        out.extend_from_slice(&head);
        out.extend_from_slice(&item.data);
        out.resize(out.len().next_multiple_of(512), 0);
    }
    out.resize(out.len() + 1024, 0);
    out
}

fn manifest(archive: &Path) -> Manifest {
    let bytes = std::fs::read(archive).unwrap();
    Manifest {
        version: "0.2.0".parse().unwrap(),
        file: format!("{ROOT}.tar.zst"),
        size: bytes.len() as u64,
        sha256: Sha256::digest(&bytes).into(),
        project_format: 4,
        notes: String::new(),
        files: core_files(),
    }
}

/// Packt `tar` mit `zstd` in `dir`.
fn packed(dir: &TempDir, tar: &[u8]) -> (PathBuf, Manifest) {
    let plain = dir.path().join("a.tar");
    std::fs::write(&plain, tar).unwrap();
    let archive = dir.path().join("a.tar.zst");
    let status = Command::new("zstd")
        .args(["-q", "-f", "-o"])
        .arg(&archive)
        .arg(&plain)
        .status()
        .expect("die Tests brauchen zstd");
    assert!(status.success());
    let manifest = manifest(&archive);
    (archive, manifest)
}

fn refused(items: &[Item]) -> UnpackError {
    let dir = TempDir::new("refused");
    let (archive, manifest) = packed(&dir, &tar_bytes(items));
    let into = dir.path().join("staging");
    let result = unpack(&archive, &into, &manifest);
    assert!(!into.exists(), "nach einem Fehler bleibt nichts liegen");
    result.expect_err("abgelehnt")
}

#[test]
fn an_archive_of_tar_itself_is_unpacked() {
    let dir = TempDir::new("good");
    let stage = dir.path().join(ROOT);
    for name in CORE {
        let path = stage.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, name).unwrap();
        std::fs::set_permissions(&path, Permissions::from_mode(0o600)).unwrap();
    }
    let archive = dir.path().join("a.tar.zst");
    // Beide Formate, die `tar` mit einfachen Köpfen schreibt.
    for format in ["--format=ustar", "--format=gnu"] {
        let status = Command::new("tar")
            .args(["--zstd", format, "--owner=0", "--group=0", "-C"])
            .arg(dir.path())
            .arg("-cf")
            .arg(&archive)
            .arg(ROOT)
            .status()
            .unwrap();
        assert!(status.success());

        let into = dir.path().join(format).join("staging");
        let root = unpack(&archive, &into, &manifest(&archive)).unwrap();
        assert_eq!(root, into.join(ROOT));
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o7777;
        assert_eq!(mode(&into), 0o700);
        assert_eq!(mode(&root.join("bin")), 0o755);
        assert_eq!(mode(&root.join("bin/arpeo")), 0o755);
        assert_eq!(mode(&root.join("install.sh")), 0o755);
        for name in CORE {
            assert_eq!(std::fs::read_to_string(root.join(name)).unwrap(), name);
        }
        assert_eq!(std::fs::read_dir(&into).unwrap().count(), 1);
    }
}

#[test]
fn the_hand_made_archive_is_accepted_too() {
    let dir = TempDir::new("hand");
    let (archive, manifest) = packed(&dir, &tar_bytes(&release()));
    // Ein vorhandener leerer Ordner wird genommen.
    let into = dir.path().join("staging");
    std::fs::create_dir(&into).unwrap();
    unpack(&archive, &into, &manifest).unwrap();
}

#[test]
fn links_are_refused() {
    for kind in *b"12" {
        let mut items = release();
        let mut link = item(&format!("{ROOT}/share/mime/packages/arpeo.xml"), kind, b"");
        link.link = "/etc/passwd";
        items.push(link);
        assert!(matches!(refused(&items), UnpackError::Unexpected(_)));
    }
}

#[test]
fn special_files_and_extensions_of_the_format_are_refused() {
    for kind in *b"3467xgLKS" {
        let mut items = release();
        items.push(item(
            &format!("{ROOT}/share/mime/packages/arpeo.xml"),
            kind,
            b"",
        ));
        assert!(
            matches!(refused(&items), UnpackError::Unexpected(_)),
            "{}",
            char::from(kind)
        );
    }
}

#[test]
fn paths_leading_out_are_refused() {
    let outside = TempDir::new("outside");
    let absolute = outside.path().join("datei");
    for name in [
        absolute.to_str().unwrap().to_owned(),
        "../datei".to_owned(),
        format!("{ROOT}/../datei"),
        format!("{ROOT}/bin/../../datei"),
        format!("./{ROOT}/install.sh"),
        format!("{ROOT}//install.sh"),
    ] {
        let mut items = release();
        items.push(item(&name, b'0', b"x"));
        assert!(
            matches!(refused(&items), UnpackError::Unexpected(_)),
            "{name}"
        );
    }
    assert!(!absolute.exists());
}

#[test]
fn additional_files_and_folders_are_refused() {
    let extra = [
        file("bin/sh"),
        file("README"),
        folder(&format!("{ROOT}/lib")),
        folder("zweiter"),
        item("datei", b'0', b"x"),
        item("arpeo-0.3.0-x86_64-linux/bin/arpeo", b'0', b"x"),
        // Zweimal derselbe Name.
        file("bin/arpeo"),
    ];
    for one in extra {
        let name = one.name.clone();
        let mut items = release();
        items.push(one);
        assert!(
            matches!(refused(&items), UnpackError::Unexpected(_)),
            "{name}"
        );
    }
}

#[test]
fn another_top_folder_is_refused() {
    let items = [
        folder("arpeo-0.3.0-x86_64-linux"),
        item("arpeo-0.3.0-x86_64-linux/install.sh", b'0', b"x"),
    ];
    assert!(matches!(refused(&items), UnpackError::Unexpected(_)));
}

#[test]
fn an_incomplete_release_is_refused() {
    let mut items = release();
    items.retain(|i| !i.name.ends_with("plugin-host"));
    assert!(matches!(refused(&items), UnpackError::Missing(_)));
}

#[test]
fn nothing_may_follow_the_end() {
    let dir = TempDir::new("after");
    let mut tar = tar_bytes(&release());
    tar.extend(tar_bytes(&[item("datei", b'0', b"x")]));
    let (archive, manifest) = packed(&dir, &tar);
    let result = unpack(&archive, &dir.path().join("staging"), &manifest);
    assert!(matches!(result, Err(UnpackError::Unexpected(_))));
}

#[test]
fn a_cut_off_or_broken_archive_is_refused() {
    let dir = TempDir::new("cut");
    let whole = tar_bytes(&release());
    let mut wrong_sum = whole.clone();
    wrong_sum[0] ^= 1;
    for tar in [&whole[..1100], &whole[..512 * 3], &wrong_sum, b"kein tar"] {
        let (archive, manifest) = packed(&dir, tar);
        let result = unpack(&archive, &dir.path().join("staging"), &manifest);
        assert!(matches!(result, Err(UnpackError::Unexpected(_))));
    }
    let archive = dir.path().join("a.tar.zst");
    std::fs::write(&archive, b"kein zstd").unwrap();
    let result = unpack(&archive, &dir.path().join("staging"), &manifest(&archive));
    assert!(matches!(result, Err(UnpackError::Tool(_))));
}

#[test]
fn a_bomb_stops_at_the_limit() {
    let dir = TempDir::new("bomb");
    let mut items = release();
    items.push(item(
        &format!("{ROOT}/share/licenses/arpeo/LICENSE"),
        b'0',
        &vec![0; 4 * 1024 * 1024],
    ));
    let (archive, mut manifest) = packed(&dir, &tar_bytes(&items));
    assert!(manifest.size < 64 * 1024, "klein gepackt, groß entpackt");
    // Die Liste nennt die Datei klein, mehr als sie erlaubt wird nicht geschrieben.
    manifest.files = listed(&items);
    manifest.files.last_mut().unwrap().size = 10;
    let into = dir.path().join("staging");
    let result = unpack(&archive, &into, &manifest);
    assert!(matches!(result, Err(UnpackError::TooLarge)));
    assert!(!into.exists());
}

#[test]
fn size_and_hash_are_checked_first() {
    let dir = TempDir::new("hash");
    let (archive, mut manifest) = packed(&dir, &tar_bytes(&release()));
    manifest.sha256[0] ^= 1;
    let into = dir.path().join("staging");
    let result = unpack(&archive, &into, &manifest);
    assert!(matches!(
        result,
        Err(UnpackError::Verify(VerifyError::HashMismatch))
    ));
    assert!(!into.exists());
}

#[test]
fn only_an_empty_folder_of_its_own_is_used() {
    let dir = TempDir::new("full");
    let (archive, manifest) = packed(&dir, &tar_bytes(&release()));
    let full = dir.path().join("voll");
    std::fs::create_dir(&full).unwrap();
    std::fs::write(full.join("bleibt"), b"x").unwrap();
    let link = dir.path().join("link");
    let empty = dir.path().join("leer");
    std::fs::create_dir(&empty).unwrap();
    std::os::unix::fs::symlink(&empty, &link).unwrap();
    for into in [&full, &link] {
        let result = unpack(&archive, into, &manifest);
        assert!(matches!(result, Err(UnpackError::NotEmpty)));
    }
    assert!(full.join("bleibt").exists());
}
