//! Der ganze Weg ohne Netz: ein falsches `curl` liefert Liste, Manifest, Signatur und ein kleines
//! Archiv mit Attrappen, der Schlüssel entsteht für den Test. Alles in Temp Ordnern.

use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use rustdaw_ui::update::{Mode, Offer, Progress, Staged, UpdateError, Updater};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::*;
use crate::update::install::tests::output;
use crate::update::install::{self, InstallKind, Layout};
use crate::update::manifest::{archive_name, manifest_name, root_name, signature_name};
use crate::update::relaunch::{self, Outcome};
use crate::update::testkit::{TempDir, TestKey, hex};

const OLD: &str = "0.1.0";
const NEW: &str = "9.9.9";
const WAIT: Duration = Duration::from_secs(20);

/// Schreibt die Argumente mit und liefert die Datei, die wie das Ende der Adresse heißt. Liegt
/// `reply` daneben, antwortet es stattdessen damit.
const CURL: &str = r#"dir=$(dirname "$0")
printf '%s\n' "$@" >>"$dir/args"
out= url= previous=
for a; do
  [ "$previous" = --output ] && out=$a
  [ "$previous" = --url ] && url=$a
  previous=$a
done
if [ -f "$dir/reply" ]; then . "$dir/reply"; fi
cp "$dir/serve/${url##*/}" "$out" || exit 6
printf '200\n\n\n'
"#;

/// Die neue Version meldet sich, die kaputte endet vor dem Fenster.
const READY: &str = "for a; do case $a in --restarted=*) : >\"${a#*=}\";; esac; done";
const BROKEN: &str = "exit 1";

fn v(text: &str) -> Version {
    text.parse().unwrap()
}

fn write(path: &Path, text: &str, executable: bool) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
    let mode = if executable { 0o755 } else { 0o644 };
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

/// Der Ordner eines Release der Version `version`, `arpeo` führt nach `--version` noch `start`
/// aus.
fn release_folder(into: &Path, version: &str, start: &str) -> PathBuf {
    let root = into.join(root_name(&v(version)));
    let program = format!(
        "#!/bin/sh\n[ \"$1\" = --version ] && {{ echo Arpeo {version}; exit; }}\n{start}\n"
    );
    write(&root.join("bin/arpeo"), &program, true);
    write(&root.join("bin/rustdaw-plugin-scan"), "#!/bin/sh\n", true);
    write(&root.join("bin/rustdaw-plugin-host"), "#!/bin/sh\n", true);
    write(&root.join("install.sh"), "#!/bin/sh\n", true);
    write(
        &root.join("share/applications/arpeo.desktop"),
        "[Desktop Entry]\nExec=arpeo %f\n",
        false,
    );
    root
}

/// Eine Umgebung: Installation, Cache und das falsche Netz.
struct World {
    tmp: TempDir,
    key: TestKey,
}

impl World {
    /// Version [`OLD`] ist installiert.
    fn new() -> Self {
        let world = Self {
            tmp: TempDir::new("port"),
            key: TestKey::new(1),
        };
        std::fs::write(world.path("curl.sh"), CURL).unwrap();
        std::fs::create_dir_all(world.path("serve")).unwrap();
        let old = release_folder(&world.path("alt"), OLD, "");
        install::install(&world.layout(), &old, &v(OLD)).unwrap();
        world
    }

    fn path(&self, rest: &str) -> PathBuf {
        self.tmp.path().join(rest)
    }

    fn layout(&self) -> Layout {
        Layout::new(self.path("prefix"))
    }

    fn cache(&self) -> PathBuf {
        self.path("cache/arpeo/update")
    }

    /// Ein frisch gestartetes Arpeo der Version `version`.
    fn updater(&self, version: &str) -> (AppUpdater, Restart) {
        let restart = Restart::default();
        let updater = AppUpdater::with(Parts {
            mode: Mode::Active,
            layout: Some(self.layout()),
            base: self.path("cache"),
            keys: vec![self.key.public.clone()],
            current: v(version),
            fetcher: Box::new(Curl::script(&self.path("curl.sh"))),
            restart: restart.clone(),
        });
        (updater, restart)
    }

    /// Legt das Release [`NEW`] ins falsche Netz, `change` darf das Manifest vor dem
    /// Unterschreiben ändern.
    fn publish(&self, start: &str, key: &TestKey, change: impl FnOnce(&mut Value)) {
        let build = self.path("bau");
        let _ = std::fs::remove_dir_all(&build);
        let root = release_folder(&build, NEW, start);
        write(&root.join("share/arpeo/neu/preset.json"), "{}", false);
        let archive = self.path("serve").join(archive_name(&v(NEW)));
        let status = Command::new("tar")
            .args(["--zstd", "--format=ustar", "--owner=0", "--group=0", "-C"])
            .arg(&build)
            .arg("-cf")
            .arg(&archive)
            .arg(root_name(&v(NEW)))
            .status()
            .unwrap();
        assert!(status.success());
        let files: Vec<Value> = [
            "bin/arpeo",
            "bin/rustdaw-plugin-scan",
            "bin/rustdaw-plugin-host",
            "install.sh",
            "share/applications/arpeo.desktop",
            "share/arpeo/neu/preset.json",
        ]
        .into_iter()
        .map(|path| {
            let bytes = std::fs::read(root.join(path)).unwrap();
            let mode = std::fs::metadata(root.join(path))
                .unwrap()
                .permissions()
                .mode();
            json!({
                "path": path,
                "size": bytes.len(),
                "sha256": hex(&Sha256::digest(&bytes)),
                "executable": mode & 0o111 != 0,
            })
        })
        .collect();
        let bytes = std::fs::read(&archive).unwrap();
        let mut manifest = json!({
            "version": NEW,
            "file": archive_name(&v(NEW)),
            "size": bytes.len(),
            "sha256": hex(&Sha256::digest(&bytes)),
            "project_format": 5,
            "notes": "- neu",
            "min_updater": 1,
            "files": files,
        });
        change(&mut manifest);
        self.serve_manifest(&manifest, key);
    }

    fn serve_manifest(&self, manifest: &Value, key: &TestKey) {
        let bytes = serde_json::to_vec(manifest).unwrap();
        let serve = self.path("serve");
        std::fs::write(serve.join(manifest_name(&v(NEW))), &bytes).unwrap();
        std::fs::write(serve.join(signature_name(&v(NEW))), key.sign(&bytes)).unwrap();
        let asset = |name: String| {
            json!({
                "name": name,
                "browser_download_url": format!(
                    "https://github.com/jona1502/arpeo_daw/releases/download/v{NEW}/{name}"
                ),
            })
        };
        let list = json!([{
            "tag_name": format!("v{NEW}"),
            "assets": [
                asset(archive_name(&v(NEW))),
                asset(manifest_name(&v(NEW))),
                asset(signature_name(&v(NEW))),
            ],
        }]);
        std::fs::write(serve.join("releases"), list.to_string()).unwrap();
    }

    /// Alle angefragten Adressen.
    fn asked(&self) -> Vec<String> {
        let args = std::fs::read_to_string(self.path("args")).unwrap_or_default();
        let mut lines = args.lines();
        let mut urls = Vec::new();
        while let Some(line) = lines.next() {
            if line == "--url" {
                urls.extend(lines.next().map(str::to_owned));
            }
        }
        urls
    }

    /// Die Version hinter dem festen Pfad.
    fn starts(&self) -> String {
        let out = output(Command::new(self.layout().bin_link()).arg("--version"));
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    }

    fn preset_link(&self) -> PathBuf {
        self.layout().prefix().join("share/arpeo/neu/preset.json")
    }

    fn downloads(&self) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(self.cache().join("downloads")) else {
            return Vec::new();
        };
        entries
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect()
    }
}

/// Sucht und lädt, wie die Oberfläche es tut.
fn found_and_loaded(updater: &AppUpdater) -> (Offer, Staged) {
    let offer = updater.check().unwrap().unwrap();
    let progress = Progress::default();
    let staged = updater.download(&offer, &progress).unwrap();
    assert_eq!(progress.percent(), 100);
    (offer, staged)
}

#[test]
fn from_the_search_to_the_new_version() {
    let w = World::new();
    w.publish(READY, &w.key, |_| {});
    let (first, _) = w.updater(OLD);
    assert_eq!(first.remembered(), Ok(None));
    let offer = first.check().unwrap().unwrap();
    assert_eq!(offer.version, NEW);
    assert_eq!(offer.notes, "- neu");
    assert_eq!(offer.project_format, 5);
    assert_eq!(w.asked()[0], crate::update::releases::RELEASES_URL);

    // Programm neu gestartet: die Marke steht ohne Anfrage wieder da.
    let before = w.asked().len();
    let (second, _) = w.updater(OLD);
    assert_eq!(second.remembered(), Ok(Some(offer.clone())));
    assert_eq!(w.asked().len(), before);
    let progress = Progress::default();
    let staged = second.download(&offer, &progress).unwrap();
    assert_eq!(w.asked().len(), before + 1, "nur das Archiv");

    // Und noch einmal: das geladene Archiv wird geprüft und wiederverwendet.
    let (third, restart) = w.updater(OLD);
    assert_eq!(third.remembered(), Ok(Some(offer.clone())));
    assert_eq!(
        third.download(&offer, &Progress::default()),
        Ok(staged.clone())
    );
    assert_eq!(w.asked().len(), before + 1);

    third.install(&staged).unwrap();
    assert_eq!(
        w.starts(),
        format!("Arpeo {OLD}"),
        "noch nicht umgeschaltet"
    );
    assert!(w.layout().exe_of(&v(NEW)).is_file(), "schon abgelegt");
    assert_eq!(restart.take(), None);

    let project = Path::new("/m/Mein Song.arpeo");
    third.restart(Some(project)).unwrap();
    assert_eq!(restart.take(), Some(Some(project.to_path_buf())));
    assert_eq!(w.starts(), format!("Arpeo {NEW}"));
    assert_eq!(w.layout().previous(), Some(v(OLD)));
    assert_eq!(std::fs::read_to_string(w.preset_link()).unwrap(), "{}");

    let outcome = relaunch::watch(&w.layout(), &v(OLD), Some(project), WAIT);
    assert_eq!(outcome, Outcome::Ready);

    // Die neue Version räumt Angebot und Download weg.
    let (new, _) = w.updater(NEW);
    assert_eq!(new.remembered(), Ok(None));
    assert_eq!(w.downloads(), Vec::<String>::new());
    assert!(!w.cache().join("offer.json").exists());
}

#[test]
fn a_new_version_that_fails_gives_way_to_the_old_one() {
    let w = World::new();
    w.publish(BROKEN, &w.key, |_| {});
    let (updater, _) = w.updater(OLD);
    let (_, staged) = found_and_loaded(&updater);
    updater.install(&staged).unwrap();
    updater.restart(None).unwrap();

    let outcome = relaunch::watch(&w.layout(), &v(OLD), None, WAIT);

    assert_eq!(outcome, Outcome::Failed(v(NEW)));
    assert_eq!(w.starts(), format!("Arpeo {OLD}"));
    assert!(w.preset_link().symlink_metadata().is_err());
}

/// Kopiert wird im Hintergrund durch `install`. Ohne das schaltet `restart` nichts um.
#[test]
fn restart_only_switches_what_install_laid_down() {
    let w = World::new();
    w.publish(READY, &w.key, |_| {});
    let (updater, restart) = w.updater(OLD);
    let (_, staged) = found_and_loaded(&updater);

    assert!(updater.restart(None).is_err());
    assert_eq!(restart.take(), None);
    assert_eq!(w.starts(), format!("Arpeo {OLD}"));

    updater.install(&staged).unwrap();
    updater.restart(None).unwrap();
    assert_eq!(restart.take(), Some(None));
    assert_eq!(w.starts(), format!("Arpeo {NEW}"));
}

/// Eine Suche, die nach dem Laden antwortet, nimmt dem geladenen Update nichts weg.
#[test]
fn a_late_search_keeps_the_chosen_update() {
    for answer in ["nichts", "falsche Signatur"] {
        let w = World::new();
        w.publish(READY, &w.key, |_| {});
        let (updater, restart) = w.updater(OLD);
        let (_, staged) = found_and_loaded(&updater);

        if answer == "nichts" {
            std::fs::write(w.path("serve/releases"), "[]").unwrap();
            assert_eq!(updater.check(), Ok(None));
        } else {
            let bytes = std::fs::read(w.path("serve").join(manifest_name(&v(NEW)))).unwrap();
            let signature = w.path("serve").join(signature_name(&v(NEW)));
            std::fs::write(signature, TestKey::new(2).sign(&bytes)).unwrap();
            assert_eq!(updater.check(), Err(UpdateError::Signature));
        }

        assert_eq!(w.downloads(), [archive_name(&v(NEW))], "{answer}");
        updater.install(&staged).unwrap();
        updater.restart(None).unwrap();
        assert_eq!(restart.take(), Some(None), "{answer}");
        assert_eq!(w.starts(), format!("Arpeo {NEW}"), "{answer}");
    }
}

fn mode(path: &Path, mode: u32) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

/// Darf ein anderer in den Cache schreiben, wird nichts davon benutzt.
#[test]
fn a_cache_others_can_write_is_refused() {
    for open in ["cache", "cache/arpeo", "cache/arpeo/update"] {
        let w = World::new();
        w.publish(READY, &w.key, |_| {});
        std::fs::create_dir_all(w.cache()).unwrap();
        mode(&w.path(open), 0o775);
        let (updater, _) = w.updater(OLD);

        let error = updater.check().unwrap_err();

        assert!(
            error.detail().contains("may write there"),
            "{open}: {error:?}"
        );
        assert!(w.asked().is_empty(), "{open}");
        assert_eq!(updater.remembered(), Ok(None));
    }
}

#[test]
fn opened_rights_stop_the_install_before_unpacking() {
    for open in ["cache/arpeo/update", "cache/arpeo/update/unpacked"] {
        let w = World::new();
        w.publish(READY, &w.key, |_| {});
        let (updater, _) = w.updater(OLD);
        let (_, staged) = found_and_loaded(&updater);
        std::fs::create_dir_all(w.path("cache/arpeo/update/unpacked")).unwrap();
        mode(&w.path(open), 0o777);

        assert!(updater.install(&staged).is_err(), "{open}");
        assert!(!w.layout().version_dir(&v(NEW)).exists(), "{open}");
        assert_eq!(w.starts(), format!("Arpeo {OLD}"));
    }
}

#[test]
fn a_foreign_signature_is_refused_and_nothing_is_kept() {
    let w = World::new();
    w.publish(READY, &TestKey::new(2), |_| {});
    let (updater, _) = w.updater(OLD);
    assert_eq!(updater.check(), Err(UpdateError::Signature));
    assert!(!w.cache().join("offer.json").exists());
    assert_eq!(w.updater(OLD).0.remembered(), Ok(None));
}

#[test]
fn a_changed_memory_or_archive_is_refused_and_deleted() {
    let w = World::new();
    w.publish(READY, &w.key, |_| {});
    let (updater, _) = w.updater(OLD);
    let (offer, staged) = found_and_loaded(&updater);

    // Ein verändertes Archiv wird neu geladen, nie benutzt.
    std::fs::write(&staged.path, b"falsch").unwrap();
    updater.install(&staged).unwrap();
    assert_ne!(std::fs::read(&staged.path).unwrap(), b"falsch");

    let stored = w.cache().join("offer.json");
    let text = std::fs::read_to_string(&stored).unwrap();
    std::fs::write(&stored, text.replace("- neu", "- boese")).unwrap();
    let (again, _) = w.updater(OLD);
    assert_eq!(again.remembered(), Err(UpdateError::Signature));
    assert!(!stored.exists());
    assert_eq!(w.downloads(), Vec::<String>::new());
    assert!(again.download(&offer, &Progress::default()).is_err());
}

#[test]
fn a_release_for_newer_updaters_asks_for_an_install_by_hand() {
    let w = World::new();
    w.publish(READY, &w.key, |m| m["min_updater"] = json!(2));
    let (updater, _) = w.updater(OLD);
    assert_eq!(
        updater.check(),
        Err(UpdateError::ManualInstall(NEW.to_owned()))
    );
}

#[test]
fn network_trouble_is_named_and_a_limit_is_respected() {
    let w = World::new();
    w.publish(READY, &w.key, |_| {});
    let (updater, _) = w.updater(OLD);
    std::fs::write(w.path("reply"), "exit 6\n").unwrap();
    assert_eq!(updater.check(), Err(UpdateError::Offline));

    let limit = "printf '429\\n\\n99999999999\\n'; exit 22\n";
    std::fs::write(w.path("reply"), limit).unwrap();
    assert_eq!(updater.check(), Err(UpdateError::RateLimited));
    let before = w.asked().len();
    assert_eq!(updater.check(), Err(UpdateError::RateLimited));
    assert_eq!(w.asked().len(), before, "bis dahin keine Anfrage");
}

#[test]
fn a_cancelled_download_says_so() {
    let w = World::new();
    w.publish(READY, &w.key, |_| {});
    let (updater, _) = w.updater(OLD);
    let offer = updater.check().unwrap().unwrap();
    let progress = Progress::default();
    progress.cancel();
    assert_eq!(
        updater.download(&offer, &progress),
        Err(UpdateError::Cancelled)
    );
}

#[test]
fn an_install_folder_without_write_access_is_reported() {
    let w = World::new();
    w.publish(READY, &w.key, |_| {});
    let (updater, _) = w.updater(OLD);
    let (_, staged) = found_and_loaded(&updater);
    let root = w.layout().root();
    let versions = root.join("versions");
    std::fs::set_permissions(&versions, std::fs::Permissions::from_mode(0o555)).unwrap();
    // Root darf trotzdem schreiben, dann sagt der Test nichts.
    if std::fs::File::create(versions.join("probe")).is_err() {
        assert_eq!(updater.install(&staged), Err(UpdateError::ReadOnly));
        assert_eq!(w.starts(), format!("Arpeo {OLD}"));
    }
    std::fs::set_permissions(&versions, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn tidying_never_leaves_the_own_folders() {
    let w = World::new();
    let outside = w.path("fremd");
    write(&outside.join("1/wichtig"), "meins", false);
    write(
        &outside.join(archive_name(&v("0.5.0"))),
        "auch meins",
        false,
    );
    std::fs::create_dir_all(w.cache()).unwrap();
    for folder in ["downloads", "unpacked", "check"] {
        symlink(&outside, w.cache().join(folder)).unwrap();
    }
    let (updater, _) = w.updater(OLD);
    assert_eq!(updater.remembered(), Ok(None));
    assert!(outside.join("1/wichtig").exists());
    assert!(outside.join(archive_name(&v("0.5.0"))).exists());
}

/// Ist ein eigener Ordner ein Link anderswohin, wird dort weder geschrieben noch gelöscht.
#[test]
fn a_linked_folder_is_refused() {
    for folder in ["check", "downloads", "unpacked"] {
        let w = World::new();
        w.publish(READY, &w.key, |_| {});
        let outside = w.path("fremd");
        let own = std::process::id().to_string();
        write(&outside.join(&own).join("wichtig"), "meins", false);
        std::fs::create_dir_all(w.cache()).unwrap();
        symlink(&outside, w.cache().join(folder)).unwrap();
        let (updater, _) = w.updater(OLD);

        let result = updater.check().and_then(|offer| {
            let staged = updater.download(&offer.unwrap(), &Progress::default())?;
            updater.install(&staged)
        });

        assert!(result.is_err(), "{folder}");
        let left: Vec<_> = std::fs::read_dir(&outside)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(left, std::slice::from_ref(&own), "{folder}");
        assert!(outside.join(own).join("wichtig").exists(), "{folder}");
    }
}

#[test]
fn old_downloads_and_leftovers_are_removed() {
    let w = World::new();
    let cache = w.cache();
    let old = cache.join("downloads").join(archive_name(&v("0.0.5")));
    write(&old, "alt", false);
    // Eine Prozessnummer, die es nicht gibt.
    write(&cache.join("unpacked/999999999/rest"), "rest", false);
    write(&cache.join("downloads/fremd.txt"), "bleibt", false);
    let (updater, _) = w.updater(OLD);
    assert_eq!(updater.remembered(), Ok(None));
    assert!(!old.exists());
    assert!(!cache.join("unpacked/999999999").exists());
    assert_eq!(w.downloads(), ["fremd.txt"]);
}

#[test]
fn only_a_managed_install_with_keys_updates_itself() {
    let managed = InstallKind::Managed {
        layout: Layout::new("/p"),
        version: v(OLD),
    };
    let flat = InstallKind::Flat {
        prefix: "/p".into(),
    };
    let cases = [
        (&managed, Mode::Active),
        (&InstallKind::Pacman, Mode::PackageManager),
        (&flat, Mode::Off),
        (&InstallKind::Developer, Mode::Off),
        (&InstallKind::Unknown, Mode::Off),
    ];
    for (kind, mode) in cases {
        assert_eq!(mode_for(kind, true), mode, "{kind:?}");
        assert_eq!(mode_for(kind, false), Mode::Off, "{kind:?}");
    }
}

/// Nichts, was das Programm zur Laufzeit liest, kann Adresse oder Schlüssel ersetzen. Gelesen
/// werden nur die Ordner des Nutzers.
#[test]
fn no_environment_variable_reaches_address_or_keys() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = vec![src.join("bin/arpeo.rs")];
    let mut folders = vec![src.join("update")];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_str().unwrap();
            if name.ends_with("tests.rs") || name == "tests" || name == "testkit.rs" {
                continue;
            }
            if path.is_dir() {
                folders.push(path);
            } else {
                files.push(path);
            }
        }
    }
    assert!(files.len() > 8, "{files:?}");
    let allowed = ["HOME", "XDG_CACHE_HOME", "RUSTDAW_MOCK"];
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        // Die Tests am Ende einer Datei zählen nicht.
        let code = text.split("#[cfg(test)]\nmod tests {").next().unwrap();
        assert!(!code.contains("option_env!"), "{file:?}");
        for (at, _) in code.match_indices("env::var") {
            let call = &code[at..];
            let name = call.split('"').nth(1).unwrap_or_default();
            assert!(allowed.contains(&name), "{file:?}: {name}");
        }
    }
}

/// Für `release.yml`: das echte Archiv aus `$ARPEO_PROBE_DIST`, mit einem Schlüssel nur für
/// diesen Lauf unterschrieben, durch denselben Weg wie im Programm.
#[test]
#[ignore = "braucht das Archiv aus bundle.sh in ARPEO_PROBE_DIST"]
fn release_probe() {
    let dist = PathBuf::from(std::env::var_os("ARPEO_PROBE_DIST").expect("ARPEO_PROBE_DIST"));
    let manifest = std::fs::read_dir(&dist)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.to_string_lossy().ends_with(".manifest.json"))
        .expect("kein Manifest");
    let manifest: Value = serde_json::from_slice(&std::fs::read(manifest).unwrap()).unwrap();
    let version = manifest["version"].as_str().unwrap().to_owned();
    let file = manifest["file"].as_str().unwrap().to_owned();
    let w = World::new();
    std::fs::copy(dist.join(&file), w.path("serve").join(&file)).unwrap();
    // Liste, Manifest und Signatur unter den Namen dieser Version.
    let bytes = serde_json::to_vec(&manifest).unwrap();
    let serve = w.path("serve");
    let manifest_file = manifest_name(&v(&version));
    let signature_file = signature_name(&v(&version));
    std::fs::write(serve.join(&manifest_file), &bytes).unwrap();
    std::fs::write(serve.join(&signature_file), w.key.sign(&bytes)).unwrap();
    let url = "https://github.com/jona1502/arpeo_daw/releases/download/probe";
    let asset = |name: &str| json!({"name": name, "browser_download_url": format!("{url}/{name}")});
    let list = json!([{
        "tag_name": format!("v{version}"),
        "assets": [asset(&file), asset(&manifest_file), asset(&signature_file)],
    }]);
    std::fs::write(serve.join("releases"), list.to_string()).unwrap();

    let (updater, restart) = w.updater(OLD);
    let (offer, staged) = found_and_loaded(&updater);
    assert_eq!(offer.version, version);
    updater.install(&staged).unwrap();
    updater.restart(None).unwrap();
    assert_eq!(restart.take(), Some(None));
    assert_eq!(w.starts(), format!("Arpeo {version}"));
    assert_eq!(install::rollback(&w.layout()).unwrap(), v(OLD));
    assert_eq!(w.starts(), format!("Arpeo {OLD}"));
}
