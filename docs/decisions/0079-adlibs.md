# 0079 Adlibs: Telefon, Boxig, Stimmfeld und Ketten

Status: angenommen. Berührt weder `model` noch `protocol`. Neu sind zwei Arten in `dsp` (`rack::phone`, `rack::boxy`), das XY Feld im Fenster von `Pitch`, Kurven, Werkspresets und fünf Werksketten.

Adlibs sollen hinter der Hauptstimme stehen und anders klingen als sie: dünner, weiter weg, höher oder tiefer. Hall, Echo und ein Effekt für Tonhöhe und Formant waren schon da, ein Telefonklang und ein kistiger Klang fehlten.

## Entscheidung

* **Kein zweiter Effekt für die Tonhöhe.** `Pitch` verschiebt Tonhöhe und Formant schon getrennt mit 3,5 ms Verzögerung. Er bekommt nur ein eigenes Fenster: ein XY Feld, waagerecht Halbtöne, senkrecht Formant. Es rastet auf ganze Halbtöne, mit Umschalt geht es fein, ein Doppelklick stellt beide auf 0. Cent bleibt ein Regler.
* **`Telefon`.** Vier Geräte: Telefon, Handy, Funk, Megafon. Bandgrenzen, Näseln, Zerre, Körnung und Rauschen sind einzeln regelbar. Ohne die letzten drei ist der Effekt linear. Rauschen folgt der Stimme, in Pausen ist es still.
* **`Boxig`.** Ein Regler für beide Richtungen: über 0 kommt eine Glocke und mit `Wände` die Reflexion einer kleinen Kiste dazu, unter 0 senkt er nur, was gegenüber den Nachbarbändern heraussticht, höchstens 12 dB.
* **Kurven.** Beide Fenster zeigen ihren Frequenzgang. Die Oberfläche kennt `dsp` nicht und rechnet selbst, ein Test in `app` vergleicht sie mit dem Klang.
* **Werksketten.** "Adlibs weit", "Adlibs Telefon", "Adlibs tief", "Adlibs hoch" und "Adlibs Karton". Hoch und tief verschieben um eine Oktave, damit Gesungenes in der Tonart bleibt. Anders als beim Hauptgesang (ADR 0073) dürfen Hall und Echo hier bis 40 % Mix haben, und `Pitch` ist erlaubt.

## Folgen

* `Telefon` rechnet seine Kennlinie mit mindestens 176,4 kHz: unter 88,2 kHz vierfach, bis unter 176,4 kHz zweifach, darüber einfach. Seine Latenz richtet sich danach: 9 Samples (0,2 ms bei 48 kHz), 8 oder 0. `Boxig` meldet 0.
* Die Spiegelungen liegen bei 88,2 und 176,4 kHz meist so tief wie bei 44,1 kHz, bei 96 und 192 kHz meist so tief wie bei 48 kHz. Einzelne Töne spiegeln 8 bis 13 dB stärker, etwa beim Megafon 2980 Hz mit -56,5 statt -65,6 dB (96 kHz).
* Vor der Kennlinie sitzt kein Tiefpass. Kräftiger Ultraschall am Eingang, etwa hinter einem Synth bei 192 kHz, spiegelt deshalb stärker in den Hörbereich als mit vierfacher Rate: Ein Ton bei 61 kHz mit -10 dBFS landet beim Funkgerät mit -25 statt -43 dBFS darin.
* `Telefon` braucht rund 1,2 % eines Kerns bei 48 kHz und 2,7 % bei 192 kHz (mit fester vierfacher Rate auf derselben Maschine 1,6 und 6,5 %). `Boxig` braucht bei 48 kHz rund 0,7 %.
* Bei `Wände` 100 % entstehen tiefe Löcher im Klang wie in einer echten Kiste.
* `Boxig` misst beide Seiten einzeln und senkt sie gemeinsam, das Stereobild bleibt stehen.
* Alle Werte stammen von Messungen an künstlichen Stimmen. Ein Hörtest mit echten Adlibs steht aus.
* Echozeiten stehen in ms, nicht im Takt. Das ist weiter offen (ADR 0066).
