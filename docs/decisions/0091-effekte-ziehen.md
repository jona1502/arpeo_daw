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

Ein Rechtsklick auf einen Insert Platz öffnet überall dasselbe Menü an der Mausstelle: Öffnen,
Bypass, Kopieren, Einfügen, Ersetzen…, Entfernen. Das Menü gehört der Shell, die Ansichten melden
nur Platz und Stelle. Ein freier Platz öffnet es nur mit etwas Kopiertem. Kopieren und Einfügen
gehen den Weg der Kopie per Ziehen (Werte, Bypass, eigene Instanz mit demselben Zustand,
Instrumente nur auf MIDI Spuren), Automation kommt nicht mit. Die Zwischenablage gilt für die
Sitzung und hält den Stand beim Kopieren: ein Plugin bekommt dafür eine nie gestartete Instanz,
die auch ein Projektwechsel nicht vergisst. Dabei entfallen ihre Kabel auf Spuren.

Der Browser ist unverändert: ein belegter Zielplatz weicht auf den ersten freien aus.

## Folgen

Ein Sidechain, der nach dem Verschieben auf die eigene Spur oder im Kreis zeigt, bleibt am Effekt
gespeichert, wirkt aber nicht (wie bisher in `Project::active_cables`). MIDI Zuweisungen
eingebauter Effekte hängen weiter am Platz und ziehen nicht mit.
