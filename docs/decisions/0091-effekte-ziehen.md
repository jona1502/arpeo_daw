# 0091 Insert Effekte ziehen: verschieben, tauschen, kopieren

## Stand

Umgesetzt. Ersetzt "Ziehen mit Strg ordnet um" aus ADR 0017.

## Kontext

Ein Zug ohne Taste kopierte, Strg verschob, und der Insert Stack des Inspektors hatte ein eigenes
Ziehen, bei dem die Plätze dazwischen nachrückten.

## Entscheidung

Ein Zug verhält sich überall gleich (Spurliste, Seitenleiste, beide Mixer, Inspektor):

* Ohne Taste wird verschoben. Auf einem belegten Platz tauschen beide, die übrigen Plätze bleiben.
* Mit Umschalt beim Loslassen wird kopiert. Ein belegter Platz wird ersetzt.
* Die Vorschau am Zeiger nennt "Verschieben", "Tauschen" oder "Kopieren". Escape bricht ab.
* Werte, Bypass, Fenster, Spur Automation und Sidechain ziehen mit, die Clip Automation nur
  innerhalb der Spur (ADR 0089). Ein verschobenes Plugin behält seine Instanz, nur eine Kopie
  bekommt eine neue mit demselben Zustand.
* Mit dem ersetzten Effekt entfällt seine Automation, Undo bringt sie samt seinen Werten zurück.
* Jeder Zug ist ein Undo Schritt. Was nicht geht, nennt die Statuszeile.

Der Browser ist unverändert: ein belegter Zielplatz weicht auf den ersten freien aus.

## Folgen

Ein Sidechain, der nach dem Verschieben auf die eigene Spur oder im Kreis zeigt, bleibt am Effekt
gespeichert, wirkt aber nicht (wie bisher in `Project::active_cables`). MIDI Zuweisungen
eingebauter Effekte hängen weiter am Platz und ziehen nicht mit.
