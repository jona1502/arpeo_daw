# 0093 Tune an rauen und knarrenden Stimmen

## Stand

Umgesetzt. Ergänzt ADR 0070.

## Kontext

Tune machte aus rauen und knarrenden Stimmen ein zerhacktes, kratziges Geräusch.

* Die Marken folgen der Phase des Grundtons. Ist dieser schwach (Knarren, gehaltene doppelte
  Periode), springen sie, und die Stücke löschen sich teilweise aus.
* Bei einem Oktavsprung blieb in "Hart" die alte Note kurz stehen. Die Korrektur war dann zwölf
  Halbtöne groß.

## Entscheidung

* Die Erkennung bleibt, wie sie war.
* Neu gesucht wird eine Marke nur, solange die Schätzung unsicher ist: sie springt von Marke zu
  Marke um mehr als 0,15 Perioden, oder jeder zweite Impuls ist anders (die doppelte Periode passt
  deutlich besser), und noch 16 Marken danach. Dann sucht Tune um die Schätzung den Abstand, bei
  dem sich die Wellenform am besten wiederholt.
* Der gefundene Versatz zur Schätzung bleibt auch danach, bis die Schätzung wieder nahtlos passt
  oder der Ton endet. Auf einmal losgelassen ist er ein Phasensprung, in kleinen Schritten
  zurückgenommen verstimmt er.
* An klaren Stimmen, auch mit weitem Vibrato, gilt die Schätzung unverändert. Eine Suche führt
  dort in die Irre: sie vergleicht Vergangenes, und dort hat das Vibrato eine andere Periode. Der
  Pegel brach damit um mehrere dB ein.
* Bei einem Oktavsprung geht die Note sofort mit.

Verworfen:

* Die Nachsicht für Knarren einschränken, damit die Erkennung nach einem knarrenden Einsatz früher
  von der doppelten Periode zurückkehrt: tiefe Töne mit kurz schwachen ungeraden Teiltönen sprangen
  dann bis zu 800 ms eine Oktave hoch. Am Signal ist das vom Knarren nicht zu unterscheiden.
* Doppelt oder halb so lange Stücke, wo halbe und ganze Periode verschieden gut passen: wenig
  Gewinn oder schlechter.
* Bei Unsicherheit unverändert durchlassen (Schwelle auf die Unperiodizität): half nur an sehr
  rauen Stellen, riss dafür beim Ein- und Ausblenden und korrigierte weniger.

## Folgen

Latenz, Rechenlast und Korrekturstärke bleiben. Nach einem knarrenden Einsatz kann die Erkennung
wie bisher etwa eine halbe Sekunde bei der doppelten Periode bleiben. Die Korrektur in Cent ist
dieselbe, nur die Anzeige steht so lange eine Oktave tiefer. Ein Wechsel um zwei Halbtöne macht
die Wellenform für einige Millisekunden unperiodisch; das gehört zur Korrektur, besonders in
"Hart". `tuner/rough.rs` baut die rauen Stimmen mit künstlichen Stimmimpulsen nach,
`tuner/clean.rs` hält fest, dass klare Stimmen unberührt bleiben.
