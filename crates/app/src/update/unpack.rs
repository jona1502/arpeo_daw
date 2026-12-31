//! Das geprüfte Archiv entpacken (ADR 0100).
//!
//! Drei Stufen: `zstd` entpackt mit Größengrenze zu einer `.tar` Datei, diese Datei wird Kopf
//! für Kopf geprüft, erst dann packt `tar` aus. Danach wird nachgesehen, was wirklich da liegt.

use std::collections::HashSet;
use std::fmt;
use std::fs::{self, File, Permissions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use rustdaw_plugins::private_fs::{
    create_private_dir, create_private_dir_all, create_private_file,
};

use super::manifest::{Manifest, root_name};
use super::verify::{VerifyError, verify_archive};

/// So groß darf das entpackte Archiv höchstens werden.
pub const MAX_UNPACKED: u64 = 1024 * 1024 * 1024;

/// Die Dateien eines Release unter dem obersten Ordner, wie `packaging/bundle.sh` sie anlegt.
/// Etwas anderes darf nicht im Archiv sein: kommt dort eine Datei dazu, muss sie zuerst ein
/// Release hier erlauben.
const FILES: [&str; 10] = [
    "bin/arpeo",
    "bin/rustdaw-plugin-scan",
    "bin/rustdaw-plugin-host",
    "share/applications/arpeo.desktop",
    "share/icons/hicolor/scalable/apps/arpeo.svg",
    "share/icons/hicolor/scalable/mimetypes/application-x-arpeo.svg",
    "share/mime/packages/arpeo.xml",
    "share/licenses/arpeo/LICENSE",
    "share/licenses/arpeo/THIRD-PARTY.txt",
    "install.sh",
];
/// Ohne diese ist es kein Arpeo.
const REQUIRED: [&str; 3] = [
    "bin/arpeo",
    "bin/rustdaw-plugin-scan",
    "bin/rustdaw-plugin-host",
];

/// Warum das Archiv nicht entpackt wurde.
#[derive(Debug)]
pub enum UnpackError {
    /// Größe oder Prüfsumme stimmen nicht.
    Verify(VerifyError),
    /// Der Zielordner ist nicht leer oder kein Ordner.
    NotEmpty,
    /// Das Programm ist nicht installiert.
    MissingProgram(&'static str),
    /// `zstd` oder `tar` sind gescheitert.
    Tool(String),
    /// Entpackt wäre es zu groß.
    TooLarge,
    /// Etwas im Archiv gehört dort nicht hin.
    Unexpected(String),
    /// Eine nötige Datei fehlt.
    Missing(String),
    /// Lesen oder Schreiben ging nicht.
    Io(io::Error),
}

impl fmt::Display for UnpackError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Verify(e) => write!(f, "{e}"),
            Self::NotEmpty => f.write_str("Der Ordner zum Entpacken ist nicht leer"),
            Self::MissingProgram(name) => write!(f, "Das Programm {name} fehlt"),
            Self::Tool(why) => write!(f, "Entpacken ging nicht: {why}"),
            Self::TooLarge => f.write_str("Das Update ist entpackt zu groß"),
            Self::Unexpected(what) => write!(f, "Unerwarteter Inhalt im Update: {what}"),
            Self::Missing(what) => write!(f, "Im Update fehlt {what}"),
            Self::Io(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for UnpackError {}

impl From<io::Error> for UnpackError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<VerifyError> for UnpackError {
    fn from(e: VerifyError) -> Self {
        Self::Verify(e)
    }
}

/// Entpackt `archive` in den leeren Ordner `into`, angelegt mit 0700, und gibt den Ordner des
/// Release darin zurück. Bei einem Fehler verschwindet `into` wieder.
pub fn unpack(archive: &Path, into: &Path, manifest: &Manifest) -> Result<PathBuf, UnpackError> {
    unpack_limited(archive, into, manifest, MAX_UNPACKED)
}

fn unpack_limited(
    archive: &Path,
    into: &Path,
    manifest: &Manifest,
    limit: u64,
) -> Result<PathBuf, UnpackError> {
    verify_archive(archive, manifest)?;
    prepare(into)?;
    let result = extract(archive, into, &root_name(&manifest.version), limit);
    if result.is_err() {
        // Er war vorher leer, alles darin stammt von hier.
        let _ = fs::remove_dir_all(into);
    }
    result
}

/// Legt `into` an oder nimmt einen leeren Ordner.
fn prepare(into: &Path) -> Result<(), UnpackError> {
    match fs::symlink_metadata(into) {
        Ok(found) => {
            if !found.is_dir() || fs::read_dir(into)?.next().is_some() {
                return Err(UnpackError::NotEmpty);
            }
            fs::set_permissions(into, Permissions::from_mode(0o700))?;
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            if let Some(parent) = into.parent() {
                create_private_dir_all(parent)?;
            }
            create_private_dir(into)?;
        }
        Err(e) => return Err(e.into()),
    }
    Ok(())
}

fn extract(archive: &Path, into: &Path, root: &str, limit: u64) -> Result<PathBuf, UnpackError> {
    let tar = into.join(".arpeo.tar");
    decompress(archive, &tar, limit)?;
    check_tar(&tar, root)?;
    let mut command = Command::new("tar");
    command
        .args(["--extract", "--no-same-owner", "--no-same-permissions"])
        .arg("--keep-old-files")
        .arg("--file")
        .arg(&tar)
        .arg("--directory")
        .arg(into)
        // Sonst könnte die Umgebung weitere Schalter unterschieben.
        .env_remove("TAR_OPTIONS")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let done = command.output().map_err(|e| missing(e, "tar"))?;
    if !done.status.success() {
        return Err(UnpackError::Tool(said(&done.stderr)));
    }
    fs::remove_file(&tar)?;
    check_tree(into, root, limit)?;
    Ok(into.join(root))
}

fn missing(e: io::Error, program: &'static str) -> UnpackError {
    match e.kind() {
        io::ErrorKind::NotFound => UnpackError::MissingProgram(program),
        _ => UnpackError::Io(e),
    }
}

fn said(stderr: &[u8]) -> String {
    let start = stderr.len().saturating_sub(500);
    String::from_utf8_lossy(&stderr[start..]).trim().to_owned()
}

/// `zstd -d` nach `tar`, höchstens `limit` Byte.
fn decompress(archive: &Path, tar: &Path, limit: u64) -> Result<(), UnpackError> {
    let mut child = Command::new("zstd")
        .args(["-d", "-c", "-q", "--"])
        .arg(archive)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| missing(e, "zstd"))?;
    let mut copy = || -> Result<(), UnpackError> {
        let mut out = create_private_file(tar)?;
        let Some(mut from) = child.stdout.take() else {
            return Err(UnpackError::Tool("zstd ohne Ausgabe".to_owned()));
        };
        let mut buffer = vec![0; 64 * 1024];
        let mut total = 0;
        loop {
            let n = match from.read(&mut buffer) {
                Ok(0) => return Ok(()),
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e.into()),
            };
            total += n as u64;
            if total > limit {
                return Err(UnpackError::TooLarge);
            }
            out.write_all(&buffer[..n])?;
        }
    };
    let copied = copy();
    if copied.is_err() {
        let _ = child.kill();
    }
    let status = child.wait()?;
    copied?;
    if !status.success() {
        return Err(UnpackError::Tool(
            "zstd meldet ein kaputtes Archiv".to_owned(),
        ));
    }
    Ok(())
}

const BLOCK: u64 = 512;

/// Der Inhalt eines Feldes bis zum ersten Nullbyte.
fn field(bytes: &[u8]) -> &[u8] {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    &bytes[..end]
}

/// Eine Zahl in Oktalschreibweise, mit Leerzeichen oder Nullbytes dahinter.
fn octal(bytes: &[u8]) -> Option<u64> {
    let text = std::str::from_utf8(field(bytes)).ok()?.trim_matches(' ');
    if !text.bytes().all(|b| (b'0'..=b'7').contains(&b)) {
        return None;
    }
    u64::from_str_radix(text, 8).ok()
}

/// Ein Kopf im Archiv.
struct Header {
    name: String,
    directory: bool,
    size: u64,
}

/// Liest einen Kopf. Angenommen werden nur normale Dateien und Ordner im Format von GNU oder
/// POSIX tar. Alles, was Namen oder Größen anderswo nachliefert (`pax`, lange Namen, Lücken),
/// wird abgelehnt, damit `tar` nichts anderes sehen kann als diese Prüfung.
fn header(block: &[u8; 512]) -> Result<Header, UnpackError> {
    let bad = |why: &str| UnpackError::Unexpected(why.to_owned());
    let sum: u64 = block
        .iter()
        .enumerate()
        .map(|(i, &b)| u64::from(if (148..156).contains(&i) { b' ' } else { b }))
        .sum();
    if octal(&block[148..156]) != Some(sum) {
        return Err(bad("falsche Prüfsumme im Kopf"));
    }
    let posix = &block[257..265] == b"ustar\x0000";
    if !posix && &block[257..265] != b"ustar  \0" {
        return Err(bad("unbekanntes Format"));
    }
    let mut name = field(&block[..100]).to_vec();
    if posix {
        let prefix = field(&block[345..500]);
        if !prefix.is_empty() {
            name = [prefix, b"/", &name].concat();
        }
    }
    let name = String::from_utf8(name).map_err(|_| bad("Name ohne UTF-8"))?;
    let directory = match block[156] {
        b'0' | 0 => false,
        b'5' => true,
        _ => return Err(UnpackError::Unexpected(format!("{name} ist keine Datei"))),
    };
    let size = octal(&block[124..136]).ok_or_else(|| bad("unlesbare Größe"))?;
    Ok(Header {
        name,
        directory,
        size,
    })
}

/// Die Ordner, die zu den Dateien führen, samt dem obersten.
fn folders(root: &str) -> HashSet<String> {
    let mut all = HashSet::from([root.to_owned()]);
    for file in FILES {
        for (end, _) in file.match_indices('/') {
            all.insert(format!("{root}/{}", &file[..end]));
        }
    }
    all
}

/// Prüft jeden Eintrag, bevor `tar` etwas davon anlegt.
fn check_tar(path: &Path, root: &str) -> Result<(), UnpackError> {
    let mut tar = File::open(path)?;
    let length = tar.metadata()?.len();
    let folders = folders(root);
    let files: HashSet<String> = FILES.iter().map(|f| format!("{root}/{f}")).collect();
    let mut seen = HashSet::new();
    let mut block = [0; 512];
    let mut at = 0;
    while at + BLOCK <= length {
        tar.seek(SeekFrom::Start(at))?;
        tar.read_exact(&mut block)?;
        at += BLOCK;
        if block.iter().all(|&b| b == 0) {
            // Ende: danach darf nichts mehr kommen, das `tar` doch noch läse.
            return zeros(&mut tar);
        }
        let entry = header(&block)?;
        // Nur ein Ordner endet auf `/`. Absolute Pfade, `.` und `..` stehen in keiner Liste.
        let name = match entry.name.strip_suffix('/') {
            Some(name) if entry.directory => name,
            _ => entry.name.as_str(),
        };
        let expected = if entry.directory {
            folders.contains(name) && entry.size == 0
        } else {
            files.contains(name)
        };
        if !expected || !seen.insert(name.to_owned()) {
            return Err(UnpackError::Unexpected(entry.name));
        }
        at = entry
            .size
            .div_ceil(BLOCK)
            .checked_mul(BLOCK)
            .and_then(|data| at.checked_add(data))
            .filter(|&end| end <= length)
            .ok_or_else(|| UnpackError::Unexpected("abgeschnittenes Archiv".to_owned()))?;
    }
    Err(UnpackError::Unexpected("abgeschnittenes Archiv".to_owned()))
}

/// Ob der Rest der Datei nur aus Nullen besteht.
fn zeros(tar: &mut File) -> Result<(), UnpackError> {
    let mut buffer = [0; 4096];
    loop {
        match tar.read(&mut buffer)? {
            0 => return Ok(()),
            n if buffer[..n].iter().all(|&b| b == 0) => {}
            _ => return Err(UnpackError::Unexpected("Daten nach dem Ende".to_owned())),
        }
    }
}

/// Sieht nach dem Auspacken nach, was da liegt, und setzt feste Rechte.
fn check_tree(into: &Path, root: &str, limit: u64) -> Result<(), UnpackError> {
    let folders = folders(root);
    let files: HashSet<String> = FILES.iter().map(|f| format!("{root}/{f}")).collect();
    let mut todo = vec![into.to_path_buf()];
    let mut total: u64 = 0;
    while let Some(dir) = todo.pop() {
        for entry in fs::read_dir(&dir)? {
            let path = entry?.path();
            let name = path
                .strip_prefix(into)
                .ok()
                .and_then(Path::to_str)
                .unwrap_or_default()
                .to_owned();
            let found = fs::symlink_metadata(&path)?;
            let mode = if found.is_dir() && folders.contains(&name) {
                todo.push(path.clone());
                0o755
            } else if found.is_file() && found.nlink() == 1 && files.contains(&name) {
                total = total.saturating_add(found.len());
                if name.ends_with(".sh") || path.parent().is_some_and(|p| p.ends_with("bin")) {
                    0o755
                } else {
                    0o644
                }
            } else {
                return Err(UnpackError::Unexpected(name));
            };
            fs::set_permissions(&path, Permissions::from_mode(mode))?;
        }
    }
    if total > limit {
        return Err(UnpackError::TooLarge);
    }
    for file in REQUIRED {
        if !into.join(root).join(file).is_file() {
            return Err(UnpackError::Missing(file.to_owned()));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
