#!/usr/bin/env python3
"""Schreibt die Lizenztexte aller Crates, die in den Programmen stecken, in eine Datei.

Aufruf im Hauptordner: packaging/third-party.py ZIEL. Fehlt einem Crate der Lizenztext, stehen seine
Autoren da und der übliche Text am Ende. Hat ein Crate keine Lizenzangabe, bricht das Skript ab.
"""

import json
import pathlib
import subprocess
import sys

TARGET = "x86_64-unknown-linux-gnu"
NAMES = ("license", "licence", "copying", "notice", "unlicense", "copyright")
ROOTS = ("rustdaw-app", "rustdaw-plugins")

MIT = """Permission is hereby granted, free of charge, to any person obtaining a copy of this software and
associated documentation files (the "Software"), to deal in the Software without restriction,
including without limitation the rights to use, copy, modify, merge, publish, distribute,
sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or
substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT
NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM,
DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT
OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE."""


def crates():
    """Die Crates, die im Programm landen, ohne Tests und ohne die eigenen."""
    out = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--locked", "--all-features",
         "--filter-platform", TARGET],
        check=True, capture_output=True, text=True).stdout
    meta = json.loads(out)
    packages = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    todo = [i for i, p in packages.items() if p["name"] in ROOTS and p["source"] is None]
    seen = set()
    while todo:
        node = todo.pop()
        if node in seen:
            continue
        seen.add(node)
        for dep in nodes[node]["deps"]:
            if any(kind["kind"] != "dev" for kind in dep["dep_kinds"]):
                todo.append(dep["pkg"])
    found = [packages[i] for i in seen if packages[i]["source"] is not None]
    return sorted(found, key=lambda p: (p["name"], p["version"]))


def texts(package):
    folder = pathlib.Path(package["manifest_path"]).parent
    files = [f for f in folder.iterdir()
             if f.is_file() and f.name.lower().startswith(NAMES) and f.suffix != ".rs"]
    return [(f.name, f.read_text(errors="replace").strip()) for f in sorted(files)]


def main():
    target = pathlib.Path(sys.argv[1])
    out = ["Arpeo enthält Software anderer Autoren. Unverändert übernommen, Quelltext unter der",
           "jeweils genannten Adresse oder auf https://crates.io.", ""]
    for name, path in (("Schrift Inter", "crates/ui/assets/fonts/OFL.txt"),
                       ("Icons Lucide", "crates/ui/assets/icons/LICENSE")):
        out += ["=" * 80, name, "", pathlib.Path(path).read_text().strip(), ""]
    missing = []
    apache = None
    for p in crates():
        if not p["license"] and not p["license_file"]:
            missing.append(p["name"])
        source = p["repository"] or f"https://crates.io/crates/{p['name']}"
        out += ["=" * 80, f"{p['name']} {p['version']}", f"Lizenz: {p['license']}",
                f"Quelle: {source}", ""]
        found = texts(p)
        for name, text in found:
            out += [f"--- {name}", text, ""]
            if apache is None and "apache" in name.lower():
                apache = text
        if not found:
            people = ", ".join(p["authors"]) or "die Autoren von " + p["name"]
            out += [f"Copyright: {people}", "Der Lizenztext steht am Ende dieser Datei.", ""]
    if missing:
        sys.exit(f"Ohne Lizenzangabe: {', '.join(missing)}")
    out += ["=" * 80, "Texte für Crates ohne eigene Lizenzdatei", "", "--- MIT", MIT, "",
            "--- Apache-2.0", apache or "https://www.apache.org/licenses/LICENSE-2.0", ""]
    target.write_text("\n".join(out) + "\n")


main()
