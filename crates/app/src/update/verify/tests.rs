use sha2::{Digest, Sha256};

use super::*;
use crate::update::testkit::{TempDir, TestKey, core_files, core_json};

fn v(text: &str) -> Version {
    text.parse().expect(text)
}

fn manifest_json(version: &str, file_version: &str) -> Vec<u8> {
    format!(
        r#"{{"version":"{version}","file":"arpeo-{file_version}-x86_64-linux.tar.zst","size":4,"sha256":"{}","project_format":4,"notes":"","files":{}}}"#,
        "0".repeat(64),
        core_json()
    )
    .into_bytes()
}

fn check(bytes: &[u8], sig: &str, keys: &[&str], current: &str) -> Result<Manifest, VerifyError> {
    verify_manifest(bytes, sig, keys, v(current))
}

#[test]
fn either_of_the_two_keys_is_enough() {
    let (work, reserve) = (TestKey::new(1), TestKey::new(2));
    let keys = [work.public.as_str(), reserve.public.as_str()];
    let bytes = manifest_json("0.2.0", "0.2.0");
    for key in [&work, &reserve] {
        let manifest = check(&bytes, &key.sign(&bytes), &keys, "0.1.0").unwrap();
        assert_eq!(manifest.version, v("0.2.0"));
    }
}

#[test]
fn a_foreign_key_is_refused() {
    let (own, foreign) = (TestKey::new(1), TestKey::new(1));
    let bytes = manifest_json("0.2.0", "0.2.0");
    // Auch mit derselben Kennung wie der eigene Schlüssel.
    let result = check(&bytes, &foreign.sign(&bytes), &[&own.public], "0.1.0");
    assert!(matches!(result, Err(VerifyError::BadSignature)));
}

#[test]
fn a_changed_content_is_refused() {
    let key = TestKey::new(1);
    let bytes = manifest_json("0.2.0", "0.2.0");
    let sig = key.sign(&bytes);
    let changed = manifest_json("0.3.0", "0.3.0");
    let result = check(&changed, &sig, &[&key.public], "0.1.0");
    assert!(matches!(result, Err(VerifyError::BadSignature)));
}

#[test]
fn a_changed_trusted_comment_is_refused() {
    let key = TestKey::new(1);
    let bytes = manifest_json("0.2.0", "0.2.0");
    let sig = key.sign(&bytes).replace("file:test", "file:Test");
    let result = check(&bytes, &sig, &[&key.public], "0.1.0");
    assert!(matches!(result, Err(VerifyError::BadSignature)));
}

#[test]
fn what_is_no_signature_is_refused() {
    let key = TestKey::new(1);
    let bytes = manifest_json("0.2.0", "0.2.0");
    for sig in ["", "abc", "untrusted comment: x\n!!!\ntrusted comment: y\n"] {
        let result = check(&bytes, sig, &[&key.public], "0.1.0");
        assert!(matches!(result, Err(VerifyError::BadSignature)), "{sig}");
    }
}

/// Manifest, öffentliche Schlüssel und Signaturen von `minisign` 2.0.1 selbst, mit
/// Wegwerfschlüsseln, deren private Hälfte gelöscht ist.
const SIGNED: &[u8] = include_bytes!("fixtures/manifest.json");
const SLH_KEY: &str = include_str!("fixtures/slh.pub");
const SLH_SIGNATURE: &str = include_str!("fixtures/manifest.slh.minisig");
const ED_KEY: &str = include_str!("fixtures/ed.pub");
const ED_SIGNATURE: &str = include_str!("fixtures/manifest.ed.minisig");

#[test]
fn a_signature_of_minisign_2_is_accepted() {
    let manifest = check(SIGNED, SLH_SIGNATURE, &[SLH_KEY], "0.1.0").unwrap();
    assert_eq!(manifest.version, v("9.9.9"));
    // Sie passt durch die Grenze beim Herunterladen, mit Luft für längere Kommentare.
    let size = SLH_SIGNATURE.len() as u64;
    assert!(size > 10_000 && size < MAX_SIGNATURE - 4096, "{size}");

    let mut changed = SIGNED.to_vec();
    let at = changed.len() - 3;
    changed[at] ^= 1;
    let comment = SLH_SIGNATURE.replace("commit 0000", "commit 0001");
    assert_ne!(comment, SLH_SIGNATURE);
    let foreign = TestKey::new(9);
    for (bytes, sig, key) in [
        (&changed[..], SLH_SIGNATURE, SLH_KEY),
        (SIGNED, &comment, SLH_KEY),
        (SIGNED, SLH_SIGNATURE, &foreign.public),
    ] {
        let result = check(bytes, sig, &[key], "0.1.0");
        assert!(
            matches!(result, Err(VerifyError::BadSignature)),
            "{result:?}"
        );
    }
}

/// Nur SLH-DSA (ADR 0100): eine gültige Ed25519 Signatur von minisign zählt nicht, auch nicht mit
/// ihrem Schlüssel.
#[test]
fn ed25519_is_refused() {
    let signature = minisign_verify::Signature::decode(ED_SIGNATURE).unwrap();
    let key = minisign_verify::PublicKey::decode(ED_KEY).unwrap();
    key.verify(SIGNED, &signature, false).unwrap();

    for keys in [&[ED_KEY][..], &[SLH_KEY, ED_KEY]] {
        let result = check(SIGNED, ED_SIGNATURE, keys, "0.1.0");
        assert!(
            matches!(result, Err(VerifyError::BadSignature)),
            "{result:?}"
        );
    }
}

#[test]
fn an_older_or_the_same_version_is_refused() {
    let key = TestKey::new(1);
    let bytes = manifest_json("0.2.0", "0.2.0");
    let sig = key.sign(&bytes);
    for current in ["0.3.0", "0.2.0", "1.0.0"] {
        let result = check(&bytes, &sig, &[&key.public], current);
        assert!(
            matches!(result, Err(VerifyError::NotNewer { .. })),
            "{current}: {result:?}"
        );
    }
}

#[test]
fn a_signed_manifest_with_another_file_name_is_refused() {
    let key = TestKey::new(1);
    let bytes = manifest_json("0.2.0", "0.2.1");
    let result = check(&bytes, &key.sign(&bytes), &[&key.public], "0.1.0");
    assert!(matches!(result, Err(VerifyError::Manifest(_))));
}

#[test]
fn a_release_for_a_newer_updater_asks_for_a_manual_install() {
    let key = TestKey::new(1);
    // Die übrigen Felder darf ein späteres Format ganz anders haben.
    for rest in ["", r#","files":"anders""#] {
        let needed = UPDATER + 1;
        let bytes = format!(r#"{{"version":"0.2.0","min_updater":{needed}{rest}}}"#).into_bytes();
        let result = check(&bytes, &key.sign(&bytes), &[&key.public], "0.1.0");
        assert!(
            matches!(&result, Err(VerifyError::ManualInstall { version }) if *version == v("0.2.0")),
            "{result:?}"
        );
        // Nicht neuer geht vor.
        let result = check(&bytes, &key.sign(&bytes), &[&key.public], "0.2.0");
        assert!(matches!(result, Err(VerifyError::NotNewer { .. })));
    }
    // Ohne gültige Signatur gilt auch das nicht.
    let bytes = br#"{"version":"0.2.0","min_updater":99}"#;
    let result = check(bytes, "nichts", &[&key.public], "0.1.0");
    assert!(matches!(result, Err(VerifyError::BadSignature)));
}

#[test]
fn the_updater_of_today_is_enough() {
    let key = TestKey::new(1);
    let mut bytes = manifest_json("0.2.0", "0.2.0");
    bytes.pop();
    bytes.extend_from_slice(format!(r#","min_updater":{UPDATER}}}"#).as_bytes());
    check(&bytes, &key.sign(&bytes), &[&key.public], "0.1.0").unwrap();
}

#[test]
fn too_large_manifests_are_not_even_checked() {
    let key = TestKey::new(1);
    let bytes = vec![b' '; MAX_MANIFEST as usize + 1];
    let result = check(&bytes, &key.sign(&bytes), &[&key.public], "0.1.0");
    assert!(matches!(result, Err(VerifyError::TooLarge)));
    let sig = "x".repeat(MAX_SIGNATURE as usize + 1);
    let result = check(b"{}", &sig, &[&key.public], "0.1.0");
    assert!(matches!(result, Err(VerifyError::TooLarge)));
}

#[test]
fn without_keys_nothing_is_accepted() {
    let key = TestKey::new(1);
    let bytes = manifest_json("0.2.0", "0.2.0");
    let result = check(&bytes, &key.sign(&bytes), &[], "0.1.0");
    assert!(matches!(result, Err(VerifyError::NoKeys)));
}

fn archive_manifest(content: &[u8]) -> Manifest {
    Manifest {
        version: v("0.2.0"),
        file: "arpeo-0.2.0-x86_64-linux.tar.zst".to_owned(),
        size: content.len() as u64,
        sha256: Sha256::digest(content).into(),
        project_format: 4,
        notes: String::new(),
        files: core_files(),
    }
}

#[test]
fn the_archive_must_match_size_and_hash() {
    let dir = TempDir::new("archive");
    let path = dir.path().join("a.tar.zst");
    let manifest = archive_manifest(b"richtig");
    std::fs::write(&path, b"richtig").unwrap();
    verify_archive(&path, &manifest).unwrap();

    std::fs::write(&path, b"richtig!").unwrap();
    let result = verify_archive(&path, &manifest);
    assert!(matches!(result, Err(VerifyError::SizeMismatch)));

    std::fs::write(&path, b"Richtig").unwrap();
    let result = verify_archive(&path, &manifest);
    assert!(matches!(result, Err(VerifyError::HashMismatch)));
}

#[test]
fn the_archive_must_be_a_plain_file() {
    let dir = TempDir::new("link");
    let manifest = archive_manifest(b"richtig");
    let file = dir.path().join("a");
    std::fs::write(&file, b"richtig").unwrap();
    let link = dir.path().join("link");
    std::os::unix::fs::symlink(&file, &link).unwrap();
    for path in [link.as_path(), dir.path(), &dir.path().join("fehlt")] {
        let result = verify_archive(path, &manifest);
        assert!(matches!(result, Err(VerifyError::Io(_))), "{path:?}");
    }
}
