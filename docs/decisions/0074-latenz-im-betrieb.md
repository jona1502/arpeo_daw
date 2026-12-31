# 0074 Latenz im Betrieb umschalten

Status: angenommen. Berührt weder `model` noch `protocol`. Ändert den Vertrag der Studio Effekte ([0066](0066-studio-effekte.md)) in `dsp` und den Latenzausgleich ([0055](0055-latenzausgleich.md)) in `engine`.

`Tune` klingt mit 20 ms Vorlauf genau, zum Einsingen und für Auftritte ist das zu spät. Ein Regler "Live" soll auf 0 ms umschalten, auch während der Wiedergabe. Bisher stand die Latenz eines Effekts nach dem Bau fest.

## Entscheidung

* **Vertrag.** `latency_samples` darf den Reglern folgen, die in der Tabelle mit `with_latency()` markiert sind. `max_latency_samples` nennt den Höchstwert, danach bemisst die Engine den Trockenweg für den Bypass. Die gemeinsamen Prüfungen lassen nur markierte Regler die Latenz ändern.
* **Umgeschaltet wird nur, was nicht zu hören ist.** Der Platz merkt sich den neuen Wert und geht vier Schritte:
  1. In 10 ms vom Effekt auf das Trockensignal an der alten Stelle.
  2. Der Effekt bekommt den Wert, der Ausgleich rechnet im selben Stück neu.
  3. Wird die Latenz größer, bleibt das Trockensignal an der alten Stelle, bis der neue Weg gefüllt ist.
  4. In 10 ms zum Effekt an der neuen Stelle. Im selben Takt blenden die Leitungen der anderen Spuren, der Sends, Busse und des Klicks.
* **Weich ohne Knick.** Diese Blenden und die des Ausgleichs beginnen und enden mit Steigung 0. Eine gerade Rampe knickt an beiden Enden, der Prüfer im Test hört das.
* **Schnelles Hin und Her** fasst der Platz zusammen: Es gilt der letzte Wert, eine begonnene Blende läuft zu Ende. Während ein Plan Wechsel überblendet, wartet das Umschalten.
* **Zusammen mit Einsetzen und Entfernen** ([0073](0073-effektketten.md)): Ein Effekt, der noch einblendet, schaltet erst danach um. Wird er mitten im Umschalten ersetzt, nimmt er seine laufenden Blenden mit in das Ausblenden.
* **Während einer Aufnahme gesperrt**, vom Eingang wie vom Master. Die Aufnahme rechnet mit der Latenz ihres Beginns, danach läge sie um die Differenz versetzt. Die Brücke hält den Wert zurück, egal ob er vom Regler, aus einem Preset oder vom Rückgängig kommt, schickt ihn nach dem Ende und sagt es in der Statuszeile.
* **Vor dem ersten Block** gilt der neue Wert sofort. Laden, Einfrieren und Export brauchen deshalb nichts Eigenes.
* **Keine Automation.** Ein Export schneidet die Latenz des Anfangs ab. Schaltet eine Lane mitten im Lied um, verrutscht der Rest der Datei. Die Lane gibt es im Menü nicht, die Engine übergeht sie auch in einem Plan.
* **Mithören wartet nicht.** Wird eine Spur überwacht, gehen ihr Ausgang und ihre Sends ohne Ausgleich weiter, mit oder ohne "Live" (bis 31.12.2026 nur mit). Ein langsames Plugin auf einer anderen Spur verzögert die eigene Stimme nie, die Effekte der eigenen Spur zählen mit ihrer Latenz.

## Folgen

* `Tune` meldet mit "Live" 0 Samples. Richtig begonnene Töne und Stimmloses laufen ohne Verzögerung durch. Solange korrigiert wird, liegt die Stimme im Mittel etwa eine Periode zurück, weil es den nächsten Puls noch nicht gibt: 7,8 bis 9,8 ms bei 110 Hz, 5 ms bei 196 Hz, 2,5 ms bei 392 Hz. Der Ausgleich rechnet das nicht ein.
* Was hinter der Spur liegt, verzögert weiter: Effekte auf dem Master, der feste Begrenzer (2 ms) und eine Gruppe, die auf andere Spuren wartet. Andere Effekte in der Spur selbst zählen ebenfalls.
* Clips derselben Spur bleiben an ihrem Platz, sie warten beim Mithören vor der Kette statt dahinter. Ihre Sends kommen dafür bis zu diesem Ausgleich später in den Bus.
* Beim Umschalten verschiebt sich der hörbare Ton des ganzen Songs um die 20 ms, wenn `Tune` auf dem längsten Weg liegt, überblendet in 10 ms. Die Spuren bleiben zueinander und zur Position richtig. In der Blende klingen beide Stellen zugleich, je nach Ton kurz leiser oder hohler, aber ohne Knacks.
* Die Stimme ist beim Einschalten von "Live" rund 20 ms lang unkorrigiert, beim Ausschalten rund 40 ms.
* Auch beim Einsetzen und Entfernen eines Effekts mit Latenz klingen 10 ms lang zwei Zeitpunkte zugleich. Bei den Effekten mit höchstens 4 ms ist das ein kurzer Kammfilter, kein Knacks.
* Einsetzen und Entfernen von Effekten mit Latenz sind während einer Aufnahme weiter erlaubt und verschieben wie bisher (ADR 0055).
* Offen: Mithören ganz am Master vorbei. Dafür braucht der Weg einen eigenen Begrenzer.

## Nachtrag: Mithören wartet nie (31.12.2026)

**Ausgleich.** Der Eingang kommt erst hinter dem Ausgleich des eigenen Inhalts in den Bus. Was die Spur bisher hinter der Kette wartete, warten ihre Clips davor: so liegen sie auf jedem Frame wie ohne Mithören, also auch die Aufnahme ([0027](0027-recording.md)). Beim Einschalten schaltet der Ausgang erst um, wenn das verschobene Signal durch die Kette ist. Beim Ausschalten bleibt die Spur so, bis sie still ist (kein Clip, Leitung leer, Fahne aus), denn zurück geht es während eines Tons nicht ohne ein doppeltes oder fehlendes Stück. Der Eingang klingt jetzt auch im Vorzähler. Eine Gruppe wartet weiter auf ihre anderen Quellen, ein Bus am Ende eines Sends ebenso: trocken ist die Stimme sofort da, ihr Hall um den Ausgleich später.

**Ring.** Die Engine hält nach jedem Stück nur den Vorrat, den die Blöcke verlangen (64 bis 128 Frames, nach Aussetzern mehr), und blendet Überschuss weg. Vorher blieb ein Stau bis 2048 Frames (43 ms) liegen.

**Puffer.** Der Eingabestream verlangt den Puffer des Ausgabestreams (mindestens 64). Mit dem Standard kam er über PipeWire in Blöcken von 512 Frames, auch bei eingestellten 64.

**Was bleibt.** Bei 48 kHz und Puffer 64 sind es vom Eingang bis zum gerechneten Ausgang 192 Frames (4 ms), dazu Kette, Master, Begrenzer (24) und die Wandler samt Puffern des Geräts. `Tune` ohne "Live" kostet 960 Frames (20 ms), `Pitch` 168 (3,5 ms), `Denoise` 128 (2,7 ms). Der Vorschlag, `Tune` auf einer mitgehörten Spur von selbst auf "Live" zu stellen, ist nicht gebaut: es ändert den Klang ungefragt, und während der Aufnahme ist die Latenz gesperrt.
