# 0095 Regler je Band in Multi 4

Multi 4 hatte je Band nur Schwelle und Gain, Ratio und Tempo galten für alle. Jedes Band soll Attack, Release und Kennlinie bekommen. Projekte, Presets und Automation Lanes nennen Regler am Index. Berührt weder `model` noch `protocol`, keine neuen Abhängigkeiten.

## Entscheidung

* Die Regler 0 bis 13 bleiben mit Name, Bereich, Vorgabe und Kurve. Dahinter kommen je Band ab 14 + 7 × Band: Bereich, Attack, Release, Ratio, Knie, Solo, Bypass. Zuletzt Output (42).
* Die Vorgaben lassen den Klang bitgleich: Bereich -60 dB heißt offen, die Zeiten sind die bisher festen, die Band Ratio 2 ergibt mal der gemeinsamen durch 2 wieder die gemeinsame (begrenzt auf 1 bis 20), Knie 6 dB, Output 0 dB.
* Zeit eines Bandes geteilt durch Tempo. Der Detektor fällt je Band fest ab (40/15/8/5 ms) und das Release folgt ihm. Liegt das Release unter einem Viertel der Vorgabe (62,5/45/30/20 ms), fällt der Detektor quadratisch schneller und hält dafür die Spitze bis zu einer halben Periode des tiefsten Tons (12,5/4,2/1,7/0,25 ms). Darüber bleibt alles wie bisher, sonst klängen die Vorgaben bei Tempo 4 anders.
* Der Bereich deckelt die Änderung: negativ senkt laute Stellen, positiv hebt sie um denselben Betrag der Kennlinie an. Attack gilt, wenn die Änderung wächst. Ein kleiner gestellter Bereich gilt sofort, nicht erst nach dem Release.
* Anheben darf über 0 dBFS führen (bei 0 dBFS am Eingang und allen Bändern auf +24 dB rund +10 dBFS). Kein Schutz im Effekt, er würde hart kappen und verzerren: intern ist Platz nach oben, das Anheben hat der Nutzer so eingestellt, am Ausgang schützt der Begrenzer.
* Bypass nimmt dem Band Dynamik und Gain, Solo lässt nur die gewählten Bänder hören, auch mehrere. Beide blenden wie jeder Regler.
* Kennlinie, Detektor und Weichenbaum stehen in `dsp/rack/band_dynamics.rs`, damit ein Effekt mit mehr Bändern sie ohne Kopie nutzt.
* Ein Effekt des Racks darf 96 statt 40 Regler haben.
* Die erweiterte Ansicht ist ein grafisches Fenster (`ui/popup/band_window.rs`): Bänder über den Frequenzen mit Spektrum und Gesamtkurve, Trennfrequenzen, Bereich und Schwelle zum Ziehen (Schwelle auf einer Pegelachse von -60 bis 0 dB), darunter alle Bänder als Spalten nebeneinander: Solo und Bypass, der Pegel des Detektors mit der Schwelle darauf, Gain, Bereich, Attack, Release, Ratio und Knie in der Farbe des Bandes, die Kennlinie und die aktuelle Änderung. Freie Bänder zeigen Frequenz und Güte als Zahlen. Links die Spalte für alle Bänder mit Ratio, Tempo, Mix, Output sowie Schwelle und Gain. Die beiden sind keine Regler des Effekts, sondern verschieben die Werte aller Bänder gemeinsam (ein Undo Schritt) und zeigen den Versatz seit der letzten einzelnen Änderung, deshalb haben sie weder MIDI noch Automation. Welche Bänder ein Effekt hat, sagt eine `BandSpec` (`ui/band_view.rs`): so viele mit Übergang und so viele freie mit Güte, die Regler findet sie am Namen. Achsen, Spektrum und Zeichenhilfen sind die des EQ Fensters, die Regler die des Effektfensters, damit Undo, MIDI und Automation wie überall gelten. Ihre Werte lassen sich mit einem Klick auf die Zahl tippen, vorerst nur in diesem Fenster. Die einfache Ansicht bleibt. Mit vier Bändern (Multi 4) ist das Fenster 878, mit sechs (Multi 6) 1238 Pixel breit, 600 hoch, und passt auf 1280 mal 720. Bei Multi 6 folgt die Kurve der freien Bänder ihrem Bandpass. Bei Multi 6 hat jede Spalte neben Solo und Bypass den Schalter "E" für den Sidechain.

## Sidechain und Solo in Multi 6

Je Band lässt der Schalter "Extern" den Detektor statt auf das eigene Signal auf den Sidechain des Platzes hören, durch dieselben Weichen oder denselben Bandpass. Es bleibt bei einer Quelle je Platz (ADR 0063, `Slot::Plugin::sidechain`, `model` unverändert), Latenzausgleich, Export und Stems nehmen den vorhandenen Weg, Einfrieren ist wie bei jedem Kabel gesperrt. Der Schalter blendet wie jeder Regler. Ohne Kabel hört das Band intern, ohne Schalter rechnet der Sidechain nichts.

Das Solo eines freien Bandes holt seinen Bereich nur aus dem, was die Weichenbänder ohne dieses Solo stumm lassen. So klingt er genau einmal, und weil die Weichenbänder phasengleich sind, löscht sich nichts aus. Es hört damit den fertigen Klang in seinem Bereich, also samt der Dynamik der Weichenbänder dort. Neben dem Solo eines Weichenbandes liegt der Pegel an dessen Flanken weiter unter dem ohne Solo, so weit das freie Band dort nicht hinreicht.

## Release, gemessen

Bis 63 % nach einem Sprung von 24 dB über der Schwelle, in ms. Ein Ton mitten im Band (60, 350, 2500, 11000 Hz).

| Soll | Band 1 | Band 2 | Band 3 | Band 4 |
|---|---|---|---|---|
| 5 | 19 | 9 | 7 | 6 |
| 10 | 25 | 15 | 13 | 12 |
| 20 | 38 | 27 | 26 | 27 |
| 40 | 72 | 58 | 51 | 47 |
| 100 | 160 | 121 | 111 | 107 |
| 250 | 307 | 270 | 261 | 257 |

Band 1 bleibt länger als eingestellt: bis 40 Hz hält der Detektor eine halbe Periode von 12,5 ms, ab 62,5 ms fällt er mit 40 ms ab. Ein schnellerer Abfall wellte den tiefen Bass oder änderte den Klang der Vorgaben. Die Welligkeit der Absenkung bei 40 und 60 Hz liegt auch bei 5 ms Release unter 0,25 dB, vorher bis 1,6 dB.

## Folgen

* Alte Projekte und Presets nennen 14 Werte, der Rest steht auf der Vorgabe. Eine ältere Version liest neue Projekte und lässt die neuen Werte weg.
* Ganz unten am Bereich fällt die Grenze von 60 dB weg, der Übergang dorthin ist nicht stufenlos. Das zählt erst bei mehr als 60 dB Absenkung.
* Zehn Plätze mit vielen Reglern sind mehr Befehle, als der Ring von 1024 fasst. Export und Abgleich holten ihn schon ab, das Einfrieren jetzt auch.
