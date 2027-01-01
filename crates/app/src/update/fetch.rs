//! Laden über das System `curl` (ADR 0100).
//!
//! Nur HTTPS, nur zu den Rechnern von GitHub. Umleitungen folgt nicht `curl`, sondern diese
//! Datei, jede einzeln geprüft. Läuft in einem Hintergrund Thread und ist abbrechbar.

use crate::i18n::CoreMsg;
use std::ffi::OsString;
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Höchstens so viele Umleitungen je Abruf.
pub const MAX_REDIRECTS: usize = 3;

/// Die einzigen Rechner, die gefragt werden.
const HOSTS: [&str; 4] = [
    "api.github.com",
    "github.com",
    "release-assets.githubusercontent.com",
    "objects.githubusercontent.com",
];

/// Was `curl` nach der Antwort ausgibt, eine Angabe je Zeile.
const WRITE_OUT: &str = "%{http_code}\n%{redirect_url}\n%header{x-ratelimit-reset}\n";

/// Lädt eine Adresse in eine Datei.
pub trait Fetcher {
    /// Lädt `url` nach `dest`, höchstens `max` Byte. `dest` entsteht nur bei Erfolg, ein
    /// angefangener Download liegt unter [`part_path`].
    fn fetch(
        &self,
        url: &str,
        dest: &Path,
        max: u64,
        cancel: &AtomicBool,
    ) -> Result<(), FetchError>;
}

/// Warum ein Abruf nicht geklappt hat.
#[derive(Debug)]
pub enum FetchError {
    /// Abgebrochen.
    Cancelled,
    /// Das Programm ist nicht installiert.
    MissingProgram(&'static str),
    /// Die Adresse ist nicht HTTPS oder gehört nicht zu GitHub.
    DisallowedUrl(String),
    /// Mehr als [`MAX_REDIRECTS`] Umleitungen.
    TooManyRedirects,
    /// Die Antwort ist größer als erlaubt.
    TooLarge,
    /// GitHub nimmt gerade keine Anfragen an (403 oder 429).
    RateLimited {
        /// Ab wann wieder, in Sekunden seit 1970.
        reset: Option<u64>,
    },
    /// Eine andere Fehlerantwort.
    Http(u16),
    /// Keine Verbindung oder abgerissen.
    Network(String),
    /// Schreiben ging nicht, etwa weil die Platte voll ist.
    Io(io::Error),
}

impl fmt::Display for FetchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cancelled => f.write_str(&CoreMsg::UpdateCancelled.text()),
            Self::MissingProgram(name) => f.write_str(&CoreMsg::ProgramMissing { name }.text()),
            Self::DisallowedUrl(url) => f.write_str(&CoreMsg::AddressNotAllowed { url }.text()),
            Self::TooManyRedirects => f.write_str(&CoreMsg::TooManyRedirects.text()),
            Self::TooLarge => f.write_str(&CoreMsg::ResponseTooLarge.text()),
            Self::RateLimited { .. } => f.write_str(&CoreMsg::GithubRateLimited.text()),
            Self::Http(code) => f.write_str(
                &CoreMsg::GithubStatus {
                    code: &code.to_string(),
                }
                .text(),
            ),
            Self::Network(why) => f.write_str(&CoreMsg::NoConnection { why }.text()),
            Self::Io(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for FetchError {}

impl From<io::Error> for FetchError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

fn suffixed(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// Wo der angefangene Download von `dest` liegt. An seiner Größe lässt sich der Fortschritt
/// ablesen.
pub fn part_path(dest: &Path) -> PathBuf {
    suffixed(dest, ".part")
}

/// Der Rechner von `url`, wenn die Adresse erlaubt ist.
fn allowed_host(url: &str) -> Option<&'static str> {
    // Leerzeichen, Steuerzeichen und `\` lesen verschiedene Programme verschieden.
    if !url.bytes().all(|b| b.is_ascii_graphic() && b != b'\\') {
        return None;
    }
    let rest = url.strip_prefix("https://")?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    // Anmeldedaten und Ports machen den Namen ungleich und damit unerlaubt.
    HOSTS
        .into_iter()
        .find(|host| host.eq_ignore_ascii_case(&rest[..end]))
}

fn length(path: &Path) -> u64 {
    fs::metadata(path).map_or(0, |m| m.len())
}

fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Was `curl` gemeldet hat.
struct Reply {
    exit: Option<i32>,
    code: u16,
    redirect: String,
    reset: Option<u64>,
    error: String,
}

/// Der echte [`Fetcher`].
#[derive(Debug, Clone)]
pub struct Curl {
    program: OsString,
    /// Argumente vor `-q`, nur für die Attrappe in den Tests.
    lead: Vec<OsString>,
}

impl Default for Curl {
    fn default() -> Self {
        Self::new()
    }
}

impl Curl {
    /// `curl` aus dem `PATH`.
    pub fn new() -> Self {
        Self {
            program: "curl".into(),
            lead: Vec::new(),
        }
    }

    /// Ein Skript anstelle von `curl`, gestartet über `sh`, damit die Tests keine frisch
    /// geschriebene Datei ausführen müssen.
    #[cfg(test)]
    pub(crate) fn script(script: &Path) -> Self {
        Self {
            program: "sh".into(),
            lead: vec![script.into()],
        }
    }

    fn run(
        &self,
        url: &str,
        output: &Path,
        resume: bool,
        max: u64,
        cancel: &AtomicBool,
    ) -> Result<Reply, FetchError> {
        if cancel.load(Ordering::Relaxed) {
            return Err(FetchError::Cancelled);
        }
        let mut command = Command::new(&self.program);
        command.args(&self.lead);
        // `-q` muss vorn stehen, sonst liest curl die `.curlrc` des Nutzers. Ohne `-L`.
        command.args(["-q", "--silent", "--show-error", "--fail", "--globoff"]);
        command.args(["--proto", "=https", "--user-agent", "Arpeo"]);
        command.args(["--connect-timeout", "15", "--max-time", "3600"]);
        command.args(["--speed-limit", "1024", "--speed-time", "60"]);
        command.arg("--max-filesize").arg(max.to_string());
        command.args(["--write-out", WRITE_OUT]);
        if resume {
            command.args(["--continue-at", "-"]);
        }
        command.arg("--output").arg(output).args(["--url", url]);
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command.spawn().map_err(|e| match e.kind() {
            io::ErrorKind::NotFound => FetchError::MissingProgram("curl"),
            _ => FetchError::Io(e),
        })?;
        let status = loop {
            if let Some(status) = child.try_wait()? {
                break status;
            }
            let stop = if cancel.load(Ordering::Relaxed) {
                Some(FetchError::Cancelled)
            } else if length(output) > max {
                Some(FetchError::TooLarge)
            } else {
                None
            };
            if let Some(error) = stop {
                let _ = child.kill();
                let _ = child.wait();
                return Err(error);
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        let mut said = String::new();
        let mut error = String::new();
        if let Some(out) = child.stdout.take() {
            out.take(8 * 1024).read_to_string(&mut said)?;
        }
        if let Some(err) = child.stderr.take() {
            let mut bytes = Vec::new();
            err.take(8 * 1024).read_to_end(&mut bytes)?;
            error = String::from_utf8_lossy(&bytes).trim().to_owned();
        }
        let mut lines = said.lines();
        Ok(Reply {
            exit: status.code(),
            code: lines.next().and_then(|l| l.parse().ok()).unwrap_or(0),
            redirect: lines.next().unwrap_or_default().to_owned(),
            reset: lines.next().and_then(|l| l.trim().parse().ok()),
            error,
        })
    }

    /// Folgt den Umleitungen und legt das Ergebnis unter `dest` ab.
    fn follow(
        &self,
        url: &str,
        dest: &Path,
        max: u64,
        cancel: &AtomicBool,
    ) -> Result<(), FetchError> {
        let part = part_path(dest);
        let hop = suffixed(dest, ".hop");
        let mut url = url.to_owned();
        let mut redirects = 0;
        let mut restarted = false;
        loop {
            let Some(host) = allowed_host(&url) else {
                return Err(FetchError::DisallowedUrl(url));
            };
            // Fortgesetzt wird nur dort, wo die Datei selbst liegt. Die Stationen davor schreiben
            // in eine eigene Datei, damit der angefangene Teil unberührt bleibt.
            let storage = host.ends_with(".githubusercontent.com");
            let output = if storage { &part } else { &hop };
            if !storage || length(output) > max {
                remove(output)?;
            }
            let have = length(output);
            let resume = have > 0;
            let reply = self.run(&url, output, resume, max, cancel)?;
            // 33: der Server setzt nicht fort. 416: es gibt nichts mehr fortzusetzen.
            if resume && !restarted && (reply.exit == Some(33) || reply.code == 416) {
                remove(&part)?;
                restarted = true;
                continue;
            }
            match reply.exit {
                Some(0) => {}
                Some(63) => return Err(FetchError::TooLarge),
                Some(23) => {
                    return Err(FetchError::Io(io::Error::other(reply.error)));
                }
                Some(22) if matches!(reply.code, 403 | 429) => {
                    return Err(FetchError::RateLimited { reset: reply.reset });
                }
                Some(22) => return Err(FetchError::Http(reply.code)),
                _ => return Err(FetchError::Network(reply.error)),
            }
            match reply.code {
                200 => {}
                206 if resume => {}
                301 | 302 | 303 | 307 | 308 if !reply.redirect.is_empty() => {
                    // Was die Umleitung selbst mitschickt, gehört nicht zur Datei.
                    if resume {
                        OpenOptions::new().write(true).open(output)?.set_len(have)?;
                    } else {
                        remove(output)?;
                    }
                    redirects += 1;
                    if redirects > MAX_REDIRECTS {
                        return Err(FetchError::TooManyRedirects);
                    }
                    url = reply.redirect;
                    continue;
                }
                code => return Err(FetchError::Http(code)),
            }
            if length(output) > max {
                return Err(FetchError::TooLarge);
            }
            fs::rename(output, dest)?;
            return Ok(());
        }
    }
}

impl Fetcher for Curl {
    fn fetch(
        &self,
        url: &str,
        dest: &Path,
        max: u64,
        cancel: &AtomicBool,
    ) -> Result<(), FetchError> {
        let result = self.follow(url, dest, max, cancel);
        let _ = remove(&suffixed(dest, ".hop"));
        // Zu groß oder nicht zu schreiben: nichts davon aufheben. Sonst bleibt der Teil liegen
        // und wird beim nächsten Mal fortgesetzt.
        if matches!(result, Err(FetchError::TooLarge | FetchError::Io(_))) {
            let _ = remove(&part_path(dest));
        }
        result
    }
}

#[cfg(test)]
mod tests;
