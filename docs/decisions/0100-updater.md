# 0100 Updates aus signierten GitHub Releases

Neue Versionen kamen nur von Hand ins Programm: Archiv laden, entpacken, `install.sh`. Status: mit dem Nutzer abgestimmt.

## Entscheidung

### Für den Nutzer

* Suche kurz nach dem Start, höchstens alle 24 Stunden, abschaltbar. Vorher wird einmal gefragt, bis dahin geht keine Anfrage hinaus: "Bei der Suche fragt Arpeo bei GitHub nach neuen Versionen. GitHub sieht dabei deine IP-Adresse und den Zeitpunkt; Arpeo sendet keine Kennung und keine Nutzungsdaten." Dazu "Jetzt suchen" im Menü und in den Einstellungen.
* Eine Marke in der Titelleiste, kein Fenster beim Arbeiten. Laden, Installieren und Neustart nur auf Wunsch, nie während Wiedergabe, Aufnahme, Export, Einfrieren, Import oder Speichern.

### Vertrauen

* Signiert wird mit `minisign` das Manifest `arpeo-<v>-x86_64-linux.manifest.json` (Felder `version`, `file`, `size`, `sha256`, `project_format`, `notes`), nicht das Archiv.
* Zwei Schlüssel: einer zum Arbeiten, mit Passwort, auf dem Rechner des Nutzers, und eine Reserve, offline. Die App kennt beide öffentlichen aus `packaging/keys/*.pub` (eingebaut von `crates/app/build.rs`), eine gültige Signatur genügt. Ohne Schlüssel dort ist der Updater aus. Weder Adresse noch Schlüssel lassen sich zur Laufzeit ändern.
* Die Signatur wird vor dem Lesen des Manifests geprüft. Tag, Version im Manifest, Dateiname und oberster Ordner im Archiv müssen übereinstimmen, die Version muss höher sein als die laufende. Zurück geht es nur auf die lokal behaltene Vorversion.
* Eine falsche Signatur ist ein Fehler. Es gibt kein "trotzdem installieren" und kein Ausweichen auf ein älteres Release.

### Laden

* `GET https://api.github.com/repos/jona1502/arpeo_daw/releases`, Vorabversionen zählen, Entwürfe nicht.
* System `curl` mit `-q`, `--proto =https`, `--fail`, Größen und Zeitgrenzen, ohne `-L`. Jede Umleitung wird selbst geprüft, höchstens drei, nur zu `api.github.com`, `github.com`, `release-assets.githubusercontent.com` und `objects.githubusercontent.com`. Ein abgebrochener Download wird fortgesetzt. Fester User-Agent `Arpeo`.

### Entpacken

* Erst Größe und SHA-256, dann `zstd` in eine `.tar` Datei mit Größengrenze, dann jeder Kopf darin: nur normale Dateien und Ordner mit genau den erwarteten Namen. Erst dann `tar` in einen leeren Ordner mit 0700, danach eine Prüfung des Ergebnisses.
* Die erwarteten Dateien stehen in `update/unpack.rs`, ein Test hält sie mit `bundle.sh` gleich.

### Installation und Neustart

* `~/.local/lib/arpeo/versions/<v>/`, Symlinks `current` und `previous`, `~/.local/bin/arpeo` zeigt auf `current`. Umgeschaltet wird mit einem `rename`.
* Die alte Binärdatei startet die neue und kehrt zu `previous` zurück, wenn diese nicht bereit meldet. `arpeo --rollback` tut dasselbe von Hand.
* Pacman Installationen bekommen nur einen Hinweis, Entwickler und unbekannte Installationen werden nie angefasst.

### Release

1. Der Workflow `release.yml`, Schritt `entwurf`, baut Archiv und Manifest, bescheinigt ihre Herkunft (Attestation) und legt einen Entwurf an.
2. `packaging/sign-release.sh` auf dem eigenen Rechner prüft Bescheinigung, Commit und Prüfsumme, signiert und lädt die Signatur hoch. Das Passwort sieht nur `minisign`.
3. Schritt `veroeffentlichen` prüft die Signatur mit den Schlüsseln von `main` und gibt den Entwurf frei. Liegt dort keiner, geht es wie bisher ohne Signatur.

## Folgen

* Neue Abhängigkeit `minisign-verify`, dazu `sha2` direkt. `curl`, `tar` und `zstd` müssen auf dem Rechner sein, fehlt eines, nennt die Meldung es.
* **Eine neue Datei im Archiv braucht zwei Releases:** erst eines, das sie in `update/unpack.rs` erlaubt, dann eines, das sie mitbringt. Sonst lehnen ältere Programme das Update ab.
* Gehen beide privaten Schlüssel verloren, muss jeder einmal von Hand neu installieren. Wird einer gestohlen, hilft nur ein Release mit neuen Schlüsseln, bis dahin nehmen ältere Programme den alten an.
* Wer auf GitHub schreiben darf, kann ohne privaten Schlüssel kein Update unterschieben, wohl aber die Suche stören.
* Programme ohne Updater und Releases ohne Manifest bleiben außen vor: dorthin führt nur die Installation von Hand.
