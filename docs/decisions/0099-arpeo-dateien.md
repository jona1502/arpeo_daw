# 0099 Projektdateien heißen .arpeo und öffnen per Doppelklick

Die Projektdatei trug die Endung des Code Namens (`*.rustdaw`, ADR 0051 und 0056). Der Dateimanager kannte sie nicht: kein Symbol, kein Doppelklick, `arpeo <Pfad>` tat nichts. Status: mit dem Nutzer abgestimmt.

## Entscheidung

### Endung

* Neue Projekte, "Speichern unter", ihre Sicherungen und die Autosaves nie gespeicherter Projekte nutzen `.arpeo`. Das Format bleibt unverändert (ADR 0056).
* `.rustdaw` wird weiter gelesen und beim Speichern in dieselbe Datei geschrieben. Nichts wird umbenannt oder gelöscht.
* `x.rustdaw` und `x.arpeo` im selben Ordner sind zwei Projekte:
  * Sicherungen tragen die Endung ihrer Projektdatei, jedes Projekt räumt nur die eigenen auf.
  * Die MIDI Zuweisungen (ADR 0071) des alten bleiben in `x.controller.json`, das neue schreibt `x.arpeo.controller.json`.
* Endung und Erkennung stehen an einer Stelle (`project_file::extension_of`), ohne Rücksicht auf Groß und Kleinschreibung. Wer Projektdateien sucht oder danach etwas löscht, fragt dort.

### Kommandozeile und laufende Instanz

* `arpeo <Pfad>` und `arpeo file://…` öffnen das Projekt. Fehlt die Datei oder ist sie kaputt, erscheint das Fenster mit einer Meldung.
* Läuft Arpeo schon, gibt der neue Aufruf den Pfad weiter und endet. Die laufende Instanz fragt wie beim Öffnen nach ungespeicherten Änderungen und öffnet während einer Aufnahme nichts.
* Weitergabe über einen Unix Socket `$XDG_RUNTIME_DIR/arpeo/open.sock` (Ordner 0700). Er kennt nur den Befehl "öffne Pfad" mit höchstens 4096 Byte. Die Sperre auf `open.lock` sagt, wer hört, so wird ein liegen gebliebener Socket erkannt. Ohne `XDG_RUNTIME_DIR`, mit `--mock`, unter Windows und macOS gibt es keine Weitergabe.
* Ein Aufruf ohne Pfad startet wie bisher eine eigene Instanz.

### Dateityp

MIME Typ `application/x-arpeo` für `*.arpeo` und `*.rustdaw` (`packaging/arpeo-mime.xml`), Symbol `application-x-arpeo` aus dem Programm Symbol, `Exec=arpeo %f` im Startmenü Eintrag.

## Folgen

* Eine ältere Version von Arpeo findet `.arpeo` Dateien nicht von selbst und räumt den Stretch Cache ohne sie auf: nach einem Wechsel zurück nicht mehr mit demselben Projekt Ordner arbeiten.
* Liegt `x.rustdaw` neben `x.arpeo`, teilen beide die Audiodateien des Ordners.
