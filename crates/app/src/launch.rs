//! Was der Aufruf von Arpeo öffnen soll: ein Pfad oder eine `file://` Adresse (ADR 0099).

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

/// Der erste Pfad unter den Argumenten `args` (ohne den Programmnamen), relative gegen `cwd`.
/// Schalter wie `--mock` zählen nicht, nach `--` ist alles ein Pfad.
pub fn file_to_open(args: impl IntoIterator<Item = OsString>, cwd: &Path) -> Option<PathBuf> {
    let mut switches = true;
    for arg in args {
        if switches {
            if arg == "--" {
                switches = false;
                continue;
            }
            if arg.as_encoded_bytes().starts_with(b"-") {
                continue;
            }
        }
        if arg.is_empty() {
            continue;
        }
        let path = from_url(&arg).unwrap_or_else(|| PathBuf::from(&arg));
        return Some(cwd.join(path));
    }
    None
}

/// Der Wert des Schalters `name` vor `--`: `--name=wert` gibt `wert`, `--name` allein nichts.
pub fn switch(args: &[OsString], name: &str) -> Option<OsString> {
    args.iter().take_while(|a| *a != "--").find_map(|arg| {
        match arg.as_encoded_bytes().strip_prefix(name.as_bytes())? {
            [] => Some(OsString::new()),
            [b'=', value @ ..] => Some(path_from_value(value.to_vec())),
            _ => None,
        }
    })
}

#[cfg(unix)]
fn path_from_value(bytes: Vec<u8>) -> OsString {
    <OsString as std::os::unix::ffi::OsStringExt>::from_vec(bytes)
}

/// Unter Windows und macOS hängt kein Schalter von den genauen Bytes ab.
#[cfg(not(unix))]
fn path_from_value(bytes: Vec<u8>) -> OsString {
    String::from_utf8_lossy(&bytes).into_owned().into()
}

/// Der Pfad einer `file://` Adresse dieses Rechners, sonst `None`.
fn from_url(arg: &OsStr) -> Option<PathBuf> {
    const SCHEME: &[u8] = b"file://";
    let bytes = arg.as_encoded_bytes();
    let head = bytes.get(..SCHEME.len())?;
    if !head.eq_ignore_ascii_case(SCHEME) {
        return None;
    }
    let rest = &bytes[SCHEME.len()..];
    let rest = rest.strip_prefix(b"localhost".as_slice()).unwrap_or(rest);
    rest.starts_with(b"/").then(|| path_from(decode(rest)))
}

/// Löst `%XY` auf. Ein `%` ohne zwei Hex Ziffern bleibt, wie es ist.
fn decode(bytes: &[u8]) -> Vec<u8> {
    let digit = |b: Option<&u8>| char::from(*b?).to_digit(16);
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&byte) = bytes.get(i) {
        if byte == b'%'
            && let (Some(high), Some(low)) = (digit(bytes.get(i + 1)), digit(bytes.get(i + 2)))
        {
            // Zwei Hex Ziffern sind höchstens 255.
            out.push((high * 16 + low) as u8);
            i += 3;
        } else {
            out.push(byte);
            i += 1;
        }
    }
    out
}

#[cfg(unix)]
fn path_from(bytes: Vec<u8>) -> PathBuf {
    PathBuf::from(<OsString as std::os::unix::ffi::OsStringExt>::from_vec(
        bytes,
    ))
}

/// Unter Windows steht vor dem Laufwerk ein Schrägstrich, der wegfällt.
#[cfg(not(unix))]
fn path_from(bytes: Vec<u8>) -> PathBuf {
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let drive = text.as_bytes().get(2) == Some(&b':');
    PathBuf::from(if drive { &text[1..] } else { &text })
}

#[cfg(test)]
mod tests;
