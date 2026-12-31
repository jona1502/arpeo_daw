# 0092 Alle zehn Insert und Send Plätze in der Spurliste

Die Spurliste zeigte A bis E oder F bis J. Wer beide Hälften braucht, musste umschalten. Berührt weder `model` noch `protocol`, keine neuen Abhängigkeiten.

## Entscheidung

* Der Umschalter in INSERTS und SENDS hat eine dritte Wahl "A-J", je Spalte getrennt.
* Mit "A-J" stehen zehn Plätze untereinander. Alle großen Zeilen samt Master werden dann 243 statt 128 px hoch, auch wenn nur eine der beiden Spalten "A-J" zeigt. Die Höhe kommt wie bisher aus `Collapsed`, so bleiben Spurliste und Zeitleiste bündig. Name, Knöpfe, Regler, I/O und fünf Plätze bleiben oben, der Pegel nutzt die ganze Höhe.
* A-E oder A-J ist eine Einstellung (`TrackView`, in `ui.conf` `track_inserts_all` und `track_sends_all`), im Einstellungsfenster und am Umschalter derselbe Wert. F-J gilt nur für die Sitzung. Standard bleibt A-E.
* Die niedrige Zeile zeigt fünf Plätze nebeneinander und bleibt bei "A-J" auf A bis E. Ohne die Spalte (abgeschaltet oder Seitenleiste) bleibt die Zeile normal hoch.
* Eine Spalte, die nur aus Platzmangel zu ist, zählt für die Höhe mit. Sonst spränge die Höhe beim Ändern der Fensterbreite.

## Folgen

* Mit "A-J" passen etwa halb so viele Spuren auf den Schirm.
* Der dritte Eintrag braucht Platz im Kopf: schmale Spalten titeln "INS" und "SND", unter 110 px entfällt der Titel.
* Der Mixer behält seinen Umschalter A-E und F-J.
