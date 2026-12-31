//! Hilfen für die Tests des Updaters: Wegwerf Schlüssel und Signaturen im Format von minisign.
//!
//! Die Schlüssel entstehen bei jedem Testlauf neu mit `openssl` und liegen nur im Ordner des
//! Tests. Ins Repo kommt nie ein privater Schlüssel.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::manifest::{CORE, FileEntry};

/// Die Liste eines kleinsten Release, jede Datei enthält ihren Pfad.
pub fn core_files() -> Vec<FileEntry> {
    CORE.map(|path| FileEntry {
        path: path.to_owned(),
        size: path.len() as u64,
        sha256: Sha256::digest(path).into(),
        executable: true,
    })
    .to_vec()
}

/// Bytes als Hexzahl.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Dieselbe Liste, wie sie im Manifest steht.
pub fn core_json() -> Value {
    core_files()
        .iter()
        .map(|f| {
            json!({
                "path": f.path,
                "size": f.size,
                "sha256": hex(&f.sha256),
                "executable": f.executable,
            })
        })
        .collect()
}

/// Ein leerer Ordner, der beim Aufräumen verschwindet.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(name: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "arpeo-update-{}-{}-{name}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("Testordner");
        Self(dir)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |acc, (i, &b)| acc | u32::from(b) << (16 - 8 * i));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(char::from(ALPHABET[(n >> (18 - 6 * i)) as usize & 63]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn openssl(args: &[&str], paths: &[(&str, &Path)]) -> Vec<u8> {
    let mut command = Command::new("openssl");
    command.args(args);
    for (flag, path) in paths {
        command.arg(flag).arg(path);
    }
    let output = command.output().expect("die Tests brauchen openssl");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

/// Ein Schlüsselpaar für die Dauer eines Tests.
pub struct TestKey {
    dir: TempDir,
    id: [u8; 8],
    /// Inhalt der `.pub` Datei.
    pub public: String,
}

impl TestKey {
    /// `number` unterscheidet die Kennungen der Schlüssel.
    pub fn new(number: u8) -> Self {
        let dir = TempDir::new("key");
        let secret = dir.path().join("secret.pem");
        openssl(&["genpkey", "-algorithm", "ed25519"], &[("-out", &secret)]);
        let der = openssl(&["pkey", "-pubout", "-outform", "DER"], &[("-in", &secret)]);
        // Die letzten 32 Byte der DER Form sind der öffentliche Schlüssel.
        let id = [number; 8];
        let blob = [b"Ed".as_slice(), &id, &der[der.len() - 32..]].concat();
        let public = format!("untrusted comment: Testschlüssel\n{}\n", base64(&blob));
        Self { dir, id, public }
    }

    fn raw_sign(&self, data: &[u8]) -> Vec<u8> {
        let input = self.dir.path().join("input");
        std::fs::write(&input, data).expect("Eingabe");
        openssl(
            &["pkeyutl", "-sign", "-rawin"],
            &[
                ("-inkey", &self.dir.path().join("secret.pem")),
                ("-in", &input),
            ],
        )
    }

    /// Eine Signatur wie von `minisign -S`: über den BLAKE2b Hash, der vertraute Kommentar ist
    /// mit unterschrieben.
    pub fn sign(&self, data: &[u8]) -> String {
        let file = self.dir.path().join("data");
        std::fs::write(&file, data).expect("Daten");
        let hashed = self.dir.path().join("hash");
        let hash_args = ["dgst", "-blake2b512", "-binary", "-out"];
        let status = Command::new("openssl")
            .args(hash_args)
            .args([&hashed, &file])
            .status()
            .expect("die Tests brauchen openssl");
        assert!(status.success());
        let hash = std::fs::read(&hashed).expect("Hash");
        self.signature(b"ED", &hash, "trusted comment: timestamp:1\tfile:test")
    }

    /// Das alte Format ohne Hash vorab, das die App ablehnt.
    pub fn sign_legacy(&self, data: &[u8]) -> String {
        self.signature(b"Ed", data, "trusted comment: timestamp:1\tfile:test")
    }

    fn signature(&self, algorithm: &[u8; 2], signed: &[u8], trusted: &str) -> String {
        let signature = self.raw_sign(signed);
        let comment = &trusted["trusted comment: ".len()..];
        let global = self.raw_sign(&[signature.as_slice(), comment.as_bytes()].concat());
        let blob = [algorithm.as_slice(), &self.id, &signature].concat();
        format!(
            "untrusted comment: Testsignatur\n{}\n{trusted}\n{}\n",
            base64(&blob),
            base64(&global)
        )
    }
}
