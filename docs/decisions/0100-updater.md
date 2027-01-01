# 0100 Updates aus signierten GitHub Releases

Neue Versionen kamen nur von Hand ins Programm: Archiv laden, entpacken, `install.sh`. Status: mit dem Nutzer abgestimmt.

## Entscheidung

### Für den Nutzer

* Suche kurz nach dem Start, höchstens alle 24 Stunden, abschaltbar. Vorher wird einmal gefragt, bis dahin geht keine Anfrage hinaus: "Bei der Suche fragt Arpeo bei GitHub nach neuen Versionen. GitHub sieht dabei deine IP-Adresse und den Zeitpunkt; Arpeo sendet keine Kennung und keine Nutzungsdaten." Dazu "Jetzt suchen" im Menü und in den Einstellungen.
* Eine Marke in der Titelleiste, kein Fenster beim Arbeiten. Laden, Installieren und Neustart nur auf Wunsch, nie während Wiedergabe, Aufnahme, Export, Einfrieren, Import oder Speichern.

### Vertrauen

* Signiert wird mit `minisign` das Manifest `arpeo-<v>-x86_64-linux.manifest.json` (Felder `version`, `file`, `size`, `sha256`, `project_format`, `notes`, `min_updater`, `files`), nicht das Archiv. Unbekannte Felder werden ignoriert.
* Zwei Schlüssel: einer zum Arbeiten, mit Passwort, auf dem Rechner des Nutzers, und eine Reserve, offline. Die App kennt beide öffentlichen aus `packaging/keys/*.pub` (eingebaut von `crates/app/build.rs`), eine gültige Signatur genügt. Ohne Schlüssel dort ist der Updater aus. Weder Adresse noch Schlüssel lassen sich zur Laufzeit ändern.
* Angenommen werden nur SLH-DSA Signaturen (SLH-DSA-SHA2-128s, der Standard von `minisign` ab Version 2), Ed25519 nicht, auch nicht mit eingetragenem Schlüssel. Gründe: beide Schlüssel sind SLH-DSA, ein zweites Verfahren wäre nur zusätzliche Angriffsfläche, und Signaturen von heute sollen auch gegen Quantenrechner halten. Der Preis: eine Signatur ist rund 10 KB groß (7,9 KB ohne Base64), die Grenze beim Laden 16 KiB, und zum Signieren und Prüfen braucht es `minisign` 2. `minisign-verify` kann beides ohne weitere Abhängigkeit.
* Die Signatur wird vor dem Lesen des Manifests geprüft. Tag, Version im Manifest, Dateiname und oberster Ordner im Archiv müssen übereinstimmen, die Version muss höher sein als die laufende. Zurück geht es nur auf die lokal behaltene Vorversion.
* Eine falsche Signatur ist ein Fehler. Es gibt kein "trotzdem installieren" und kein Ausweichen auf ein älteres Release.

### Laden

* `GET https://api.github.com/repos/jona1502/arpeo_daw/releases`, Vorabversionen zählen, Entwürfe nicht.
* System `curl` mit `-q`, `--proto =https`, `--fail`, Größen und Zeitgrenzen, ohne `-L`. Jede Umleitung wird selbst geprüft, höchstens drei, nur zu `api.github.com`, `github.com`, `release-assets.githubusercontent.com` und `objects.githubusercontent.com`. Ein abgebrochener Download wird fortgesetzt. Fester User-Agent `Arpeo`.

### Die Dateien eines Release

`files` nennt jede Datei mit relativem Pfad, Größe, SHA-256 und `executable`. Die Liste ist mitsigniert und gilt genau: ein Release darf neue Dateien bringen, ohne dass ältere Programme sie kennen oder ein Zwischenrelease nötig wäre. `manifest.py` liest sie aus dem fertigen Archiv. Regeln, die Client und `manifest.py` gleich prüfen:

* Pfade nur unter `bin/` und `share/`, ganz oben nur `install.sh` und `LICENSE`, `THIRD-PARTY`, `README`, `NOTICE`, `CHANGELOG`, `COPYING`, auch mit `.txt` oder `.md`.
* Namen nur aus `A-Z a-z 0-9 . _ - + @`, nicht mit `.` oder `-` beginnend, höchstens 64 Zeichen, der ganze Pfad höchstens 150. Damit auch kein `..` und kein absoluter Pfad.
* Kein Name doppelt oder nur in Groß und Klein verschieden, keine Datei, die zugleich Ordner ist. Keine Links, keine Sonderdateien.
* Höchstens 512 Dateien und zusammen 1 GiB, das Manifest höchstens 256 KiB.
* `bin/arpeo`, `bin/rustdaw-plugin-scan`, `bin/rustdaw-plugin-host` und `install.sh` müssen da und ausführbar sein.

`min_updater` ist der Stand, den ein Updater mindestens haben muss (heute 1). Verlangt ein Release mehr, meldet das Programm, dass einmal von Hand zu installieren ist, auch wenn es die übrigen Felder nicht mehr versteht. So lassen sich diese Regeln später ändern.

### Entpacken

* Erst Größe und SHA-256 des Archivs, dann `zstd` in eine `.tar` Datei, höchstens so groß wie die Liste es erlaubt, dann jeder Kopf darin: nur normale Dateien und Ordner aus der Liste mit der genannten Größe. Erst dann `tar` in einen leeren Ordner mit 0700, danach Prüfsumme und Rechte jeder Datei nach der Liste.
* `bundle.sh` packt im Format `ustar`: lange Pfade brauchen so keine Zusatzköpfe, die der Client ablehnt.

### Installation und Neustart

* `<prefix>/lib/arpeo/versions/<v>/{bin,share}`, Symlinks `current` und `previous`. `<prefix>/bin/arpeo` und die Einträge in `<prefix>/share` zeigen auf `current`. Umgeschaltet wird mit einem `rename`, ein Abbruch an jeder Stelle lässt eine startbare Fassung zurück.
* Installiert, ersetzt und gelöscht wird nur, was nachweislich zu Arpeo gehört. Als Archiv gilt nur ein Ordner `arpeo-<v>-x86_64-linux` mit `install.sh`, den Programmen und dem Startmenü Eintrag, der nicht mit dem Ziel verschachtelt und weder `/`, `/usr`, `$HOME` noch `$HOME/.local` ist. Liegt im Ziel etwas, das weder ein Link in den eigenen Ordner noch eine Datei der flachen Installation ist, bricht alles vor der ersten Änderung ab. Versionsordner tragen das Kennzeichen `.arpeo`, nur solche werden ersetzt oder gelöscht.
* Übernommen wird alles unter `bin/` und `share/`: beim Update aus dem Programm ist das genau die geprüfte Liste, `install.sh` nimmt den Inhalt des entpackten Archivs. Neue Dateien eines Release kommen auf beiden Wegen an und gehen mit `--remove` wieder.
* Von Hand installiert `install.sh` über `arpeo --install`, derselbe Code wie im Programm. Eine flache Installation (bis 0.1.2) stellt es um. Ihre Version wird nicht zur Vorversion, weil sie ihre Nummer nicht nennen kann. Läuft sie dabei, bleiben ihre Helfer in `bin/` liegen.
* `update.lock` hält, wer etwas ändert. Jede laufende Instanz sperrt ihre Version, gelöscht werden nur ungesperrte außer `current` und `previous`.
* Nach der Frage zum Speichern wird im Hintergrund entpackt und die Version abgelegt, ohne umzuschalten. Eine Sperre hält sie fest. Umgeschaltet wird erst, wenn das Schließen feststeht, dabei wird nichts mehr kopiert. Scheitert etwas, läuft Arpeo weiter und sagt warum.
* `install.sh --remove` nimmt `update.lock`, lehnt bei laufendem Arpeo ab und entfernt Links nur, wenn sie in den eigenen Ordner zeigen.
* Danach ersetzt sich die alte Instanz durch ihren Aufpasser (ohne Fenster und Audio). Er startet die neue und kehrt zur alten zurück, wenn diese nicht innerhalb von 120 Sekunden meldet, dass ihr Fenster steht. `arpeo --rollback` tut dasselbe von Hand. Startet die aktive Version gar nicht: `<prefix>/lib/arpeo/previous/bin/arpeo --rollback`.
* Pacman Installationen bekommen nur einen Hinweis, Entwickler und unbekannte Installationen werden nie angefasst.

### Gemerktes

Unter `$XDG_CACHE_HOME/arpeo/update` liegen das letzte Angebot (Manifest, Signatur, Adresse) und das geladene Archiv. Beim Start wird beides ohne Netz erneut geprüft, die Marke steht gleich wieder da. Jeder Ordner bis hinauf zum Cache muss dem Nutzer gehören und darf für Gruppe und andere nicht beschreibbar sein, sonst wird nichts davon benutzt. Alte Downloads und Entpackordner räumt Arpeo selbst weg, nur dort und nie durch Links.

### Release

1. Der Workflow `release.yml`, Schritt `entwurf`, baut Archiv und Manifest, bescheinigt ihre Herkunft (Attestation) und legt einen Entwurf an.
2. `packaging/sign-release.sh` auf dem eigenen Rechner prüft Bescheinigung, Commit, Prüfsumme und Liste, zeigt die Commits seit dem vorigen Release und die Unterschiede zu dessen Liste (fremde Texte ohne Steuerzeichen), signiert und lädt die Signatur hoch. Das Passwort sieht nur `minisign`.
3. Schritt `veroeffentlichen` prüft die Signatur mit den Schlüsseln von `main` (in einem Arch Container, Ubuntu hat kein `minisign` mit SLH-DSA) und gibt den Entwurf frei. Liegt dort keiner, geht es wie bisher ohne Signatur.

Schon beim Bauen spielt `packaging/probe.sh` Installieren, Umstellen, Update, Rollback und Entfernen mit dem echten Archiv durch, der Test `release_probe` den Weg aus dem Programm mit einem Schlüssel, der nur in diesem Lauf entsteht.

## Folgen

* Wer signiert, braucht `minisign` ab 2.0, `sign-release.sh` lehnt ältere mit Meldung ab.
* Neue Abhängigkeit `minisign-verify`, dazu `sha2` direkt. `curl`, `tar` und `zstd` müssen auf dem Rechner sein, fehlt eines, nennt die Meldung es.
* Ein neuer Ort außerhalb von `bin/`, `share/` und dem Lesestoff oben braucht `min_updater`, also eine Installation von Hand.
* Was das Archiv mitbringt, entscheidet allein die Unterschrift. Der Vergleich beim Signieren ist die Stelle, an der eine unerwartete Datei auffallen soll.
* Gehen beide privaten Schlüssel verloren, muss jeder einmal von Hand neu installieren. Wird einer gestohlen, hilft nur ein Release mit neuen Schlüsseln, bis dahin nehmen ältere Programme den alten an.
* Wer auf GitHub schreiben darf, kann ohne privaten Schlüssel kein Update unterschieben, wohl aber die Suche stören.
* Programme ohne Updater und Releases ohne Manifest bleiben außen vor: dorthin führt nur die Installation von Hand.
