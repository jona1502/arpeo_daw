use std::cell::RefCell;
use std::collections::HashMap;

use serde_json::json;
use sha2::{Digest, Sha256};

use super::*;
use crate::update::testkit::{TempDir, TestKey, core_json, hex};

/// Attrappe: antwortet aus dem Speicher und merkt sich, wonach gefragt wurde.
#[derive(Default)]
struct Memory {
    files: HashMap<String, Vec<u8>>,
    asked: RefCell<Vec<String>>,
}

impl Fetcher for Memory {
    fn fetch(
        &self,
        url: &str,
        dest: &Path,
        max: u64,
        _cancel: &AtomicBool,
    ) -> Result<(), FetchError> {
        self.asked.borrow_mut().push(url.to_owned());
        let bytes = self.files.get(url).ok_or(FetchError::Http(404))?;
        if bytes.len() as u64 > max {
            return Err(FetchError::TooLarge);
        }
        std::fs::write(dest, bytes)?;
        Ok(())
    }
}

fn v(text: &str) -> Version {
    text.parse().expect(text)
}

fn url(tag: &str, name: &str) -> String {
    format!("https://github.com/jona1502/arpeo_daw/releases/download/{tag}/{name}")
}

fn asset(tag: &str, name: &str) -> Value {
    json!({"name": name, "browser_download_url": url(tag, name)})
}

/// Ein Eintrag mit allen drei Dateien.
fn entry(version: &str) -> Value {
    let tag = format!("v{version}");
    let v = v(version);
    json!({
        "tag_name": tag,
        "draft": false,
        "prerelease": true,
        "assets": [
            asset(&tag, &archive_name(&v)),
            asset(&tag, &manifest_name(&v)),
            asset(&tag, &signature_name(&v)),
        ],
    })
}

fn manifest_json(version: &str, archive: &[u8]) -> Vec<u8> {
    let sha = hex(&Sha256::digest(archive));
    json!({
        "version": version,
        "file": archive_name(&v(version)),
        "size": archive.len(),
        "sha256": sha,
        "project_format": 4,
        "notes": "- neu",
        "files": core_json(),
    })
    .to_string()
    .into_bytes()
}

/// Ein Server mit der Liste `entries` und dem signierten Manifest von `signed` unter dem Tag
/// `tag`.
fn server(entries: Vec<Value>, tag: &str, signed: &str, key: &TestKey) -> Memory {
    let manifest = manifest_json(signed, b"archiv");
    let version = v(tag);
    let tag = format!("v{tag}");
    let mut memory = Memory::default();
    memory.files.insert(
        RELEASES_URL.to_owned(),
        Value::Array(entries).to_string().into_bytes(),
    );
    memory.files.insert(
        url(&tag, &signature_name(&version)),
        key.sign(&manifest).into_bytes(),
    );
    memory
        .files
        .insert(url(&tag, &manifest_name(&version)), manifest);
    memory
        .files
        .insert(url(&tag, &archive_name(&version)), b"archiv".to_vec());
    memory
}

fn run(memory: &Memory, key: &TestKey, current: &str) -> Result<Option<Offer>, CheckError> {
    let dir = TempDir::new("check");
    let result = check(
        memory,
        &[&key.public],
        &v(current),
        dir.path(),
        &AtomicBool::new(false),
    );
    let left = std::fs::read_dir(dir.path()).unwrap().count();
    assert_eq!(left, 0, "keine Zwischendateien bleiben liegen");
    result
}

#[test]
fn the_newest_complete_release_wins() {
    let without_signature = json!({
        "tag_name": "v0.9.0",
        "assets": [
            asset("v0.9.0", &archive_name(&v("0.9.0"))),
            asset("v0.9.0", &manifest_name(&v("0.9.0"))),
        ],
    });
    let mut draft = entry("0.8.0");
    draft["draft"] = json!(true);
    let list = json!([
        entry("0.2.0"),
        "kaputt",
        {"tag_name": 3},
        {"tag_name": "nightly", "assets": []},
        {"tag_name": "v0.7.0"},
        without_signature,
        draft,
        entry("0.10.0"),
        entry("0.3.0"),
    ]);
    let found = parse_list(list.to_string().as_bytes()).unwrap();
    let versions: Vec<String> = found.iter().map(|r| r.version.to_string()).collect();
    assert_eq!(versions, ["0.10.0", "0.3.0", "0.2.0"]);
}

#[test]
fn an_answer_that_is_no_list_is_an_error() {
    for bytes in [&b"{\"message\":\"Not Found\"}"[..], b"<html>", b""] {
        assert!(matches!(parse_list(bytes), Err(CheckError::List(_))));
    }
    let large = vec![b' '; MAX_LIST as usize + 1];
    assert!(matches!(parse_list(&large), Err(CheckError::List(_))));
}

#[test]
fn a_newer_signed_release_is_offered() {
    let key = TestKey::new(1);
    let memory = server(vec![entry("0.2.0")], "0.2.0", "0.2.0", &key);
    let offer = run(&memory, &key, "0.1.0").unwrap().unwrap();
    assert_eq!(offer.manifest.version, v("0.2.0"));
    assert_eq!(offer.manifest.notes, "- neu");
    assert_eq!(offer.archive_url, url("v0.2.0", &archive_name(&v("0.2.0"))));
    assert_eq!(memory.asked.borrow()[0], RELEASES_URL);
}

#[test]
fn nothing_newer_means_only_the_list_is_asked() {
    let key = TestKey::new(1);
    let memory = server(vec![entry("0.2.0")], "0.2.0", "0.2.0", &key);
    for current in ["0.2.0", "0.3.0"] {
        assert_eq!(run(&memory, &key, current).unwrap(), None);
    }
    assert_eq!(*memory.asked.borrow(), [RELEASES_URL, RELEASES_URL]);
}

#[test]
fn an_old_manifest_under_a_new_tag_is_refused() {
    let key = TestKey::new(1);
    // Echt signiert, aber von gestern: erst recht nicht die laufende oder eine ältere.
    for signed in ["0.1.0", "0.0.9", "0.2.5"] {
        let memory = server(vec![entry("0.3.0")], "0.3.0", signed, &key);
        let result = run(&memory, &key, "0.1.0");
        assert!(
            matches!(result, Err(CheckError::Verify(_))),
            "{signed}: {result:?}"
        );
    }
}

#[test]
fn a_bad_signature_does_not_fall_back_to_an_older_release() {
    let (own, foreign) = (TestKey::new(1), TestKey::new(2));
    let memory = server(
        vec![entry("0.3.0"), entry("0.2.0")],
        "0.3.0",
        "0.3.0",
        &foreign,
    );
    let result = run(&memory, &own, "0.1.0");
    assert!(matches!(
        result,
        Err(CheckError::Verify(VerifyError::BadSignature))
    ));
}

#[test]
fn without_keys_nothing_is_asked() {
    let memory = Memory::default();
    let dir = TempDir::new("nokeys");
    let result = check(
        &memory,
        &[],
        &v("0.1.0"),
        dir.path(),
        &AtomicBool::new(false),
    );
    assert!(matches!(result, Err(CheckError::Disabled)));
    assert!(memory.asked.borrow().is_empty());
}

#[test]
fn the_archive_is_loaded_and_checked() {
    let key = TestKey::new(1);
    let mut memory = server(vec![entry("0.2.0")], "0.2.0", "0.2.0", &key);
    let offer = run(&memory, &key, "0.1.0").unwrap().unwrap();
    let dir = TempDir::new("download");
    let cancel = AtomicBool::new(false);

    let path = download(&memory, &offer, dir.path(), &cancel).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"archiv");
    // Liegt es schon da, wird nicht noch einmal geladen.
    let asked = memory.asked.borrow().len();
    download(&memory, &offer, dir.path(), &cancel).unwrap();
    assert_eq!(memory.asked.borrow().len(), asked);

    std::fs::remove_file(&path).unwrap();
    memory
        .files
        .insert(offer.archive_url.clone(), b"ARCHIV".to_vec());
    let result = download(&memory, &offer, dir.path(), &cancel);
    assert!(matches!(
        result,
        Err(CheckError::Verify(VerifyError::HashMismatch))
    ));
    assert!(!path.exists());

    memory
        .files
        .insert(offer.archive_url.clone(), b"archiv und mehr".to_vec());
    let result = download(&memory, &offer, dir.path(), &cancel);
    assert!(matches!(
        result,
        Err(CheckError::Fetch(FetchError::TooLarge))
    ));
}

/// Die Signatur wird nur bis zu ihrer Grenze geladen.
#[test]
fn an_oversized_signature_is_not_loaded() {
    let key = TestKey::new(1);
    let mut memory = server(vec![entry("0.2.0")], "0.2.0", "0.2.0", &key);
    let address = url("v0.2.0", &signature_name(&v("0.2.0")));
    let signature = memory.files.get_mut(&address).unwrap();
    assert!(signature.len() > 10_000 && signature.len() < MAX_SIGNATURE as usize);
    signature.resize(MAX_SIGNATURE as usize + 1, b'\n');
    let result = run(&memory, &key, "0.1.0");
    assert!(
        matches!(result, Err(CheckError::Fetch(FetchError::TooLarge))),
        "{result:?}"
    );
}
