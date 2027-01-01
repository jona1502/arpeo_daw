//! Prüfung von Signatur und Archiv (ADR 0100).
//!
//! Die Reihenfolge ist fest: erst die Signatur über die rohen Byte, dann wird gelesen. Das Archiv
//! prüfen Größe und SHA-256 aus dem signierten Manifest, bevor etwas entpackt wird.

use crate::i18n::CoreMsg;
use std::fmt;
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use minisign_verify::{PublicKey, Signature};
use sha2::{Digest, Sha256};

use super::manifest::{MAX_MANIFEST, Manifest, UPDATER, Version};

/// Größte Signaturdatei, die gelesen wird.
pub const MAX_SIGNATURE: u64 = 16 * 1024;

/// Warum ein Update nicht angenommen wird.
#[derive(Debug)]
pub enum VerifyError {
    /// Kein öffentlicher Schlüssel hinterlegt.
    NoKeys,
    /// Manifest oder Signatur sind zu groß.
    TooLarge,
    /// Die Signatur passt zu keinem Schlüssel oder nicht zum Inhalt.
    BadSignature,
    /// Das signierte Manifest ist nicht lesbar oder widerspricht sich.
    Manifest(String),
    /// Das Release verlangt einen neueren Updater.
    ManualInstall {
        /// Angebotene Version.
        version: Version,
    },
    /// Die angebotene Version ist nicht neuer als die laufende.
    NotNewer {
        /// Angebotene Version.
        found: Version,
        /// Laufende Version.
        current: Version,
    },
    /// Das Archiv hat nicht die Größe aus dem Manifest.
    SizeMismatch,
    /// Das Archiv hat nicht die Prüfsumme aus dem Manifest.
    HashMismatch,
    /// Lesen ging nicht.
    Io(io::Error),
}

impl fmt::Display for VerifyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoKeys => f.write_str(&CoreMsg::NoUpdateKey.text()),
            Self::TooLarge => f.write_str(&CoreMsg::ManifestTooLarge.text()),
            Self::BadSignature => f.write_str(&CoreMsg::BadSignature.text()),
            Self::Manifest(why) => f.write_str(&CoreMsg::InvalidManifest { why }.text()),
            Self::ManualInstall { version } => f.write_str(
                &CoreMsg::ManualInstall {
                    version: &version.to_string(),
                }
                .text(),
            ),
            Self::NotNewer { found, current } => f.write_str(
                &CoreMsg::NotNewer {
                    found: &found.to_string(),
                    current: &current.to_string(),
                }
                .text(),
            ),
            Self::SizeMismatch => f.write_str(&CoreMsg::ArchiveWrongSize.text()),
            Self::HashMismatch => f.write_str(&CoreMsg::ArchiveWrongChecksum.text()),
            Self::Io(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for VerifyError {}

impl From<io::Error> for VerifyError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

/// Ob die Base64 Zeile eines Schlüssels oder einer Signatur SLH-DSA nennt, also mit den Byte
/// „SL“ beginnt. Nur diese zählen (ADR 0100).
pub(super) fn is_slh_dsa(line: &str) -> bool {
    line.starts_with("U0") && matches!(line.as_bytes().get(2), Some(b'w'..=b'z'))
}

/// Ob eine der Schlüsseldateien `keys` (Inhalt einer `.pub` Datei) `bytes` unterschrieben hat.
fn signed(bytes: &[u8], sig: &str, keys: &[&str]) -> bool {
    let Ok(signature) = Signature::decode(sig) else {
        return false;
    };
    keys.iter()
        .filter(|key| key.lines().nth(1).is_some_and(is_slh_dsa))
        .filter_map(|key| PublicKey::decode(key).ok())
        // Ein SLH-DSA Schlüssel nimmt nur SLH-DSA Signaturen an, `false` betrifft nur Ed25519.
        .any(|key| key.verify(bytes, &signature, false).is_ok())
}

/// Prüft die Signatur von `bytes` mit den `keys`, liest dann das Manifest und verlangt eine
/// Version über `current`.
pub fn verify_manifest(
    bytes: &[u8],
    sig: &str,
    keys: &[&str],
    current: Version,
) -> Result<Manifest, VerifyError> {
    if keys.is_empty() {
        return Err(VerifyError::NoKeys);
    }
    if bytes.len() as u64 > MAX_MANIFEST || sig.len() as u64 > MAX_SIGNATURE {
        return Err(VerifyError::TooLarge);
    }
    if !signed(bytes, sig, keys) {
        return Err(VerifyError::BadSignature);
    }
    // Zuerst nur Version und Stand: ein späteres Format soll um die Installation von Hand
    // bitten und nicht als kaputt gelten.
    let (found, needed) = Manifest::head(bytes).map_err(VerifyError::Manifest)?;
    if found <= current {
        return Err(VerifyError::NotNewer { found, current });
    }
    if needed > UPDATER {
        return Err(VerifyError::ManualInstall { version: found });
    }
    Manifest::parse(bytes).map_err(VerifyError::Manifest)
}

/// Prüft Größe und SHA-256 der Datei `path` gegen das Manifest.
pub fn verify_archive(path: &Path, manifest: &Manifest) -> Result<(), VerifyError> {
    // Erst prüfen, dann öffnen: ein FIFO würde beim Öffnen hängen.
    if !std::fs::symlink_metadata(path)?.is_file() {
        return Err(VerifyError::Io(io::Error::other(
            CoreMsg::NotARegularFile.text(),
        )));
    }
    let file = File::open(path)?;
    if file.metadata()?.len() != manifest.size {
        return Err(VerifyError::SizeMismatch);
    }
    // Höchstens ein Byte mehr, falls die Datei beim Lesen wächst.
    let (total, hash) = digest(file.take(manifest.size.saturating_add(1)))?;
    if total != manifest.size {
        return Err(VerifyError::SizeMismatch);
    }
    if hash != manifest.sha256 {
        return Err(VerifyError::HashMismatch);
    }
    Ok(())
}

/// Länge und SHA-256 von allem, was `reader` liefert.
pub(super) fn digest(mut reader: impl Read) -> io::Result<(u64, [u8; 32])> {
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 64 * 1024];
    let mut total = 0;
    loop {
        let n = match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        total += n as u64;
        hash.update(&buffer[..n]);
    }
    Ok((total, hash.finalize().into()))
}

#[cfg(test)]
mod tests;
