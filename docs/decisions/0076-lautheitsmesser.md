# 0076 Lautheitsmesser

Status: angenommen. Berührt weder `model` noch `protocol`. Baut auf der Master Lautheit ([0004](0004-engine-link.md), Nachtrag), den Studio Effekten ([0066](0066-studio-effekte.md)), den Effektfenstern ([0070](0070-tune-fenster.md)) und dem Export ([0054](0054-export.md)) auf.

Wer einen Song herausgibt, muss seinen wirklichen größten Pegel und seine Lautheit kennen. Der Master zeigt beides klein, ohne Ziel, ohne Stelle im Song und nur für die laufende Wiedergabe. Der Effekt `Loudness` misst auf jeder Spur und auf dem Master.

## Entscheidung

### Messen

* **Außerhalb des Audio Threads.** Der Effekt lässt das Signal bitgleich durch, ohne Latenz, auch beim Einsetzen, im Bypass und beim Entfernen. Er kopiert seine Frames in einen Ring, der vorhandene Messthread der `app` rechnet. Eine eigene Rechnung im Audio Thread mit festem Histogramm ginge auch. Sie stünde aber neben ebur128, und zwei Rechnungen zeigen früher oder später zwei Zahlen.
* **Eine Messung für alles.** `analysis::LiveLoudness` misst den Master, jeden Platz und den ganzen Song. Neu sind Maxima, Lautheitsspanne, Werte je Kanal, Sample Peak, PLR, PSR und die Verteilung.
* **True Peak immer vierfach überabgetastet.** ebur128 nimmt ab 96 kHz nur das Doppelte und bei 192 kHz gar nichts. Sein Filter rechnet in Samples, deshalb läuft der True Peak in einer zweiten Instanz, die immer 48 kHz nennt.
* **Feine Schritte.** Die größte Momentan Lautheit wird alle 10 ms gesucht, die größte Kurzzeit Lautheit alle 50 ms. Mit den üblichen 100 ms läse ein kurzer Anschlag bis zu 0,6 dB zu leise.
* **Ring nur, wenn jemand misst.** Die Brücke verlangt ihn mit `CommandSender::collect_meters`. Export, Bounce und Einfrieren bauen den Effekt ohne Ring.
* **Stelle im Song.** Neben den Frames läuft ein kleiner Ring mit Marken: welches Frame an welchem Tick klingt, mit der Latenz des ganzen Wegs davor. Eine Marke entsteht nur bei Start, Stop, Sprung, Schleifen- und Songende und Tempowechsel, mitten im Block mit ihrem Versatz.
* **Stille.** Ein Messer ändert nichts, auch nicht, wann eine Kette einschläft: er hält keine wach, sonst liefen etwa LFOs davor in Pausen weiter. Kommt während der Wiedergabe ein Stück nicht an, schreibt der Audio Thread dafür Stille in den Ring. Nur er kennt die Zahl der Frames genau, der Messthread hat für einen Platz keine eigene Uhr. Im Bypass gibt es auch keine Stille.

### Auf dem Master zählt der Ausgang

* Ein Messer auf dem Master zeigt nicht seinen Platz, sondern den Ausgang hinter allen Effekten, dem Begrenzer und der Master Lautstärke. Nur diese Zahl steht so auch in der exportierten Datei.
* Die Master Lautstärke der Brücke legt der Messthread mit derselben Stufe auf wie der Audio Callback. Damit zählt sie auch in den Anzeigen am Master Kanal und im Metering mit, anders als bisher (0004).

### Fenster

* **Einfach.** Der größte True Peak als große Zahl, rot über der Grenze, bis zum Zurücksetzen. Daneben Integrated mit Ampel: grün bis 1 dB neben dem Ziel, gelb bis 3 dB, sonst rot. Beide Karten sagen, wie viel dB fehlen oder zu viel sind.
* **Erweitert.** Dazu der Verlauf über dem Song mit Kurzzeit und Momentan, die Verteilung auf derselben Skala und alle übrigen Werte.
* **Markierungen** stehen, wo der True Peak über der Grenze lag. Ein Klick springt dorthin. Dieser Sprung setzt nichts zurück, sonst löschte er die Markierung, auf die man geklickt hat.
* **Grenze.** Verglichen werden die gerundeten Zahlen: Was als -1,0 dasteht, ist bei einer Grenze von -1,0 nicht rot.

### Vorgaben

| Vorgabe | Ziel | Grenze |
| --- | --- | --- |
| Streaming | -14 LUFS | -1 dBTP |
| Streaming laut | -9 LUFS | -1 dBTP |
| Rundfunk | -23 LUFS | -1 dBTP |
| Eigene | Regler "Lautheit" | Regler "Grenze" |

* Die Regler heißen für immer 0 Vorgabe, 1 Lautheit, 2 Grenze, 3 Werte behalten. "Lautheit" und "Grenze" gelten nur bei "Eigene".

### Zurücksetzen

* Start aus dem Stop und ein Sprung in der Wiedergabe beginnen eine neue Messung. Stop lässt die Werte stehen, auch wenn er den Kopf an den Start zurückholt. Dasselbe gilt für die Anzeige am Master, dort löschte dieser Sprung bisher die Werte.
* "Werte behalten" schaltet das ab. Der Knopf "Zurücksetzen" gilt immer, auch im Bypass, dort leert er das Fenster. Sonst bleiben im Bypass die letzten Werte stehen. Steht "Werte behalten" bei einem Messer auf dem Master, behält auch der Master Kanal seine Werte, es ist dieselbe Messung.

### Ganzen Song messen

* Rendert den Mix im Hintergrund auf dem Weg des Exports, vom Anfang bis zum Ende des Ausklangs, mit der Rate der laufenden Engine, auch bei 88,2, 176,4 und 192 kHz, die keine Datei anbietet. Er misst ihn, statt ihn zu schreiben. Abbrechen geht jederzeit. Lehnt ein Plugin dabei seine Kabel ab, steht das wie beim Export in der Meldung.
* Das Ergebnis nennt den größten True Peak, seine Stelle und Integrated. Ändert sich danach das Projekt, ein Regler oder der Master, steht "vor der letzten Änderung" daneben.
* Auch auf einer Spur misst der Knopf den ganzen Mix.

## Messung

Künstliche Signale, Abweichung vom Sollwert:

| Rate | LUFS, Schlagzeug | True Peak, Schlagzeug | True Peak, Prüftöne |
| --- | --- | --- | --- |
| 44,1 kHz | +0,004 LU | -0,014 bis +0,005 dB | -0,033 bis +0,015 dB |
| 48 kHz | 0,000 LU | +0,002 bis +0,004 dB | -0,033 bis +0,015 dB |
| 96 kHz | -0,001 LU | +0,002 bis +0,003 dB | -0,033 bis +0,015 dB |
| 192 kHz | +0,004 LU | -0,001 bis 0,000 dB | -0,033 bis +0,015 dB |

* "Schlagzeug" ist ein Signal aus Schlägen, Rauschen und Pausen. Der Sollwert kommt aus einer eigenen Rechnung nach BS.1770 und einer 16fach dichten Suche nach der Spitze. Die Prüftöne liegen bei einem Viertel bis einem Achtel der Rate und verfehlen die Spitze mit ihren Abtastwerten um bis zu 3 dB.
* Die nachgebildeten Fälle aus EBU Tech 3341 (Lautheit ±0,1 LU, True Peak +0,2/-0,4 dB) und 3342 (Spanne ±1 LU) bestehen. Nicht nachgebildet sind die Fälle mit fünf Kanälen und mit echten Aufnahmen. Die Größe der Stücke ändert nichts am Ergebnis.
* Derselbe Song über die Anzeige am Master, über "Ganzen Song messen" und aus der exportierten Datei: LUFS auf 0,1 LU, True Peak auf 0,02 dB, die Stelle auf 20 ms gleich.

* Gegen `analysis::loudness`, die Messung für Dateien, an einer aus dem Programm exportierten WAV (32 s, 48 kHz): Integrated -19,655 und -19,660 LUFS, größte Kurzzeit auf 0,004 LU, Spanne auf 0,01 LU, True Peak und Sample Peak gleich. An Prüftönen von 44,1 bis 192 kHz liegen beide bei Integrated bis 0,05 LU auseinander (Histogramm). Bei 192 kHz liest `analysis::loudness` den True Peak eines Prüftons um 3 dB zu leise, weil ebur128 dort nicht mehr überabtastet, der Messer nicht.

## Rechenzeit

Anteil eines Kerns je Sekunde Ton, gemessen im Release Bau auf einem geteilten, voll ausgelasteten 4 Kern Rechner (bester von mehreren Läufen), also eher zu hoch.

| Rate | Audio Thread, je Messer | Messthread, je Messer |
| --- | --- | --- |
| 48 kHz | rund 0,05 % | 1,4 % |
| 96 kHz | nicht gemessen | 2,5 % |
| 192 kHz | rund 0,05 % | 4,9 % |

* Der Audio Thread kopiert nur in den Ring. Seine Werte liegen nahe am Rauschen der Messung.
* Die Kurzzeit Lautheit kommt aus den Schritten und ist höchstens 40 ms alt. Sie je Abfrage neu zu summieren kostete bei 192 kHz mehr als alles andere zusammen.

## Folgen

* Was im Ring lag, als zurückgesetzt wurde, zählt mit, wie beim Master höchstens 20 ms und ein Puffer des Geräts.
* Jeder Messer auf einer Spur braucht rund 0,5 MB für den Ring. Sobald es einen gibt, misst der Thread auch den Master.
* Zieht der Effekt in einen anderen Platz um, beginnt seine Messung neu. Eine neue Engine (andere Rate, anderes Gerät, Neustart eines hängenden Streams) beginnt immer neu, auch mit "Werte behalten".
* Auf einer eingefrorenen Spur misst nichts, ihre Effekte laufen nicht.
* In einer Schleife zeigt der Verlauf die Lautheit des letzten Durchgangs und die größte Spitze aller Durchgänge.
* Integrated ist auf 0,1 LU genau (Histogramm), dafür kostet eine lange Sitzung keinen Speicher.
* Die Messung des Songs hält den ganzen Mix im Speicher, wie der Export. Eine Datei mit 16 oder 24 Bit kappt, was über 0 dBFS liegt, etwa bei einer Master Lautstärke über 0 dB. Der Messer zeigt den Wert davor.
* Nach Stop gibt es auf einer Spur keine Stille mehr: Momentan und Kurzzeit bleiben dort beim letzten Stand stehen.
* Nach Stop laufen Ausklang und Blende noch in die Messung. Integrated kann dabei um bis zu 0,1 LU sinken, nach nur wenigen Sekunden Wiedergabe auch mehr.
* Dicht unter der halben Rate liest auch die vierfache Abtastung zu wenig, bei weißem Rauschen rund 0,5 dB, bei einem Ton von 20 kHz und 44,1 kHz im schlimmsten Fall ebenso.
