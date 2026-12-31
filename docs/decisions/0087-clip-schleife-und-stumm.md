# 0087 Clip Schleife und Stumm: Bedienung und Klang

ADR 0080 legt die Felder `muted`, `loop_len` und `loop_phase` fest. Offen war, wie man sie bedient und wie sie klingen, ohne dass Engine oder Audio Thread Schleifen kennen.

## Entscheidung

### Bedienung

* Der obere rechte Rand eines Clips (obere Hälfte, eigener Mauszeiger) ist der Schleifengriff. Bei Audio behält die Ecke den Blendengriff. Der untere rechte Rand trimmt wie bisher.
* Beim ersten Zug nach außen wird die bisherige Länge zur Schleifenlänge. Passt danach wieder alles in einen ganzen Durchlauf (Phase 0), entfällt die Schleife, damit späteres Trimmen wieder Material zeigt.
* Der linke Rand einer Schleife hält nicht bei `offset` an.
* Kontextmenü "Stumm" / "Stumm aufheben" (Kürzel `0`) und "Schleife aufheben", je für die Auswahl als ein Schritt.
* Die Piano Roll zeigt einen Durchlauf. Die Schleife wächst nicht mit den Noten.
* Stumme Clips überblenden nicht von selbst, sonst würde ein hörbarer Clip gegen Stille ausgeblendet.

### Klang

Beim Bau des Plans (`app/plan_loop`) wird ein Clip in Durchläufe zerlegt: Audio je ein Bereich, MIDI ausgerollte Noten. Ein stummer Clip fehlt im Plan.

* `RegionFade` kann mitten in den Blenden eines Clips beginnen (`skip`), so laufen Ein und Ausblendung über mehrere Durchläufe.
* An jeder Naht wird 5 ms aus und wieder eingeblendet (gleiche Leistung), an den Rändern des Clips nicht.
* Ein gestreamter Clip öffnet einen Strom für alle Durchläufe und hält den Schleifenanfang als Kopf im Speicher.
* Höchstens 4096 Durchläufe je Clip, dahinter bleibt er still.

## Folgen

* Eine geteilte Schleife klingt wie die ungeteilte. Nur bei einem Schnitt genau auf einer Naht fehlt dort die Entklickung des rechten Teils.
* Die Entklickung senkt durchgehendes Material an der Naht kurz ab. Eine Überblendung bräuchte Material hinter dem Schleifenende und einen zweiten Strom.
* Sehr viele Durchläufe kosten den Audio Thread je Block einen Vergleich pro Bereich.
* Die Akkord Erkennung liest bei einer Schleife weiter am Material entlang.
