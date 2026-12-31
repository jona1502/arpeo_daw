# 0085 Clips verbinden und in neue Spur rendern

Status: angenommen. Berührt weder `model` noch `protocol`.

Zerschnittene Clips sollen wieder einer werden können, und eine Spur samt Effekten soll sich als Audio festhalten lassen. Einen zweiten Render Weg neben Einfrieren (ADR 0043) und Export (ADR 0054) soll es nicht geben.

## Entscheidung

* **Ein Render Weg.** Gerendert wird wie beim Einfrieren: vom Songanfang an, nach den Inserts, vor Fader und Pan, Latenz ausgeglichen. Vorn wird am Sample des ersten Clips abgeschnitten. Der Ausklang endet nach der Stille des Exports (2,5 s), damit lange Echos nicht reißen. Die Datei liegt in `Audio Files` wie eine Aufnahme und überschreibt nie eine vorhandene.
* **Clips verbinden** (mehrere gewählte Clips einer Spur):
  * MIDI: ein Clip mit allen hörbaren Noten, Lücken bleiben.
  * Audio ohne Rendern, wenn die Teile dieselbe Quelle, denselben Gain und dasselbe Warp haben, lückenlos liegen, der Versatz passt (in Ticks und auf 1 ms in Sekunden) und an den Nähten keine Blende sitzt.
  * Sonst trocken gerendert, ohne Inserts: Clip Gain, Blenden, Überblendungen und Warp stecken in der Datei.
* **In neue Spur rendern** (Clips oder Spur): neue Audio Spur direkt darunter mit Fader, Pan, Solo, Ausgang, Sends und der Automation davon. Das Original bleibt unverändert, seine Spur wird stumm geschaltet. Eine Mute Automation des Originals wird dabei ausgeschaltet, sonst höbe sie das Stummschalten wieder auf.
* **Ein Render zur Zeit**, im Hintergrund mit Fortschritt und "Abbrechen". Ändern sich währenddessen die Clips, die Spur, das Tempo oder die Regler ihrer Effekte, wird die Datei verworfen und gemeldet, das Projekt bleibt, wie es ist. Jedes Ergebnis ist ein Undo Schritt.

## Folgen

* Wer nur einen Teil der Clips in eine neue Spur rendert, hört die übrigen Clips der Spur nicht mehr, weil die ganze Spur stumm ist.
* Spuren mit Sidechain oder weiteren Plugin Ausgängen lassen sich nicht rendern, wie beim Einfrieren. Hört ein anderer Effekt per Sidechain auf die Originalspur, gilt für ihn jetzt eine stumme Spur.
* Die Dateien bleiben nach einem Undo auf der Platte, wie Aufnahmen auch.
* Der Master (Inserts, Pegel) ist nie in der Datei.
* Änderungen am Zustand eines externen Plugins während des Renderns werden nicht erkannt.
