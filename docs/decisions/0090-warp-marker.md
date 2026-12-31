# 0090 Warp Marker: Klang und Bedienung

ADR [0080](0080-clip-felder.md) legt `markers` und die Zuordnung `source_at` an, ADR [0088](0088-rueckwaerts-und-tonhoehe.md) die vorgerechneten Fassungen.

## Entscheidung

* **Eine Fassung je Zuordnung.** `ui::song::warp_curve` macht aus Markern und Tempo Karte eine stückweise gerade Zuordnung "Sekunden der Fassung zu Sekunden des Materials" über die ganze Datei. `app::clip_variant` rechnet danach. Geraden Stücken folgende Punkte fallen weg, deshalb rechnen Trimmen, Verschieben bei gleichem Tempo und neue Marker ohne Zug nichts neu. `offset` zählt in der Fassung in Ticks des Tempos am Clip Anfang, der Plan Bauer bleibt.
* **Dehnen** (`dsp::warpstretch`): jeder Abschnitt für sich mit den Verfahren aus ADR 0025 und 0033. Die Tonhöhe entsteht durch Umrechnen davor, gedehnt wird einmal. An jeder Naht steht das Material selbst (40 ms davor, 30 ms danach), so liegt eine Markerstelle samplegenau. Ungedehnte Abschnitte werden kopiert. Das Verfahren folgt `warp.quality`, ohne Tempo Bezug der Phase Vocoder.
* **Bis die Fassung da ist** spielt der Clip die vorige, sonst ungedehnt ab der richtigen Stelle. Überholte Aufträge werden nicht gerechnet.
* **Bedienung.** "Warp Marker…" im Clip Menü zeigt die Marker. Doppelklick in den oberen 14 Pixeln setzt einen (auf einen nahen Transienten), darunter beginnt die Clip Automation. Ein Abschnitt bleibt beim Ziehen zwischen Faktor 0,25 und 4. Gemeldet und gerechnet wird beim Loslassen.
* **Tempo Wechsel.** Gewarpte Clips bleiben ganz auf ihren Ticks: Länge, Blenden, Schleife und Clip Automation. Das weicht von ADR 0080 ab, das Schleife und Automation jedes Audio Clips in Sekunden hält. Mit stehenden Markern spielte eine gewarpte Schleife sonst anderes Material.
* **Inhalt verschieben** rückt bei gewarpten Clips die Marker, bis höchstens der Dateianfang am Clip Anfang liegt. "Auf Takt ausrichten" lässt gewarpte Clips aus.

## Folgen

* Anschläge zwischen zwei Markern liegen beim Verfahren "Beats" nur auf etwa 20 ms genau.
* Eine Schleife über einen Tempo Wechsel spielt jeden Durchgang im Tempo des ersten.
* Nach einem Teilen hinter dem ersten Abschnitt entsteht für den rechten Teil eine eigene Fassung.
* Tempo, Akkord und Melodie Erkennung sehen die Datei ohne Marker.
