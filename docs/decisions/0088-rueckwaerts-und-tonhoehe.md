# 0088 Rückwärts und Tonhöhe je Clip

ADR [0080](0080-clip-felder.md) legt die Felder `reversed` und `transpose_cents` an. Die Engine spielt sie nicht, und der Audio Thread soll dafür nichts rechnen.

## Entscheidung

* **Fassungen statt Engine.** `app` rechnet je Quelle, Richtung, Cent Wert, Verfahren und Rate die ganze Datei in eine neue 32 Bit Float WAV (`clip_variant`), im Ordner der gedehnten Dateien. Der Name folgt aus Quelle (Pfad, Größe, Änderungszeit) und Angaben, eine vorhandene Datei wird wieder benutzt. Vor dem Plan Bau bekommt der Clip eine eigene Quelle, die auf die Fassung zeigt. `plan_build` und `engine` bleiben, lange Fassungen laufen als Strom.
* **Tonhöhe** ist Dehnen mit den vorhandenen Verfahren (ADR 0025, 0033, ohne `warp` der Phase Vocoder) und Zurückrechnen mit gefenstertem Sinc (`dsp::pitchshift`). Ein Dehnverhältnis geht im selben Gang mit.
* **Wiedergabe** rechnet in einem eigenen Thread. Bis die Fassung geladen ist, spielt der Clip die zuletzt gespielte, sonst seine Datei, an derselben Stelle wie vorher. **Export, Stems, Einfrieren, Verbinden und Rendern** rechnen Fehlendes sofort.
* **Umschalten** rechnet `offset`, Schleifen Phase und Marker in das umgedrehte Material um, der hörbare Ausschnitt bleibt. Zweimal ergibt den Ausgangszustand. Reicht ein Clip ohne Schleife über das Ende seiner Datei, verliert er dabei das stille Stück. Blenden und Clip Automation bleiben, wo sie auf der Zeitleiste sind.
* **Aufräumen** wie bei gedehnten Dateien (Issue #303 und #334): nur selbst geschriebene Dateien, nie gehaltene. Die 16 zuletzt benutzten bleiben auch ungenutzt liegen, damit Undo nicht neu rechnet.

## Folgen

* Jede Fassung kostet Platz in der Größe der Quelle als Float WAV. Dateien aus früheren Läufen bleiben liegen.
* Fassungen stehen in keiner Projektdatei. Nach "Speichern unter" oder auf einem anderen Rechner entstehen sie neu.
* `warp.follow` wird weiterhin nirgends abgespielt (ADR 0041, Schritt 3).
* Warp Marker kommen in `Variant` (`ui`) und in die Rechnung von `app::clip_variant` dazu.
* "Auf Takt ausrichten", Tempo und Akkord Erkennung sehen bei rückwärts laufenden Clips noch die Datei vorwärts.
