//! Deutsch: Updater.

use crate::i18n::{UpdateKey, UpdateMsg};

pub(crate) fn text(key: UpdateKey) -> &'static str {
    use UpdateKey as K;
    match key {
        K::TitleSignature => "Update verworfen: Signatur ungültig",
        K::TitleManual => "Bitte einmal von Hand installieren",
        K::TitleFailed => "Update nicht möglich",
        K::DetailSignature => {
            "Die Datei stammt nicht nachweislich vom Arpeo Projekt oder wurde verändert. Sie wird nicht installiert, deine jetzige Version bleibt unverändert."
        }
        K::DetailOffline => {
            "Keine Verbindung zu GitHub. Prüfe deine Internetverbindung und versuche es noch einmal."
        }
        K::DetailRateLimited => {
            "GitHub nimmt gerade keine Anfragen von hier an. Versuche es später noch einmal."
        }
        K::DetailCancelled => "Abgebrochen.",
        K::DetailDiskFull => "Nicht genug freier Speicherplatz für das Update.",
        K::DetailReadOnly => {
            "Arpeo darf seinen Programmordner nicht beschreiben. Lade die neue Version von https://github.com/jona1502/arpeo_daw/releases und installiere sie selbst."
        }
        K::Disabled => "Updates sind aus.",
        K::BlockRecording => "Erst die Aufnahme stoppen",
        K::BlockPlaying => "Erst die Wiedergabe stoppen",
        K::BlockPendingTake => "Erst wird noch die Aufnahme eingelesen",
        K::BlockExport => "Erst den Export abschließen oder abbrechen",
        K::BlockJob => "Erst läuft noch ein Import, Dehnen oder Einfrieren",
        K::BlockSaving => "Erst wird noch gespeichert",
        K::AlreadyLoading => "Das Update wird schon geladen",
        K::AlreadyChecking => "Die Suche läuft schon",
        K::Checking => "Suche nach Updates …",
        K::UpToDateTitle => "Arpeo ist aktuell",
        K::Loaded => "Update geladen, oben „Neu starten“",
        K::DownloadCancelled => "Download abgebrochen",
        K::QuestionTitle => "Beim Start nach Updates suchen?",
        K::QuestionDetail => {
            "Bei der Suche fragt Arpeo bei GitHub nach neuen Versionen. GitHub sieht dabei deine IP-Adresse und den Zeitpunkt; Arpeo sendet keine Kennung und keine Nutzungsdaten."
        }
        K::QuestionYes => "Ja, suchen",
        K::QuestionNo => "Nein",
        K::Cancelling => "Wird abgebrochen …",
        K::Restart => "Neu starten",
        K::Available => "Update verfügbar",
        K::Downloaded => "Update geladen",
        K::Later => "Später",
        K::Skip => "Version überspringen",
        K::Download => "Herunterladen und installieren",
        K::Notes => "Neuerungen",
        K::RestartNote => "Zum Installieren startet Arpeo neu und öffnet dasselbe Projekt wieder.",
        K::Installing => "Update wird installiert …",
        K::RestartAnyway => "Trotzdem neu starten",
    }
}

pub(crate) fn msg(msg: UpdateMsg<'_>) -> String {
    use UpdateMsg as M;
    match msg {
        M::MissingTool { name } => {
            format!("Das Programm „{name}“ fehlt. Installiere es und versuche es noch einmal.")
        }
        M::ManualInstall { version } => format!(
            "Version {version} lässt sich nicht aus Arpeo heraus installieren. Lade sie von \
             https://github.com/jona1502/arpeo_daw/releases, entpacke sie und führe install.sh \
             aus. Projekte und Einstellungen bleiben erhalten."
        ),
        M::UpToDate { version } => format!("Version {version} ist die neueste."),
        M::Mark { version } => format!("Update {version}"),
        M::Progress { percent } => format!("Update {percent} %"),
        M::VersionReady { version } => format!("Version {version} ist geladen"),
        M::Headline {
            version,
            size,
            current,
        } => format!("Arpeo {version} · {size} (jetzt {current})"),
        M::NewFormat { version } => format!(
            "Neues Projektformat: Projekte, die Version {version} speichert, kann deine jetzige \
             Version nicht mehr öffnen."
        ),
    }
}
