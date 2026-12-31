# 0084 Zeitbereich über mehrere Spuren

Status: angenommen

## Kontext

Die Rahmenauswahl wählt nur ganze Clips. Wer eine Stelle über mehrere Spuren herausnehmen, wiederholen oder verschieben will, muss vorher jeden Clip teilen.

## Entscheidung

* **Eigenes Werkzeug** "Zeitbereich" (Taste R) neben der Rahmenauswahl. Eine Zusatztaste am Rahmenwerkzeug wurde verworfen: Umschalt und Strg ergänzen dort schon die Auswahl, und ob Clips oder Zeit gewählt werden, soll man an der Leiste sehen.
* **Bedienung.** Ziehen wählt `start..end` auf benachbarten Spuren, Snap und Edit Modus gelten wie bei Clips (Alt frei). Umschalt und Klick erweitert, die Ränder links und rechts lassen sich nachziehen, Ziehen innen verschiebt (Strg beim Loslassen kopiert), ein Klick ohne Zug oder Escape hebt auf. Ein Bereich und eine Clip Auswahl stehen nie nebeneinander, ein Werkzeugwechsel verwirft den Bereich.
* **Aktionen** (Tasten wie bei Clips, dazu das Menü auf Rechtsklick): Löschen, Ausschneiden, Kopieren, Einfügen, Duplizieren direkt dahinter, an beiden Rändern teilen (S), als Loop (Umschalt+L). Jede Änderung ist ein `GroupClipEdit`, also ein Undo Schritt.
* **Teilen an den Rändern** geht immer über `split_edit` (`Clip::split_at`): Noten an der Grenze werden gekürzt, Blenden begrenzt, neue Clip Felder wandern mit. Kopieren und Duplizieren schneiden die Originale nicht.
* **Einfügen** setzt den Beginn des Bereichs auf den gerasteten Abspielkopf und die oberste Spur auf die gewählte Spur (ohne Wahl auf die Ursprungsspuren). Lücken und Spurabstand bleiben. Passt ein Teil nicht auf seine Spur (Audio, MIDI, Ende der Liste), wird nichts eingefügt und die Statuszeile sagt es. Das Verschieben lehnt genauso ab.
* **Kein Überschreiben.** Verschobene, kopierte und eingefügte Teile liegen oben auf dem, was am Ziel steht, wie beim Ziehen und Einfügen von Clips.
* **Shuffle** wirkt nur beim Löschen und Ausschneiden: auf den Spuren des Bereichs rückt alles dahinter um die Länge des Bereichs nach vorn, die Spuren bleiben zueinander im Takt.
* **Automation** der Spuren bleibt bei jeder Aktion unberührt. Sie gehört zur Spur, nicht zum Material; ein Mitnehmen wäre eine eigene Entscheidung.
* **Comps.** Clips eines Comps lassen sich nicht teilen, löschen oder verschieben (ADR 0038), die Aktion wird ganz abgelehnt. Kopien sind normale Clips. Take Gruppen selbst bleiben unberührt.
* **Zeilen ohne Clips** (Automation, Takes, "+ Spur", Bus Spuren) gehören zu keinem Bereich und zählen nicht als Spurabstand, auch beim Einfügen einzelner Clips.
* Der Bereich ist Zustand der Ansicht, wie die Auswahl: nicht gespeichert, ohne eigenen Undo Schritt.

## Folgen

* Logik ohne gpui in `ui::timeline::timerange`, Ansicht in `ui::timeline::view::timerange`. `model`, `protocol` und `engine` bleiben unberührt.
* `ClipEditKind::Range` trägt das Label eines Schritts am Zeitbereich.
