# 0086 Große Spurzeile als Standardansicht der Song Seite

Status: angenommen. Berührt weder `model` noch `protocol`, keine neuen Abhängigkeiten.

Die Spurliste zeigte je Spur eine 54 px hohe Zeile mit Inserts und Sends nebeneinander. Namen wurden gekürzt, Eingang, Ausgang, Panorama, Pegel und Automationsmodus waren nur im Mixer oder gar nicht zu sehen.

## Entscheidung

* **Große Zeile ist der Standard.** 128 px hoch: Farbstreifen, Name mit Spurmenü, Aufnahme, I (MIDI: Instrument), S, M, "Ansicht", Automationsmodus, Lautstärke Regler und ein senkrechter Stereo Pegel. Daneben INSERTS und SENDS mit je fünf Plätzen untereinander und die Spalte I/O mit Eingang, Ausgang, Vol und Pan. Send Spuren haben keine Sends. Die Master Zeile sieht genauso aus, in I/O nur Ausgang und Vol.
* **Ausgänge.** Eine Spur gibt nur auf "Main" oder eine Send Spur (Bus) aus, Hardware Ausgänge je Spur gibt es nicht. Beim Master steht das Audiogerät aus den Audio Einstellungen.
* **Kleine Zeile ist die bisherige.** Sie erscheint beim Einklappen (je Spur oder alle) und auf der Beat Seite. In der Seitenleisten Ansicht gibt es die Spalte I/O nicht.
* **Wenig Platz.** Die Zeitleiste behält die halbe Fensterbreite. Die Spalten geben in dieser Folge nach: I/O, SENDS, INSERTS, erst schmaler, dann zu. Die schmale Spalte TRACK kommt zuletzt. So bleiben die fünf Plätze der Inserts bei 1280 px mit offenem Browser sichtbar. Die kompakte Spalte mit Anzahl entfällt. Ein Klick auf den Schalter zeigt eine zugefallene Spalte trotzdem, die gemerkten Breiten und die Wahl bleiben.
* **"Ansicht" nutzt die Automation Zeilen.** Die Zeitleiste bekommt für diese Spur eine Zeile ohne Clips mit genau dieser Lane und zeichnet und bearbeitet sie wie darunter liegende Automation Zeilen. Gibt es die Lane noch nicht, ist sie nur gedacht (Kennung ab `0x8000_0000`). Erst der erste Punkt legt sie an, ein Undo Schritt. Send Spuren haben keine Clips und zeigen ohne andere Wahl ihre Lautstärke.
* **Automationsmodus je Lane.** `model` kennt den Modus nur an der Lane. Das Feld zeigt den Modus der Kurve in der Zeile, sonst den der Lautstärke, und schaltet ihn mit jedem Klick weiter. Ohne Lane legt der erste Klick sie an.
* **Ein Zug ist ein Schritt.** Vol und Pan wirken während des Zugs auf Projekt und Klang, gemeldet wird beim Loslassen ein Edit. Doppelklick tippt den Wert.
* **Pegel als eigene Ansichten.** Jeder Balken ist eine gpui Entity und wird nur benachrichtigt, wenn sich ein Pixel ändert. Große Zeilen außerhalb des Sichtbaren werden nicht gebaut.

## Latenz unter Vol und Pan

Unter Pan (beim Master unter Vol) steht klein und gedämpft die Latenz aller Effekte der Spur, zum Beispiel "Lat 22,7 ms", ebenso im Inspektor des Vollbild Mixers. Der Wert ist nicht gerechnet, sondern gemessen an der Engine: sie schreibt die Latenz je Insert Platz, sobald sie den Ausgleich neu rechnet (ADR 0055, atomare Werte, keine Sperre). Er zählt also wie der Ausgleich auch Plätze im Bypass, folgt "Live" von Tune und gilt auch bei schlafender Kette. Ohne Effekt bleibt die Zeile leer. Ab 10 ms steht die Zahl auf einer scharfen oder mitgehörten Spur in der Warnfarbe. Der Hinweis nennt jeden Effekt, die Summe und, um wie viel der Ausgang des Projekts insgesamt später kommt (samt Begrenzer). In einer Spalte unter 84 px oder einer Zeile unter 124 px fällt die Zeile als Erstes weg.

## Folgen

* Bei gleicher Fensterhöhe passen halb so viele Spuren auf den Schirm.
* Der kleine Pegel eines Sends ist gerechnet (Spurpegel und Sendepegel), die Engine misst Sends nicht einzeln.
* Ein Automationsmodus je Spur, auch ohne Lane, bräuchte ein Feld an `Track` in `model`.
* Eingeklappt und "Ansicht" gelten für die Sitzung und stehen nicht im Projekt.
* Die Kurve des Masters steht nicht in seiner Zeile, sie liegt im Kopf der Zeitleiste. "Automation" öffnet dort wie bisher die Automation Zeilen des Masters.
* Der Eingang in I/O öffnet bei Audio Spuren dieselbe Liste wie der Rechtsklick auf "I" (ADR 0082).
