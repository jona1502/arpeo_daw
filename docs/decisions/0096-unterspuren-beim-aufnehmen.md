# 0096 Unterspuren beim Aufnehmen

Status: Angenommen (ändert `model`). Ersetzt [0052-unterspuren.md](0052-unterspuren.md).

## Problem

Wer auf eine Spur aufnimmt, auf der schon etwas liegt, will den neuen Take daneben haben: auf einer eigenen Spur, die zur ursprünglichen gehört und wie sie klingt, ohne dass Plugins kopiert werden.

ADR 0052 schlug dafür Ordner Spuren vor, deren Unterspuren eigene Inserts und Sends behalten und bis zu zwei Ebenen tief sind. Dabei liefe die neue Aufnahme nicht durch die Effekte der Hauptspur.

## Entscheidung

Eine Unterspur ist eine echte Audio Spur mit `Track::parent`. Ihr Signal läuft durch Inserts, Fader, Pan und Sends der Hauptspur.

* Eigen: Pegel, Pan, Stumm, Solo, Eingang, Clips.
* Nicht erlaubt: Inserts, Sends, eigener Ausgang.
* Eine Ebene. Hauptspur und Unterspur sind Audio Spuren, MIDI, Bus und Master haben keine Unterspuren.
* Eine neue Unterspur heißt wie ihre Hauptspur mit einer Nummer ab 2. Wird die Hauptspur umbenannt, ziehen die so benannten Unterspuren im selben Schritt mit und behalten ihre Nummer, ist der Name vergeben, nehmen sie die erste freie. Selbst vergebene Namen bleiben.

### Modell

* `Track::parent: Option<TrackId>`, `None` fehlt in der Datei.
* `Project::check_parent(track, parent)` prüft vor einer Änderung und nennt den Grund (`ParentError`: `UnknownTrack`, `UnknownParent`, `NotAudio`, `Nested`, `HasOwnChain`).
* `Project::layers(parent)` und `Project::family_root(track)` beschreiben die Familie.
* `Project::check_output` lehnt jedes Ziel einer Unterspur mit `RouteError::SubTrack` ab.
* Die Verknüpfung zählt im Routing wie ein Ausgang: `Project::feeds` folgt ihr, ein Plugin Kabel dagegen wirkt nicht, `check` meldet einen Kreis.
* Unterspuren stehen in `Project::tracks` direkt hinter ihrer Hauptspur.

### Laden

`repair` löst eine Verknüpfung (`parent = None`, gemeldet als `Repair::Parent`), wenn die Hauptspur fehlt, die Spur selbst ist, keine Audio Spur ist oder selbst eine Unterspur ist, wenn die Unterspur keine Audio Spur ist oder eigene Inserts, Sends oder einen Ausgang hat, und wenn ein Send der Hauptspur (auch über Umwege) in die Unterspur zurückführt. Es geht nichts verloren, die Spur ist dann eine normale Spur. Steht eine Unterspur nicht bei ihrer Hauptspur, wird sie hinter sie sortiert, ebenfalls gemeldet.

### Projektdatei

Version 4 wird nur geschrieben, wenn es eine Unterspur gibt, sonst weiter Version 3, byteweise wie bisher. ADR 0056 hebt die Version eigentlich nur bei geänderter Bedeutung. Hier muss sie steigen, weil ein älteres Programm das Feld überläse, die Unterspur an den Master spielte und die Verknüpfung beim Speichern verlöre. Es lehnt Version 4 ab.

### Verhalten (folgt in eigenen Paketen)

* Engine: die Unterspur geht in den Eingang der Hauptspur, ihr Pan ist eine Balance ohne 3 dB Verlust. Solo auf einer Unterspur lässt den eigenen Inhalt der Hauptspur schweigen, deren Kette läuft. Mithören markiert auch die Hauptspur.
* Aufnahme: es zählen die scharfen Audio Spuren, ist keine scharf, die angeklickte. Liegt am Startpunkt (oder im Punch und Loop Bereich) schon ein Clip, nimmt die erste freie Lage der Familie auf, sonst eine neue Unterspur. Ein Undo Schritt. Abschaltbar mit der Einstellung `record_layers`, Standard an.
* Stumm und Solo der Hauptspur gelten für alle Lagen. Löschen der Hauptspur löscht die Lagen mit.
* Eine Familie friert nur als Ganzes an der Hauptspur ein (siehe [0043-spur-einfrieren.md](0043-spur-einfrieren.md)), eine Unterspur allein nicht.

Plan, Export und Rendern (`app`): Der Export macht aus einer Familie einen Stem auf den Namen der Hauptspur, auch trocken mit Pegel, Pan und Stumm der Unterspuren. "In neue Spur rendern" rechnet bei der Hauptspur die ganze Familie durch ihre Inserts in eine eigene Spur hinter den Unterspuren, eine Unterspur wird trocken gerendert und bleibt Unterspur. Eine schon eingefrorene Spur, die eine Unterspur bekommt, gilt nicht mehr als eingefroren und rechnet live. Neu eingefroren wird die ganze Familie.

In der Oberfläche ist das Anlegen schon beim Start der Aufnahme ein Schritt der Historie, der beim Landen um die Clips ergänzt und bei einem Abbruch wieder entfernt wird. Was während der Aufnahme geschieht, liegt so darüber und rechnet mit der Unterspur, und Undo während der Aufnahme verliert nichts: die fertige Datei legt das Zurückgenommene wieder an. Ein Schritt, der Plätze in der Spurliste zählt, kann durch die spätere Ergänzung oder den Abbruch verrutschen; Undo und Redo stellen deshalb jede Unterspur wieder hinter ihre Hauptspur. Verschieben nimmt eine Familie als Block mit, eine Unterspur bleibt darin, und "Zur eigenen Spur machen" (`SongPage::detach_layer`) stellt sie dahinter.

Ansicht: Eine Unterspur steht eingerückt und niedriger direkt unter ihrer Hauptspur, mit einer Linie in deren Farbe; statt der Plätze steht "über <Hauptspur>", Sends und Ausgang fehlen. Im Mixer ist sie ein schmaler Zug neben der Hauptspur, und wer sie wählt, sieht in der Plugin Reihe die Kette der Hauptspur. Der Pfeil der Hauptspur klappt ihre Unterspuren in Spurliste, Zeitleiste, Übersicht und beiden Mixern zugleich ein. Das ist Zustand der Ansicht wie das übrige Einklappen: nicht gespeichert, kein Undo. Die Liedlänge zählt verdeckte Clips mit. Nimmt eine verdeckte Unterspur auf, klappt die Familie auf.

Werkzeuge: Eingeklappt gehören die Unterspuren zur Hauptspur, sonst liefen beide unbemerkt auseinander. Zeitbereich (Löschen, Ausschneiden, Kopieren, Einfügen, Duplizieren, Teilen, Verschieben) und das Nachrücken im Modus Shuffle wirken dann auf sie mit, als ein Undo Schritt; dünne Striche in der Zeile der Hauptspur zeigen, dass darunter Clips liegen. Hat das Ziel beim Einfügen oder Verschieben nicht genug Unterspuren, wird abgelehnt. Ausgeklappt gilt die Auswahl wie bei jeder Spur. Abschnitte und Tempo erfassen Unterspuren immer. Klick und Rahmen wählen nur sichtbare Clips, und wer eine Familie einklappt, wählt die Clips ihrer Unterspuren ab. Strg+A erfasst alle Clips, auch die eingeklappter Unterspuren: was danach mit der Auswahl geschieht, gilt für sie mit, jeder bleibt auf seiner Lage, und ihre Striche tragen die Farbe der Auswahl.

## Folgen

* Effekte gelten für alle Lagen, kein Plugin läuft doppelt.
* Wer eine Lage anders bearbeiten will, macht daraus eine normale Spur.
* Jede Unterspur kostet einen Kanal wie jede Spur.
* Bearbeitungen, die Spuren löschen, verschieben, einfügen oder ihre Kette ändern, müssen Familien kennen. Bis dahin löst erst das Speichern und Laden, was sie zerreißen.
* Projekte ohne Unterspuren ändern sich nicht, auch die Hashes eingefrorener Spuren nicht.
* `protocol` bleibt unverändert.
