# 0083 Fehlende Dateien neu verbinden

Status: angenommen. Berührt weder `model` noch `protocol`.

Fehlten beim Öffnen Audio Dateien, gab es nur eine Warnung. Die Clips blieben stumm, und es gab keinen Weg, die Dateien wieder zu verbinden.

## Entscheidung

* **Fenster statt Warnung.** "Fehlende Dateien" erscheint beim Öffnen und lässt sich über "Datei" wieder öffnen, solange das Projekt eine davon nutzt. Gemerkt werden die Pfade, die beim Öffnen fehlten.
* **Neue Kennung statt neuer Pfad.** Die gefundene Datei bekommt eine neue `AssetId`, Clips, Takes und Sampler zeigen auf sie (`RelinkEdit`). Damit ist das Übernehmen ein gewöhnlicher Edit am Projekt: ein Undo Schritt, und die app lädt Wellenform und Wiedergabe wie bei jeder neuen Datei. Die Datei Tabelle selbst muss nie rückgängig gemacht werden.
* **Suche hinter einem Port.** `FileSearch` in `ui`, `FsFileSearch` in `app`. Gesucht wird nach genau demselben Namen, höchstens 12 Ordner tief und 200 000 Einträge, abbrechbar. Besuchte Ordner werden an ihrem echten Ort erkannt, Schleifen aus Symlinks enden so.
* **Die übrigen folgen.** Nach einer von Hand gewählten Datei werden die anderen an derselben Stelle relativ zum neuen Ort und im selben Ordner gesucht.
* **Passt sie?** Die Projektdatei kennt von einer Quelle weder Länge noch Rate. Geprüft wird, dass die Datei so lang ist, wie Clips und Takes es brauchen, und bei schon einmal gelesenen Dateien die Länge. Eine abweichende gilt erst nach "Trotzdem". Mehrere Treffer wählt der Nutzer.

## Folgen

* Die Abtastrate wird nicht geprüft, eine gleich lange andere Datei fällt nicht auf.
* Eine Datei, die erst nach dem Öffnen verschwindet, steht nicht in der Liste.
* Sollen Länge und Rate genau geprüft werden, muss `AssetEntry` sie speichern. Das ändert `model` und braucht beide.
