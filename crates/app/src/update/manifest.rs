//! Manifest eines Release und Versionsnummern (ADR 0100).
//!
//! Signiert wird das Manifest, nicht das Archiv. Gelesen wird es erst, nachdem
//! [`super::verify`] seine Signatur geprüft hat.

use crate::i18n::CoreMsg;
use std::cmp::Ordering;
use std::fmt;
use std::str::FromStr;

use serde::Deserialize;

mod files;

pub use files::{CORE, FileEntry, MAX_FILES, MAX_UNPACKED};
pub(crate) use files::{check_files, folders};

/// Größtes Manifest, das gelesen wird.
pub const MAX_MANIFEST: u64 = 256 * 1024;
/// Größtes Archiv, das geladen wird.
pub const MAX_ARCHIVE: u64 = 256 * 1024 * 1024;
/// Stand dieses Updaters. Verlangt ein Manifest mit `min_updater` mehr, geht es nur von Hand.
pub const UPDATER: u32 = 1;

/// Eine Version der Form `1.2.3` oder `1.2.3-rc.1`.
///
/// Sie steht in Dateinamen und Pfaden, deshalb gelten strenge Regeln: nur Ziffern, Buchstaben,
/// Punkt und Bindestrich, keine Build Angaben mit `+`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Version {
    core: [u64; 3],
    /// Teile der Vorabversion, leer bei einer fertigen Version.
    pre: Vec<Part>,
}

/// Ein Teil der Vorabversion. Die Reihenfolge der Varianten ist die von SemVer: Zahlen kommen
/// vor Wörtern.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Part {
    Number(u64),
    Word(String),
}

/// Keine gültige Version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionError;

impl fmt::Display for VersionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&CoreMsg::BadVersion.text())
    }
}

impl std::error::Error for VersionError {}

/// Eine Zahl ohne Vorzeichen und ohne führende Null.
fn number(text: &str) -> Option<u64> {
    let plain = !text.is_empty()
        && text.bytes().all(|b| b.is_ascii_digit())
        && (text == "0" || !text.starts_with('0'));
    text.parse().ok().filter(|_| plain)
}

impl FromStr for Version {
    type Err = VersionError;

    fn from_str(text: &str) -> Result<Self, VersionError> {
        if text.len() > 64 {
            return Err(VersionError);
        }
        let (core, pre) = match text.split_once('-') {
            Some((core, pre)) => (core, Some(pre)),
            None => (text, None),
        };
        let numbers: Vec<u64> = core
            .split('.')
            .map(number)
            .collect::<Option<_>>()
            .ok_or(VersionError)?;
        let core: [u64; 3] = numbers.try_into().map_err(|_| VersionError)?;
        let pre = match pre {
            None => Vec::new(),
            Some(pre) => pre
                .split('.')
                .map(|part| {
                    let allowed = !part.is_empty()
                        && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
                    if !allowed {
                        return Err(VersionError);
                    }
                    if part.bytes().all(|b| b.is_ascii_digit()) {
                        number(part).map(Part::Number).ok_or(VersionError)
                    } else {
                        Ok(Part::Word(part.to_owned()))
                    }
                })
                .collect::<Result<_, _>>()?,
        };
        Ok(Self { core, pre })
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [major, minor, patch] = self.core;
        write!(f, "{major}.{minor}.{patch}")?;
        for (i, part) in self.pre.iter().enumerate() {
            f.write_str(if i == 0 { "-" } else { "." })?;
            match part {
                Part::Number(n) => write!(f, "{n}")?,
                Part::Word(w) => f.write_str(w)?,
            }
        }
        Ok(())
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        self.core.cmp(&other.core).then_with(|| {
            // Eine Vorabversion liegt vor der fertigen Version mit denselben Zahlen.
            match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => self.pre.cmp(&other.pre),
            }
        })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Name des obersten Ordners im Archiv.
pub fn root_name(version: &Version) -> String {
    format!("arpeo-{version}-x86_64-linux")
}

/// Name des Archivs.
pub fn archive_name(version: &Version) -> String {
    format!("{}.tar.zst", root_name(version))
}

/// Name des Manifests.
pub fn manifest_name(version: &Version) -> String {
    format!("{}.manifest.json", root_name(version))
}

/// Name der Signatur des Manifests.
pub fn signature_name(version: &Version) -> String {
    format!("{}.minisig", manifest_name(version))
}

/// Ein geprüftes Manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    /// Version des Release.
    pub version: Version,
    /// Name des Archivs, immer [`archive_name`] der Version.
    pub file: String,
    /// Größe des Archivs in Byte.
    pub size: u64,
    /// SHA-256 des Archivs.
    pub sha256: [u8; 32],
    /// Neueste Version der Projektdatei, die dieses Release schreibt.
    pub project_format: u32,
    /// Neuerungen als Markdown.
    pub notes: String,
    /// Die Dateien im Archiv, genau diese.
    pub files: Vec<FileEntry>,
}

/// Die Felder, wie sie in der Datei stehen. Unbekannte Felder späterer Versionen sind erlaubt.
#[derive(Deserialize)]
struct Raw {
    version: String,
    file: String,
    size: u64,
    sha256: String,
    project_format: u32,
    notes: String,
    files: Vec<RawFile>,
}

#[derive(Deserialize)]
struct RawFile {
    path: String,
    size: u64,
    sha256: String,
    executable: bool,
}

/// Was auch ein späteres Manifest so sagen muss, dessen übrige Felder dieses Programm nicht mehr
/// versteht.
#[derive(Deserialize)]
struct Head {
    version: String,
    #[serde(default)]
    min_updater: u32,
}

fn digest(text: &str) -> Option<[u8; 32]> {
    let bytes = text.as_bytes();
    if bytes.len() != 64 || !bytes.iter().all(u8::is_ascii_hexdigit) {
        return None;
    }
    let mut out = [0; 32];
    for (slot, pair) in out.iter_mut().zip(bytes.as_chunks::<2>().0) {
        *slot = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(out)
}

impl Manifest {
    /// Nur die Version und der verlangte Stand des Updaters.
    pub(crate) fn head(bytes: &[u8]) -> Result<(Version, u32), String> {
        let head: Head = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        let version = head
            .version
            .parse()
            .map_err(|_| CoreMsg::ManifestVersionField.text())?;
        Ok((version, head.min_updater))
    }

    /// Liest die Felder und prüft, dass sie zueinander passen. Die Signatur prüft der Aufrufer
    /// vorher, siehe [`super::verify::verify_manifest`].
    pub(crate) fn parse(bytes: &[u8]) -> Result<Self, String> {
        let raw: Raw = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        let version: Version = raw
            .version
            .parse()
            .map_err(|_| CoreMsg::ManifestVersionField.text())?;
        if raw.file != archive_name(&version) {
            return Err(CoreMsg::ManifestFileName.text());
        }
        if raw.size == 0 || raw.size > MAX_ARCHIVE {
            return Err(CoreMsg::ImpossibleSize.text());
        }
        let files = raw
            .files
            .into_iter()
            .map(|f| {
                Ok(FileEntry {
                    sha256: digest(&f.sha256).ok_or_else(|| CoreMsg::Checksum.text())?,
                    path: f.path,
                    size: f.size,
                    executable: f.executable,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        check_files(&files)?;
        Ok(Self {
            files,
            file: raw.file,
            size: raw.size,
            sha256: digest(&raw.sha256).ok_or_else(|| CoreMsg::Checksum.text())?,
            project_format: raw.project_format,
            notes: raw.notes,
            version,
        })
    }
}

#[cfg(test)]
mod tests;
