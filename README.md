# rustdaw

Produktname: Arpeo, Code heißt weiter rustdaw.

## Bauen und Starten

Voraussetzung für das Live Binary ist die Bibliothek `alsa-lib`. LV2 Plugins lädt Arpeo über `lilv`, zum Bauen braucht das auch `lv2` (Arch: `sudo pacman -S alsa-lib lilv lv2`).

```
# Demo Beat offline in eine WAV Datei rendern (Datei, Takte, BPM)
cargo run --release -p rustdaw-app --bin render beat.wav 4 128

# Live Wiedergabe mit Terminal Steuerung
cargo run --release -p rustdaw-app --bin daw

# Oberfläche mit Transport und Pegel über der Engine (Feature gui, Leertaste ist Play und Stop)
cargo run -p rustdaw-app --features gui --bin arpeo

# Scanner und Host für Plugins, sie müssen neben `arpeo` liegen (einmal bauen reicht)
cargo build -p rustdaw-plugins --bins

# Tests
cargo test --workspace

# Ohne Audio Feature und damit ohne alsa-lib bauen
cargo build --workspace --no-default-features
```

## Installieren (Arch, CachyOS)

```
cd packaging/arch && makepkg -si
```

Das Paket bringt `arpeo`, den Plugin Scanner, den Plugin Host, einen Eintrag im Startmenü und den Dateityp für Projekte mit.

## Updates

Mit `install.sh` installiert aktualisiert sich Arpeo selbst, sobald die Releases signiert sind (ADR 0100): Beim ersten Start fragt es, ob es suchen darf, danach höchstens einmal am Tag, von Hand über „Jetzt suchen“. Eine Marke in der Titelleiste zeigt die neue Version, installiert wird erst auf Klick und mit Neustart. Zurück geht es mit `arpeo --rollback`, startet die neue Version gar nicht mit `~/.local/lib/arpeo/previous/bin/arpeo --rollback`. Das Paket für Pacman aktualisiert der Paketmanager.

## Projektdateien

Projekte heißen `*.arpeo`, ein Doppelklick im Dateimanager öffnet sie, ebenso `arpeo <Pfad>`. Läuft Arpeo schon, öffnet das laufende Fenster das Projekt. Dateien `*.rustdaw` älterer Versionen öffnen weiter und werden beim Speichern nicht umbenannt.

## Release vorbereiten

`packaging/bundle.sh` baut das Archiv für andere Rechner. Der Workflow „Release“ (von Hand auf `main` starten, Version wie in `Cargo.toml`, Text aus `packaging/notes`) baut es in der CI und legt mit Schritt `entwurf` einen Entwurf an. `packaging/sign-release.sh <Version>` signiert ihn auf dem eigenen Rechner (minisign ab 2.0), Schritt `veroeffentlichen` prüft die Signatur und gibt ihn frei. Die Schlüssel legt `packaging/sign-release.sh --init` an, die öffentlichen kommen nach `packaging/keys`.

## Plugins

Arpeo lädt Plugins in den Formaten CLAP, LV2 und VST3, Effekte und Instrumente. Gesucht wird für CLAP in `$CLAP_PATH`, `~/.clap`, `/usr/lib/clap` und `/usr/local/lib/clap`, für LV2 in `$LV2_PATH`, `~/.lv2`, `/usr/lib/lv2` und `/usr/local/lib/lv2`, für VST3 in `$VST3_PATH`, `~/.vst3`, `/usr/lib/vst3` und `/usr/local/lib/vst3`. Weitere Ordner stehen in den Einstellungen unter "Plugins". Die Suche läuft bei jedem Start im Hintergrund. Gefundene Plugins stehen in jedem Menü eines Insert Platzes und links im Browser, Instrumente nur auf MIDI Spuren.

## Dokumentation

Übersicht über Planung, Konzepte, Entscheidungen und Entwürfe in [docs/README.md](docs/README.md).
