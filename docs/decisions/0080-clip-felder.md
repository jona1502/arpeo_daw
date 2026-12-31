# 0080 Clip Felder: Stumm, Schleife, Rückwärts, Transpose, Warp Marker, Blendenformen, Clip Automation

Status: angenommen mit dem Merge. Ändert `model`, der Pull Request braucht deshalb die Zustimmung beider Personen. `protocol` und `engine` bleiben. Bedienung und Klang folgen in eigenen Aufgaben.

Mehrere Clip Funktionen sollen nebeneinander entstehen. Damit sie dieselben Daten und dieselben Regeln beim Teilen und Trimmen benutzen, steht der Vertrag zuerst. Alle Standardwerte erhalten das bisherige Verhalten.

## Entscheidung

Neue Felder:

* `Clip::muted`: der Clip klingt nicht.
* `Clip::loop_len: Option<Tick>` und `Clip::loop_phase: Tick`: Schleife.
* `Clip::lanes: Vec<AutoLane>`: Automation, die mit dem Clip wandert.
* `ClipContent::Audio`: `reversed`, `transpose_cents` (höchstens ±2400, die Länge bleibt), `markers: Vec<WarpMarker>`.
* `Fades::curve_in` und `curve_out` statt `curve`, dazu `FadeCurve::Exponential` und `SCurve`.

### Inhaltszeit und Schleife

Die **Inhaltszeit** an der Stelle `p` (Ticks ab Clip Beginn) ist `(loop_phase + p) mod loop_len`, ohne Schleife `p` (`Clip::content_position`). Bei Audio liegt sie im Material bei `offset + Inhaltszeit`, bei MIDI ist sie die Zeit der Noten (`offset` wirkt dort nicht). Die Schleife beginnt also bei `offset` und wiederholt sich alle `loop_len` bis zum Ende des Clips. `loop_phase` sagt, wie weit im Durchgang der Clip beginnt. Ohne dieses zweite Feld klänge eine geteilte oder vorne gekürzte Schleife anders als vorher.

`loop_len` 0 ist ungültig, das Lesen entfernt die Schleife. `loop_phase` liegt immer unter `loop_len`, ohne Schleife ist es 0.

### Teilen und Trimmen

* Rechts am Clip ändert sich nur `length`.
* Teilen (`Clip::split_at`): links bleibt alles, der rechte Teil beginnt später im Inhalt.
* Vorne trimmen (`Clip::trim_start`, für Züge der Oberfläche `Clip::with_span`): der Inhalt bleibt auf der Zeitleiste stehen. Ohne Schleife wandert `offset`, mit Schleife nur `loop_phase`.
* Marker und Clip Automation hängen am Inhalt und rücken mit. An der Schnittstelle entsteht ein Punkt mit dem dortigen Wert. Gerade und gestufte Verläufe bleiben genau, gebogene ungefähr.
* MIDI ohne Schleife: beim Ziehen am linken Rand bleiben Noten und Automation wie bisher relativ zum Clip Beginn.

### Warp Marker

`WarpMarker { source_seconds, tick }`: die Stelle im Material in Sekunden ab Dateianfang und die Inhaltszeit, an der sie klingt. Beide steigen streng. Dazwischen verläuft die Zuordnung gerade, davor und dahinter mit der Steigung des äußeren Abschnitts (`source_at`). Es sind mindestens zwei oder keine. Mit Markern bestimmen nur sie die Stelle im Material, `offset` wird beim Teilen und Trimmen weiter geführt.

### Rückwärts

Bei `reversed` zählen `offset`, Schleife und Marker im umgedrehten Material, also vom Dateiende her. Teilen und Trimmen brauchen deshalb keine Sonderregel. Wer das Feld umschaltet, rechnet `offset` und Marker selbst um, dafür braucht es die Länge der Datei.

### Clip Automation

Punkte stehen relativ zum Clip Beginn in Ticks der Zeitleiste und wiederholen sich nicht mit der Schleife. Die Spur im Ziel zählt nicht, es gilt die Spur des Clips (`AutoTarget::on_track`), Ziele am Master gibt es nicht. Die Kennung einer Lane ist nur innerhalb ihres Clips eindeutig, Kopien brauchen keine neue.

### Projektdatei

Version 3. Ältere Programme lehnen die Datei ab, statt die neuen Felder beim Speichern zu verlieren. Ein altes `curve` gilt beim Lesen für beide Blenden.

## Folgen

* Der Hash eingefrorener Spuren bleibt für Clips ohne die neuen Funktionen gleich: `Debug` von `ClipContent` und `Fades` nennt neue Werte nur, wenn sie vom Standard abweichen.
* Die Engine spielt die neuen Felder noch nicht. `Exponential` und `SCurve` klingen bis dahin linear, `curve_out` bleibt ohne Wirkung.
* Wer Inserts verschiebt oder ersetzt, muss die Ziele der Clip Automation mitziehen, sobald es eine Bedienung dafür gibt.
* Ein Tempo Wechsel rechnet Schleife und Clip Automation von Audio Clips mit, Marker nicht: sie sind musikalisch in Ticks gemeint.
