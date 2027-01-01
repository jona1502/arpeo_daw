#!/usr/bin/env python3
"""Das Manifest eines Release, das signiert wird (ADR 0100).

    packaging/manifest.py write ARCHIV VERSION            neben das Archiv schreiben
    packaging/manifest.py check MANIFEST ARCHIV VERSION   Angaben gegen das Archiv prüfen
    packaging/manifest.py show MANIFEST                   lesbar ausgeben
    packaging/manifest.py diff ALT NEU                    Listen der Dateien vergleichen,
                                                          ALT darf "-" sein
    packaging/manifest.py mask                            stdin ohne Steuerzeichen ausgeben
"""

import hashlib
import json
import pathlib
import re
import subprocess
import sys
import tarfile

# Wie in crates/app/src/update/manifest.rs und manifest/files.rs. Was der Client ablehnt, soll
# schon beim Bauen auffallen.
LIMIT = 256 * 1024
MIN_UPDATER = 1
MAX_FILES = 512
MAX_UNPACKED = 1024 * 1024 * 1024
MAX_PATH = 150
NAME = re.compile(r"[A-Za-z0-9_+@][A-Za-z0-9._+@-]{0,63}")
CORE = ["bin/arpeo", "bin/rustdaw-plugin-scan", "bin/rustdaw-plugin-host", "install.sh"]
DOCUMENT = re.compile(r"(LICENSE|THIRD-PARTY|README|NOTICE|CHANGELOG|COPYING)(\.txt|\.md)?")
ROOT = pathlib.Path(__file__).resolve().parent.parent


def shown(text, keep=""):
    """Fremder Text fürs Terminal: alles, was nicht druckbar ist, steht als \\x.. da, auch
    Schreibrichtungswechsel."""
    return "".join(
        c if c.isprintable() or c in keep else c.encode("unicode_escape").decode("ascii")
        for c in str(text)
    )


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


def problem(files):
    """Was der Client an der Liste ablehnen würde."""
    if len(files) > MAX_FILES:
        return "zu viele Dateien"
    seen = {}
    for file in files:
        path = file["path"]
        parts = path.split("/")
        allowed = parts[0] in ("bin", "share") if len(parts) > 1 else (
            path == "install.sh" or DOCUMENT.fullmatch(path)
        )
        if len(path) > MAX_PATH or not allowed or not all(map(NAME.fullmatch, parts)):
            return f"Pfad nicht erlaubt: {path!r}"
        for end in range(1, len(parts) + 1):
            prefix = "/".join(parts[:end])
            entry = (prefix, end < len(parts))
            before = seen.setdefault(prefix.lower(), entry)
            if before != entry or (end == len(parts) and before is not entry):
                return f"Name doppelt oder nur in Groß und Klein verschieden: {path!r}"
    if sum(file["size"] for file in files) > MAX_UNPACKED:
        return "zusammen zu groß"
    for core in CORE:
        if not any(f["path"] == core and f["executable"] for f in files):
            return f"{core} fehlt oder ist nicht ausführbar"
    return None


def listing(archive, version):
    """Die Liste der Dateien, gelesen aus dem Archiv selbst."""
    files = []
    zstd = subprocess.Popen(
        ["zstd", "-d", "-c", "-q", "--", str(archive)], stdout=subprocess.PIPE
    )
    with tarfile.open(fileobj=zstd.stdout, mode="r|") as tar:
        for member in tar:
            if member.isdir():
                continue
            if member.type not in (tarfile.REGTYPE, tarfile.AREGTYPE):
                sys.exit(f"{shown(member.name)} ist keine normale Datei")
            top, _, path = member.name.partition("/")
            if top != stem(version) or not path:
                sys.exit(f"{shown(member.name)} liegt nicht unter {stem(version)}")
            content = tar.extractfile(member)
            found = hashlib.sha256()
            while block := content.read(1 << 20):
                found.update(block)
            files.append(
                {
                    "path": path,
                    "size": member.size,
                    "sha256": found.hexdigest(),
                    "executable": bool(member.mode & 0o111),
                }
            )
    # Den Rest abholen, sonst endet zstd mit einem Fehler.
    while zstd.stdout.read(1 << 20):
        pass
    if zstd.wait() != 0:
        sys.exit(f"{archive.name} lässt sich nicht entpacken")
    if why := problem(files):
        sys.exit(why)
    return sorted(files, key=lambda file: file["path"])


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
        "min_updater": MIN_UPDATER,
        "files": listing(archive, version),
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
    if fields.get("files") != listing(archive, version):
        sys.exit("Manifest: die Liste der Dateien passt nicht zum Archiv")


def show(manifest):
    fields = json.loads(manifest.read_bytes())
    for name in ["version", "file", "size", "sha256", "project_format", "min_updater"]:
        print(f"{name}: {shown(fields.get(name))}")
    print(f"files: {len(fields.get('files', []))}")
    print(f"notes:\n\n{shown(fields.get('notes'), keep=chr(10) + chr(9))}")


def entries(manifest):
    if manifest is None:
        return {}
    fields = json.loads(manifest.read_bytes())
    return {file["path"]: file for file in fields.get("files", [])}


def diff(old, new):
    before, after = entries(old), entries(new)
    same = 0
    for path in sorted(before.keys() | after.keys()):
        a, b = before.get(path), after.get(path)
        if a is None:
            right = ", ausführbar" if b["executable"] else ""
            print(f"+ {shown(path)}: {int(b['size'])} Byte{right}")
        elif b is None:
            print(f"- {shown(path)}")
        elif a == b:
            same += 1
        else:
            old_size, new_size = int(a["size"]), int(b["size"])
            size = f"{old_size} -> {new_size} Byte" if old_size != new_size else None
            parts = [size or f"{new_size} Byte, Inhalt anders"]
            if a["executable"] != b["executable"]:
                parts.append("jetzt ausführbar" if b["executable"] else "nicht mehr ausführbar")
            print(f"~ {shown(path)}: {', '.join(parts)}")
    print(f"{same} unverändert")


def main(args):
    match args:
        case ["write", archive, version]:
            write(pathlib.Path(archive), version)
        case ["check", manifest, archive, version]:
            check(pathlib.Path(manifest), pathlib.Path(archive), version)
        case ["show", manifest]:
            show(pathlib.Path(manifest))
        case ["mask"]:
            text = sys.stdin.buffer.read().decode("utf-8", errors="backslashreplace")
            sys.stdout.write(shown(text, keep="\n\t"))
        case ["diff", old, new]:
            diff(None if old == "-" else pathlib.Path(old), pathlib.Path(new))
        case _:
            sys.exit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
