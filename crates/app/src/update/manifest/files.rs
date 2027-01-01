//! Die Liste der Dateien im Manifest und ihre Regeln (ADR 0100).
//!
//! Die Liste ist mitsigniert: ein Release darf neue Dateien bringen, ohne dass ältere Programme
//! sie kennen. Die Regeln halten sie trotzdem in Grenzen. `packaging/manifest.py` kennt
//! dieselben, damit ein Verstoß schon beim Bauen auffällt.

use crate::i18n::CoreMsg;
use std::collections::{HashMap, HashSet};

/// So viele Dateien darf ein Release höchstens haben.
pub const MAX_FILES: usize = 512;
/// So groß dürfen alle Dateien zusammen höchstens sein.
pub const MAX_UNPACKED: u64 = 1024 * 1024 * 1024;
/// Längster Pfad und längster Name darin, so passt jeder in die Köpfe von `ustar`.
const MAX_PATH: usize = 150;
const MAX_NAME: usize = 64;
/// Ohne diese ist es kein Arpeo.
pub const CORE: [&str; 4] = [
    "bin/arpeo",
    "bin/rustdaw-plugin-scan",
    "bin/rustdaw-plugin-host",
    "install.sh",
];
/// Außer `install.sh` darf ganz oben nur Lesestoff liegen, auch mit `.txt` oder `.md`.
const DOCUMENTS: [&str; 6] = [
    "LICENSE",
    "THIRD-PARTY",
    "README",
    "NOTICE",
    "CHANGELOG",
    "COPYING",
];

/// Eine Datei des Release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileEntry {
    /// Pfad unter dem obersten Ordner des Archivs, mit `/`.
    pub path: String,
    /// Größe in Byte.
    pub size: u64,
    /// SHA-256 des Inhalts.
    pub sha256: [u8; 32],
    /// Ob die Datei ausführbar wird.
    pub executable: bool,
}

/// Ein Name aus schlichten Zeichen, der nicht versteckt ist und wie kein Schalter aussieht.
fn name_allowed(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_NAME
        && !name.starts_with(['.', '-'])
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-+@".contains(&b))
}

/// Unter `bin/` und `share/`, sonst nur `install.sh` und Lesestoff.
fn place_allowed(path: &str) -> bool {
    match path.split_once('/') {
        Some((top, _)) => top == "bin" || top == "share",
        None => {
            let stem = path
                .strip_suffix(".txt")
                .or_else(|| path.strip_suffix(".md"))
                .unwrap_or(path);
            path == "install.sh" || DOCUMENTS.contains(&stem)
        }
    }
}

/// Die Ordner, die zu den Dateien führen.
pub(crate) fn folders(files: &[FileEntry]) -> HashSet<&str> {
    files
        .iter()
        .flat_map(|f| f.path.match_indices('/').map(|(end, _)| &f.path[..end]))
        .collect()
}

/// Prüft die ganze Liste: erlaubte Pfade, keine Namen doppelt oder nur in Groß und Klein
/// verschieden, der Kern vorhanden und ausführbar, Zahl und Summe begrenzt.
pub(crate) fn check_files(files: &[FileEntry]) -> Result<(), String> {
    if files.len() > MAX_FILES {
        return Err(CoreMsg::TooManyFiles.text());
    }
    // Kleingeschriebener Pfad zu Schreibweise und ob es ein Ordner ist.
    let mut seen: HashMap<String, (&str, bool)> = HashMap::new();
    let mut total: u64 = 0;
    for file in files {
        let path = file.path.as_str();
        let refused = || {
            CoreMsg::PathNotAllowed {
                path: &format!("{path:?}"),
            }
            .text()
        };
        if path.len() > MAX_PATH || !path.split('/').all(name_allowed) || !place_allowed(path) {
            return Err(refused());
        }
        for (end, _) in path.match_indices('/') {
            let folder = &path[..end];
            let before = seen.insert(folder.to_ascii_lowercase(), (folder, true));
            if before.is_some_and(|before| before != (folder, true)) {
                return Err(refused());
            }
        }
        if seen
            .insert(path.to_ascii_lowercase(), (path, false))
            .is_some()
        {
            return Err(refused());
        }
        total = total
            .checked_add(file.size)
            .filter(|&total| total <= MAX_UNPACKED)
            .ok_or_else(|| CoreMsg::TotalTooLarge.text())?;
    }
    for core in CORE {
        if !files.iter().any(|f| f.path == core && f.executable) {
            return Err(CoreMsg::MissingOrNotExecutable { path: core }.text());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
