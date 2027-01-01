//! Deutsch: Effekte und Instrumente (ADR 0102). Texte mit Werten stehen in `fx/msg.rs`.

use crate::i18n::FxKey as K;

mod msg;
pub(crate) use msg::msg;

pub(crate) fn text(key: K) -> &'static str {
    match key {
        K::ChainsEntry => "Ketten \u{2026}",
        K::TrackGone => "Die Spur gibt es nicht mehr",
        K::NothingToSave => "Hier ist kein Effekt zum Speichern",
        K::OneAutomationGone => "Eine Automation entfällt.",
        K::Copy => "Kopieren",
        K::Swap => "Tauschen",
        K::Move => "Verschieben",
        K::DragHint => "Ziehen: verschieben oder tauschen · Umschalt: kopieren",
        K::DetectRoot => "Grundton erkennen",
        K::OnTarget => "genau am Ziel",
        K::OnLimit => "genau an der Grenze",
        K::Loudness => "Lautheit",
        K::ShortTermHistory => "Kurzzeit Lautheit, letzte 60 s",
        K::Channels => "Kanäle",
        K::AllBands => "Alle Bänder",
        K::EchoTip => {
            "Setzt die Zeit einmal im aktuellen Tempo. Sie folgt dem Tempo nicht von selbst."
        }
        K::InTime => "Im Takt",
        K::Reset => "Zurücksetzen",
        K::Remove => "Entfernen",
        K::BandHint => {
            "Trennlinien, Bereich und Schwelle ziehen \u{b7} Umschalt: fein \u{b7} Doppelklick: Vorgabe \u{b7} Tab: nächstes Band"
        }
        K::ControlsPending => "Regler folgen, sobald die Engine den Effekt liefert (Spur A).",
        K::Off => "Aus",
        K::NoTrack => "Keine Spur",
        K::OwnNotes => "Eigene Noten",
        K::Octave => "Oktave",
        K::PluginsUnavailable => "Plugins sind nicht angebunden",
        K::Loading => "Lädt …",
        K::PluginResting => "Ruht, solange die Spur eingefroren ist",
        K::PluginCrashed => {
            "Abgestürzt, der Song läuft ohne das Plugin weiter. „Neu laden“ startet es mit dem letzten Zustand."
        }
        K::PluginReady => "Bereit",
        K::CloseWindow => "Fenster schließen",
        K::OpenWindow => "Fenster öffnen",
        K::Reload => "Neu laden",
        K::Before => "Vorher",
        K::Peaks => "Spitzen",
        K::EqHint => {
            "Ziehen: Frequenz und Gain · Rad oder Alt+Ziehen: Güte · Doppelklick: 0 dB · Rechtsklick: an/aus"
        }
        K::LiveTip => "Ohne Verzögerung zum Einsingen. Aus ist genauer, gut fürs Mischen.",
        K::ViewSimple => "Einfach",
        K::ViewAdvanced => "Erweitert",
        K::Reduction => "Absenkung",
        K::HoldValues => "Werte behalten",
        K::HoldValuesTip => "Start und Sprung beginnen keine neue Messung",
        K::Cancel => "Abbrechen",
        K::MeasureSong => "Ganzen Song messen",
        K::MeasureTip => "Misst den Song ohne Abspielen",
        K::BeforeLastChange => "vor der letzten Änderung",
        K::WholeSong => "Ganzer Song",
        K::WholeSongTitle => "GANZER SONG",
        K::PlayForHistory => "Song abspielen, dann steht hier der Verlauf",
        K::ShortTerm => "Kurzzeit",
        K::Momentary => "Momentan",
        K::OverLimit => "Über der Grenze",
        K::Distribution => "Verteilung",
        K::ShortTermLufs => "Kurzzeit in LUFS",
        K::MomentaryMax => "Momentan / Max",
        K::ShortTermMax => "Kurzzeit / Max",
        K::Range => "Spanne (LRA)",
        K::MeasuredOutput => "Gemessen am Ausgang, wie die exportierte Datei",
        K::MeasuredSlot => "Gemessen an diesem Platz der Spur",
        K::EnterName => "Bitte einen Namen eingeben",
        K::FactoryHeading => "Ab Werk",
        K::OwnHeading => "Eigene",
        K::NoneSaved => "Noch keine gespeichert",
        K::Overwrite => "Überschreiben",
        K::Delete => "Löschen",
        K::Replace => "Ersetzen",
        K::Save => "Speichern",
        K::Name => "Name",
        K::DropSample => "Audio Datei hierher ziehen oder wählen",
        K::SampleMissing => "Datei fehlt, die Spur bleibt still",
        K::NoFile => "Keine Datei",
        K::ChooseFile => "Datei wählen",
        K::OnlyPeaks => "senkt nur, was heraussticht",
        K::CreateMelodyTrack => "Lege eine MIDI Spur mit der Melodie an",
        K::MelodyRhythm => "Nur die Tonhöhe folgt, der Rhythmus bleibt wie gesungen",
        K::TrackMissing => "Spur fehlt, neu wählen",
        K::ChooseTrack => "Spur wählen",
        K::TuneTarget => "Ziel von Tune",
        K::TuneOwnNotes => "Eigene Noten in Tune",
        K::Sung => "Gesungen",
        K::Target => "Ziel",
        K::Deviation => "Abweichung",
        K::Correction => "Korrektur",
        K::NoVoice => "Noch keine Stimme zu hören",
        K::Detected => "Erkannt",
        K::Apply => "Übernehmen",
        K::NoProjectKey => "Das Projekt hat keine Tonart",
        K::MelodyNote => "Note der Melodie",
        K::AllowedNotes => "Erlaubte Noten",
        K::PadHint => "Ziehen: Tonhöhe und Formant · Umschalt: fein · Doppelklick: 0",
        K::AutoAdvanced => "Auto (Erweitert)",
        K::NoMatches => "Keine Treffer",
        K::Search => "Suchen",
        K::OwnPlugins => "Eigene Plugins",
        K::NoVendor => "Ohne Hersteller",
        K::Control => "Regler",
        K::On => "an",
        K::Frozen => "eingefroren",
        K::BandAll => "alles",
    }
}
