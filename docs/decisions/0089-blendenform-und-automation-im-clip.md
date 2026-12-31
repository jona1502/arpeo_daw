# 0089 Blendenform je Seite und Automation im Clip

Status: angenommen mit dem Merge. Berührt weder `model` noch `protocol` und setzt die Felder aus [ADR 0080](0080-clip-felder.md) um.

## Entscheidung

### Blendenform

* Jede Blende hat ihre Form (Linear, Gleiche Leistung, Exponentiell, S Kurve). Referenz ist `FadeCurve::gain`. Die exponentielle Form liest die Engine aus einer beim Übersetzen gerechneten Tabelle mit 512 Abschnitten (Fehler unter 3e-5).
* Rechtsklick auf die Fläche einer Blende oder ihren Griff, oder das Clip Menü, öffnet die Wahl. Sie gilt für alle gewählten Clips, die auf dieser Seite eine Blende haben, als ein Undo Schritt.

### Automation im Clip: Bedienung

* Clip Menü "Automation im Clip": Lautstärke, Pan und die Parameter der Inserts der Spur. Die gewählte Kurve liegt offen im Clip. Welche offen ist, ist Ansicht und steht nicht im Projekt, die übrigen sind dünn gezeichnet.
* Die Handgriffe sind die der Spur Lanes. Jede Geste ist ein Undo Schritt. Am oberen Streifen des Clips greift man weiter den Clip selbst.

### Automation im Clip: Klang

* Der Plan legt die Clip Lanes über die Spur Lanes (`app::clip_lanes`). Innerhalb des Clips gilt die Clip Automation, außerhalb die Spur Lane. Bei Überlappung gewinnt der später beginnende Clip, stumme Clips und Lanes im Modus Aus zählen nicht.
* Ohne Spur Lane wirkt die Lane nur in ihren Bereichen (`Plan::lane_windows`), sonst gilt der Regler. Fader, Pan und Sends folgen ihm live. Einem Insert schickt die Engine außerhalb den Reglerwert zurück: die Brücke trägt ihren Stand in den Plan ein, jeder spätere `SetInsertParam` ersetzt ihn.
* Eine gebogene Kurve, die an einer Clip Grenze abreißt, wird im Plan zu 32 Geraden.
* Einfrieren backt nur die Insert Automation in die Datei. Pegel und Pan wirken weiter live, ein Audio Clip bleibt dafür in der gespielten Fassung als leerer MIDI Clip mit seiner Lane stehen.

### Verbinden, Rendern, Inserts

* "Clips verbinden" führt die Punkte zusammen, wenn die Clips lückenlos liegen, dieselben Ziele haben, gleich stumm sind und keine gebogene Kurve an einer Naht abreißt, und nur ohne Rendern (MIDI oder verlustfrei verbundene Audio Teile). Sonst lehnt es ab.
* "In neue Spur rendern" gibt Pegel und Pan an den neuen Clip weiter, nach denselben Regeln, sonst lehnt es ab.
* Umsortierte Inserts ziehen die Ziele der Clip Automation mit. Ein durch eine Kette ersetzter Effekt verliert sie, ebenso einer, der auf eine andere Spur wandert: die Clips bleiben auf ihrer Spur. Undo bringt sie zurück. Entfernen oder Tauschen eines einzelnen Effekts lässt sie wie die Spur Lanes stehen.

## Folgen

* Bei einem Plugin des Systems kennt das Programm den Reglerwert nicht. Ohne Spur Lane behält es nach dem Clip den letzten Wert der Lane.
* Wandert ein Clip auf eine andere Spur, meint seine Insert Automation den Platz dort, auch wenn ein anderer Effekt darin steckt.
* In schmalen Spurzeilen ist die Kurve flach, die große Zeile gibt ihr mehr Höhe.
