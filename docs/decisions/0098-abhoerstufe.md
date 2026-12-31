# 0098 Mono, Dim, Stereobild und Spektrum am Master Ausgang

Die Master Spalte bekommt Mono, Dim und ein Stereobild, ihr Spektrum läuft ohne Master Effekt. Berührt weder `model` noch `protocol`, keine neuen Abhängigkeiten. Ergänzt [0050](0050-eq-analyse.md).

## Entscheidung

* **Abhörstufe.** Mono (beide Seiten (L+R)/2) und Dim (-20 dB) liegen ganz am Ende von `Engine::render`, hinter Lautheit, Pegel, True Peak, Spektrum und Mitschnitt, mit der Rampe von `PARAM_RAMP_MS`. Aus fasst sie kein Sample an. Die Schalter (`ListenControl`) bekommt nur die Engine am Gerät, Export, Stems, Einfrieren und Resampling sehen sie nie. Sie gehören nicht zum Projekt, sind kein Undo Schritt und nach dem Start aus. Die Master Lautstärke der Brücke liegt dahinter, beides sind Faktoren, die Reihenfolge ändert den Klang nicht.
* **Stereobild.** Korrelation des Ausgangs vor der Abhörstufe und ohne Metronom, über 300 ms geglättet, -1 bis +1. Sind beide Seiten unter -70 dBFS, gibt es keinen Wert. Klingt nur eine Seite, ist er 0.
* **Spektrum.** Eine zweite Sonde hinter Master Effekten und Begrenzer, die nur schreibt, solange der Vollbild Mixer offen ist. Die Master Lautstärke wirkt außerhalb der Engine und kommt beim Abholen in dB dazu. Die Sonde eines EQ Fensters bleibt unberührt, der Vorrang aus der bisherigen Spalte entfällt.
* **Anzeige.** Ist Mono oder Dim an, steht es zusätzlich in der Titelleiste, ein Klick schaltet aus.

## Folgen

* Nach dem Ende eines Tons bleibt das Stereobild einige Sekunden stehen, bis der geglättete Pegel unter die Schwelle fällt.
* Das Spektrum zeigt wie bisher das Mittel beider Seiten, gegenphasige Anteile fehlen darin.
