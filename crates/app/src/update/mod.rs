//! Updates aus signierten GitHub Releases (ADR 0100), nur unter Linux.
//!
//! Ablauf: [`releases::check`], [`releases::download`], [`unpack::unpack`], [`install::stage`],
//! [`install::activate`], Neustart über [`relaunch`]. Alles blockiert und gehört nie in den Audio
//! Thread.

pub mod fetch;
pub mod install;
pub mod manifest;
#[cfg(feature = "gui")]
pub mod port;
pub mod relaunch;
pub mod releases;
pub mod unpack;
pub mod verify;

#[cfg(test)]
mod bundle_tests;
#[cfg(test)]
mod testkit;

pub use manifest::{FileEntry, Manifest, Version};

// Die Dateien `packaging/keys/*.pub`, eingesammelt von `build.rs`.
include!(concat!(env!("OUT_DIR"), "/update_keys.rs"));

impl Version {
    /// Die Version des laufenden Programms.
    pub fn current() -> Self {
        env!("CARGO_PKG_VERSION")
            .parse()
            .expect("die Version aus Cargo.toml, siehe Test")
    }
}

/// Die öffentlichen Schlüssel, eine gültige Signatur mit einem davon genügt.
pub fn public_keys() -> &'static [&'static str] {
    PUBLIC_KEYS
}

/// Ob dieses Programm Updates prüfen kann. Ohne Schlüssel gibt es weder Knopf noch Anfrage.
pub fn enabled() -> bool {
    !PUBLIC_KEYS.is_empty()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use minisign_verify::PublicKey;

    use super::*;

    #[test]
    fn the_running_version_is_one() {
        assert_eq!(Version::current().to_string(), env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn every_built_in_key_can_be_read() {
        assert_eq!(enabled(), !public_keys().is_empty());
        for key in public_keys() {
            assert!(PublicKey::decode(key).is_ok(), "{key}");
            assert!(key.lines().nth(1).is_some_and(verify::is_slh_dsa), "{key}");
        }
    }

    /// Auch mit eingebauten Schlüsseln bleibt ein Entwickler Bau aus.
    #[test]
    #[cfg(feature = "gui")]
    fn a_developer_build_never_updates_itself() {
        let kind = install::detect(
            Path::new("/home/x/rustdaw/target/release/arpeo"),
            Path::new("/home/x"),
        );
        assert_eq!(kind, install::InstallKind::Developer);
        let updater = port::AppUpdater::new(&kind, relaunch::Restart::default());
        assert_eq!(
            rustdaw_ui::update::Updater::mode(&updater),
            rustdaw_ui::update::Mode::Off
        );
    }

    /// Im Ordner der Schlüssel liegen nur öffentliche, und alle sind eingebaut.
    #[test]
    fn the_key_folder_holds_public_keys_only() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packaging/keys");
        let mut keys = 0;
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.file_name().is_some_and(|n| n == "README.md") {
                continue;
            }
            assert!(path.extension().is_some_and(|e| e == "pub"), "{path:?}");
            let text = std::fs::read_to_string(&path).unwrap();
            assert_eq!(text.lines().count(), 2, "{path:?}");
            assert!(PublicKey::decode(&text).is_ok(), "{path:?}");
            keys += 1;
        }
        assert_eq!(keys, public_keys().len());
    }
}
