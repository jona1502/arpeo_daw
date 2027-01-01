//! Liste der Releases lesen, das Angebot prüfen und das Archiv laden (ADR 0100).

use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use rustdaw_plugins::private_fs::create_private_dir_all;
use serde::Deserialize;
use serde_json::Value;

use super::fetch::{FetchError, Fetcher, part_path};
use super::manifest::{
    MAX_MANIFEST, Manifest, Version, archive_name, manifest_name, signature_name,
};
use super::verify::{MAX_SIGNATURE, VerifyError, verify_archive, verify_manifest};

/// Die einzige Adresse, die nach neuen Versionen gefragt wird. Entwürfe zeigt sie ohne
/// Anmeldung nicht.
pub const RELEASES_URL: &str = "https://api.github.com/repos/jona1502/arpeo_daw/releases";
/// Größte Antwort mit der Liste.
pub const MAX_LIST: u64 = 4 * 1024 * 1024;

/// Ein Eintrag der Liste, der alles für ein Update mitbringt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    /// Aus dem Tag `v<Version>`.
    pub version: Version,
    /// Adresse des Archivs.
    pub archive_url: String,
    /// Adresse des Manifests.
    pub manifest_url: String,
    /// Adresse der Signatur.
    pub signature_url: String,
}

/// Ein geprüftes, neueres Release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    /// Das signierte Manifest.
    pub manifest: Manifest,
    /// Adresse des Archivs.
    pub archive_url: String,
    /// Die Byte des Manifests und seine Signatur, um das Angebot später erneut zu prüfen.
    pub signed: Vec<u8>,
    pub signature: String,
}

/// Warum die Suche oder das Laden nicht geklappt hat.
#[derive(Debug)]
pub enum CheckError {
    /// Ohne Schlüssel sucht Arpeo nicht.
    Disabled,
    /// Laden ging nicht.
    Fetch(FetchError),
    /// Die Liste der Releases ist nicht lesbar.
    List(String),
    /// Die Prüfung ist gescheitert.
    Verify(VerifyError),
    /// Lesen oder Schreiben ging nicht.
    Io(io::Error),
}

impl fmt::Display for CheckError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Disabled => f.write_str("Die Suche nach Updates ist nicht eingerichtet"),
            Self::Fetch(e) => write!(f, "{e}"),
            Self::List(why) => write!(f, "Die Liste der Versionen ist nicht lesbar: {why}"),
            Self::Verify(e) => write!(f, "{e}"),
            Self::Io(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for CheckError {}

impl From<FetchError> for CheckError {
    fn from(e: FetchError) -> Self {
        Self::Fetch(e)
    }
}

impl From<VerifyError> for CheckError {
    fn from(e: VerifyError) -> Self {
        Self::Verify(e)
    }
}

impl From<io::Error> for CheckError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

#[derive(Deserialize)]
struct Entry {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    assets: Vec<Value>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

fn release(entry: Value) -> Option<Release> {
    let entry: Entry = serde_json::from_value(entry).ok()?;
    if entry.draft {
        return None;
    }
    let version: Version = entry.tag_name.strip_prefix('v')?.parse().ok()?;
    let assets: Vec<Asset> = entry
        .assets
        .into_iter()
        .filter_map(|a| serde_json::from_value(a).ok())
        .collect();
    let url = |name: String| {
        assets
            .iter()
            .find(|a| a.name == name)
            .map(|a| a.browser_download_url.clone())
    };
    Some(Release {
        archive_url: url(archive_name(&version))?,
        manifest_url: url(manifest_name(&version))?,
        signature_url: url(signature_name(&version))?,
        version,
    })
}

/// Die brauchbaren Releases der Antwort von GitHub, das neueste zuerst. Entwürfe, Einträge ohne
/// Archiv, Manifest oder Signatur und kaputte Einträge fallen weg, Vorabversionen zählen.
pub fn parse_list(bytes: &[u8]) -> Result<Vec<Release>, CheckError> {
    if bytes.len() as u64 > MAX_LIST {
        return Err(CheckError::List("zu groß".to_owned()));
    }
    let entries: Vec<Value> =
        serde_json::from_slice(bytes).map_err(|e| CheckError::List(e.to_string()))?;
    let mut releases: Vec<Release> = entries.into_iter().filter_map(release).collect();
    releases.sort_by(|a, b| b.version.cmp(&a.version));
    Ok(releases)
}

/// Lädt eine kleine Datei frisch, liest sie und räumt sie wieder weg.
fn read_remote(
    fetcher: &dyn Fetcher,
    url: &str,
    path: &Path,
    max: u64,
    cancel: &AtomicBool,
) -> Result<Vec<u8>, CheckError> {
    // Reste eines früheren Versuchs werden nicht fortgesetzt.
    for stale in [path.to_path_buf(), part_path(path)] {
        let _ = fs::remove_file(stale);
    }
    fetcher.fetch(url, path, max, cancel)?;
    let mut bytes = Vec::new();
    let read = File::open(path).and_then(|f| f.take(max + 1).read_to_end(&mut bytes));
    let _ = fs::remove_file(path);
    read?;
    if bytes.len() as u64 > max {
        return Err(FetchError::TooLarge.into());
    }
    Ok(bytes)
}

/// Sucht das neueste Release über `current` und prüft sein Manifest. `dir` nimmt die
/// Zwischendateien auf.
///
/// Passt die Signatur des neuesten nicht, ist das ein Fehler und kein Anlass, ein älteres zu
/// nehmen.
pub fn check(
    fetcher: &dyn Fetcher,
    keys: &[&str],
    current: &Version,
    dir: &Path,
    cancel: &AtomicBool,
) -> Result<Option<Offer>, CheckError> {
    if keys.is_empty() {
        return Err(CheckError::Disabled);
    }
    create_private_dir_all(dir)?;
    let list = read_remote(
        fetcher,
        RELEASES_URL,
        &dir.join("releases.json"),
        MAX_LIST,
        cancel,
    )?;
    let Some(newest) = parse_list(&list)?
        .into_iter()
        .find(|r| r.version > *current)
    else {
        return Ok(None);
    };
    let signed = read_remote(
        fetcher,
        &newest.manifest_url,
        &dir.join(manifest_name(&newest.version)),
        MAX_MANIFEST,
        cancel,
    )?;
    let signature = read_remote(
        fetcher,
        &newest.signature_url,
        &dir.join(signature_name(&newest.version)),
        MAX_SIGNATURE,
        cancel,
    )?;
    let signature = String::from_utf8(signature).map_err(|_| VerifyError::BadSignature)?;
    let manifest = verify_manifest(&signed, &signature, keys, current.clone())?;
    // Ein echtes Manifest unter einem fremden Tag wäre ein Zurück durch die Hintertür.
    if manifest.version != newest.version {
        return Err(VerifyError::Manifest("die Version passt nicht zum Tag".to_owned()).into());
    }
    Ok(Some(Offer {
        manifest,
        archive_url: newest.archive_url,
        signed,
        signature,
    }))
}

/// Lädt das Archiv des Angebots nach `dir` und prüft Größe und Prüfsumme. Ein schon geladenes,
/// passendes Archiv bleibt, ein falsches wird gelöscht.
pub fn download(
    fetcher: &dyn Fetcher,
    offer: &Offer,
    dir: &Path,
    cancel: &AtomicBool,
) -> Result<PathBuf, CheckError> {
    create_private_dir_all(dir)?;
    // Der Name ist beim Lesen des Manifests gegen die Version geprüft, er führt nirgendwo hin.
    let dest = dir.join(&offer.manifest.file);
    if verify_archive(&dest, &offer.manifest).is_ok() {
        return Ok(dest);
    }
    let _ = fs::remove_file(&dest);
    fetcher.fetch(&offer.archive_url, &dest, offer.manifest.size, cancel)?;
    if let Err(e) = verify_archive(&dest, &offer.manifest) {
        let _ = fs::remove_file(&dest);
        return Err(e.into());
    }
    Ok(dest)
}

#[cfg(test)]
mod tests;
