# 0102 Englisch als Standard, Deutsch umschaltbar

Die Oberfläche war deutsch mit englischen Menünamen, die Texte standen fest im Code. Der Nutzer will Englisch als Standard und Deutsch zur Wahl. Status: Wunsch des Nutzers, Rahmen umgesetzt, die übrigen Bereiche folgen.

## Entscheidung

* **Eigenes Modul `ui::i18n`**, keine Abhängigkeit. Zwei ähnliche Sprachen, die Vollständigkeit prüft der Compiler. Fluent erst, wenn externe Übersetzer oder Sprachen mit vielen Mehrzahlformen kommen.
* **Standard Englisch.** Ohne `language=` in `ui.conf` gilt Englisch, die Sprache des Systems zählt nicht. Wer aktualisiert, sieht Englisch.
* **Umschalter** "Language / Sprache" im Reiter General, "English" und "Deutsch" werden nie übersetzt. Er wirkt sofort in allen Fenstern (`refresh_windows`) und steht als `language=en` oder `de` in `ui.conf`.
* **Gespeichert und verglichen werden Kennungen, übersetzt wird beim Zeichnen.** Effekt- und Reglernamen, Wahlwerte, Preset- und Ordnernamen, Befehls- und Kontext Kennungen und der Name "Unbenannt" in der Projektdatei ändern sich nie. Im Zustand stehen Schlüssel oder Werte statt fertiger Sätze. Eine Meldung der Titelleiste, die schon steht, bleibt in ihrer Sprache.
* **Zahlen** über `i18n::decimal` oder `i18n::localize`: Englisch Punkt, Deutsch Komma, auch Tempo und Abtastrate. Gespeichert wird mit Punkt, Eingaben nehmen beides. Daten und Zeiten bleiben wie sie sind.
* **Befehlssuche** und Suche der Einstellungen finden die Titel beider Sprachen.
* **Deutsch heißt auch deutsche Menünamen** (Datei, Bearbeiten, Ansicht, Spur, Werkzeuge, Einstellungen). Bei langen Namen und einem Fenster unter 1400 Pixeln rücken sie zusammen.
* Begriffe in beide Richtungen nach dem Glossar: Spur/Track, Platz/Slot, Dehnen/Stretch, Einfrieren/Freeze, Vorzähler/Count-in, Mithören/Monitoring, Takt/Bar, Raster/Grid, Einrasten/Snap, Strg/Ctrl, Umschalt/Shift, Entf/Del.

## Aufbau

```
i18n/mod.rs            Lang, current, set, decimal, localize, plural
i18n/keys/<bereich>.rs Schlüssel als Enum, Texte mit Werten als …Msg
i18n/en/<bereich>.rs   match ohne `_`
i18n/de/<bereich>.rs   match ohne `_`
```

| Bereich | Inhalt | Paket |
|---|---|---|
| `common`, `shell`, `commands`, `shortcuts`, `settings`, `update` | Rahmen | P1 |
| `fx` | Effekte, Instrumente, Presets, dazu `effect_label`, `knob_label`, `choice_label` | P2 |
| `song` | Song Seite, Zeitleiste, Mixer, Piano Roll | P3 |
| `windows` | Fenster und Dialoge der Shell | P4 |
| `core` | Fehler der unteren Schichten und der app (`CoreMsg`) | P5 |

## Untere Schichten und app

* `model`, `io`, `engine`, `plugins` und `analysis` kennen `ui` nicht. Ihr `Display` ist Englisch für Logs. `dsp` bleibt unverändert, seine Namen sind Kennungen.
* Was der Nutzer davon liest, entsteht in `app/src/error_text.rs` aus der Art des Fehlers, Gründe für gesperrte Ausgänge in `i18n::route_error`.
* Plugin Prozess und Scanner schicken weiter Sätze, kein Protokollumbau. Feste Gründe stehen in `plugins::reason` und werden übersetzt. Gründe mit Werten, Angaben des Betriebssystems, Gründe des Scanners (sie stehen im Plugin Cache) und JSON Fehler bleiben Englisch.
* `app` schreibt seine Texte als `CoreMsg`. Ohne `gui` bindet `app/src/i18n.rs` die Dateien `keys/core.rs` und `en/core.rs` direkt ein: die Crate baut ohne `ui`, Englisch steht nur einmal da. Beide Dateien dürfen deshalb von nichts sonst abhängen.
* Reine Zeilen für Terminal und Log sind Englisch und stehen im Code, ebenso `daw` und `render`.

## Einen Text hinzufügen

1. In `keys/<bereich>.rs` eine Variante eintragen.
2. In `en/<bereich>.rs` und `de/<bereich>.rs` je einen Arm ergänzen. Fehlt er, baut die Crate nicht. In leeren Dateien wird aus `match key {}` ein `match key { FxKey::Neu => "…", }`.
3. Beim Zeichnen `FxKey::Neu.t()` benutzen, nicht beim Anlegen eines Zustands.

Texte mit Werten sind Varianten eines `…Msg` mit Feldern (Vorbild `ShellMsg` in `keys/shell.rs`): `msg(…) -> String` je Sprache, ohne `..`, Mehrzahl über `plural`, Zahlen über `decimal`. Ein neuer Typ bekommt `text_in` und `text` wie dort.

## Schutztest

`crates/ui/tests/i18n_guard.rs` verbietet sichtbare Texte außerhalb der Tabellen. Noch nicht umgestellte Dateien stehen je Paket in `tests/i18n_offen/<paket>.txt` mit ihrer Anzahl, sie darf nur sinken. Kennungen, die wie Text aussehen, stehen in `tests/i18n_ids/<paket>.txt`. Nach P5 sind die Listen in `i18n_offen` leer.

`I18N_GUARD_PRINT=1 cargo test -p rustdaw-ui --test i18n_guard -- --nocapture` zeigt die Funde.

Tests, die deutsche Texte prüfen, wählen die Sprache selbst: `let _lang = i18n::scoped(Lang::De);`. Das gilt nur für den Thread des Tests.

## Folgen

Bis P3 fertig ist, mischt die englische Oberfläche Deutsch auf der Song Seite. Meldungen, die als fertiger Satz im Zustand stehen (Plugin, Update, Clip laden), behalten die Sprache, in der sie entstanden sind. Neue Texte gehören ab jetzt in die Tabellen.
