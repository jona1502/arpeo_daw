//! Eine laufende Instanz öffnet den Doppelklick selbst, statt dass eine zweite mit ihr um das
//! Audio Gerät streitet (ADR 0099).
//!
//! Ein Unix Socket in `$XDG_RUNTIME_DIR/arpeo/` (0700) nimmt genau einen Befehl an: `open\n`
//! und ein absoluter Pfad. Wer ihn hält, sagt die Sperre auf `open.lock`: sie fällt auch nach
//! einem Absturz, dann darf der liegen gebliebene Socket weg.

use crate::i18n::CoreMsg;
use std::ffi::{OsStr, OsString};
use std::fs::{File, OpenOptions, TryLockError};
use std::io::{self, Read, Write};
use std::net::Shutdown;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use rustdaw_plugins::private_fs::create_private_dir_all;

const SOCKET: &str = "open.sock";
const LOCK: &str = "open.lock";
const COMMAND: &[u8] = b"open\n";
const ANSWER: &[u8] = b"ok";
/// Längster Pfad, den der Socket annimmt.
const MAX_PATH: usize = 4096;
/// So lange wartet die laufende Instanz auf den Befehl.
const SERVER_TIMEOUT: Duration = Duration::from_secs(1);
/// So lange wartet der neue Aufruf auf die Antwort, sonst startet er selbst.
const CLIENT_TIMEOUT: Duration = Duration::from_secs(3);

/// `$XDG_RUNTIME_DIR/arpeo`, `None` ohne absoluten Pfad. Ohne ihn gibt es keine Weitergabe.
pub fn default_dir() -> Option<PathBuf> {
    dir_in(std::env::var_os("XDG_RUNTIME_DIR").as_deref())
}

fn dir_in(runtime: Option<&OsStr>) -> Option<PathBuf> {
    let base = PathBuf::from(runtime?);
    base.is_absolute().then(|| base.join("arpeo"))
}

/// Ob `dir` ein echter Ordner ist, in den nur der Besitzer kommt.
fn is_private(dir: &Path) -> bool {
    std::fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir() && m.permissions().mode() & 0o077 == 0)
}

/// Gibt `file` an die laufende Instanz. `true`, wenn sie den Auftrag angenommen hat.
pub fn forward(dir: &Path, file: &Path) -> bool {
    is_private(dir) && send(dir, file).unwrap_or(false)
}

fn send(dir: &Path, file: &Path) -> io::Result<bool> {
    let mut stream = UnixStream::connect(dir.join(SOCKET))?;
    stream.set_read_timeout(Some(CLIENT_TIMEOUT))?;
    stream.set_write_timeout(Some(CLIENT_TIMEOUT))?;
    stream.write_all(&[COMMAND, file.as_os_str().as_bytes()].concat())?;
    stream.shutdown(Shutdown::Write)?;
    let mut answer = Vec::new();
    stream.take(16).read_to_end(&mut answer)?;
    Ok(answer == ANSWER)
}

/// Nimmt ab jetzt Aufträge an und gibt jeden Pfad an `deliver`, in einem eigenen Thread. Hört
/// schon eine andere Instanz, übernimmt diese hier, sobald jene endet.
///
/// # Errors
///
/// Wenn sich der Ordner, die Sperre oder der Socket nicht anlegen lassen. Arpeo läuft dann ohne
/// Weitergabe.
pub fn listen(dir: &Path, deliver: impl Fn(PathBuf) + Send + 'static) -> io::Result<()> {
    create_private_dir_all(dir)?;
    if !std::fs::symlink_metadata(dir)?.is_dir() {
        return Err(io::Error::other(
            CoreMsg::IsNotAFolder {
                path: &dir.display().to_string(),
            }
            .text(),
        ));
    }
    // Scheitert, wenn der Ordner einem anderen gehört.
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .open(dir.join(LOCK))?;
    let listener = match lock.try_lock() {
        Ok(()) => Some(bind(dir)?),
        Err(TryLockError::WouldBlock) => None,
        Err(TryLockError::Error(e)) => return Err(e),
    };
    let dir = dir.to_path_buf();
    std::thread::Builder::new()
        .name("arpeo-open".into())
        .spawn(move || serve(&dir, &lock, listener, &deliver))?;
    Ok(())
}

/// Bindet den Socket neu. Nur mit der Sperre aufrufen.
fn bind(dir: &Path) -> io::Result<UnixListener> {
    let socket = dir.join(SOCKET);
    match std::fs::remove_file(&socket) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    UnixListener::bind(socket)
}

/// Läuft bis zum Ende des Programms und hält solange `lock`.
fn serve(dir: &Path, lock: &File, listener: Option<UnixListener>, deliver: &dyn Fn(PathBuf)) {
    let listener = match listener {
        Some(listener) => listener,
        None => {
            let Ok(listener) = lock.lock().and_then(|()| bind(dir)) else {
                return;
            };
            listener
        }
    };
    for stream in listener.incoming() {
        match stream {
            // Ein kaputter Auftrag kostet nur sich selbst.
            Ok(stream) => {
                let _ = answer(stream, deliver);
            }
            Err(_) => std::thread::sleep(SERVER_TIMEOUT),
        }
    }
}

fn answer(mut stream: UnixStream, deliver: &dyn Fn(PathBuf)) -> io::Result<()> {
    stream.set_read_timeout(Some(SERVER_TIMEOUT))?;
    stream.set_write_timeout(Some(SERVER_TIMEOUT))?;
    let limit = COMMAND.len() + MAX_PATH;
    let mut request = Vec::new();
    (&mut stream)
        .take(limit as u64 + 1)
        .read_to_end(&mut request)?;
    let path = request
        .strip_prefix(COMMAND)
        .filter(|p| request.len() <= limit && p.starts_with(b"/") && !p.contains(&0));
    if let Some(path) = path {
        deliver(PathBuf::from(OsString::from_vec(path.to_vec())));
        stream.write_all(ANSWER)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
