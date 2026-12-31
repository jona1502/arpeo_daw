# 0081 MIDI Aufnahme auf scharfe Spuren (Vorschlag)

Status: Vorschlag. `ui` und `app` ändern sich, `model` und `protocol` bleiben unberührt. Baut auf [0027](0027-aufnahme-vom-eingang.md), [0044](0044-midi-erfassen.md) und [0045](0045-live-noten-und-midi-eingang.md) auf.

## Problem

Der Aufnahme Knopf verlangte eine scharfe Audio Spur. Ein MIDI Keyboard wurde nur nachträglich über "MIDI erfassen" zu einem Clip.

## Entscheidung

* **Wer nimmt auf.** Jede scharfe MIDI Spur bekommt alle live gespielten Noten (MIDI Eingang und Tastaturklavier), gleichzeitig mit den Audio Spuren oder der Master Aufnahme. Die Meldung "Keine Spur scharf" erscheint nur, wenn weder eine Audio noch eine MIDI Spur scharf ist. Angehörte Noten der Piano Roll zählen nicht.
* **Wer klingt.** Ist mindestens eine MIDI Spur scharf, spielen MIDI Eingang und Tastaturklavier alle scharfen MIDI Spuren, sonst wie in ADR 0045. Die Engine bekommt je Spur ein Ereignis, `protocol` braucht dafür nichts. Die app hält die Ziele als Bits in Atomics (512 Spuren), der MIDI Callback sperrt dafür nicht. Eine Spur, die aus den Zielen fällt, klingt mit der nächsten gespielten Note oder dem Loslassen aus. Angehörte Noten der Piano Roll bleiben auf deren Spur.
* **Zeit und Latenz.** Eine Note trägt ihre Ankunftszeit (`Instant`): beim MIDI Eingang aus dem MIDI Thread, beim Tastaturklavier vom Tastendruck. Die Oberfläche legt bei jedem Takt eine Probe der gehörten Position ab und rechnet von dort mit dem Tempo zurück (`song/position_trail.rs`): über das Schleifenende hinweg in den alten Durchgang, vor dem Start in den Stand, vor der Pause in die laufende Zeit. "MIDI erfassen" nutzt dieselbe Zeit. Die Position ist schon die gehörte: die app zieht von der Engine Position die Laufzeit bis zum Ohr ab (Engine, Block und Treiber, `latency.rs`). Wer im Takt zu dem spielt, was er hört, landet damit im Takt. Ein zweiter Abzug hier wöge die Latenz doppelt.
* **Vorzähler.** Solange die Position steht (Vorzähler, Laden), wird nichts aufgenommen. Eine Taste, die in den Start hinein gehalten wird, beginnt dort. Eine höchstens 100 ms vor dem Start angeschlagene und schon losgelassene Note fällt auf die Eins.
* **Punch** kürzt jede Note auf den Bereich, wie beim Audio Clip. **Loop** legt alle Durchgänge übereinander in denselben Clip.
* **Keine hängenden Noten.** Gehaltene Noten enden beim Stopp, bei Pause, am Schleifenende, bei einem Sprung dort, wo sie waren. Jede Note ist mindestens ein 1/128 lang.
* **Wachsender Clip.** Während der Aufnahme zeigt die Zeitleiste den Clip, wie er würde. Er ist nur Anzeige: ein Edit während der Aufnahme baute den Plan neu und bräche klingende Stimmen ab. Ohne Note erscheint keiner und es entsteht keiner.
* **Vorhandene Clips.** Liegt im Bereich der Aufnahme schon ein MIDI Clip der Spur, wird er zum Ziel: er behält Kennung, Name und Farbe, wächst bei Bedarf und bekommt die neuen Noten dazu. Liegen dort mehrere, werden sie zu einem vereint. Ein Clip darüber verdeckte die alten Noten. Was ein alter Clip abgeschnitten hatte, erklingt durch das Wachsen nicht wieder, das Rückgängig bringt ihn samt diesen Noten zurück. Ohne Überschneidung entsteht ein neuer Clip "Aufnahme" in ganzen Takten.
* **Ein Schritt für Rückgängig.** Die MIDI Clips liegen sofort beim Stopp. Die Audio Clips kommen erst, wenn die Datei gelesen ist, und werden dann mit dem MIDI Schritt zusammengefasst, solange seither nichts anderes geschah.
* **Tastaturklavier.** Nehmen scharfe MIDI Spuren auf, schreibt es nicht zusätzlich in den offenen Clip. Ohne scharfe MIDI Spur bleibt das wie bisher.

## Folgen

Gespieltes landet ohne Umweg im Clip. Die Historie kann zwei Schritte nachträglich zu einem zusammenfassen, weil die Audio Clips einer Aufnahme erst später kommen.

## Offen

* Die Laufzeit vom Anschlag bis zur Ankunft (Gerät, USB, Tastatur Ereignisse des Systems) ist nicht abgezogen, die Zeitmarken von `midir` bleiben ungenutzt.
* Frühere Durchgänge einer Loop Aufnahme erklingen erst nach dem Stopp.
* Pitchbend und Controller werden nicht aufgenommen, das Modell kennt sie nicht.
