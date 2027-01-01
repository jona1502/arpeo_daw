//! Inhalt des Untermenüs "Open Recent" ohne gpui.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::submenu::{SubAction, SubEntry, SubRow};
use crate::i18n::{ShellKey, ShellMsg};

/// So viele Zeichen hat ein gekürzter Ordner höchstens.
pub const MAX_DETAIL: usize = 44;

fn file_name(file: &Path) -> String {
    file.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

/// Die letzten `n` Teile des Ordners von `file`, mit "…" davor, wenn welche fehlen.
fn tail(file: &Path, n: usize) -> String {
    let parts: Vec<_> = file
        .parent()
        .into_iter()
        .flat_map(Path::components)
        .filter_map(|c| match c {
            std::path::Component::Normal(part) => Some(part.to_string_lossy()),
            _ => None,
        })
        .collect();
    let skip = parts.len().saturating_sub(n);
    let lead = if skip > 0 { "…/" } else { "/" };
    format!("{lead}{}", parts[skip..].join("/"))
}

/// Behält das Ende, dort unterscheiden sich die Ordner meist.
fn shorten(text: String) -> String {
    let count = text.chars().count();
    if count <= MAX_DETAIL {
        return text;
    }
    let keep = text.chars().skip(count + 1 - MAX_DETAIL);
    std::iter::once('…').chain(keep).collect()
}

/// Je Datei ihr gekürzter Ordner. Gleiche Dateinamen bekommen so viele Teile, bis sie sich
/// unterscheiden.
pub fn details(files: &[PathBuf]) -> Vec<String> {
    files
        .iter()
        .map(|file| {
            let depth = file.components().count();
            let clashes = |n: usize| {
                files.iter().any(|other| {
                    other != file
                        && other.file_name() == file.file_name()
                        && tail(other, n) == tail(file, n)
                })
            };
            let mut n = 2;
            while n < depth && clashes(n) {
                n += 1;
            }
            shorten(tail(file, n))
        })
        .collect()
}

/// Die Einträge: je Projekt eine Zeile, neueste zuerst, darunter "Clear list", in der gewählten Sprache. Ohne Projekte leer.
pub fn entries(recent: &[PathBuf], missing: &HashSet<PathBuf>) -> Vec<SubEntry> {
    if recent.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<SubEntry> = recent
        .iter()
        .zip(details(recent))
        .map(|(file, detail)| {
            let gone = missing.contains(file);
            let name = file_name(file);
            SubEntry::Row(SubRow {
                label: if gone {
                    ShellMsg::MissingRecent { name: &name }.text()
                } else {
                    name
                },
                detail,
                hint: Some(file.display().to_string()),
                dimmed: gone,
                action: if gone {
                    SubAction::MissingRecent(file.clone())
                } else {
                    SubAction::OpenRecent(file.clone())
                },
            })
        })
        .collect();
    out.push(SubEntry::Separator);
    out.push(SubEntry::Row(SubRow {
        label: ShellKey::ClearRecent.t().to_owned(),
        detail: String::new(),
        hint: None,
        dimmed: false,
        action: SubAction::ClearRecent,
    }));
    out
}

#[cfg(test)]
#[path = "recent_menu_tests.rs"]
mod tests;
