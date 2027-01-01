# 0103 Zwei Ansichten der Spurliste: Spalten und Kanalzüge

Die Spurliste hatte zwei Arten, Spalten und Seitenleiste. Die Seitenleiste ging erst nach einem Klick auf eine Spur auf, zeigte nur zehn Inserts und zehn Sends und hatte eine eigene Bedienung. Der Nutzer will zwei Ansichten, zwischen denen man direkt wechselt. Status: Wunsch des Nutzers, umgesetzt.

## Entscheidung

* **Umschalten** mit zwei Symbolen neben dem Titel "Spuren". Das Menü hinter dem Regler Symbol schaltet nur noch Inserts und Sends und steht nur in der Spalten Ansicht. Gespeichert wird wie bisher `TrackViewMode`.
* **Ansicht Seitenleiste:** links zwei Kanalzüge, die gewählte Spur (ohne Auswahl die erste) und immer der Master. Sie schließen nicht durch einen zweiten Klick.
* **Eine Bedienung.** Die Kanalzüge sind eine zweite `FullMixerView` im Inspektor Modus (`mixer/full/view/inspector.rs`). Fader, Pan, Knöpfe, Plätze, Menüs, Ziehen von Effekten und Ereignisse sind die des Vollbild Mixers, die Shell behandelt beide gleich. Neu ist nur das Feld für den Automationsmodus, das denselben Schritt auslöst wie in der Spurzeile.
* **Master** zeigt nur, was er hat: Inserts, Automationsmodus, Pegelwert, Fader, Mono und Dim. Kein Pan, keine Sends.
* **Schmale Zeilen** von 60 Pixel mit Farbe, Name, M, S, R, I und Lautstärke. Gezogene Höhen (ADR 0094) bleiben gespeichert und gelten in der Spalten Ansicht weiter, in der schmalen Ansicht lassen sich Höhen nicht ziehen. Die Master Zeile hat dort die niedrige Form.
* **Höhe.** Inserts und Sends scrollen, Automationsmodus, Pan, Pegelwert, Fader und Knöpfe bleiben stehen, die Fader Bahn wird bei wenig Platz kürzer.

## Folgen

Die frühere Seitenleiste mit ihren Zeilen für zehn Plätze entfällt. Die Kanalzüge bekommen Pegel nur, solange sie zu sehen sind.
