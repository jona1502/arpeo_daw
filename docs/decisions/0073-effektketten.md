# 0073 Effektketten

Status: angenommen. Berührt weder `model` noch `protocol` noch die Projektdatei. Neu sind `fx_chains` und die Schnittstelle `PresetStore` in `ui`, `chain_presets` in `app`.

Wer Gesang mischt, setzt jedes Mal dieselben Effekte in derselben Reihenfolge ein, Tune zuerst. Das soll ein Klick erledigen.

## Entscheidung

* **Ort.** Die Zeile "Ketten …" steht im Menü jedes Insert Platzes: Spurliste, Master Zeile und beide Mixer. Dort fügt man Effekte hinzu, und Spur oder Master stehen damit fest. Der Browser bekommt keinen zweiten Weg.
* **Laden belegt die Plätze ab A.** Die Kette ersetzt alles, was in den Plätzen liegt, übrige werden leer. Ist etwas zu ersetzen, fragt die Liste vorher und nennt die Effekte, externe Plugins und entfallende Automation. Ein Instrument bleibt mit allem davor stehen, die Kette beginnt dahinter.
* **Ein Undo Schritt.** Ein Edit trägt Plätze, Lanes und alle Reglerwerte. `Edit::insert_values` (ADR 0068) nennt dafür jetzt mehrere Plätze.
* **Automation.** Eine Lane zeigt auf Platz und Reglernummer. Bekommt der Platz einen anderen Effekt, entfällt sie, sonst führte sie einen fremden Regler. Beim selben Effekt bleibt sie, auf einem leer gewordenen Platz steht sie ohne Ziel wie nach dem Entfernen. Undo bringt sie zurück.
* **Was zum Song gehört, bleibt.** Tonart, Grundton, Tonleiter, eigene Noten, Feinstimmung und Stimmlage setzt und speichert keine Kette. Trug die Spur schon Tune, gelten dessen Werte weiter, sonst die Vorgabe. Eine Tonart im Projekt übernimmt das Laden nicht.
* **Eigene Ketten** liegen als `$XDG_DATA_HOME/arpeo/chains/<Name>.json`, nach denselben Regeln für Namen, Schreiben und Prüfen wie die Presets und mit demselben Code (`preset_files`). Nennt eine Datei einen unbekannten Effekt, überspringt die Liste sie mit Grund.
* **Nur eingebaute Effekte.** Externe Plugins kommen nicht in eine Kette, die Meldung nach dem Speichern nennt, welche fehlen.
* **Werksketten.** Gesang natürlich, Gesang Pop, Gesang hart, Rap, Sprache, Drum Bus, Bass, Akustikgitarre und Mastering, dazu fünf für Adlibs ([0079](0079-adlibs.md)). Atem und Lin EQ fehlen im Gesang wegen ihrer Latenz. Ein Test in `app` schickt künstliche Signale durch die Kette der Engine: höchstens 3 dB Unterschied in LUFS, True Peak nicht über 0 dB. Für Mastering gilt nur die zweite Grenze.
* **Tune und Denoise zuerst** (Nachtrag 31.12.2026). Jede Werkskette beginnt mit Tune auf A und Denoise auf B. Bei Drum Bus, Bass, Akustikgitarre und Mastering stehen beide umgangen bereit, bei Sprache nur Tune: Dort zerlegt Tune den Klang, und Denoise hält liegende Töne für Rauschen.
* **V Comp in "Adlibs tief"** (Nachtrag 31.12.2026). Die Stärke steht auf der Vorgabe 40 % statt 45 %. Mit 45 % hob der Ausgleich einzelne Einsätze der um eine Oktave tieferen Stimme über die Decke des Schutzes im V Comp, der sie ohne Vorlauf kappt: Die Wellenform war für einige Samples flach. Ob es einen Einsatz trifft, hängt davon ab, wo er auf die Körner von `Pitch` fällt, die Latenz von Tune und Denoise verschiebt das nur. Ohne die beiden trat dieselbe Kante bei anderem Beginn der Stimme ebenso auf, `Pitch` allein erzeugt sie nicht. Ein Test beginnt die Stimme deshalb verschieden spät.
* **Kein Knacksen.** Einsetzen, Ersetzen und Entfernen schalteten bisher hart, bei der Wiedergabe knackte es fast jedes Mal, schon bei einem einzelnen Effekt. Jetzt blendet die Engine in 10 ms: der neue Effekt bekommt seinen Eingang eingeblendet, der alte rechnet so lange weiter und blendet aus. Hat der neue Latenz, arbeitet der alte, bis der neue etwas liefert, dazwischen kommt nichts Unbearbeitetes durch. Das gilt für jeden Platz, nicht nur für Ketten. Ein externes Plugin geht sofort an sein Rack zurück, dort gleicht die Kette nur den Pegelsprung aus.

## Folgen

* Tune in den Werksketten nennt schon Modus, Flex und Vibrato. Solange die Reglertabelle sie nicht kennt, zählen sie nicht, es wirken Tempo und Natürlich.
* Die Werksketten sind an künstlichen Signalen eingestellt und noch nicht mit echten Aufnahmen gehört. Schwellen passen zu Spitzen um -9 dB, leisere Aufnahmen brauchen mehr Eingangspegel.
* Beim Wechsel einer ganzen Kette rechnen alte und neue Effekte 10 ms lang zugleich.
* Undo stellt die Werte beim Laden her. Was danach von Hand gedreht wurde, steht nicht im Verlauf (ADR 0068).
* Ein umbenannter Effekt macht eigene Ketten unlesbar, ein umbenannter Regler seinen Wert unwirksam.
