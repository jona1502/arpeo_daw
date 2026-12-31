# 0094 Spurhöhe je Spur frei ziehen

Status: angenommen. Berührt weder `model` noch `protocol`, keine neuen Abhängigkeiten.

Es gab nur drei feste Höhen: groß (128), mit A-J (243) und eingeklappt (28). Gewünscht ist, jede Spur beliebig klein ziehen zu können.

## Entscheidung

* **Greifzone.** An der Unterkante jeder Spurzeile und der Master Zeile, in Spurliste und Zeitleiste, 5 px. Ziehen ändert nur diese Spur, stufenlos von 24 bis 600 px, und rastet innerhalb von 5 px bei 54, 128 und 243 ein. Eingeklappt (28) zählt nicht dazu, sonst wäre 24 nicht zu erreichen.
* **Umschalt** beim Ziehen gilt für alle Spuren und den Master. Eine Mehrfachauswahl von Spuren gibt es nicht, deshalb hat Strg keine Wirkung.
* **Zurücksetzen.** Doppelklick auf die Greifzone (mit Umschalt für alle) oder "Höhe zurücksetzen" im Spurmenü.
* **Eine Quelle.** Die Höhen stehen in `Collapsed`, daraus baut `row_layout` wie bisher die Zeilen für Liste, Zeitleiste, Ziehen und Treffer. Beim Ziehen bleibt die Zeile an ihrer Stelle, die Zeitleiste darf dafür kurz über das Ende hinaus gescrollt bleiben.
* **Inhalt in Stufen.** Unter 114 px fällt der Regler weg, unter 96 der Automationsmodus, unter 72 "Ansicht", unter 48 bleibt eine Reihe mit Name, Aufnahme, S und M. I/O verliert von unten Pan (unter 98), Vol (unter 80), dann alles (unter 48). Die Plätze richten sich nach der Höhe: mehr Höhe zeigt weitere Plätze ohne A-J, weniger zuerst die belegten und "+N" für die verdeckten belegten.

## Regeln zum Zusammenspiel

* Einklappen zeigt 28 px, die gezogene Höhe bleibt und kommt beim Ausklappen wieder. Ziehen an einer eingeklappten Zeile klappt sie auf.
* A-E und A-J ändern nur Zeilen ohne eigene Höhe. Wer auf die gerade übliche Höhe zieht, hat keine eigene mehr.
* Die Beat Seite zeigt weiter niedrige Zeilen ohne Greifzone. Die Seitenleiste nutzt dieselben Höhen.

## Merken

Die Höhen sind Ansicht: kein Undo Schritt, das Projekt gilt nicht als geändert. Sie stehen in `ui.conf` je Projektpfad (`row_heights=<Höhen>|<Pfad>`, die letzten 50). "Speichern unter" nimmt sie mit. Ein noch nicht gespeichertes Projekt merkt sie erst beim ersten Speichern.

## Folgen

* Eine verschobene oder kopierte Projektdatei beginnt mit den üblichen Höhen.
* Ganz niedrige Zeilen zeigen keinen Eingangspegel und kein "I".
