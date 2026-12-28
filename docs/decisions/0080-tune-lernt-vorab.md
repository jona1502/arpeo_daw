# 0080 Tune lernt den Versatz vorab

Status: angenommen. Berührt weder `model` noch `protocol`. Ergänzt `dsp` um `RackEffect::set_miss`, `engine` um den Befehl `SetInsertMiss`, `ui` um `project_replaced` und `app` um `tune_learn`. Baut auf [0075](0075-tune-melodie.md) auf.

Tune lernt beim Hören, wie weit jemand dauerhaft daneben singt. Dafür braucht es ein paar Töne, die bis dahin auf der falschen Note landen. Export und Einfrieren beginnen immer mit einer frischen Instanz und klangen deshalb anders als die zweite Wiedergabe.

## Entscheidung

* **Ein Durchlauf vorab.** Die App rechnet das Material der Spur bis vor Tune und misst daran den Versatz (`tuner::miss`), auf ein Cent gerundet. Alle drei Wege bekommen denselben Wert.
* **Nichts wird gespeichert.** Der Wert folgt aus Aufnahme und Reglern und wird neu bestimmt. Die Projektdatei bleibt gleich.
* **Export und Einfrieren** lernen vor dem Rendern. Ein abgebrochener Export bricht auch das Lernen ab.
* **Wiedergabe** lernt in einem eigenen Thread. Play wartet nicht: bis der Wert da ist, lernt Tune wie bisher. Gefragt wird neu, wenn sich Clips, Dateien, Tempo, Effekte vor Tune oder die Tonart ändern. Ein laufender Durchlauf zum alten Stand bricht ab, seine Antwort zählt nicht. Bei anderen Clips gilt der alte Wert bis zur Antwort, bei anderer Tonart sofort nicht mehr.
* **Projektwechsel.** Spur und Platz heißen im nächsten Projekt wieder gleich. Die Oberfläche meldet Öffnen, Neu und Demo (`EngineLink::project_replaced`), gelernte Werte und laufende Aufträge fallen sofort weg. Jeder Stand des Songs trägt die Nummer des Projekts, ein noch unterwegs befindlicher alter Stand fragt nicht mehr.
* **Audio Thread.** Er bekommt nur `SetInsertMiss` mit einer Zahl, ohne Allokation und Sperre.
* **Kein Wert** bei Tonart "Auto", Melodie als Ziel, einer Lane auf der Tonart, ohne Audio Clips auf der Spur, auf Bussen und Master. Dann bleibt alles beim Lernen beim Hören.
* **Mehrere Stimmen.** Widerspricht das Gehörte dem Wert klar, gilt das Gehörte.
* **Gleiche Datei.** Die Zeit von Tune beginnt nach einem Neustart erst mit dem ersten Signal. Vorher hing die Lage der Stimmpulse an der Länge der Stille davor, und Export (512 Samples Vorlauf) und Wiedergabe schrieben bei denselben Noten verschiedene Samples.

## Messung

Künstliche Stimmen (drei Arten, zwei Lagen), Tonart A Dur, "Hart". Anteil der Zeit auf der falschen Note im ersten Durchlauf, so wie Export und Einfrieren bisher rechneten. "Natürlich" und Live liegen gleich.

| Gesungen | 10 Noten ohne | mit | 4 Noten ohne | mit |
| --- | --- | --- | --- | --- |
| 120 Cent zu tief | 17 % | 0 % | 40 % | 0 % |
| 80 Cent zu tief | 12 % | 0 % | 27 % | 0 % |
| 50 Cent zu tief | 7 % | 0 % | 17 % | 0 % |
| 30 Cent zu tief bis 50 Cent zu hoch | 0 % | 0 % | 0 % | 0 % |
| 80 Cent zu hoch | 2 % | 0 % | 4 % | 0 % |
| 120 Cent zu hoch | 23 % | 0 % | 53 % | 0 % |

Das Lernen von 4 Minuten Gesang braucht neben dem Rendern der Spur etwa 0,6 Sekunden.

## Folgen

* Export, Einfrieren und jede Wiedergabe nach dem Lernen klingen ab dem ersten Ton gleich. Samplegleich sind sie, wenn die Kette vorher geschlafen hat und die Stimme nicht in den ersten 64 Frames ansetzt, die `Play` einblendet. Wer sofort neu startet, hört dieselben Noten mit anders liegenden Stimmpulsen.
* Jede Änderung an Clips oder an Effekten vor Tune rechnet die Spur im Hintergrund neu, ganz im Speicher.
* Plugins des Systems vor Tune rechnen beim Lernen nicht mit, ihre Instanzen gehören der Wiedergabe. Verschiebt eines die Tonhöhe, stimmt der Wert nicht, bis das Gehörte ihm widerspricht.
* Wer die ersten Töne vor der Antwort abspielt, hört noch das Lernen beim Hören.
