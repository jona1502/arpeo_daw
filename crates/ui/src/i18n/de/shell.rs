//! Deutsch: Rahmen: Titelleiste, Menüs, Transportleiste, Meldungen der Shell.

use crate::i18n::{ShellKey, ShellMsg, plural};

pub(crate) fn text(key: ShellKey) -> &'static str {
    use ShellKey as K;
    match key {
        K::MenuFile => "Datei",
        K::MenuEdit => "Bearbeiten",
        K::MenuView => "Ansicht",
        K::MenuTrack => "Spur",
        K::MenuTools => "Werkzeuge",
        K::MenuSettings => "Einstellungen",
        K::OpenRecent => "Zuletzt benutzt",
        K::ClearRecent => "Liste leeren",
        K::PlayWaiting => "Lädt…",
        K::Pause => "Pause",
        K::RecordTip => "Aufnahme, Rechtsklick zum Vorzählen",
        K::PunchTip => "Nur der Loop Bereich wird aufgenommen, Klick schaltet aus",
        K::Bpm => "BPM",
        K::AutoBpm => "Auto BPM",
        K::AutoBpmNote => "Erkennt das Tempo beim Import. Dein eigenes gilt immer.",
        K::BpmForget => "Gemerkte Antwort zurücksetzen",
        K::RememberedDetect => "Gemerkt: immer erkennen",
        K::RememberedSkip => "Gemerkt: nie erkennen",
        K::Grid => "Raster",
        K::Snap => "Einrasten",
        K::SnapOnNote => "Clips und Noten rasten am Raster ein.",
        K::SnapOffNote => "Frei: kein Einrasten.",
        K::GridFree => "frei",
        K::SnapOff => "Aus",
        K::SnapBar => "Takt",
        K::SnapBeat => "Schlag",
        K::ClickVolume => "Lautstärke",
        K::ClickAccent => "Akzent auf der Eins",
        K::CountInHint => "Vorzählen: Rechtsklick auf den Aufnahme Knopf",
        K::CountInQuestion => "Vor der Aufnahme zählen?",
        K::CountInPlay => "Auch beim Abspielen",
        K::CountInOff => "Aus",
        K::CountInBeats => "3 2 1",
        K::CountInOneBar => "1 Takt",
        K::CountInTwoBars => "2 Takte",
        K::MeterClipped => "Eingang übersteuert, am Gerät leiser drehen (Klick setzt zurück)",
        K::MeterSilent => "Eingangspegel: kein Signal",
        K::MeterLevel => "Eingangspegel",
        K::StatusNoAudioClip => "Kein Audio Clip mit Datei gewählt",
        K::StatusTempoChanged => "Tempo inzwischen geändert, Clips bleiben, wo sie liegen",
        K::StatusNoChords => "Keine sicheren Akkorde zu übernehmen",
        K::StatusEstimatingTempo => "Tempo des Clips wird geschätzt…",
        K::StatusFilesToTempo => "Neue Dateien werden ans Tempo angepasst…",
        K::StatusLoopsFit => "Loops passen schon zum Projekt Tempo",
        K::StatusDetectingBar => "Takt wird erkannt…",
        K::StatusPunchOn => {
            "Punch an: die Aufnahme läuft durch, der Clip gilt nur im Schleifenbereich"
        }
        K::StatusPunchOff => "Punch aus",
        K::StatusPianoRollInBeat => "Die Piano Roll ist im Editor der Beat Seite offen",
        K::StatusPadPlaying => "Aufnahme geht nicht, solange ein Scratch Pad spielt",
        K::StatusStillSaving => "Erst wird noch gespeichert",
        K::StatusNothingArmed => "Keine Spur scharf, es wird nichts aufgenommen",
        K::StatusRecordMasterOn => {
            "Aufnahme nimmt den Master auf, Clip auf neuer Spur \"Resample\""
        }
        K::StatusRecordMasterOff => "Aufnahme nimmt wieder vom Eingang auf",
        K::StatusLoggerOff => "Audio Logger ist aus, in den Einstellungen unter Audio einschalten",
        K::StatusSavingLog => "Letzte Minuten werden gesichert ...",
        K::StatusTakeOtherProject => {
            "Aufnahme ohne Clip, ein anderes Projekt ist offen. Die Datei bleibt"
        }
        K::StatusTakeNotPlaying => {
            "Aufnahme ohne Clip: die Wiedergabe lief noch nicht, die Datei bleibt"
        }
        K::Inspector => "Inspektor",
        K::GroupPianoRoll => "Piano Roll",
        K::GroupTimeline => "Zeitleiste",
        K::GroupTrackList => "Spurliste",
        K::GroupBeat => "Beat",
        K::GroupBrowser => "Browser",
        K::GroupHistory => "Verlauf",
        K::GroupInserts => "Insert Effekte",
        K::GroupMixer => "Mixer",
        K::GroupFullMixer => "Mixer im Vollbild",
        K::GroupMouse => "Maus",
        K::GroupEffectWindow => "Effektfenster",
    }
}

pub(crate) fn msg(msg: ShellMsg<'_>) -> String {
    match msg {
        ShellMsg::DetectingTempo { name } => format!("Tempo wird erkannt: {name}"),
        ShellMsg::MovedClipsStay { count: 1 } => {
            "Ein verschobener Clip bleibt, wo er liegt".to_owned()
        }
        ShellMsg::MovedClipsStay { count } => {
            format!("{count} verschobene Clips bleiben, wo sie liegen")
        }
        ShellMsg::OwnTempoStays { found, own } => format!("{found}, dein Tempo {own} BPM bleibt"),
        ShellMsg::StemsStretch { count, bpm } => {
            let stems = plural(count, "Stem wird", "Stems werden");
            format!("{count} {stems} gemeinsam auf {bpm} BPM gedehnt…")
        }
        ShellMsg::LogSaved { name } => format!("Mitschnitt gesichert: {name}"),
        ShellMsg::TimeSignature { signature } => format!("Taktart {signature}"),
        ShellMsg::RecordFailed { why } => format!("Aufnahme fehlgeschlagen: {why}"),
        ShellMsg::TempoDetected { bpm, name } => format!("Tempo erkannt: {bpm} BPM ({name})"),
        ShellMsg::NoTempo { names } => format!("Kein Tempo erkannt: {names}"),
        ShellMsg::MissingRecent { name } => format!("{name} (fehlt)"),
    }
}
