#!/usr/bin/env python3
"""Das Manifest eines Release, das signiert wird (ADR 0100).

    packaging/manifest.py write ARCHIV VERSION            neben das Archiv schreiben
    packaging/manifest.py check MANIFEST ARCHIV VERSION   Angaben gegen das Archiv prüfen
    packaging/manifest.py show MANIFEST                   lesbar ausgeben
"""

import hashlib
import json
import pathlib
import re
import sys

# Wie `MAX_MANIFEST` in crates/app/src/update/manifest.rs.
LIMIT = 64 * 1024
ROOT = pathlib.Path(__file__).resolve().parent.parent


def digest(path):
    found = hashlib.sha256()
    with path.open("rb") as file:
        while block := file.read(1 << 20):
            found.update(block)
    return found.hexdigest()


def stem(version):
    return f"arpeo-{version}-x86_64-linux"


def project_format():
    source = (ROOT / "crates/app/src/project_file.rs").read_text(encoding="utf-8")
    found = re.search(r"^pub const VERSION: u32 = (\d+);$", source, re.MULTILINE)
    if not found:
        sys.exit("Version der Projektdatei nicht gefunden")
    return int(found[1])


def write(archive, version):
    if archive.name != f"{stem(version)}.tar.zst":
        sys.exit(f"{archive.name} passt nicht zu Version {version}")
    notes = ROOT / "packaging/notes" / f"{version}.md"
    fields = {
        "version": version,
        "file": archive.name,
        "size": archive.stat().st_size,
        "sha256": digest(archive),
        "project_format": project_format(),
        "notes": notes.read_text(encoding="utf-8") if notes.is_file() else "",
    }
    data = (json.dumps(fields, ensure_ascii=False, indent=2) + "\n").encode()
    if len(data) > LIMIT:
        sys.exit("Das Manifest ist zu groß, bitte die Notizen kürzen")
    archive.with_name(f"{stem(version)}.manifest.json").write_bytes(data)


def check(manifest, archive, version):
    if manifest.stat().st_size > LIMIT:
        sys.exit("Das Manifest ist zu groß")
    fields = json.loads(manifest.read_bytes())
    expected = {
        "version": version,
        "file": f"{stem(version)}.tar.zst",
        "size": archive.stat().st_size,
        "sha256": digest(archive),
    }
    for name, value in expected.items():
        if fields.get(name) != value:
            sys.exit(f"Manifest: {name} ist {fields.get(name)!r}, erwartet {value!r}")


def show(manifest):
    fields = json.loads(manifest.read_bytes())
    for name in ["version", "file", "size", "sha256", "project_format"]:
        print(f"{name}: {fields.get(name)}")
    print(f"notes:\n\n{fields.get('notes')}")


def main(args):
    match args:
        case ["write", archive, version]:
            write(pathlib.Path(archive), version)
        case ["check", manifest, archive, version]:
            check(pathlib.Path(manifest), pathlib.Path(archive), version)
        case ["show", manifest]:
            show(pathlib.Path(manifest))
        case _:
            sys.exit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
