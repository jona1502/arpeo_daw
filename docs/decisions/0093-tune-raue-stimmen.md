# 0093 Tune an rauen und knarrenden Stimmen

## Stand

Umgesetzt. Ergänzt ADR 0070.

## Kontext

Tune machte aus rauen und knarrenden Stimmen ein zerhacktes, kratziges Geräusch. Drei Ursachen:

* War beim knarrenden Einsatz die doppelte Periode erkannt, blieb sie bis zu 400 ms an einem längst
  klaren Ton hängen. Die Nachsicht für Knarren erließ auch den Zuschlag für tiefere Perioden.
* Die Marken folgen der Phase des Grundtons. Ist dieser schwach (Knarren, doppelte Periode),
  sprangen sie, und die Stücke löschten sich teilweise aus.
* Bei einem Oktavsprung blieb in "Hart" die alte Note kurz stehen. Die Korrektur war dann zwölf
  Halbtöne groß.

## Entscheidung

* Passt die halbe Periode selbst fast sauber, erlässt die Nachsicht nur die zusätzliche Rauheit,
  nicht den Zuschlag für tiefe Töne. Allgemein gestrichen wurde der Zuschlag nicht: er schützt
  gehaltene Töne auch vor Sprüngen nach oben, die Melodie Messung fiel sonst um bis zu 8 Punkte.
* Passt eine Marke deutlich schlechter zur Wellenform der vorigen als ein anderer Abstand in der
  Nähe, wird dieser genommen. Der Versatz bleibt, bis die Schätzung wieder genau passt. Er kehrt
  nicht in kleinen Schritten zurück, denn das verstimmt. Bei klaren Tönen entfällt die Suche.
* Bei einem Oktavsprung geht die Note sofort mit.

Verworfen:

* Doppelt so lange Stücke, wo sich die Welle erst nach zwei Impulsen wiederholt: wenig Gewinn, der
  raue Testton flatterte.
* Bei Unsicherheit unverändert durchlassen (Schwelle auf die Unperiodizität): half nur an sehr
  rauen Stellen, riss dafür beim Ein- und Ausblenden und korrigierte weniger.

## Folgen

Latenz, Rechenlast und Korrekturstärke bleiben. Nur "Live" mit Melodie liegt in der Messung im
Mittel 0,4 Punkte tiefer. Ein Wechsel um zwei Halbtöne macht die Wellenform für einige
Millisekunden unperiodisch; das gehört zur Korrektur, besonders in "Hart". Die Tests in
`tuner/rough.rs` bauen die Fehler mit künstlichen Stimmimpulsen nach.
