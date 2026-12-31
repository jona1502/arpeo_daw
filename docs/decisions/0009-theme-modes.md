# 0009 Theme Modi

## Kontext

Bisher gab es nur das dunkle Theme (siehe 0003). M1 Spur B verlangt ein helles Theme und Umschalten ohne Neustart.

## Entscheidung

* `ThemeMode { Dark, Light }` (Standard `Dark`) mit `toggled()`. `Theme::light()` hat dieselben Felder wie `Theme::dark()`, `Theme::for_mode(mode)` wählt aus.
* Es kamen keine neuen Theme Felder hinzu: Playhead, Taktschlag Rand, Meter Balken und Hover leiten ihre Farben aus `text`, `text_muted`, `border` und `accent` ab.
* Kontrast nach WCAG 2 in beiden Themes getestet: `text` gegen `background` mindestens 7.0, `text_muted` mindestens 4.5, `accent` mindestens 3.0. `background`, `surface` und `border` sind paarweise verschieden.
* Die Shell hält den Modus und reicht das Theme an Kinder weiter. Das Step Grid bekommt es über `set_theme(theme, cx)`.
* Umschalten per gpui Action `ToggleTheme` (`ctrl-shift-t`, Kontext `Shell`) und per Knopf rechts in der Statusleiste. Der Knopf zeigt den Modus, zu dem er wechselt: im dunklen Modus "Hell", im hellen "Dunkel".
* Der Start ist immer dunkel. `app` liest keine Umgebungsvariable.

## Folgen

* Die Wahl geht beim Beenden verloren. Persistenz kommt mit den Einstellungen in einem späteren Meilenstein.
* Neue Ansichten müssen alle Farben aus dem `Theme` lesen, nie fest verdrahten.

## Nachtrag: wählbare Akzentfarbe

Neben dem Modus ist der Akzent wählbar: `Accent { Orange, Green }`, Standard Orange. `Theme::new(mode, accent)` ersetzt nur `accent`, `on_accent` und `playhead`. Grün ist dunkel `#549893`, hell dunkler (`#2f7a74`). Bedeutungsfarben und Spurpalette bleiben gleich, `for_mode` liefert Orange. Die Wahl steht in den Einstellungen als zwei Farbfelder neben dem Theme und in `ui.conf` als `accent=orange|green`, fehlend oder unbekannt heißt Orange. Sie gilt wie der Modus sofort in allen offenen Fenstern.

Grün ist auch die erste Spurfarbe. Der Abspielkopf ist im dunklen Theme mit Grün deshalb eine hellere Abstufung, sonst verschwände er auf der Wellenform dieser Spur. Ein gewählter Clip bleibt am Rand erkennbar, weil der Akzent dort deutlich heller ist als der Rand nicht gewählter Clips (Test: Kontrast mindestens 2.0 auf jeder Spurfarbe, mit beiden Akzenten und Modi). Die Piano Roll markiert gewählte Noten mit `text`, unabhängig vom Akzent.
