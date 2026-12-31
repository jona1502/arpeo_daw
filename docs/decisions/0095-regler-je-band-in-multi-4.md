# 0095 Regler je Band in Multi 4

Multi 4 hatte je Band nur Schwelle und Gain, Ratio und Tempo galten für alle. Jedes Band soll Attack, Release und Kennlinie bekommen. Projekte, Presets und Automation Lanes nennen Regler am Index. Berührt weder `model` noch `protocol`, keine neuen Abhängigkeiten.

## Entscheidung

* Die Regler 0 bis 13 bleiben mit Name, Bereich, Vorgabe und Kurve. Dahinter kommen je Band ab 14 + 7 × Band: Bereich, Attack, Release, Ratio, Knie, Solo, Bypass. Zuletzt Output (42).
* Die Vorgaben lassen den Klang bitgleich: Bereich -60 dB heißt offen, die Zeiten sind die bisher festen, die Band Ratio 2 ergibt mal der gemeinsamen durch 2 wieder die gemeinsame (begrenzt auf 1 bis 20), Knie 6 dB, Output 0 dB.
* Zeit eines Bandes geteilt durch Tempo. Der Detektor fällt wie bisher je Band fest ab, bei kürzerem Release so schnell wie dieser, sonst bliebe der Regler unten wirkungslos.
* Der Bereich deckelt die Änderung: negativ senkt laute Stellen, positiv hebt sie um denselben Betrag der Kennlinie an. Attack gilt, wenn die Änderung wächst.
* Bypass nimmt dem Band Dynamik und Gain, Solo lässt nur die gewählten Bänder hören, auch mehrere. Beide blenden wie jeder Regler.
* Kennlinie, Detektor und Weichenbaum stehen in `dsp/rack/band_dynamics.rs`, damit ein Effekt mit mehr Bändern sie ohne Kopie nutzt.
* Ein Effekt des Racks darf 96 statt 40 Regler haben.

## Folgen

* Alte Projekte und Presets nennen 14 Werte, der Rest steht auf der Vorgabe. Eine ältere Version liest neue Projekte und lässt die neuen Werte weg.
* Ganz unten am Bereich fällt die Grenze von 60 dB weg, der Übergang dorthin ist nicht stufenlos. Das zählt erst bei mehr als 60 dB Absenkung.
* Zehn Plätze mit vielen Reglern sind mehr Befehle, als der Ring von 1024 fasst. Export und Abgleich holten ihn schon ab, das Einfrieren jetzt auch.
