//! Installation in Versionsordnern, Umschalten und Rollback.
//!
//! ```text
//! <prefix>/lib/arpeo/versions/<v>/{bin,share}
//! <prefix>/lib/arpeo/current  -> versions/<v>
//! <prefix>/lib/arpeo/previous -> versions/<alt>
//! <prefix>/bin/arpeo          -> ../lib/arpeo/current/bin/arpeo
//! <prefix>/share/...          -> ../lib/arpeo/current/share/...
//! ```
//!
//! Jeder Wechsel ist ein `rename` eines neuen Links. Ein Abbruch an jeder Stelle lässt das
//! bisherige oder das neue Arpeo startbar, nie ein halbes. `update.lock` hält, wer etwas ändert,
//! jede laufende Instanz hält eine geteilte Sperre auf ihre Version.

use std::fs::{File, OpenOptions, TryLockError};
use std::io::{self, ErrorKind};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use super::Version;

/// Die Programme jeder Version. Die Helfer liegen neben `arpeo`, dort sucht es sie.
const BINARIES: [&str; 3] = ["arpeo", "rustdaw-plugin-scan", "rustdaw-plugin-host"];
/// Die Helfer einer flachen Installation (bis 0.1.2).
const HELPERS: [&str; 2] = ["rustdaw-plugin-scan", "rustdaw-plugin-host"];
const DESKTOP: &str = "share/applications/arpeo.desktop";
const UPDATE_LOCK: &str = "update.lock";
const VERSION_LOCK: &str = "in-use.lock";
/// Anfang des Ordners, in den gerade kopiert wird.
const STAGING: &str = ".neu-";
/// So lange wartet ein Wechsel auf einen anderen.
const LOCK_WAIT: Duration = Duration::from_millis(if cfg!(test) { 200 } else { 5000 });
/// So lange darf `arpeo --version` der neuen Version brauchen.
const PROBE_TIMEOUT: Duration = Duration::from_secs(20);

/// Die Orte einer Installation unter `prefix`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    prefix: PathBuf,
}

impl Layout {
    pub fn new(prefix: impl Into<PathBuf>) -> Self {
        Self {
            prefix: prefix.into(),
        }
    }

    pub fn prefix(&self) -> &Path {
        &self.prefix
    }

    /// `<prefix>/lib/arpeo`.
    pub fn root(&self) -> PathBuf {
        self.prefix.join("lib/arpeo")
    }

    pub fn version_dir(&self, version: &Version) -> PathBuf {
        self.root().join("versions").join(version.to_string())
    }

    /// Das Programm der Version `version`.
    pub fn exe_of(&self, version: &Version) -> PathBuf {
        self.version_dir(version).join("bin/arpeo")
    }

    /// Der feste Pfad, über den Menü, Dateityp und Kommandozeile starten.
    pub fn bin_link(&self) -> PathBuf {
        self.prefix.join("bin/arpeo")
    }

    /// Die aktive Version.
    pub fn current(&self) -> Option<Version> {
        linked_version(&self.root().join("current"))
    }

    /// Die Version, auf die ein Rollback zurückgeht.
    pub fn previous(&self) -> Option<Version> {
        linked_version(&self.root().join("previous"))
    }
}

fn linked_version(link: &Path) -> Option<Version> {
    let target = std::fs::read_link(link).ok()?;
    target.strip_prefix("versions").ok()?.to_str()?.parse().ok()
}

/// Wie das laufende Arpeo installiert ist.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InstallKind {
    /// In Versionsordnern, darf sich selbst aktualisieren.
    Managed { layout: Layout, version: Version },
    /// Flach nach `<prefix>/bin` (bis 0.1.2), `install.sh` stellt um.
    Flat { prefix: PathBuf },
    /// Vom Paketmanager, nur ein Hinweis.
    Pacman,
    /// Aus `target/`, nie anfassen.
    Developer,
    /// Alles andere, nie anfassen.
    Unknown,
}

/// Erkennt die Installation am Pfad des laufenden Programms `exe` (Links aufgelöst, wie
/// `current_exe`). `home` zählt nicht zum Pfad, ein Nutzer darf `target` heißen.
pub fn detect(exe: &Path, home: &Path) -> InstallKind {
    // Linux hängt das an, wenn die Datei inzwischen ersetzt wurde.
    let exe = exe
        .to_str()
        .and_then(|s| s.strip_suffix(" (deleted)"))
        .map_or(exe, Path::new);
    if let Some((layout, version)) = managed(exe) {
        return InstallKind::Managed { layout, version };
    }
    let own = exe.strip_prefix(home).unwrap_or(exe);
    if own.components().any(|c| c.as_os_str() == "target") {
        return InstallKind::Developer;
    }
    if exe.starts_with("/usr/bin") {
        return InstallKind::Pacman;
    }
    let prefix = exe
        .parent()
        .filter(|bin| exe.ends_with("bin/arpeo") && bin.ends_with("bin"))
        .and_then(Path::parent);
    match prefix {
        Some(prefix) if prefix.join("share/licenses/arpeo").is_dir() => InstallKind::Flat {
            prefix: prefix.to_path_buf(),
        },
        _ => InstallKind::Unknown,
    }
}

/// `<prefix>/lib/arpeo/versions/<v>/bin/arpeo`.
fn managed(exe: &Path) -> Option<(Layout, Version)> {
    let mut up = exe.ancestors();
    let dir = up.nth(2)?;
    let version: Version = dir.file_name()?.to_str()?.parse().ok()?;
    let layout = Layout::new(up.nth(3)?);
    (layout.exe_of(&version) == exe).then_some((layout, version))
}

/// Geteilte Sperre einer laufenden Instanz: ihre Version wird nicht gelöscht.
#[derive(Debug)]
pub struct VersionLock {
    _file: File,
}

fn lock_file(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .mode(0o644)
        .open(path)
}

/// Hält `version` fest, solange das Ergebnis lebt.
pub fn hold(layout: &Layout, version: &Version) -> io::Result<VersionLock> {
    let file = lock_file(&layout.version_dir(version).join(VERSION_LOCK))?;
    file.lock_shared()?;
    Ok(VersionLock { _file: file })
}

/// Exklusiv für jede Änderung an der Installation, höchstens `wait` lang gewartet.
fn lock_update(layout: &Layout, wait: Duration) -> io::Result<File> {
    std::fs::create_dir_all(layout.root())?;
    let file = lock_file(&layout.root().join(UPDATE_LOCK))?;
    let start = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(TryLockError::Error(e)) => return Err(e),
            Err(TryLockError::WouldBlock) if start.elapsed() < wait => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(TryLockError::WouldBlock) => {
                return Err(io::Error::new(
                    ErrorKind::WouldBlock,
                    "Gerade läuft eine andere Installation von Arpeo",
                ));
            }
        }
    }
}

/// Ein Schritt, der gleich die Platte ändert. Tests brechen hier ab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Copy,
    Publish,
    Desktop,
    Previous,
    Current,
    BinLink,
    ShareLink,
    Cleanup,
}

type Hook<'a> = &'a mut dyn FnMut(Step) -> io::Result<()>;

/// Installiert das entpackte Archiv `bundle` als `version` und schaltet darauf um. Stellt dabei
/// eine flache Installation um. Projekte, Einstellungen und Daten rührt es nicht an.
pub fn install(layout: &Layout, bundle: &Path, version: &Version) -> io::Result<()> {
    install_with(layout, bundle, version, &mut |_| Ok(()))
}

fn install_with(
    layout: &Layout,
    bundle: &Path,
    version: &Version,
    step: Hook<'_>,
) -> io::Result<()> {
    let _lock = lock_update(layout, LOCK_WAIT)?;
    // Eine laufende flache Instanz startet weiter ihre Helfer in `bin`.
    let flat_running = is_running(&layout.bin_link());
    stage_locked(layout, bundle, version, step)?;
    switch(layout, version, Links::Create, step)?;
    if !flat_running {
        for name in HELPERS {
            let helper = layout.prefix.join("bin").join(name);
            if std::fs::symlink_metadata(&helper).is_ok_and(|m| m.is_file()) {
                warn(step(Step::Cleanup).and_then(|()| std::fs::remove_file(&helper)));
            }
        }
    }
    Ok(())
}

/// Das Update aus dem Programm: legt das geprüfte, entpackte Archiv `bundle` als `version` ab und
/// schaltet darauf um, in einem Zug unter derselben Sperre. So räumt niemand die Version weg, die
/// noch nicht aktiv ist. Ist schon diese oder eine neuere aktiv, geschieht nichts.
pub fn upgrade(layout: &Layout, bundle: &Path, version: &Version) -> io::Result<()> {
    upgrade_with(layout, bundle, version, &mut |_| Ok(()))
}

fn upgrade_with(
    layout: &Layout,
    bundle: &Path,
    version: &Version,
    step: Hook<'_>,
) -> io::Result<()> {
    let _lock = lock_update(layout, LOCK_WAIT)?;
    if layout.current().is_some_and(|current| current >= *version) {
        return Ok(());
    }
    stage_locked(layout, bundle, version, step)?;
    switch(layout, version, Links::Keep, step)?;
    refresh(layout);
    Ok(())
}

/// Schaltet auf die Vorversion zurück. Danach gibt es keine Vorversion mehr.
pub fn rollback(layout: &Layout) -> io::Result<Version> {
    rollback_with(layout, &mut |_| Ok(()))
}

fn rollback_with(layout: &Layout, step: Hook<'_>) -> io::Result<Version> {
    let none = || io::Error::new(ErrorKind::NotFound, "Es gibt keine Vorversion von Arpeo");
    if layout.current().is_none() {
        return Err(none());
    }
    let _lock = lock_update(layout, LOCK_WAIT)?;
    let previous = layout.previous().ok_or_else(none)?;
    if layout.current().as_ref() == Some(&previous) {
        return Err(none());
    }
    let left = layout.current();
    preflight(&layout.version_dir(&previous), &previous)?;
    step(Step::Current)?;
    point(layout, "current", &previous)?;
    warn(step(Step::Previous).and_then(|()| std::fs::remove_file(layout.root().join("previous"))));
    warn(link_shares(layout, &previous, left.as_ref(), step));
    refresh(layout);
    Ok(previous)
}

/// Schaltet nach einem gescheiterten Start von `failed` zurück auf `own`, die laufende alte
/// Version. Hat inzwischen jemand anderes umgeschaltet, bleibt alles, wie es ist.
pub(super) fn fall_back(layout: &Layout, failed: &Version, own: &Version) -> io::Result<()> {
    let _lock = lock_update(layout, LOCK_WAIT)?;
    if layout.current().as_ref() != Some(failed) {
        return Ok(());
    }
    point(layout, "current", own)?;
    // Die kaputte Version ist kein Ziel für ein Rollback.
    warn(std::fs::remove_file(layout.root().join("previous")));
    warn(link_shares(layout, own, Some(failed), &mut |_| Ok(())));
    refresh(layout);
    Ok(())
}

/// Nach dem Umschalten darf nichts mehr den Wechsel als gescheitert melden.
fn warn(result: io::Result<()>) {
    if let Err(e) = result {
        eprintln!("arpeo: beim Aufräumen: {e}");
    }
}

fn stage_locked(
    layout: &Layout,
    bundle: &Path,
    version: &Version,
    step: Hook<'_>,
) -> io::Result<()> {
    let versions = layout.root().join("versions");
    std::fs::create_dir_all(&versions)?;
    let staging = versions.join(format!("{STAGING}{}", std::process::id()));
    remove_tree(&staging)?;
    let result = copy_bundle(bundle, &staging, step).and_then(|files| {
        preflight(&staging, version)?;
        publish(&staging, &layout.version_dir(version), &files, step)
    });
    // Auch nach Erfolg kann ein leerer Ordner liegen bleiben.
    warn(remove_tree(&staging));
    result
}

fn remove_tree(dir: &Path) -> io::Result<()> {
    match std::fs::remove_dir_all(dir) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Die Dateien unter `dir/below`, relativ zu `dir`, ohne Links und Sonderdateien.
fn files_below(dir: &Path, below: &Path) -> io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir.join(below))? {
        let entry = entry?;
        let path = below.join(entry.file_name());
        let kind = entry.file_type()?;
        if kind.is_dir() {
            found.extend(files_below(dir, &path)?);
        } else if kind.is_file() {
            found.push(path);
        }
    }
    found.sort();
    Ok(found)
}

/// Kopiert alles unter `bin/` und `share/`: beim Update aus dem Programm ist das genau die Liste
/// des signierten Manifests, neue Dateien eines Release kommen so mit.
fn copy_bundle(bundle: &Path, into: &Path, step: Hook<'_>) -> io::Result<Vec<PathBuf>> {
    let mut files = files_below(bundle, Path::new("bin"))?;
    files.extend(files_below(bundle, Path::new("share"))?);
    for file in &files {
        step(Step::Copy)?;
        let target = into.join(file);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let source = bundle.join(file);
        let executable = file.starts_with("bin")
            || std::fs::metadata(&source)?.permissions().mode() & 0o111 != 0;
        let mode = if executable { 0o755 } else { 0o644 };
        std::fs::copy(&source, &target)
            .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", file.display())))?;
        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(mode))?;
        File::open(&target)?.sync_all()?;
    }
    Ok(files)
}

/// Macht die kopierten Dateien zur Version in `dest`. Neu in einem Zug, sonst Datei für Datei:
/// eine laufende Instanz behält ihre offenen Dateien.
fn publish(staging: &Path, dest: &Path, files: &[PathBuf], step: Hook<'_>) -> io::Result<()> {
    step(Step::Publish)?;
    if !dest.exists() {
        std::fs::rename(staging, dest)?;
        return sync_parent(dest);
    }
    for file in files {
        step(Step::Publish)?;
        let target = dest.join(file);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::rename(staging.join(file), &target)?;
        sync_parent(&target)?;
    }
    Ok(())
}

fn sync_parent(path: &Path) -> io::Result<()> {
    match path.parent() {
        Some(dir) => File::open(dir)?.sync_all(),
        None => Ok(()),
    }
}

/// Alle Programme da und ausführbar.
fn is_complete(dir: &Path) -> io::Result<()> {
    for name in BINARIES {
        let path = dir.join("bin").join(name);
        let runs = std::fs::metadata(&path)
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0);
        if !runs {
            return Err(io::Error::new(
                ErrorKind::NotFound,
                format!("{} fehlt oder ist nicht ausführbar", path.display()),
            ));
        }
    }
    Ok(())
}

/// Vorprüfung vor dem Umschalten: die Bibliotheken sind da, das Programm startet und ist die
/// erwartete Version.
fn preflight(dir: &Path, version: &Version) -> io::Result<()> {
    is_complete(dir)?;
    // Ohne `ldd` entscheidet allein der Start.
    if let Ok(out) = Command::new("ldd")
        .args(BINARIES.iter().map(|b| dir.join("bin").join(b)))
        .stderr(Stdio::null())
        .output()
    {
        let missing: Vec<_> = String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter(|l| l.contains("not found"))
            .map(|l| l.trim().to_owned())
            .collect();
        if !missing.is_empty() {
            return Err(io::Error::other(format!(
                "Es fehlen Bibliotheken des Systems:\n{}",
                missing.join("\n")
            )));
        }
    }
    let said = probe(&dir.join("bin/arpeo"))?;
    if said.split_whitespace().last() != Some(version.to_string().as_str()) {
        return Err(io::Error::other(format!(
            "Die neue Version nennt sich „{}“ statt {version}",
            said.trim()
        )));
    }
    Ok(())
}

/// Die erste Zeile von `exe --version`.
fn probe(exe: &Path) -> io::Result<String> {
    let failed = |why: String| io::Error::other(format!("Die neue Version startet nicht: {why}"));
    let mut tries = 0;
    let mut child = loop {
        let spawned = Command::new(exe)
            .arg("--version")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn();
        match spawned {
            // Kurz möglich, wenn nebenher ein anderes Programm gestartet wird.
            Err(e) if e.kind() == ErrorKind::ExecutableFileBusy && tries < 50 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(20));
            }
            other => break other.map_err(|e| failed(e.to_string()))?,
        }
    };
    let start = Instant::now();
    while child.try_wait()?.is_none() {
        if start.elapsed() > PROBE_TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            return Err(failed("keine Antwort".to_owned()));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let out = child.wait_with_output()?;
    if !out.status.success() {
        let said = String::from_utf8_lossy(&out.stderr);
        return Err(failed(format!("{} {}", out.status, said.trim())));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    Ok(text.lines().next().unwrap_or_default().to_owned())
}

/// Ob Links angelegt werden (`install.sh`) oder nur eine vorhandene Installation nachgeführt wird.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Links {
    Create,
    Keep,
}

/// Umschalten auf `version`, mit der Sperre. Gescheitert heißt: `bin/arpeo` startet wie vorher.
fn switch(layout: &Layout, version: &Version, links: Links, step: Hook<'_>) -> io::Result<()> {
    preflight(&layout.version_dir(version), version)?;
    let old = layout.current().filter(|old| old != version);
    step(Step::Desktop)?;
    let kept = old
        .as_ref()
        .filter(|_| links == Links::Keep)
        .and_then(|old| exec_of(&layout.version_dir(old)));
    set_exec(layout, version, kept)?;
    if let Some(old) = &old
        && is_complete(&layout.version_dir(old)).is_ok()
    {
        step(Step::Previous)?;
        point(layout, "previous", old)?;
    }
    step(Step::Current)?;
    point(layout, "current", version)?;
    let bin = layout.bin_link();
    if links == Links::Create || std::fs::symlink_metadata(&bin).is_ok() {
        step(Step::BinLink)?;
        link(layout, &bin, Path::new("lib/arpeo/current/bin/arpeo"))?;
        warn(link_shares(layout, version, old.as_ref(), step));
    }
    warn(prune(layout, step));
    Ok(())
}

/// Setzt den Link `lib/arpeo/<name>` auf `version`.
fn point(layout: &Layout, name: &str, version: &Version) -> io::Result<()> {
    replace_link(
        &layout.root().join(name),
        &Path::new("versions").join(version.to_string()),
    )
}

/// Ersetzt `link` in einem Zug durch einen Link auf `target`.
fn replace_link(link: &Path, target: &Path) -> io::Result<()> {
    let name = link.file_name().ok_or(ErrorKind::InvalidInput)?;
    let mut tmp = std::ffi::OsString::from(".arpeo-neu-");
    tmp.push(name);
    let tmp = link.with_file_name(tmp);
    match std::fs::remove_file(&tmp) {
        Err(e) if e.kind() != ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    symlink(target, &tmp)?;
    if let Err(e) = std::fs::rename(&tmp, link) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    sync_parent(link)
}

/// Verweist `path` (unter dem Prefix) auf `inside` (ebenfalls relativ zum Prefix).
fn link(layout: &Layout, path: &Path, inside: &Path) -> io::Result<()> {
    let parent = path.parent().ok_or(ErrorKind::InvalidInput)?;
    std::fs::create_dir_all(parent)?;
    let below = parent
        .strip_prefix(&layout.prefix)
        .map_err(|_| ErrorKind::InvalidInput)?;
    // Relativ, außer ein Ordner dazwischen ist selbst ein Link: dann stimmt `..` nicht.
    let straight = parent.canonicalize()? == layout.prefix.canonicalize()?.join(below);
    let target = if straight {
        let mut up: PathBuf = below.components().map(|_| "..").collect();
        up.push(inside);
        up
    } else {
        layout.prefix.join(inside)
    };
    if std::fs::read_link(path).is_ok_and(|t| t == target) {
        return Ok(());
    }
    replace_link(path, &target)
}

/// Menü, Symbole, Dateityp und Lizenzen zeigen auf die aktive Version. Links auf Dateien, die nur
/// die bisherige `old` hatte, gehen weg.
fn link_shares(
    layout: &Layout,
    version: &Version,
    old: Option<&Version>,
    step: Hook<'_>,
) -> io::Result<()> {
    let shares = |version: &Version| {
        let dir = layout.version_dir(version);
        if dir.join("share").is_dir() {
            files_below(&dir, Path::new("share"))
        } else {
            Ok(Vec::new())
        }
    };
    let files = shares(version)?;
    for file in &files {
        step(Step::ShareLink)?;
        let inside = Path::new("lib/arpeo/current").join(file);
        link(layout, &layout.prefix.join(file), &inside)?;
    }
    let gone = old.map(shares).transpose()?.unwrap_or_default();
    for file in gone.iter().filter(|f| !files.contains(f)) {
        let path = layout.prefix.join(file);
        let inside = Path::new("lib/arpeo/current").join(file);
        if std::fs::read_link(&path).is_ok_and(|target| target.ends_with(&inside)) {
            step(Step::ShareLink)?;
            std::fs::remove_file(&path)?;
            remove_empty_folders(&layout.prefix.join("share"), &path);
        }
    }
    Ok(())
}

/// Räumt die leeren Ordner über `path` weg, höchstens bis unter `share`.
fn remove_empty_folders(share: &Path, path: &Path) {
    let folders = path.ancestors().skip(1);
    for folder in folders.take_while(|f| *f != share && f.starts_with(share)) {
        if std::fs::remove_dir(folder).is_err() {
            break;
        }
    }
}

/// Die `Exec` Zeile für das Programm `path`, mit den Maskierungen der Desktop Entry Spezifikation.
fn exec_line(path: &str) -> String {
    let mut quoted = String::new();
    for c in path.chars() {
        if matches!(c, '\\' | '"' | '`' | '$') {
            quoted.push('\\');
        }
        quoted.push(c);
    }
    let quoted = quoted.replace('\\', "\\\\").replace('%', "%%");
    format!("Exec=\"{quoted}\" %f")
}

/// Die schon eingetragene Zeile mit vollem Pfad.
fn exec_of(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join(DESKTOP)).ok()?;
    let line = text.lines().find(|l| l.starts_with("Exec=\""))?;
    Some(line.to_owned())
}

/// Das Menü kennt den Ordner oft nicht aus dem PATH, deshalb steht dort der volle feste Pfad.
fn set_exec(layout: &Layout, version: &Version, keep: Option<String>) -> io::Result<()> {
    let path = layout.version_dir(version).join(DESKTOP);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    let line = match keep {
        Some(line) => line,
        None => exec_line(layout.bin_link().to_str().ok_or_else(|| {
            io::Error::new(ErrorKind::InvalidInput, "Der Pfad ist kein gültiges UTF-8")
        })?),
    };
    let new: String = text
        .lines()
        .map(|l| if l.starts_with("Exec=") { &line } else { l })
        .flat_map(|l| [l, "\n"])
        .collect();
    if new == text {
        return Ok(());
    }
    let tmp = path.with_extension("desktop.neu");
    std::fs::write(&tmp, new)?;
    std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o644))?;
    File::open(&tmp)?.sync_all()?;
    std::fs::rename(&tmp, &path)
}

/// Löscht Versionen, die weder aktiv noch Vorversion sind und die niemand benutzt, dazu Reste
/// abgebrochener Kopien.
fn prune(layout: &Layout, step: Hook<'_>) -> io::Result<()> {
    let keep = [layout.current(), layout.previous()];
    for entry in std::fs::read_dir(layout.root().join("versions"))? {
        let entry = entry?;
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let dir = entry.path();
        if name.starts_with(STAGING) {
            step(Step::Cleanup)?;
            remove_tree(&dir)?;
            continue;
        }
        let Ok(version) = name.parse::<Version>() else {
            continue;
        };
        if keep.iter().flatten().any(|k| *k == version) {
            continue;
        }
        let lock = lock_file(&dir.join(VERSION_LOCK))?;
        if lock.try_lock().is_ok() {
            step(Step::Cleanup)?;
            remove_tree(&dir)?;
        }
    }
    Ok(())
}

/// Ob ein Prozess das Programm `path` ausführt, auch wenn die Datei inzwischen ersetzt ist.
fn is_running(path: &Path) -> bool {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
        return false;
    };
    let Ok(exe) = dir.canonicalize().map(|d| d.join(name)) else {
        return false;
    };
    let mut gone = exe.clone().into_os_string();
    gone.push(" (deleted)");
    let Ok(processes) = std::fs::read_dir("/proc") else {
        return false;
    };
    processes
        .flatten()
        .filter_map(|p| std::fs::read_link(p.path().join("exe")).ok())
        .any(|t| t == exe || t.as_os_str() == gone)
}

/// Liest Startmenü und Dateitypen neu ein, soweit die Werkzeuge da sind.
fn refresh(layout: &Layout) {
    for (tool, dir, needs) in [
        ("update-mime-database", "share/mime", "share/mime/packages"),
        (
            "update-desktop-database",
            "share/applications",
            "share/applications",
        ),
    ] {
        if layout.prefix.join(needs).is_dir() {
            let _ = Command::new(tool)
                .arg(layout.prefix.join(dir))
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }
}

#[cfg(test)]
pub(super) mod tests;
