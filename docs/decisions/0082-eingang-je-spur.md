# 0082 Eingang je Spur: mehrere Eingänge zugleich aufnehmen

Status: angenommen. Nutzt `Track::input` aus `model`, ändert weder `model` noch `protocol`. Ergänzt ADR 0027.

Bisher gab es eine globale Kanalwahl und eine Datei, die auf jede scharfe Audio Spur kam. Stimme und Gitarre über ein Interface mit mehreren Eingängen ließen sich nicht trennen.

## Entscheidung

* **Wahl je Audio Spur.** "Wie global", Mono Eingang n oder Stereo n/n+1, in den Spur Einstellungen, in beiden Mixern und am Knopf "I" (Rechtsklick), ein Undo Schritt. Ohne Wahl gilt die der Audio Einstellungen.
* **Ein Stream, mehrere Dateien.** Die `app` öffnet das Gerät mit so vielen Kanälen, wie die Wahlen brauchen. Im Eingabe Callback bekommt jeder gewählte Eingang denselben Block in seinen eigenen Ring mit eigenem Schreiber. Spuren mit gleichem Eingang teilen sich eine Datei. Dateien und Clips heißen nach der Spur, etwa "Gitarre 02".
* **Ohne eigene Wahl wie bisher.** Hat keine scharfe Spur eine Wahl, entsteht eine Datei `rec-<sekunden>.wav` für alle.
* **Ausrichtung.** Was ein voller Ring verliert, wird in dieser Datei als Stille nachgeholt, ein Rest noch beim Stopp. So steht jedes Frame in allen Dateien an derselben Stelle. Start, Latenzausgleich, Vorzähler, Punch und Loop Takes rechnen einmal für alle.
* **Fehlender Eingang.** Hat das Gerät die Wahl nicht, gilt die globale. Die Oberfläche sagt es beim Scharfschalten und nach der Aufnahme mit dem Namen der Spur, die Wahl bleibt gespeichert. Die Zahl der Eingänge eines PipeWire Geräts kommt aus `pw-dump`, weil ALSA über PipeWire viel mehr Kanäle nennt, als das Gerät hat.
* **Fehler einer Datei.** Lässt sich eine Datei nicht anlegen oder schreiben, bleiben die anderen, die Meldung nennt die Spuren der gescheiterten.
* **Mithören.** Die Engine bekommt alle Kanäle in einem Ring, jede Spur wählt ihre zwei (`MonitorControl::set_source`). Ein Ring für alle hält die Spuren auch dann zueinander ausgerichtet, wenn er Frames verwirft.
* **Pegel.** Scharfe und mitgehörte Spuren halten den Eingang offen und zeigen ihren Pegel. Blieb eine Spur stumm oder kam Stereo nur auf einer Seite an, sagt das die Statuszeile, für die eine Seite mit dem Angebot "Als Mono". Das gilt nur für Aufnahmen mit eigener Wahl.

## Folgen

* Scharfschalten öffnet jetzt das Eingabegerät, bisher erst Aufnahme oder Mithören.
* Braucht eine neue Wahl mehr Kanäle, öffnet der Stream neu, das Mithören setzt kurz aus.
* Mitgehört werden höchstens die ersten 32 Kanäle, aufgenommen alle.
* Kanalnamen zeigt die Auswahl nicht, die `app` liest keine.
* Zwei getrennte Geräte zugleich gehen weiter nicht, nur die Eingänge eines Geräts.
