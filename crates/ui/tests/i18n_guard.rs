//! Schutz gegen feste sichtbare Texte außerhalb der Sprachtabellen (ADR 0102).
//!
//! Gelesen werden `ui/src` und `app/src`. Als sichtbar gilt ein Literal mit Umlaut, mit einem Wort
//! aus Groß- und Kleinbuchstaben oder mit einem Leerzeichen zwischen Buchstaben. Nicht geprüft
//! werden Kommentare, Tests, Argumente von `assert*`, `expect`, `panic`, `eprintln` und Kennungen
//! für Elemente und Tasten. Ein einzelnes kleingeschriebenes Wort erkennt der Test nicht.
//!
//! * `i18n_ids/<paket>.txt`: Kennungen, je Zeile `Datei<TAB>Literal`. Ein unbenutzter Eintrag
//!   lässt den Test scheitern.
//! * `i18n_offen/<paket>.txt`: noch nicht umgestellte Dateien, je Zeile `Datei<TAB>Anzahl`. Die
//!   Anzahl darf nur sinken, sie muss stimmen. Wer umstellt, zieht sie nach oder löscht die Zeile.
//!
//! `I18N_GUARD_PRINT=1 cargo test -p rustdaw-ui --test i18n_guard -- --nocapture` zeigt alle Funde.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
enum Token {
    /// Inhalt eines Literals, Fortsetzungszeilen zusammengezogen.
    Text(String),
    /// Wort oder einzelnes Zeichen.
    Code(String),
}

impl Token {
    fn is(&self, code: &str) -> bool {
        matches!(self, Token::Code(c) if c == code)
    }
}

/// Zerlegt Rust Quelltext, ohne Kommentare und Zeichenliterale.
fn lex(source: &str) -> Vec<Token> {
    let chars: Vec<char> = source.chars().collect();
    let at = |i: usize| chars.get(i).copied().unwrap_or('\0');
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = at(i);
        if c.is_whitespace() {
            i += 1;
        } else if c == '/' && at(i + 1) == '/' {
            while i < chars.len() && at(i) != '\n' {
                i += 1;
            }
        } else if c == '/' && at(i + 1) == '*' {
            let mut depth = 1;
            i += 2;
            while i < chars.len() && depth > 0 {
                if at(i) == '/' && at(i + 1) == '*' {
                    depth += 1;
                    i += 2;
                } else if at(i) == '*' && at(i + 1) == '/' {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
        } else if let Some((text, next)) = raw_string(&chars, i) {
            out.push(Token::Text(text));
            i = next;
        } else if c == '"' || (c == 'b' && at(i + 1) == '"') {
            i += if c == 'b' { 2 } else { 1 };
            let mut text = String::new();
            while i < chars.len() && at(i) != '"' {
                if at(i) == '\\' && at(i + 1) == '\n' {
                    i += 2;
                    while at(i).is_whitespace() {
                        i += 1;
                    }
                } else if at(i) == '\\' {
                    text.push('\\');
                    text.push(at(i + 1));
                    i += 2;
                } else if at(i) == '\n' {
                    text.push_str("\\n");
                    i += 1;
                } else {
                    text.push(at(i));
                    i += 1;
                }
            }
            out.push(Token::Text(text));
            i += 1;
        } else if c == '\'' {
            // Zeichenliteral oder Lebensdauer.
            if at(i + 1) == '\\' {
                i += 3;
                while i < chars.len() && at(i) != '\'' {
                    i += 1;
                }
                i += 1;
            } else if at(i + 2) == '\'' {
                i += 3;
            } else {
                i += 1;
                while word(at(i)) {
                    i += 1;
                }
            }
        } else if word(c) {
            let start = i;
            while word(at(i)) {
                i += 1;
            }
            out.push(Token::Code(chars[start..i].iter().collect()));
        } else {
            out.push(Token::Code(c.to_string()));
            i += 1;
        }
    }
    out
}

/// `r"…"`, `br#"…"#` und so weiter ab `start`, mit der Stelle danach.
fn raw_string(chars: &[char], start: usize) -> Option<(String, usize)> {
    let at = |i: usize| chars.get(i).copied().unwrap_or('\0');
    let mut i = start;
    if at(i) == 'b' || at(i) == 'c' {
        i += 1;
    }
    if at(i) != 'r' || (start > 0 && (at(start - 1).is_alphanumeric() || at(start - 1) == '_')) {
        return None;
    }
    i += 1;
    let mut hashes = 0;
    while at(i) == '#' {
        hashes += 1;
        i += 1;
    }
    if at(i) != '"' {
        return None;
    }
    i += 1;
    let mut text = String::new();
    while i < chars.len() {
        if at(i) == '"' && (1..=hashes).all(|n| at(i + n) == '#') {
            return Some((text, i + hashes + 1));
        }
        match at(i) {
            '\n' => text.push_str("\\n"),
            c => text.push(c),
        }
        i += 1;
    }
    None
}

/// Die Stelle nach der Klammer, die bei `open` beginnt.
fn after_group(tokens: &[Token], open: usize) -> usize {
    let mut depth = 0usize;
    for (i, token) in tokens.iter().enumerate().skip(open) {
        if ["(", "[", "{"].iter().any(|c| token.is(c)) {
            depth += 1;
        } else if [")", "]", "}"].iter().any(|c| token.is(c)) {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return i + 1;
            }
        }
    }
    tokens.len()
}

/// Die Stelle nach dem Element, das bei `start` beginnt: bis zum `;` oder bis zum Ende seines
/// Blocks.
fn after_item(tokens: &[Token], start: usize) -> usize {
    let mut i = start;
    while i < tokens.len() {
        if tokens[i].is(";") || tokens[i].is(",") {
            return i + 1;
        }
        if tokens[i].is("{") {
            return after_group(tokens, i);
        }
        if tokens[i].is("(") || tokens[i].is("[") {
            i = after_group(tokens, i);
        } else {
            i += 1;
        }
    }
    tokens.len()
}

/// Was aus einer Datei zu prüfen ist.
#[derive(Default)]
struct Scan {
    /// Sichtbare Literale.
    texts: Vec<String>,
    /// Nur für Tests deklarierte Module: Name und, falls angegeben, `#[path]`.
    test_modules: Vec<(String, Option<String>)>,
}

/// Namen, deren Argumente keine sichtbaren Texte sind.
fn exempt_call(name: &str) -> bool {
    name.starts_with("assert")
        || name.starts_with("debug_assert")
        || [
            "expect",
            "panic",
            "unreachable",
            "eprintln",
            "eprint",
            "debug_selector",
            "key_context",
            "env",
            "include_str",
            "include_bytes",
        ]
        .contains(&name)
}

fn scan(source: &str) -> Scan {
    let tokens = lex(source);
    let mut out = Scan::default();
    let mut i = 0;
    while i < tokens.len() {
        // Attribute: `#[…]` und `#![…]`.
        if tokens[i].is("#") {
            let bang = usize::from(tokens.get(i + 1).is_some_and(|t| t.is("!")));
            let open = i + 1 + bang;
            if tokens.get(open).is_some_and(|t| t.is("[")) {
                let end = after_group(&tokens, open);
                let words: String = tokens[open + 1..end - 1]
                    .iter()
                    .filter_map(|t| match t {
                        Token::Code(c) => Some(c.as_str()),
                        Token::Text(_) => None,
                    })
                    .collect();
                if words == "cfg(test)" || words == "test" || words.starts_with("gpui::test") {
                    let mut next = end;
                    let mut path = None;
                    while tokens.get(next).is_some_and(|t| t.is("#")) {
                        let end = after_group(&tokens, next + 1);
                        if tokens[next + 2].is("path")
                            && let Some(Token::Text(text)) = tokens.get(next + 4)
                        {
                            path = Some(text.clone());
                        }
                        next = end;
                    }
                    let item_end = after_item(&tokens, next);
                    let item = &tokens[next..item_end];
                    if item.last().is_some_and(|t| t.is(";"))
                        && let Some(at) = item.iter().position(|t| t.is("mod"))
                        && let Some(Token::Code(name)) = item.get(at + 1)
                    {
                        out.test_modules.push((name.clone(), path));
                    }
                    i = item_end;
                } else if words.starts_with("error(") {
                    i = open + 1;
                } else {
                    i = end;
                }
                continue;
            }
        }
        match &tokens[i] {
            Token::Code(name) => {
                let mut open = i + 1;
                if tokens.get(open).is_some_and(|t| t.is("!")) {
                    open += 1;
                }
                let binding =
                    name == "KeyBinding" && tokens.get(i + 3).is_some_and(|t| t.is("new"));
                if binding {
                    i = after_group(&tokens, i + 4);
                } else if exempt_call(name) && tokens.get(open).is_some_and(|t| t.is("(")) {
                    i = after_group(&tokens, open);
                } else {
                    i += 1;
                }
            }
            Token::Text(text) => {
                if is_visible(text) {
                    out.texts.push(text.clone());
                }
                i += 1;
            }
        }
    }
    out
}

/// Einheiten, die in beiden Sprachen gleich sind.
const UNITS: [&str; 5] = ["dB", "dBTP", "Hz", "kHz", "ms"];

/// Ob ein Literal nach Text aussieht, den jemand liest.
fn is_visible(literal: &str) -> bool {
    // Platzhalter und Escapes zählen nicht.
    let mut text = String::new();
    let mut chars = literal.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if chars.next() == Some('u') {
                    chars.by_ref().find(|&c| c == '}');
                }
                text.push(' ');
            }
            '{' if chars.peek() == Some(&'{') => {
                chars.next();
            }
            '{' => {
                chars.by_ref().find(|&c| c == '}');
                text.push('_');
            }
            c => text.push(c),
        }
    }
    if text.chars().any(|c| "äöüÄÖÜß".contains(c)) {
        return true;
    }
    let mixed = text
        .split(|c: char| !c.is_alphabetic())
        .filter(|w| !UNITS.contains(w))
        .any(|w| w.chars().any(char::is_uppercase) && w.chars().any(char::is_lowercase));
    let spaced = text
        .chars()
        .collect::<Vec<_>>()
        .windows(3)
        .any(|w| w[0].is_alphabetic() && w[1] == ' ' && w[2].is_alphabetic());
    mixed || spaced
}

fn crates() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("Ordner") {
        let path = entry.expect("Eintrag").path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// Name relativ zu `crates/`, etwa `ui/src/shell.rs`.
fn name(path: &Path) -> String {
    let root = crates();
    path.strip_prefix(&root)
        .expect("unter crates/")
        .to_string_lossy()
        .replace('\\', "/")
}

/// Entwicklerwerkzeuge: fest Englisch, ohne Tabelle.
const TOOLS: [&str; 2] = ["app/src/main.rs", "app/src/bin/render.rs"];

/// Alle sichtbaren Literale je Datei.
fn findings() -> BTreeMap<String, Vec<String>> {
    let mut files = Vec::new();
    rust_files(&crates().join("ui/src"), &mut files);
    rust_files(&crates().join("app/src"), &mut files);
    let mut scans = BTreeMap::new();
    let mut tests: Vec<PathBuf> = Vec::new();
    for path in &files {
        let scan = scan(&fs::read_to_string(path).expect("Quelltext"));
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        let parent = path.parent().expect("Ordner");
        let dir = if ["mod", "lib", "main"].contains(&stem) {
            parent.to_path_buf()
        } else {
            parent.join(stem)
        };
        for (module, custom) in &scan.test_modules {
            match custom {
                Some(custom) => tests.push(parent.join(custom)),
                None => {
                    tests.push(dir.join(format!("{module}.rs")));
                    tests.push(dir.join(module));
                }
            }
        }
        scans.insert(path.clone(), scan);
    }
    scans
        .into_iter()
        .filter(|(path, _)| {
            let file = name(path);
            !tests.iter().any(|t| path == t || path.starts_with(t))
                && !file.ends_with("_tests.rs")
                && !file.ends_with("/tests.rs")
                && !file.contains("/tests/")
                && !file.starts_with("ui/src/i18n/")
                && !TOOLS.contains(&file.as_str())
        })
        .map(|(path, scan)| (name(&path), scan.texts))
        .filter(|(_, texts)| !texts.is_empty())
        .collect()
}

/// Die Zeilen `Datei<TAB>Wert` aller Listen im Ordner `dir` neben diesem Test.
fn lists(dir: &str) -> Vec<(String, String)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join(dir);
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries.map(|e| e.expect("Eintrag").path()).collect();
    files.sort();
    let mut out = Vec::new();
    for file in files {
        for line in fs::read_to_string(&file).expect("Liste").lines() {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (path, value) = line.split_once('\t').expect("Datei<TAB>Wert");
            out.push((path.to_owned(), value.to_owned()));
        }
    }
    out
}

#[test]
fn visible_texts_live_in_the_language_tables() {
    let mut found = findings();
    let mut problems = Vec::new();

    let ids: BTreeSet<(String, String)> = lists("i18n_ids").into_iter().collect();
    for (file, id) in &ids {
        let used = found
            .get_mut(file)
            .map(|texts| {
                let before = texts.len();
                texts.retain(|t| t != id);
                before - texts.len()
            })
            .unwrap_or(0);
        if used == 0 {
            problems.push(format!("Kennung unbenutzt: {file}\t{id}"));
        }
    }
    found.retain(|_, texts| !texts.is_empty());

    if std::env::var_os("I18N_GUARD_PRINT").is_some() {
        for (file, texts) in &found {
            println!("{file}\t{}", texts.len());
            for text in texts {
                println!("    {text}");
            }
        }
    }

    let mut open = BTreeMap::new();
    for (file, count) in lists("i18n_offen") {
        let count: usize = count.parse().expect("Anzahl");
        if open.insert(file.clone(), count).is_some() {
            problems.push(format!("Datei steht zweimal in i18n_offen: {file}"));
        }
    }
    for (file, texts) in &found {
        let allowed = open.get(file).copied().unwrap_or(0);
        if texts.len() > allowed {
            problems.push(format!(
                "{file}: {} feste Texte, erlaubt {allowed}: {:?}",
                texts.len(),
                texts
            ));
        }
    }
    for (file, allowed) in &open {
        let left = found.get(file).map_or(0, Vec::len);
        if left < *allowed {
            problems.push(format!(
                "{file}: nur noch {left} feste Texte, in i18n_offen auf {left} nachziehen"
            ));
        }
    }
    assert!(problems.is_empty(), "\n{}", problems.join("\n"));
}

/// Die Dateien einer Sprache.
fn language_files(lang: &str) -> Vec<(String, String)> {
    let mut files = Vec::new();
    rust_files(&crates().join("ui/src/i18n").join(lang), &mut files);
    files
        .into_iter()
        .map(|path| (name(&path), fs::read_to_string(&path).expect("Quelltext")))
        .collect()
}

#[test]
fn language_files_stay_exhaustive() {
    for lang in ["en", "de"] {
        for (file, source) in language_files(lang) {
            let tokens = lex(&source);
            for pair in tokens.windows(2) {
                assert!(
                    !(pair[0].is(".") && pair[1].is(".")),
                    "{file}: `..` verschluckt Platzhalter"
                );
            }
            for three in tokens.windows(3) {
                assert!(
                    !(three[0].is("_") && three[1].is("=") && three[2].is(">")),
                    "{file}: `_ =>` verschluckt Schlüssel"
                );
            }
        }
    }
}

#[test]
fn english_files_have_no_german_letters() {
    for (file, source) in language_files("en") {
        for line in source.lines().filter(|l| !l.trim_start().starts_with("//")) {
            // Die Taste Ö der Schritteingabe heißt auf der belegten Tastatur so.
            if line.contains("K::PrStepLower") || line.contains("\"Y S X D") {
                continue;
            }
            assert!(
                !line.chars().any(|c| "äöüÄÖÜß".contains(c)),
                "{file}: {line}"
            );
        }
    }
}

#[test]
fn no_code_replaces_the_point_by_hand() {
    let mut files = Vec::new();
    rust_files(&crates().join("ui/src"), &mut files);
    rust_files(&crates().join("app/src"), &mut files);
    for path in files {
        let file = name(&path);
        if file.starts_with("ui/src/i18n/") {
            continue;
        }
        let source = fs::read_to_string(&path).expect("Quelltext");
        assert!(
            !source.contains("replace('.', \",\")") && !source.contains("replace('.', ',')"),
            "{file}: Zahlen gehen über i18n::decimal oder i18n::localize"
        );
    }
}

#[test]
fn the_lexer_skips_comments_tests_and_identifiers() {
    let scan = scan(
        r###"
        //! "Im Kommentar"
        /* "Auch /* geschachtelt */ nicht" */
        const A: &str = "Sichtbarer Text";
        const B: &str = r#"Roh mit "Zitat""#;
        fn f<'a>(c: char) {
            let _ = ('"', '\'', "snake.case", "{}/{}", "{n} samples", "48 kHz");
            assert_eq!(x, "Erwartung Eins");
            el.debug_selector(|| format!("Zeile Eins"));
            KeyBinding::new("space", Play, Some("Shell"));
        }
        #[cfg(test)]
        #[path = "x_tests.rs"]
        mod x;
        #[cfg(test)]
        mod tests {
            const C: &str = "Nur im Test";
        }
        #[derive(Debug)]
        struct S;
        const D: &str = "Über \
                         zwei Zeilen";
        "###,
    );
    assert_eq!(
        scan.texts,
        ["Sichtbarer Text", "Roh mit \"Zitat\"", "Über zwei Zeilen"]
    );
    assert_eq!(
        scan.test_modules,
        [("x".to_owned(), Some("x_tests.rs".to_owned()))]
    );
}
