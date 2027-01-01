# 0101 Ein Einstellungsfenster mit Reitern

Einstellungen lagen an vielen Orten: "Einstellungen" und "Audio Einstellungen" als zwei Fenster, die Kürzelübersicht als drittes, Einträge im Menü Tools und View, Metronom und Vorzähler nur in Popups der Transportleiste, die Ansicht der Spurliste nur in deren Kopf. Der Nutzer will das aufgeräumt. Status: Wunsch des Nutzers, umgesetzt. Ersetzt die Abschnitte "Fenster" und "Aufruf" von [0020](0020-settings-window.md) und "Fenster" von [0013](0013-audio-settings.md).

## Entscheidung

* **Menü.** Rechts neben Tools steht "Settings" mit je Reiter einem Eintrag. Aus Tools verschwinden "Audio Einstellungen", "Einstellungen" und "Tastenkürzel anzeigen", aus View "Theme umschalten" (Befehl und Kürzel bleiben). "Nach Updates suchen" ist eine Handlung und bleibt in Tools.
* **Ein Fenster** mit fester Größe 860 mal 640 (bei weniger Platz niedriger), Suche oben, Reiter links: General, Appearance, Audio, MIDI, Editing, Recording, Plugins, Shortcuts. Nur der Inhalt scrollt. Reiter und Verzeichnis der Suche stehen in `ui::settings_tabs`, neue Texte in dessen Modul `text`.
* **Wiederverwendet** statt neu gebaut: `AudioSettings` (Seiten Audio und MIDI teilen sich Auswahl und "Anwenden") und die Kürzelübersicht (`ShortcutsPage`). Die Einzelfenster entfallen, jeder frühere Aufruf springt auf seinen Reiter.
* **Neu im Fenster**, bisher nur verstreut: Vorzähler, Metronom Lautstärke und Akzent, "Noten anhören", "Alle Regler in Effektfenstern", Übersichtsleiste, Spalten oder Seitenleiste und die Spalten der Spurliste, die Liste der MIDI Zuweisungen mit "Lösen". Die bisherigen Orte bleiben als Schnellzugriff.
* **Tastatur.** Strg+, öffnet auf dem zuletzt benutzten Reiter (für die Sitzung gemerkt) und schließt, F1 öffnet Shortcuts. Tab und Umschalt+Tab gehen durch Suche, Reiter und Felder, auch die Auswahlfelder. Escape leert zuerst die Suche, dann schließt es.
* **Aufnahme.** "Anwenden" für Audio und MIDI ist während einer Aufnahme gesperrt. Bisher ging es und hätte den laufenden Take gestört.

## Folgen

Enter wendet die Audio Auswahl nicht mehr an, "Anwenden" ist ein Knopf mit Tabstopp. Ein Klick neben das Fenster schließt jetzt auch auf dem Reiter Audio, eine nicht angewendete Auswahl verfällt dabei. Die Geräte werden erst abgefragt, wenn der Reiter Audio oder MIDI zu sehen ist.
