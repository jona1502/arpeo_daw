# 0080 Tune lernt den Versatz vorab

Status: angenommen. Berührt weder `model` noch `protocol`. Ergänzt `dsp` um `RackEffect::set_miss`, `engine` um den Befehl `SetInsertMiss`, `ui` um `project_replaced` und `app` um `tune_learn`. Baut auf [0075](0075-tune-melodie.md) auf.

Tune lernt beim Hören, wie weit jemand dauerhaft daneben singt. Dafür braucht es ein paar Töne, die bis dahin auf der falschen Note landen. Export und Einfrieren beginnen immer mit einer frischen Instanz und klangen deshalb anders als die zweite Wiedergabe.

## Entscheidung

* **Ein Durchlauf vorab.** Die App rechnet das Material der Spur bis vor Tune und misst daran den Versatz (`tuner::miss`), auf ein Cent gerundet. Alle drei Wege bekommen denselben Wert.
* **Im Zweifel nichts.** Ein falscher Wert schadet mehr, als ein fehlender kostet. Gelernt wird nur, wenn alles zutrifft:
  * die Tonleiter lässt Töne aus (bei "Chromatic", der Vorgabe, passt jeder Halbton gleich gut),
  * mindestens vier Noten,
  * der Versatz ist mindestens 0,55 Halbtöne (darunter hört Tune ihn selbst schnell genug, um den halben Halbton ist die Richtung offen),
  * ein oder zwei Halbtöne daneben passen um mindestens 30 Prozentpunkte weniger Noten,
  * in jedem Ausschnitt aus fünf Noten passen mindestens 85 % auf 0,3 Halbtöne.
* **Nichts wird gespeichert.** Der Wert folgt aus Aufnahme und Reglern und wird neu bestimmt. Die Projektdatei bleibt gleich.
* **Export und Einfrieren** lernen vor dem Rendern. Ein abgebrochener Export bricht auch das Lernen ab.
* **Wiedergabe** lernt in einem eigenen Thread. Play wartet nicht: bis der Wert da ist, lernt Tune wie bisher. Gefragt wird neu, wenn sich Clips, Dateien, Tempo, Effekte vor Tune oder die Tonart ändern. Ein laufender Durchlauf zum alten Stand bricht ab, auch während die Dateien laden, seine Antwort zählt nicht. Der alte Wert gilt sofort nicht mehr, neues Material kann eine andere Stimme sein.
* **Projektwechsel.** Spur und Platz heißen im nächsten Projekt wieder gleich. Die Oberfläche meldet Öffnen, Neu und Demo (`EngineLink::project_replaced`), gelernte Werte und laufende Aufträge fallen sofort weg. Jeder Stand des Songs trägt die Nummer des Projekts, ein noch unterwegs befindlicher alter Stand fragt nicht mehr.
* **Audio Thread.** Er bekommt nur `SetInsertMiss` mit einer Zahl, ohne Allokation und Sperre.
* **Kein Wert** bei Tonart "Auto", Melodie als Ziel, einer Lane auf der Tonart, ohne Audio Clips auf der Spur, auf Bussen und Master. Dann bleibt alles beim Lernen beim Hören.
* **Nicht über 6 Minuten.** Dateien und gerechnete Spur liegen beim Lernen ganz im Speicher, je Minute gut 45 MB. Ist die Spur oder die Summe ihrer Dateien länger, gibt es keinen Wert, für Wiedergabe, Einfrieren und Export gleich. Blockweise zu rechnen bräuchte Streams im Offline Rendern.
* **Mehrere Stimmen.** Widerspricht das Gehörte dem Wert klar, gilt das Gehörte.
* **Gleiche Datei.** Die Zeit von Tune beginnt nach einem Neustart erst mit dem ersten Signal. Vorher hing die Lage der Stimmpulse an der Länge der Stille davor, und Export (512 Samples Vorlauf) und Wiedergabe schrieben bei denselben Noten verschiedene Samples.

## Messung

Künstliche Stimmen, "Hart". Anteil der Zeit auf der falschen Note im ersten Durchlauf, ohne Wert (so rechnet `main`) und mit ihm. Je 12 Aufnahmen aus drei Stimmarten und zwei Lagen, "Wert" sagt, bei wie vielen gelernt wurde.

| Gesungen | A Dur, 4 Noten | Wert | A Dur, 10 Noten | Wert | A Pentatonik, 10 Noten | Wert |
| --- | --- | --- | --- | --- | --- | --- |
| 120 Cent zu tief | 39 → 0 % | 6 | 17 → 17 % | 0 | 6 → 0 % | 6 |
| 100 Cent zu tief | 85 → 85 % | 0 | 54 → 54 % | 0 | 8 → 0 % | 6 |
| 80 Cent zu tief | 27 → 0 % | 6 | 12 → 12 % | 0 | 1 → 0 % | 6 |
| 65 Cent zu tief | 27 → 0 % | 6 | 12 → 12 % | 0 | 1 → 0 % | 6 |
| 50 Cent zu tief bis 50 Cent zu hoch | 0 bis 21 %, gleich | 0 | 0 bis 9 %, gleich | 0 | 0 → 0 % | 0 |
| 65 Cent zu hoch | 8 → 0 % | 6 | 3 → 3 % | 0 | 1 → 0 % | 6 |
| 80 Cent zu hoch | 4 → 0 % | 6 | 2 → 2 % | 0 | 2 → 0 % | 6 |
| 100 Cent zu hoch | 21 → 0 % | 6 | 23 → 23 % | 0 | 7 → 0 % | 6 |
| 120 Cent zu hoch | 54 → 18 % | 4 | 23 → 23 % | 0 | 23 → 0 % | 6 |

Ob in Dur und Moll gelernt wird, hängt an der Melodie: Passt sie zwei Halbtöne daneben fast genauso, bleibt der Wert weg. Bei längeren Aufnahmen (60 Noten) gab es ihn für 65 und 80 Cent zu tief fast immer, für 100 Cent zu tief und 80 Cent zu hoch nicht. Bei "Chromatic" gibt es nie einen.

Gegenprobe mit 3200 zufälligen Fällen (eine oder zwei Stimmen, wandernde und unsaubere Stimmen, Dur, Moll, Pentatonik, "Hart", "Natürlich", Live): In 9 Fällen war ein Abschnitt mit Wert um mehr als 2 Punkte schlechter als ohne. In drei davon waren es 3 bis 4 Punkte, in sechs traf es eine zweite Stimme oder einen Schnipsel mit höchstens drei Noten, die dann ganz falsch lagen. Ohne die Regeln oben waren es etwa 11 % aller Fälle.

Das Lernen von 4 Minuten Gesang braucht neben dem Rendern der Spur etwa 0,6 Sekunden.

## Folgen

* Nur wenn ein Wert gelernt wurde und das Gehörte ihm nicht widerspricht, beginnen Export, Einfrieren und Wiedergabe mit demselben Wissen. Ohne Wert, also in den meisten Fällen, kann der Export anders klingen als die zweite Wiedergabe, wie auf `main`.
* Mit Wert sind sie samplegleich, wenn die Kette vorher geschlafen hat und die Stimme nicht in den ersten 64 Frames ansetzt, die `Play` einblendet. Wer sofort neu startet, hört dieselben Noten mit anders liegenden Stimmpulsen.
* Eine zweite Stimme mit nur ein bis drei Tönen, die gut ein oder zwei Halbtöne neben der ersten liegt, ist am Ton allein nicht zu erkennen und wird mit deren Versatz gestimmt.
* Jede Änderung an Clips oder an Effekten vor Tune rechnet die Spur im Hintergrund neu, ganz im Speicher.
* Plugins des Systems vor Tune rechnen beim Lernen nicht mit, ihre Instanzen gehören der Wiedergabe. Verschiebt eines die Tonhöhe, stimmt der Wert nicht, bis das Gehörte ihm widerspricht.
* Wer die ersten Töne vor der Antwort abspielt, hört noch das Lernen beim Hören.
