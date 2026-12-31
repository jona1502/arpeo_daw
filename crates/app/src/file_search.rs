//! [`FileSearch`] über das Dateisystem (ADR 0083): sucht Dateien nach Namen, begrenzt in Tiefe
//! und Anzahl, abbrechbar und sicher vor Schleifen aus Symlinks. Läuft in Hintergrund Tasks der
//! Oberfläche, nie im Audio Thread.

use std::collections::{HashSet, VecDeque};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use rustdaw_ui::relink::{FileSearch, SearchResult};

/// So tief unter dem gewählten Ordner wird gesucht.
const MAX_DEPTH: usize = 12;
/// So viele Einträge werden höchstens angesehen.
const MAX_ENTRIES: usize = 200_000;
/// So viele Fundorte je Name, mehr kann niemand sinnvoll wählen.
const MAX_HITS: usize = 20;

/// Die Suche mit ihren Grenzen.
#[derive(Clone, Copy, Debug)]
pub struct FsFileSearch {
    pub max_depth: usize,
    pub max_entries: usize,
}

impl Default for FsFileSearch {
    fn default() -> Self {
        Self {
            max_depth: MAX_DEPTH,
            max_entries: MAX_ENTRIES,
        }
    }
}

impl FileSearch for FsFileSearch {
    fn search(&self, root: &Path, names: &[OsString], cancel: &AtomicBool) -> SearchResult {
        let wanted: HashSet<&OsString> = names.iter().collect();
        let mut result = SearchResult::default();
        // Echte Orte schon besuchter Ordner und gefundener Dateien.
        let mut seen: HashSet<PathBuf> = HashSet::new();
        let mut queue = VecDeque::from([(root.to_path_buf(), 0)]);
        let mut looked = 0;
        // In die Breite: nahe Fundorte kommen vor den Grenzen dran.
        while let Some((dir, depth)) = queue.pop_front() {
            let Ok(real) = std::fs::canonicalize(&dir) else {
                continue;
            };
            if !seen.insert(real) {
                continue;
            }
            // Was sich nicht lesen lässt, wird übergangen.
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            let mut paths = Vec::new();
            for entry in entries.flatten() {
                if cancel.load(Ordering::Relaxed) {
                    return result;
                }
                looked += 1;
                if looked > self.max_entries {
                    result.truncated = true;
                    return result;
                }
                paths.push(entry.path());
            }
            paths.sort();
            for path in paths {
                let Ok(meta) = std::fs::metadata(&path) else {
                    continue;
                };
                if meta.is_dir() {
                    if depth < self.max_depth {
                        queue.push_back((path, depth + 1));
                    } else {
                        result.truncated = true;
                    }
                    continue;
                }
                let Some(name) = path.file_name().map(OsString::from) else {
                    continue;
                };
                if !meta.is_file() || !wanted.contains(&name) {
                    continue;
                }
                let Ok(real) = std::fs::canonicalize(&path) else {
                    continue;
                };
                let hits = result.hits.entry(name).or_default();
                if hits.len() >= MAX_HITS {
                    result.truncated = true;
                } else if seen.insert(real) {
                    hits.push(path);
                }
            }
        }
        result
    }

    fn is_file(&self, path: &Path) -> bool {
        path.is_file()
    }
}

#[cfg(test)]
mod tests;
