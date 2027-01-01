//! Das geprüfte Archiv entpacken (ADR 0100).
//!
//! Drei Stufen: `zstd` entpackt mit Größengrenze zu einer `.tar` Datei, diese Datei wird Kopf
//! für Kopf geprüft, erst dann packt `tar` aus. Danach wird nachgesehen, was wirklich da liegt.
//! Maßstab ist jedes Mal die Liste der Dateien im signierten Manifest.

use crate::i18n::CoreMsg;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs::{self, File, Permissions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use rustdaw_plugins::private_fs::{
    create_private_dir, create_private_dir_all, create_private_file,
};

use super::manifest::{FileEntry, Manifest, check_files, folders, root_name};
use super::verify::{VerifyError, digest, verify_archive};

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
    /// Eine Datei aus der Liste fehlt.
    Missing(String),
    /// Größe oder Inhalt einer Datei sind nicht die aus der Liste.
    Mismatch(String),
    /// Lesen oder Schreiben ging nicht.
    Io(io::Error),
}

impl fmt::Display for UnpackError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Verify(e) => write!(f, "{e}"),
            Self::NotEmpty => f.write_str(&CoreMsg::UnpackFolderNotEmpty.text()),
            Self::MissingProgram(name) => f.write_str(&CoreMsg::ProgramMissing { name }.text()),
            Self::Tool(why) => f.write_str(&CoreMsg::UnpackFailed { why }.text()),
            Self::TooLarge => f.write_str(&CoreMsg::UnpackedTooLarge.text()),
            Self::Unexpected(what) => f.write_str(&CoreMsg::UnexpectedContent { what }.text()),
            Self::Missing(what) => f.write_str(&CoreMsg::MissingInUpdate { what }.text()),
            Self::Mismatch(what) => f.write_str(&CoreMsg::UpdateMismatch { what }.text()),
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

/// Was im Archiv sein muss, jeweils mit dem obersten Ordner davor.
struct Expected<'a> {
    folders: HashSet<String>,
    files: HashMap<String, &'a FileEntry>,
}

impl<'a> Expected<'a> {
    fn new(manifest: &'a Manifest) -> Self {
        let root = root_name(&manifest.version);
        let mut all: HashSet<String> = folders(&manifest.files)
            .into_iter()
            .map(|folder| format!("{root}/{folder}"))
            .collect();
        all.insert(root.clone());
        Self {
            folders: all,
            files: manifest
                .files
                .iter()
                .map(|f| (format!("{root}/{}", f.path), f))
                .collect(),
        }
    }

    /// So groß kann die `.tar` Datei dazu höchstens sein: je Eintrag ein Kopf und ein
    /// angefangener Block, am Ende das Auffüllen auf volle Sätze von 10 KiB.
    fn tar_limit(&self) -> u64 {
        let entries = (self.files.len() + self.folders.len()) as u64;
        let data: u64 = self.files.values().map(|f| f.size).sum();
        data + entries * 2 * BLOCK + 2 * 10240
    }
}

/// Entpackt `archive` in den leeren Ordner `into`, angelegt mit 0700, und gibt den Ordner des
/// Release darin zurück. Bei einem Fehler verschwindet `into` wieder.
pub fn unpack(archive: &Path, into: &Path, manifest: &Manifest) -> Result<PathBuf, UnpackError> {
    // Beim Lesen des Manifests schon geprüft, hier noch einmal: die Felder sind offen.
    check_files(&manifest.files).map_err(UnpackError::Unexpected)?;
    verify_archive(archive, manifest)?;
    prepare(into)?;
    let root = into.join(root_name(&manifest.version));
    let result = extract(archive, into, &Expected::new(manifest));
    if result.is_err() {
        // Er war vorher leer, alles darin stammt von hier.
        let _ = fs::remove_dir_all(into);
    }
    result.map(|()| root)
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

fn extract(archive: &Path, into: &Path, expected: &Expected) -> Result<(), UnpackError> {
    let tar = into.join(".arpeo.tar");
    decompress(archive, &tar, expected.tar_limit())?;
    check_tar(&tar, expected)?;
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
    check_tree(into, expected)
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
            return Err(UnpackError::Tool(CoreMsg::ZstdNoOutput.text()));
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
        return Err(UnpackError::Tool(CoreMsg::ZstdBroken.text()));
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
        return Err(bad(&CoreMsg::BadHeaderChecksum.text()));
    }
    let posix = &block[257..265] == b"ustar\x0000";
    if !posix && &block[257..265] != b"ustar  \0" {
        return Err(bad(&CoreMsg::UnknownArchiveFormat.text()));
    }
    let mut name = field(&block[..100]).to_vec();
    if posix {
        let prefix = field(&block[345..500]);
        if !prefix.is_empty() {
            name = [prefix, b"/", &name].concat();
        }
    }
    let name = String::from_utf8(name).map_err(|_| bad(&CoreMsg::NameNotUtf8.text()))?;
    let directory = match block[156] {
        b'0' | 0 => false,
        b'5' => true,
        _ => {
            return Err(UnpackError::Unexpected(
                CoreMsg::EntryNotAFile { name: &name }.text(),
            ));
        }
    };
    let size = octal(&block[124..136]).ok_or_else(|| bad(&CoreMsg::UnreadableSize.text()))?;
    Ok(Header {
        name,
        directory,
        size,
    })
}

/// Prüft jeden Eintrag, bevor `tar` etwas davon anlegt.
fn check_tar(path: &Path, expected: &Expected) -> Result<(), UnpackError> {
    let mut tar = File::open(path)?;
    let length = tar.metadata()?.len();
    let mut seen = HashSet::new();
    let mut block = [0; 512];
    let mut at = 0;
    while at + BLOCK <= length {
        tar.seek(SeekFrom::Start(at))?;
        tar.read_exact(&mut block)?;
        at += BLOCK;
        if block.iter().all(|&b| b == 0) {
            // Ende: danach darf nichts mehr kommen, das `tar` doch noch läse.
            zeros(&mut tar)?;
            return all_there(expected, &seen);
        }
        let entry = header(&block)?;
        // Nur ein Ordner endet auf `/`. Absolute Pfade, `.` und `..` stehen in keiner Liste.
        let name = match entry.name.strip_suffix('/') {
            Some(name) if entry.directory => name,
            _ => entry.name.as_str(),
        };
        let listed = if entry.directory {
            (expected.folders.contains(name) && entry.size == 0).then_some(None)
        } else {
            expected.files.get(name).map(Some)
        };
        let Some(listed) = listed.filter(|_| seen.insert(name.to_owned())) else {
            return Err(UnpackError::Unexpected(entry.name));
        };
        if let Some(file) = listed
            && file.size != entry.size
        {
            return Err(UnpackError::Mismatch(file.path.clone()));
        }
        at = entry
            .size
            .div_ceil(BLOCK)
            .checked_mul(BLOCK)
            .and_then(|data| at.checked_add(data))
            .filter(|&end| end <= length)
            .ok_or_else(|| UnpackError::Unexpected(CoreMsg::TruncatedArchive.text()))?;
    }
    Err(UnpackError::Unexpected(CoreMsg::TruncatedArchive.text()))
}

/// Ob der Rest der Datei nur aus Nullen besteht.
fn zeros(tar: &mut File) -> Result<(), UnpackError> {
    let mut buffer = [0; 4096];
    loop {
        match tar.read(&mut buffer)? {
            0 => return Ok(()),
            n if buffer[..n].iter().all(|&b| b == 0) => {}
            _ => return Err(UnpackError::Unexpected(CoreMsg::DataAfterEnd.text())),
        }
    }
}

/// Ob jede Datei der Liste im Archiv vorkam.
fn all_there(expected: &Expected, seen: &HashSet<String>) -> Result<(), UnpackError> {
    let missing = expected
        .files
        .iter()
        .filter(|(name, _)| !seen.contains(*name))
        .map(|(_, file)| &file.path)
        .min();
    match missing {
        Some(path) => Err(UnpackError::Missing(path.clone())),
        None => Ok(()),
    }
}

/// Sieht nach dem Auspacken nach, was da liegt, vergleicht jede Datei mit der Liste und setzt
/// die Rechte.
fn check_tree(into: &Path, expected: &Expected) -> Result<(), UnpackError> {
    let mut todo = vec![into.to_path_buf()];
    let mut files = 0;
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
            let mode = if found.is_dir() && expected.folders.contains(&name) {
                todo.push(path.clone());
                0o755
            } else if let Some(file) = expected.files.get(&name)
                && found.is_file()
                && found.nlink() == 1
            {
                if digest(File::open(&path)?)? != (file.size, file.sha256) {
                    return Err(UnpackError::Mismatch(file.path.clone()));
                }
                files += 1;
                if file.executable { 0o755 } else { 0o644 }
            } else {
                return Err(UnpackError::Unexpected(name));
            };
            fs::set_permissions(&path, Permissions::from_mode(mode))?;
        }
    }
    if files != expected.files.len() {
        return Err(UnpackError::Missing(CoreMsg::AFile.text()));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
