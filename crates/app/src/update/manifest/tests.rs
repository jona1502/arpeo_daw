use super::*;

fn v(text: &str) -> Version {
    text.parse().expect(text)
}

fn json(version: &str, file: &str, size: u64, sha: &str) -> Vec<u8> {
    format!(
        r#"{{"version":"{version}","file":"{file}","size":{size},"sha256":"{sha}","project_format":4,"notes":"- neu"}}"#
    )
    .into_bytes()
}

const SHA: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";
const FILE: &str = "arpeo-1.2.3-x86_64-linux.tar.zst";

#[test]
fn versions_parse_and_print() {
    for text in ["0.0.0", "1.2.3", "10.20.30", "1.0.0-rc.1", "1.0.0-alpha-2"] {
        assert_eq!(v(text).to_string(), text);
    }
}

#[test]
fn versions_reject_what_does_not_belong_in_a_path() {
    let long = format!("1.0.0-{}", "a".repeat(80));
    for text in [
        "",
        "1",
        "1.2",
        "1.2.3.4",
        "v1.2.3",
        "01.2.3",
        "1.2.3+build",
        "1.2.3-",
        "1.2.3-a..b",
        "1.2.3-../x",
        "1.2.3/..",
        " 1.2.3",
        "-1.2.3",
        &long,
    ] {
        assert!(text.parse::<Version>().is_err(), "{text}");
    }
}

#[test]
fn versions_compare_like_semver() {
    let ordered = [
        "0.1.0",
        "0.1.2",
        "0.1.10",
        "0.2.0",
        "1.0.0-alpha",
        "1.0.0-alpha.1",
        "1.0.0-alpha.beta",
        "1.0.0-beta.2",
        "1.0.0-beta.11",
        "1.0.0",
        "2.0.0",
    ];
    for pair in ordered.windows(2) {
        assert!(v(pair[0]) < v(pair[1]), "{pair:?}");
    }
    assert_eq!(v("1.0.0").cmp(&v("1.0.0")), Ordering::Equal);
}

#[test]
fn names_follow_the_version() {
    let version = v("1.2.3");
    assert_eq!(archive_name(&version), FILE);
    assert_eq!(
        manifest_name(&version),
        "arpeo-1.2.3-x86_64-linux.manifest.json"
    );
    assert_eq!(
        signature_name(&version),
        "arpeo-1.2.3-x86_64-linux.manifest.json.minisig"
    );
}

#[test]
fn a_manifest_is_read() {
    let manifest = Manifest::parse(&json("1.2.3", FILE, 17, SHA)).unwrap();
    assert_eq!(manifest.version, v("1.2.3"));
    assert_eq!(manifest.size, 17);
    assert_eq!(manifest.sha256[..3], [0x00, 0x11, 0x22]);
    assert_eq!(manifest.project_format, 4);
    assert_eq!(manifest.notes, "- neu");
}

#[test]
fn unknown_fields_of_later_releases_are_allowed() {
    let mut bytes = json("1.2.3", FILE, 17, SHA);
    bytes.pop();
    bytes.extend_from_slice(br#","later":true}"#);
    assert!(Manifest::parse(&bytes).is_ok());
}

#[test]
fn a_manifest_whose_parts_do_not_fit_is_refused() {
    let cases = [
        json("1.2.4", FILE, 17, SHA),
        json("1.2.3", "../arpeo-1.2.3-x86_64-linux.tar.zst", 17, SHA),
        json("1.2.3", "arpeo.tar.zst", 17, SHA),
        json("1.2", FILE, 17, SHA),
        json("1.2.3", FILE, 0, SHA),
        json("1.2.3", FILE, MAX_ARCHIVE + 1, SHA),
        json("1.2.3", FILE, 17, "00"),
        json("1.2.3", FILE, 17, &SHA.replace('a', "g")),
        json("1.2.3", FILE, 17, &SHA.replacen("00", "+0", 1)),
        br#"{"version":"1.2.3"}"#.to_vec(),
        b"kein json".to_vec(),
    ];
    for bytes in cases {
        assert!(
            Manifest::parse(&bytes).is_err(),
            "{}",
            String::from_utf8_lossy(&bytes)
        );
    }
}

/// Was `packaging/manifest.py` schreibt, liest dieser Parser.
#[test]
fn the_manifest_of_bundle_sh_is_understood() {
    let dir = crate::update::testkit::TempDir::new("bundle");
    let archive = dir.path().join("arpeo-9.9.9-x86_64-linux.tar.zst");
    std::fs::write(&archive, b"archiv").unwrap();
    let script =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packaging/manifest.py");
    let run = |args: &[&std::ffi::OsStr]| {
        std::process::Command::new("python3")
            .arg("-I")
            .arg(&script)
            .args(args)
            .status()
    };
    let write = run(&["write".as_ref(), archive.as_os_str(), "9.9.9".as_ref()]);
    let Ok(write) = write else {
        eprintln!("ohne python3 nicht geprüft");
        return;
    };
    assert!(write.success());

    let path = dir.path().join("arpeo-9.9.9-x86_64-linux.manifest.json");
    let manifest = Manifest::parse(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(manifest.version, v("9.9.9"));
    assert_eq!(manifest.size, 6);
    assert_eq!(manifest.project_format, crate::project_file::VERSION);
    let expected: [u8; 32] = <sha2::Sha256 as sha2::Digest>::digest(b"archiv").into();
    assert_eq!(manifest.sha256, expected);

    let check = |version: &str| {
        let args = [
            "check".as_ref(),
            path.as_os_str(),
            archive.as_os_str(),
            version.as_ref(),
        ];
        run(&args).unwrap().success()
    };
    assert!(check("9.9.9"));
    assert!(!check("9.9.8"));
    std::fs::write(&archive, b"Archiv").unwrap();
    assert!(!check("9.9.9"));
}
