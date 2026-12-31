# 0097 Großer Mixer: Plugin Reihe unten, Master fest rechts

Der große Mixer zeigte Effekte nur als Namen in den Kanalzügen und als Reiter im Inspektor, immer einen auf einmal. Berührt weder `model` noch `protocol`, keine neuen Abhängigkeiten.

## Entscheidung

* **Plugin Reihe unten.** Unter den Kanalzügen liegen die Effekte des gewählten Kanals (Spur, Send Spur oder Master), je Effekt eine Karte, von links nach rechts in Reihenfolge der Plätze. Der Master ist gewählt, bis wieder eine Spur angeklickt wird; die Spur der Spurliste ändert sich dadurch nicht.
* **Karte.** Platz, Name, Bypass, die vorhandene Kurve oder Anzeige des Effekts in klein und höchstens drei der Regler aus `main_params`, beim EQ die Gains unten, in der Mitte und oben. Plugins zeigen Name, Hersteller und "Öffnen".
* **Dieselben Regeln wie im Fenster.** Die Regler schreiben in die Effektwerte der Sitzung: ein Zug ist ein Undo Schritt, Doppelklick gibt die Vorgabe, Rechtsklick weist MIDI zu. Ziehen am Kartenkopf folgt [ADR 0091](0091-effekte-ziehen.md), Rechtsklick tut dasselbe wie auf dem Insert Platz.
* **Aufbau.** Freie Plätze zwischen Effekten sind schmale Lücken, am Ende setzt "+" in den nächsten freien ein. Die Reihe scrollt waagerecht und zeichnet nur sichtbare Karten. Die Oberkante ist ziehbar, Höhe und zugeklappt stehen in `ui.conf` (`mixer_chain`, `mixer_chain_height`).
* **Master fest rechts.** Die Master Spalte steht über die ganze Höhe neben Kanalzügen und Reihe.
* **Inspektor entfällt.** Was er zeigte, steht in Kanalzug, Master Spalte und Plugin Reihe.

## Folgen

* Die Kanalzüge bekommen weniger Höhe. Bei kleinen Fenstern scrollen sie senkrecht oder man klappt die Reihe zu.
* Master Spalte und Wegfall des Inspektors sind ein eigener Arbeitsschritt neben der Plugin Reihe.
