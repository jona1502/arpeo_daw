//! Sammelt die öffentlichen Schlüssel aus `packaging/keys/*.pub` für den Updater ein (ADR 0100).
//! Liegt dort keiner, ist der Updater im Programm aus.

use std::path::PathBuf;
use std::{env, fs, io};

fn main() -> io::Result<()> {
    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap_or_default());
    let keys = manifest.join("../../packaging/keys");
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed={}", keys.display());

    let mut found = Vec::new();
    for entry in fs::read_dir(&keys)? {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "pub") {
            found.push(path);
        }
    }
    found.sort();

    let mut code = String::from("const PUBLIC_KEYS: &[&str] = &[\n");
    for path in found {
        let path = path.to_string_lossy();
        code.push_str(&format!("    include_str!({path:?}),\n"));
    }
    code.push_str("];\n");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap_or_default());
    fs::write(out.join("update_keys.rs"), code)
}
