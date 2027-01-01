//! Der echte Fetcher gegen ein falsches `curl`, ohne Netz.

use super::*;
use crate::update::testkit::TempDir;

const START: &str = "https://github.com/jona1502/arpeo_daw/releases/download/v1/a";
const STORE: &str = "https://release-assets.githubusercontent.com/a?sig=1";

/// Schreibt die Argumente jedes Aufrufs mit und antwortet mit dem Skript `reply.<n>`.
const FAKE: &str = r#"dir=$(dirname "$0")
n=$(cat "$dir/count" 2>/dev/null || echo 0)
n=$((n + 1))
echo $n >"$dir/count"
printf '%s\n' "$@" >"$dir/args.$n"
out=
previous=
for a in "$@"; do
  [ "$previous" = --output ] && out=$a
  previous=$a
done
. "$dir/reply.$n"
"#;

struct Fake {
    dir: TempDir,
}

impl Fake {
    fn new(replies: &[String]) -> Self {
        let dir = TempDir::new("curl");
        std::fs::write(dir.path().join("curl.sh"), FAKE).unwrap();
        for (i, reply) in replies.iter().enumerate() {
            std::fs::write(dir.path().join(format!("reply.{}", i + 1)), reply).unwrap();
        }
        Self { dir }
    }

    fn curl(&self) -> Curl {
        Curl::script(&self.dir.path().join("curl.sh"))
    }

    fn dest(&self) -> PathBuf {
        self.dir.path().join("datei")
    }

    fn fetch(&self, url: &str, max: u64) -> Result<(), FetchError> {
        self.curl()
            .fetch(url, &self.dest(), max, &AtomicBool::new(false))
    }

    fn calls(&self) -> usize {
        std::fs::read_to_string(self.dir.path().join("count"))
            .map_or(0, |n| n.trim().parse().unwrap())
    }

    fn args(&self, call: usize) -> Vec<String> {
        std::fs::read_to_string(self.dir.path().join(format!("args.{call}")))
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect()
    }
}

fn ok(body: &str) -> String {
    format!("printf '%s' '{body}' >>\"$out\"\nprintf '200\\n\\n\\n'\n")
}

fn redirect(to: &str) -> String {
    format!("printf 'weiter' >>\"$out\"\nprintf '302\\n%s\\n\\n' '{to}'\n")
}

fn has_pair(args: &[String], flag: &str, value: &str) -> bool {
    args.windows(2).any(|w| w[0] == flag && w[1] == value)
}

#[test]
fn curl_is_called_with_strict_arguments() {
    let fake = Fake::new(&[ok("inhalt")]);
    fake.fetch(STORE, 100).unwrap();
    assert_eq!(std::fs::read(fake.dest()).unwrap(), b"inhalt");
    assert!(!part_path(&fake.dest()).exists());

    let args = fake.args(1);
    assert_eq!(args[0], "-q");
    assert!(args.contains(&"--fail".to_owned()));
    assert!(has_pair(&args, "--proto", "=https"));
    assert!(has_pair(&args, "--max-filesize", "100"));
    assert!(has_pair(&args, "--user-agent", "Arpeo"));
    assert!(has_pair(&args, "--connect-timeout", "15"));
    assert!(has_pair(&args, "--max-time", "3600"));
    assert!(has_pair(&args, "--url", STORE));
    for forbidden in ["-L", "--location", "-k", "--insecure", "--continue-at"] {
        assert!(!args.contains(&forbidden.to_owned()), "{forbidden}");
    }
}

#[test]
fn redirects_are_followed_one_by_one() {
    let fake = Fake::new(&[redirect(STORE), ok("inhalt")]);
    fake.fetch(START, 100).unwrap();
    assert_eq!(fake.calls(), 2);
    assert!(has_pair(&fake.args(2), "--url", STORE));
    // Der Text der Umleitung landet nicht in der Datei.
    assert_eq!(std::fs::read(fake.dest()).unwrap(), b"inhalt");
}

#[test]
fn three_redirects_are_the_limit() {
    let fake = Fake::new(&[
        redirect(START),
        redirect(START),
        redirect(STORE),
        ok("inhalt"),
    ]);
    fake.fetch(START, 100).unwrap();

    let fake = Fake::new(&[
        redirect(START),
        redirect(START),
        redirect(START),
        redirect(STORE),
        ok("inhalt"),
    ]);
    let result = fake.fetch(START, 100);
    assert!(matches!(result, Err(FetchError::TooManyRedirects)));
    assert_eq!(fake.calls(), 4);
    assert!(!fake.dest().exists());
}

#[test]
fn redirects_to_other_hosts_or_to_http_are_refused() {
    for target in [
        "https://example.com/a",
        "http://github.com/a",
        "https://github.com.example.com/a",
        "https://github.com@example.com/a",
        "ftp://github.com/a",
    ] {
        let fake = Fake::new(&[redirect(target), ok("böse")]);
        let result = fake.fetch(START, 100);
        assert!(
            matches!(result, Err(FetchError::DisallowedUrl(_))),
            "{target}: {result:?}"
        );
        assert_eq!(fake.calls(), 1, "{target}");
        assert!(!fake.dest().exists());
    }
}

#[test]
fn only_github_over_https_is_asked_at_all() {
    for url in [
        "http://github.com/a",
        "https://example.com/a",
        "https://github.com:8443/a",
        "https://user@github.com/a",
        "https://github.com\\@example.com/a",
        "https://github.com /a",
        "file:///etc/passwd",
        "-K/tmp/x",
    ] {
        let fake = Fake::new(&[]);
        let result = fake.fetch(url, 100);
        assert!(matches!(result, Err(FetchError::DisallowedUrl(_))), "{url}");
        assert_eq!(fake.calls(), 0, "{url}");
    }
}

#[test]
fn every_github_host_is_allowed() {
    for host in HOSTS {
        assert_eq!(allowed_host(&format!("https://{host}/a")), Some(host));
    }
}

#[test]
fn a_too_large_answer_is_dropped() {
    // Ohne Längenangabe merkt es curl nicht, dann zählt die Datei.
    let fake = Fake::new(&[ok("zwölf Zeichen")]);
    let result = fake.fetch(STORE, 4);
    assert!(matches!(result, Err(FetchError::TooLarge)));
    assert!(!fake.dest().exists());
    assert!(!part_path(&fake.dest()).exists());

    // curl selbst bricht mit 63 ab.
    let fake = Fake::new(&["exit 63".to_owned()]);
    let result = fake.fetch(STORE, 4);
    assert!(matches!(result, Err(FetchError::TooLarge)));
}

#[test]
fn a_running_download_stops_when_cancelled() {
    let fake = Fake::new(&["printf teil >\"$out\"\nexec sleep 30".to_owned()]);
    let cancel = AtomicBool::new(false);
    let part = part_path(&fake.dest());
    let started = std::time::Instant::now();
    let result = std::thread::scope(|s| {
        s.spawn(|| {
            while length(&part) == 0 && started.elapsed().as_secs() < 20 {
                std::thread::sleep(Duration::from_millis(5));
            }
            cancel.store(true, Ordering::Relaxed);
        });
        fake.curl().fetch(STORE, &fake.dest(), 100, &cancel)
    });
    assert!(matches!(result, Err(FetchError::Cancelled)), "{result:?}");
    assert!(started.elapsed().as_secs() < 25);
    assert!(!fake.dest().exists());
    // Der Teil bleibt zum Fortsetzen.
    assert_eq!(std::fs::read(part).unwrap(), b"teil");
}

#[test]
fn an_interrupted_download_is_continued() {
    let fake = Fake::new(&[redirect(STORE), ok("zwei")]);
    std::fs::write(part_path(&fake.dest()), "eins ").unwrap();
    fake.fetch(START, 100).unwrap();
    assert!(!fake.args(1).contains(&"--continue-at".to_owned()));
    assert!(has_pair(&fake.args(2), "--continue-at", "-"));
    assert_eq!(std::fs::read(fake.dest()).unwrap(), b"eins zwei");
}

#[test]
fn a_server_that_cannot_continue_is_asked_again() {
    let fake = Fake::new(&["exit 33".to_owned(), ok("alles")]);
    std::fs::write(part_path(&fake.dest()), "alt").unwrap();
    fake.fetch(STORE, 100).unwrap();
    assert_eq!(fake.calls(), 2);
    assert!(!fake.args(2).contains(&"--continue-at".to_owned()));
    assert_eq!(std::fs::read(fake.dest()).unwrap(), b"alles");
}

#[test]
fn errors_are_told_apart() {
    let reply = |status: u8, said: &str| format!("printf '{said}'\nexit {status}");
    for code in [403, 429] {
        let fake = Fake::new(&[reply(22, &format!("{code}\\n\\n1700000000\\n"))]);
        let result = fake.fetch(START, 100);
        assert!(
            matches!(
                result,
                Err(FetchError::RateLimited {
                    reset: Some(1_700_000_000)
                })
            ),
            "{result:?}"
        );
    }
    let fake = Fake::new(&[reply(22, "404\\n\\n\\n")]);
    assert!(matches!(fake.fetch(START, 100), Err(FetchError::Http(404))));
    let fake = Fake::new(&[reply(6, "000\\n\\n\\n")]);
    assert!(matches!(
        fake.fetch(START, 100),
        Err(FetchError::Network(_))
    ));
    let fake = Fake::new(&[reply(23, "200\\n\\n\\n")]);
    assert!(matches!(fake.fetch(START, 100), Err(FetchError::Io(_))));
}

#[test]
fn a_missing_curl_is_named() {
    let dir = TempDir::new("nocurl");
    let curl = Curl {
        program: dir.path().join("fehlt").into(),
        lead: Vec::new(),
    };
    let result = curl.fetch(START, &dir.path().join("a"), 1, &AtomicBool::new(false));
    assert!(matches!(result, Err(FetchError::MissingProgram("curl"))));
}
