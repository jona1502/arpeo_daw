//! `packaging/bundle.sh` und `packaging/manifest.py` passen zum Client: was sie bauen, liest und
//! entpackt er, und was er ablehnt, bauen sie nicht.

use std::ffi::OsStr;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use super::manifest::{Manifest, Version, manifest_name};
use super::testkit::{TempDir, TestKey};
use super::unpack::unpack;
use super::verify::{MAX_SIGNATURE, VerifyError, verify_manifest};

const VERSION: &str = "9.9.9";
const ROOT: &str = "arpeo-9.9.9-x86_64-linux";

fn version() -> Version {
    VERSION.parse().unwrap()
}
const FILES: [&str; 7] = [
    "bin/arpeo",
    "bin/rustdaw-plugin-scan",
    "bin/rustdaw-plugin-host",
    "install.sh",
    "LICENSE",
    "share/icons/hicolor/scalable/mimetypes/application-x-arpeo.svg",
    // Mit dem Ordner davor länger als die 100 Zeichen des Namensfelds von tar.
    "share/arpeo/presets/effekte/ein-ziemlich-langer-ordnername/noch-ein-langer-ordnername/preset.json",
];
/// Wie `bundle.sh` packt.
const TAR: [&str; 4] = ["--zstd", "--format=ustar", "--owner=0", "--group=0"];

fn packaging(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../packaging")
        .join(name)
}

/// `None` ohne `python3`, dann ist hier nichts zu prüfen.
fn manifest_py(args: &[&OsStr]) -> Option<Output> {
    let output = Command::new("python3")
        .arg("-I")
        .arg(packaging("manifest.py"))
        .args(args)
        .output();
    if output.is_err() {
        eprintln!("ohne python3 nicht geprüft");
    }
    output.ok()
}

fn lay(root: &Path, name: &str) {
    let path = root.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, name).unwrap();
    let mode = if name.starts_with("bin/") || name == "install.sh" {
        0o755
    } else {
        0o644
    };
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
}

/// Packt den Ordner `ROOT` in `dir`.
fn pack(dir: &Path) -> PathBuf {
    let archive = dir.join(format!("{ROOT}.tar.zst"));
    let status = Command::new("tar")
        .args(TAR)
        .arg("-C")
        .arg(dir)
        .arg("-cf")
        .arg(&archive)
        .arg(ROOT)
        .status()
        .unwrap();
    assert!(status.success());
    archive
}

fn write(archive: &Path) -> Option<Output> {
    manifest_py(&["write".as_ref(), archive.as_os_str(), VERSION.as_ref()])
}

#[test]
fn what_bundle_sh_builds_is_read_and_unpacked() {
    let script = std::fs::read_to_string(packaging("bundle.sh")).unwrap();
    let line = script.lines().find(|l| l.starts_with("tar ")).unwrap();
    assert!(
        line.starts_with(&format!("tar {} ", TAR.join(" "))),
        "{line}"
    );

    let dir = TempDir::new("bundle");
    for name in FILES {
        lay(&dir.path().join(ROOT), name);
    }
    let archive = pack(dir.path());
    let Some(written) = write(&archive) else {
        return;
    };
    assert!(written.status.success(), "{written:?}");

    let version = VERSION.parse().unwrap();
    let path = dir.path().join(manifest_name(&version));
    let manifest = Manifest::parse(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(manifest.version, version);
    assert_eq!(manifest.project_format, crate::project_file::VERSION);
    let mut listed: Vec<&str> = manifest.files.iter().map(|f| f.path.as_str()).collect();
    listed.sort_unstable();
    let mut expected = FILES.to_vec();
    expected.sort_unstable();
    assert_eq!(listed, expected);
    for file in &manifest.files {
        assert_eq!(file.size, file.path.len() as u64);
        let program = file.path.starts_with("bin/") || file.path == "install.sh";
        assert_eq!(file.executable, program, "{}", file.path);
    }
    let root = unpack(&archive, &dir.path().join("staging"), &manifest).unwrap();
    for name in FILES {
        assert_eq!(std::fs::read_to_string(root.join(name)).unwrap(), name);
    }

    let check = || {
        let args = [
            "check".as_ref(),
            path.as_os_str(),
            archive.as_os_str(),
            VERSION.as_ref(),
        ];
        manifest_py(&args).unwrap().status.success()
    };
    assert!(check());
    // Eine Liste, die nicht zum Archiv passt, fällt auf.
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, text.replace("\"LICENSE\"", "\"README\"")).unwrap();
    assert!(!check());
}

#[test]
fn a_bundle_the_client_would_refuse_gets_no_manifest() {
    for bad in [
        "lib/x.so",
        "setup.sh",
        "share/.versteckt",
        "share/arpeo/a b",
        "bin/Arpeo",
    ] {
        let dir = TempDir::new("badbundle");
        for name in FILES.iter().chain([&bad]) {
            lay(&dir.path().join(ROOT), name);
        }
        let Some(written) = write(&pack(dir.path())) else {
            return;
        };
        assert!(!written.status.success(), "{bad}");
    }

    let dir = TempDir::new("nocore");
    for name in &FILES[1..] {
        lay(&dir.path().join(ROOT), name);
    }
    let Some(written) = write(&pack(dir.path())) else {
        return;
    };
    assert!(!written.status.success(), "ohne bin/arpeo");

    let dir = TempDir::new("linked");
    for name in FILES {
        lay(&dir.path().join(ROOT), name);
    }
    std::os::unix::fs::symlink("arpeo", dir.path().join(ROOT).join("bin/link")).unwrap();
    let written = write(&pack(dir.path())).unwrap();
    assert!(!written.status.success(), "mit Link");
}

#[test]
fn the_difference_to_the_previous_list_is_shown() {
    let dir = TempDir::new("diff");
    let list = |name: &str, files: &str| {
        let path = dir.path().join(name);
        std::fs::write(&path, format!("{{\"files\":[{files}]}}")).unwrap();
        path
    };
    let file = |path: &str, size: u32, sha: &str, executable: bool| {
        format!(
            "{{\"path\":\"{path}\",\"size\":{size},\"sha256\":\"{sha}\",\"executable\":{executable}}}"
        )
    };
    let old = list(
        "alt",
        &[
            file("bin/arpeo", 10, "a", true),
            file("share/weg", 1, "a", false),
            file("LICENSE", 2, "a", false),
        ]
        .join(","),
    );
    let new = list(
        "neu",
        &[
            file("bin/arpeo", 12, "b", true),
            file("share/dazu", 3, "a", true),
            file("LICENSE", 2, "a", false),
        ]
        .join(","),
    );
    let diff = |old: &OsStr| manifest_py(&["diff".as_ref(), old, new.as_os_str()]);
    let Some(output) = diff(old.as_os_str()) else {
        return;
    };
    let text = String::from_utf8(output.stdout).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(
        lines,
        [
            "~ bin/arpeo: 10 -> 12 Byte",
            "+ share/dazu: 3 Byte, ausführbar",
            "- share/weg",
            "1 unverändert",
        ]
    );
    // Ohne vorige Liste ist alles neu.
    let text = String::from_utf8(diff("-".as_ref()).unwrap().stdout).unwrap();
    assert_eq!(text.lines().filter(|l| l.starts_with("+ ")).count(), 3);
}

/// Was `sign-release.sh` statt `gh` ruft: ein Entwurf mit Archiv und Manifest aus `$GH_DIR`,
/// ein früheres Release `v0.1.0` ohne Liste. Hochgeladenes landet in `$GH_DIR/uploaded`.
const GH: &str = r#"#!/bin/sh
case "$1 $2" in
"release view")
  case "$*" in *isDraft*) echo true ;; *) cat "$GH_DIR/commit" ;; esac ;;
"release download")
  while [ $# -gt 0 ]; do
    if [ "$1" = --dir ]; then dir=$2; fi
    shift
  done
  cp "$GH_DIR"/dist/* "$dir"/ ;;
"release upload")
  mkdir -p "$GH_DIR/uploaded" && cp "$4" "$GH_DIR/uploaded/" ;;
"release edit") : >"$GH_DIR/published" ;;
"attestation verify") ;;
"api "*)
  case "$*" in *endswith*) ;; *) echo v0.1.0 ;; esac ;;
*) exit 1 ;;
esac
"#;

/// Ein Repo mit `sign-release.sh`, einem Entwurf für Version [`VERSION`] und falschem `gh`.
struct Draft {
    dir: TempDir,
    commit: String,
}

impl Draft {
    /// `key` ist der Inhalt von `packaging/keys/arbeit.pub`.
    fn new(key: &str) -> Self {
        let mut draft = Self {
            dir: TempDir::new("sign"),
            commit: String::new(),
        };
        for name in ["sign-release.sh", "manifest.py"] {
            let text = std::fs::read_to_string(packaging(name)).unwrap();
            draft.write(&format!("repo/packaging/{name}"), &text, 0o755);
        }
        draft.write("repo/packaging/keys/arbeit.pub", key, 0o644);
        draft.write("repo/Cargo.toml", "version = \"9.9.9\"\n", 0o644);
        draft.write(
            "repo/crates/app/src/project_file.rs",
            "pub const VERSION: u32 = 4;\n",
            0o644,
        );
        draft.write(
            "repo/packaging/notes/9.9.9.md",
            "Neu\u{1b}[2Jweg\rueber\u{202e}\n",
            0o644,
        );
        draft.write("tools/gh", GH, 0o755);

        std::fs::create_dir_all(draft.at("origin")).unwrap();
        draft.git("origin", "a", &["init", "-q", "--bare", "-b", "main"]);
        draft.git("repo", "a", &["init", "-q", "-b", "main"]);
        draft.git("repo", "a", &["add", "-A"]);
        draft.git("repo", "a", &["commit", "-q", "-m", "Anfang"]);
        draft.git("repo", "a", &["tag", "v0.1.0"]);
        let subject = "Betreff \u{1b}]0;boese\u{7}";
        draft.git(
            "repo",
            "a",
            &["commit", "-q", "--allow-empty", "-m", subject],
        );
        let author = "Autor\u{202e}";
        draft.git(
            "repo",
            author,
            &["commit", "-q", "--allow-empty", "-m", "zweiter"],
        );
        let origin = draft.at("origin").display().to_string();
        draft.git("repo", "a", &["remote", "add", "origin", &origin]);
        draft.git("repo", "a", &["push", "-q", "origin", "main", "v0.1.0"]);
        // Das frühere Release muss erst geholt werden.
        draft.git("repo", "a", &["tag", "-d", "v0.1.0"]);
        draft.commit = draft.git("repo", "a", &["rev-parse", "HEAD"]);
        draft.write("gh/commit", &format!("{}\n", draft.commit), 0o644);

        let root = draft.at("gh/dist").join(ROOT);
        for name in FILES {
            lay(&root, name);
        }
        let archive = pack(&draft.at("gh/dist"));
        std::fs::remove_dir_all(root).unwrap();
        let out = Command::new("python3")
            .arg("-I")
            .arg(draft.at("repo/packaging/manifest.py"))
            .arg("write")
            .arg(&archive)
            .arg(VERSION)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        draft
    }

    fn at(&self, rest: &str) -> PathBuf {
        self.dir.path().join(rest)
    }

    fn write(&self, rest: &str, text: &str, mode: u32) {
        let path = self.at(rest);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    /// Nichts vom echten Zuhause: weder Git Einstellungen noch Schlüssel.
    fn environment(&self, command: &mut Command) {
        command
            .env("HOME", self.dir.path())
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_EMAIL", "a@example.invalid")
            .env("GIT_COMMITTER_NAME", "c")
            .env("GIT_COMMITTER_EMAIL", "c@example.invalid");
    }

    fn git(&self, folder: &str, author: &str, args: &[&str]) -> String {
        let mut command = Command::new("git");
        command.arg("-C").arg(self.at(folder)).args(args);
        self.environment(&mut command);
        let out = command.env("GIT_AUTHOR_NAME", author).output().unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    }

    /// Führt `sign-release.sh` mit `args` aus und tippt `answers`. Gibt Erfolg und alles Gesagte.
    fn sign_release(&self, args: &[&str], answers: &str) -> (bool, String) {
        let mut path = self.at("tools").into_os_string();
        path.push(":");
        path.push(std::env::var_os("PATH").unwrap_or_default());
        let mut command = Command::new("sh");
        command
            .arg(self.at("repo/packaging/sign-release.sh"))
            .args(args)
            .env("PATH", path)
            .env("GH_DIR", self.at("gh"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        self.environment(&mut command);
        let mut child = command.spawn().unwrap();
        // Bricht das Skript vorher ab, liest niemand mehr.
        let _ = child.stdin.take().unwrap().write_all(answers.as_bytes());
        let out = child.wait_with_output().unwrap();
        let said = [out.stdout, out.stderr].concat();
        (out.status.success(), String::from_utf8(said).unwrap())
    }

    fn uploaded(&self) -> PathBuf {
        self.at("gh/uploaded")
            .join(format!("{ROOT}.manifest.json.minisig"))
    }
}

/// Fremde Texte kommen ohne Steuerzeichen ins Terminal, und die Commits seit dem vorigen
/// Release stehen da.
#[test]
fn signing_shows_the_commits_and_no_control_characters() {
    if manifest_py(&["show".as_ref()]).is_none() {
        return;
    }
    let draft = Draft::new("Schlüssel\n");
    let (done, said) = draft.sign_release(&["--dry-run", VERSION], "");

    assert!(done, "{said}");
    let raw: Vec<char> = said
        .chars()
        .filter(|&c| (c.is_control() && c != '\n' && c != '\t') || c == '\u{202e}')
        .collect();
    assert!(raw.is_empty(), "{raw:?} in {said}");
    // Ein einzelnes `\r` in den Notizen liest Python schon als Zeilenende.
    for shown in [
        "Neu\\x1b[2Jweg",
        "ueber\\u202e",
        "Betreff \\x1b]0;boese\\x07",
    ] {
        assert!(said.contains(shown), "{shown} fehlt: {said}");
    }
    assert!(
        said.contains("zweiter") && said.contains("Autor\\u202e"),
        "{said}"
    );
    assert!(said.contains("Commits seit v0.1.0"), "{said}");
    assert!(
        !said.contains("Anfang"),
        "nur seit dem vorigen Release: {said}"
    );
}

#[test]
fn an_old_minisign_is_refused_with_a_clear_message() {
    for version in ["0.11", "0.12", "1.0"] {
        let draft = Draft::new("Schlüssel\n");
        let fake = format!("#!/bin/sh\necho minisign {version}\n");
        draft.write("tools/minisign", &fake, 0o755);
        draft.write(".minisign/arpeo-arbeit.key", "kein Schlüssel\n", 0o600);
        for args in [&[VERSION][..], &["--init", "reserve"]] {
            let (done, said) = draft.sign_release(args, "j\nj\nj\n");
            assert!(!done, "{said}");
            let wanted = format!("minisign {version} kann nicht");
            assert!(said.contains(&wanted) && said.contains("2.0"), "{said}");
        }
        assert!(!draft.uploaded().exists());
        assert!(!draft.at("repo/packaging/keys/reserve.pub").exists());
    }
}

/// Wer den Schlüssel selbst mit minisign angelegt hat, nennt ihn oft wie die `.pub` Datei.
#[test]
fn the_key_is_also_found_under_its_short_name() {
    if manifest_py(&["show".as_ref()]).is_none() {
        return;
    }
    let draft = Draft::new("Schlüssel\n");
    draft.write(".minisign/arbeit.key", "kein Schlüssel\n", 0o600);
    let (done, said) = draft.sign_release(&["--dry-run", VERSION], "");
    assert!(done, "{said}");
    assert!(said.contains(".minisign/arbeit.key"), "{said}");
}

/// `minisign` ab Version 2, sonst gibt es hier nichts zu prüfen.
fn minisign(home: &Path, args: &[&OsStr]) -> Option<Output> {
    let run = |args: &[&OsStr]| {
        Command::new("minisign")
            .args(args)
            .env("HOME", home)
            .stdin(Stdio::null())
            .output()
            .ok()
    };
    let version = String::from_utf8(run(&["-v".as_ref()])?.stdout).ok()?;
    let major: u32 = version
        .strip_prefix("minisign ")?
        .split('.')
        .next()?
        .parse()
        .ok()?;
    if major < 2 {
        return None;
    }
    run(args)
}

/// Ein Wegwerfschlüssel in `dir`, ohne Passwort: öffentlicher Text und Pfad des privaten. Mit
/// `-E` als Ed25519.
fn throwaway(dir: &Path, name: &str, extra: &[&str]) -> Option<(String, PathBuf)> {
    let public = dir.join(format!("{name}.pub"));
    let secret = dir.join(format!("{name}.key"));
    let mut args: Vec<&OsStr> = vec!["-G".as_ref(), "-W".as_ref()];
    args.extend(extra.iter().map(OsStr::new));
    args.extend([
        "-p".as_ref(),
        public.as_os_str(),
        "-s".as_ref(),
        secret.as_os_str(),
    ]);
    let made = minisign(dir, &args)?;
    assert!(made.status.success(), "{made:?}");
    Some((std::fs::read_to_string(public).unwrap(), secret))
}

/// Der ganze Weg mit dem echten minisign: `sign-release.sh` unterschreibt und lädt hoch, der
/// Updater prüft, was hochgeladen wurde.
#[test]
fn the_whole_way_with_minisign_2() {
    let keys = TempDir::new("minisign");
    let Some((public, secret)) = throwaway(keys.path(), "wurf", &[]) else {
        eprintln!("ohne minisign 2 nicht geprüft");
        return;
    };
    let draft = Draft::new(&public);
    let (done, said) =
        draft.sign_release(&["--key", secret.to_str().unwrap(), VERSION], "j\nj\nn\n");
    assert!(done, "{said}");

    let signature = std::fs::read_to_string(draft.uploaded()).expect(&said);
    assert!(signature.len() as u64 <= MAX_SIGNATURE);
    let trusted = format!("trusted comment: arpeo 9.9.9 commit {}", draft.commit);
    assert!(signature.lines().any(|l| l == trusted), "{signature}");
    let manifest = std::fs::read(draft.at("gh/dist").join(manifest_name(&version()))).unwrap();
    let check = |bytes: &[u8], signature: &str, key: &str| {
        verify_manifest(bytes, signature, &[key], "0.1.0".parse().unwrap())
    };
    let read = check(&manifest, &signature, &public).unwrap();
    assert_eq!(read.version, version());

    let mut content = manifest.clone();
    content.extend_from_slice(b" ");
    let comment = signature.replace("arpeo 9.9.9", "arpeo 9.9.8");
    let (other, _) = throwaway(keys.path(), "fremd", &[]).unwrap();
    for (bytes, signature, key) in [
        (&content, &signature, &public),
        (&manifest, &comment, &public),
        (&manifest, &signature, &other),
    ] {
        let result = check(bytes, signature, key);
        assert!(
            matches!(result, Err(VerifyError::BadSignature)),
            "{result:?}"
        );
    }

    // Die Testschlüssel aus openssl sind dasselbe Format: minisign prüft sie auch.
    let test = TestKey::new(3);
    let files = [
        ("t.pub", test.public.clone()),
        ("t.data", "inhalt".to_owned()),
        ("t.minisig", test.sign(b"inhalt")),
    ]
    .map(|(name, text)| {
        let path = keys.path().join(name);
        std::fs::write(&path, text).unwrap();
        path
    });
    let args = ["-V", "-q", "-p"].map(OsStr::new);
    let verified = minisign(
        keys.path(),
        &[
            args[0],
            args[1],
            args[2],
            files[0].as_os_str(),
            "-m".as_ref(),
            files[1].as_os_str(),
            "-x".as_ref(),
            files[2].as_os_str(),
        ],
    )
    .unwrap();
    assert!(verified.status.success(), "{verified:?}");
}

/// Ein Ed25519 Schlüssel taugt nicht, das fällt vor dem Hochladen auf.
#[test]
fn signing_with_ed25519_stops_before_the_upload() {
    let keys = TempDir::new("minisign-ed");
    let Some((public, secret)) = throwaway(keys.path(), "ed", &["-E"]) else {
        eprintln!("ohne minisign 2 nicht geprüft");
        return;
    };
    let draft = Draft::new(&public);
    let (done, said) =
        draft.sign_release(&["--key", secret.to_str().unwrap(), VERSION], "j\nj\nn\n");
    assert!(!done, "{said}");
    assert!(said.contains("SLH-DSA"), "{said}");
    assert!(!draft.uploaded().exists());
}

/// Das Skript des Schritts, der in `release.yml` die Signatur prüft und veröffentlicht.
fn publish_step() -> String {
    let workflow = packaging("../.github/workflows/release.yml");
    let text = std::fs::read_to_string(workflow).unwrap();
    let mut lines = text
        .lines()
        .skip_while(|l| !l.contains("name: Signatur prüfen und veröffentlichen"))
        .skip_while(|l| !l.trim_start().starts_with("run: |"));
    assert!(lines.next().is_some(), "Schritt nicht gefunden");
    lines
        .take_while(|l| l.is_empty() || l.starts_with("          "))
        .flat_map(|l| [l.get(10..).unwrap_or_default(), "\n"])
        .collect()
}

/// Führt den Schritt im Repo von `draft` aus. `true`, wenn er veröffentlicht hat.
fn publishes(draft: &Draft) -> (bool, String) {
    let _ = std::fs::remove_file(draft.at("gh/published"));
    // Der Test installiert nie etwas.
    for tool in ["sudo", "apt-get", "pacman"] {
        draft.write(&format!("tools/{tool}"), "#!/bin/sh\nexit 97\n", 0o755);
    }
    let mut path = draft.at("tools").into_os_string();
    path.push(":");
    path.push(std::env::var_os("PATH").unwrap_or_default());
    let mut command = Command::new("bash");
    command
        .args(["-c", &publish_step()])
        .current_dir(draft.at("repo"))
        .env("PATH", path)
        .env("GH_DIR", draft.at("gh"))
        .env("VERSION", VERSION)
        .stdin(Stdio::null());
    draft.environment(&mut command);
    let out = command.output().unwrap();
    let said = String::from_utf8_lossy(&[out.stdout, out.stderr].concat()).into_owned();
    let published = draft.at("gh/published").exists();
    assert_eq!(published, out.status.success(), "{said}");
    (published, said)
}

#[test]
fn the_release_is_published_only_with_a_valid_slh_dsa_signature() {
    let keys = TempDir::new("publish");
    let Some((public, secret)) = throwaway(keys.path(), "wurf", &[]) else {
        eprintln!("ohne minisign 2 nicht geprüft");
        return;
    };
    let draft = Draft::new(&public);
    let manifest = draft.at("gh/dist").join(manifest_name(&version()));
    let signature = draft.at(&format!("gh/dist/{ROOT}.manifest.json.minisig"));
    let sign = |secret: &Path| {
        let args = [
            "-S".as_ref(),
            "-s".as_ref(),
            secret.as_os_str(),
            "-m".as_ref(),
            manifest.as_os_str(),
            "-x".as_ref(),
            signature.as_os_str(),
        ];
        assert!(minisign(keys.path(), &args).unwrap().status.success());
    };

    sign(&secret);
    let (published, said) = publishes(&draft);
    assert!(published, "{said}");

    let (_, foreign) = throwaway(keys.path(), "fremd", &[]).unwrap();
    sign(&foreign);
    assert!(!publishes(&draft).0, "fremder Schlüssel");

    let (ed_public, ed) = throwaway(keys.path(), "ed", &["-E"]).unwrap();
    draft.write("repo/packaging/keys/arbeit.pub", &ed_public, 0o644);
    sign(&ed);
    assert!(!publishes(&draft).0, "Ed25519 nimmt die App nicht");

    draft.write("repo/packaging/keys/arbeit.pub", &public, 0o644);
    sign(&secret);
    draft.write("tools/minisign", "#!/bin/sh\necho minisign 0.11\n", 0o755);
    let (published, said) = publishes(&draft);
    assert!(!published && said.contains("SLH-DSA"), "{said}");
}
