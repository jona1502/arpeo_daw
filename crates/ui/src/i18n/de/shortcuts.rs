//! Deutsch: Zeilen der Kürzelübersicht, je Kürzel und Beschreibung.

use crate::i18n::ShortcutKey;

pub(crate) fn text(key: ShortcutKey) -> (&'static str, &'static str) {
    use ShortcutKey as K;
    match key {
        K::PrDelete => ("Entf / Rücktaste", "Gewählte Noten löschen"),
        K::PrQuantize => ("Q", "Gewählte Noten quantisieren"),
        K::PrQuantizeDialog => (
            "Strg+Q / Umschalt+Q",
            "Quantisieren Dialog: Raster, Stärke, Swing, Anfänge oder Enden (Umschalt+Q nicht bei Schritteingabe und Tastaturklavier)",
        ),
        K::PrLegato => (
            "Strg+L",
            "Legato Dialog: Noten bis zum nächsten Anfang verlängern oder auf Rasterlänge setzen",
        ),
        K::PrVelocityLine => (
            "Alt+Ziehen in der Velocity Spur",
            "Linie ziehen: die Noten unter der Linie bekommen deren Velocity",
        ),
        K::PrVelocityMenu => (
            "Rechtsklick in der Velocity Spur",
            "Menü: Velocity skalieren, fest setzen, Crescendo, Decrescendo",
        ),
        K::PrDialogKeys => (
            "Enter / Esc (Werkzeug Dialog)",
            "Dialog anwenden oder schließen",
        ),
        K::PrSelectAll => ("Strg+A", "Alle Noten wählen"),
        K::PrCopy => ("Strg+C", "Auswahl kopieren"),
        K::PrCut => ("Strg+X", "Auswahl ausschneiden"),
        K::PrPaste => ("Strg+V", "Einfügen (bei Schritteingabe am Cursor)"),
        K::PrDuplicate => (
            "Strg+D",
            "Auswahl direkt hinter sich duplizieren, der Clip wächst mit",
        ),
        K::PrSplit => (
            "Alt+2 / Alt+3 / Alt+4 / Alt+6 / Alt+8",
            "Gewählte Noten in gleiche Teile schneiden",
        ),
        K::PrSplitMenu => (
            "Rechtsklick auf eine Note",
            "Menü: in 2, 3, 4, 6 oder 8 Teile schneiden",
        ),
        K::PrBand => (
            "Ziehen im leeren Raster",
            "Gummiband: Noten im Rechteck wählen (mit Umschalt zur Auswahl hinzufügen)",
        ),
        K::PrShiftClick => (
            "Umschalt+Klick auf eine Note",
            "Note zur Auswahl hinzufügen oder aus ihr nehmen",
        ),
        K::PrKeyClick => (
            "Klick auf eine Taste",
            "Ton über das Instrument der Spur spielen",
        ),
        K::PrKeyDouble => (
            "Doppelklick auf eine Taste",
            "Alle Noten dieser Tonhöhe wählen",
        ),
        K::PrSemitone => (
            "Pfeil hoch / Pfeil runter",
            "Auswahl um einen Halbton verschieben",
        ),
        K::PrOctave => (
            "Umschalt+Pfeil hoch / Umschalt+Pfeil runter",
            "Auswahl um eine Oktave verschieben",
        ),
        K::PrStepMove => (
            "Pfeil links / Pfeil rechts",
            "Auswahl um einen Rasterschritt verschieben",
        ),
        K::PrEsc => ("Esc", "Ziehen abbrechen"),
        K::PrAltDrag => (
            "Alt beim Ziehen",
            "Noten und Clip Länge frei verschieben, ohne Raster",
        ),
        K::PrFit => ("F", "Ansicht an die Noten anpassen"),
        K::PrRuler => (
            "Klick ins Lineal der Piano Roll",
            "Abspielkopf auf das Raster setzen (mit Alt genau)",
        ),
        K::PrGhost => (
            "Strg+Klick auf eine Ghost Note",
            "Clip der Ghost Note in der Piano Roll öffnen",
        ),
        K::PrZoom => (
            "Alt+Mausrad / Strg+Umschalt+Mausrad",
            "Zeilenhöhe ändern (senkrecht zoomen)",
        ),
        K::PrStepLower => (
            "Y S X D C V G B H N J M , L . Ö -",
            "Schritteingabe: Noten der unteren Tastenreihe setzen",
        ),
        K::PrStepUpper => (
            "Q 2 W 3 E R 5 T 6 Z 7 U I 9 O 0 P",
            "Schritteingabe: Noten der oberen Tastenreihe setzen (eine Oktave höher)",
        ),
        K::PrStepOctave => (
            "Pfeil hoch / Pfeil runter",
            "Schritteingabe: Oktave wechseln",
        ),
        K::PrStepCursor => (
            "Pfeil links / Pfeil rechts / Rücktaste",
            "Schritteingabe: Cursor bewegen",
        ),
        K::PrKeyboard => (
            "Strg+K",
            "Tastaturklavier ein oder aus (leuchtet auf der Klaviatur, nimmt bei Wiedergabe und scharfer Aufnahme auf)",
        ),
        K::PrKeyboardOctave => (
            "Pfeil hoch / Pfeil runter (Tastaturklavier)",
            "Tastaturklavier: Oktave wechseln",
        ),
        K::PrKeyboardVelocity => (
            "Bild hoch / Bild runter (Tastaturklavier)",
            "Tastaturklavier: Velocity erhöhen oder senken",
        ),
        K::TlDelete => ("Entf / Rücktaste", "Gewählte Clips löschen"),
        K::TlSelectAll => ("Strg+A", "Alle Clips wählen"),
        K::TlCopyCut => (
            "Strg+C / Strg+X",
            "Gewählte Clips kopieren oder ausschneiden",
        ),
        K::TlPaste => (
            "Strg+V",
            "Clips am Abspielkopf einfügen (bei gewählter Spur ab dieser, nur auf gleiche Spurart)",
        ),
        K::TlDuplicate => (
            "Strg+D",
            "Gewählte Clips direkt hinter der Auswahl duplizieren",
        ),
        K::TlSplit => ("S", "Gewählten Clip am Abspielkopf teilen"),
        K::TlMute => ("0", "Gewählte Clips stumm schalten oder wieder laut"),
        K::TlEraser => ("E", "Radierer wählen"),
        K::TlRange => (
            "R",
            "Werkzeug Zeitbereich wählen (Entf, Strg+C, Strg+X, Strg+D und S gelten dann dem Bereich)",
        ),
        K::TlLoopRange => ("Umschalt+L", "Zeitbereich als Schleife"),
        K::TlLoop => ("L", "Schleife ein oder aus"),
        K::TlFollow => ("F", "Mitlaufen mit dem Abspielkopf ein oder aus"),
        K::TlZoomSelection => ("Z", "Gewählte Clips zeigen"),
        K::TlZoomAll => ("Umschalt+Z", "Ganzen Song zeigen"),
        K::TlMarker => ("M", "Marker am Abspielkopf setzen"),
        K::TlMarkerPrev => (",", "Zum vorigen Marker springen"),
        K::TlMarkerNext => (".", "Zum nächsten Marker springen"),
        K::TlWheel => (
            "Mausrad waagrecht bei laufender Wiedergabe",
            "Scrollen von Hand pausiert das Mitlaufen, bis der Abspielkopf wieder im Bild ist",
        ),
        K::TlEsc => (
            "Esc",
            "Laufenden Zug oder offenes Clip Menü abbrechen, sonst Auswahl aufheben",
        ),
        K::TlAltDrag => (
            "Alt beim Ziehen",
            "Clip oder Sektion frei verschieben oder kürzen, ohne Raster",
        ),
        K::TlCtrlDrop => ("Strg beim Loslassen eines Clip Zugs", "Clip kopieren"),
        K::TlModes => (
            "1 / 2 / 3 / 4",
            "Edit Modus Grid, Free, Ripple oder Position",
        ),
        K::TlSpot => (
            "P",
            "Gewählten Clip an eine eingetippte Position setzen (Modus Position)",
        ),
        K::TlSlip => (
            "Strg+Alt beim Ziehen im Clip",
            "Inhalt eines Audio Clips verschieben, Beginn und Länge bleiben",
        ),
        K::TlGainFine => (
            "Umschalt beim Ziehen am Gain Griff",
            "Clip Gain in feinen Schritten ändern",
        ),
        K::TlSectionName => ("Eingabe", "Sektionsnamen übernehmen"),
        K::TrSelect => (
            "Pfeil hoch / Pfeil runter",
            "Vorige oder nächste Spur wählen",
        ),
        K::TrFirstLast => ("Pos1 / Ende", "Erste oder letzte Spur wählen"),
        K::TrMove => (
            "Strg+Umschalt+Pfeil hoch / Strg+Umschalt+Pfeil runter",
            "Gewählte Spur nach oben oder unten verschieben",
        ),
        K::TrCollapse => (
            "Pfeil links / Pfeil rechts",
            "Gewählte Spur einklappen oder ausklappen",
        ),
        K::TrMute => ("Umschalt+M", "Gewählte Spur stumm schalten"),
        K::TrSolo => ("Umschalt+S", "Solo der gewählten Spur umschalten"),
        K::TrArm => ("Umschalt+R", "Aufnahme der gewählten Spur scharf schalten"),
        K::TrDuplicate => ("Strg+Umschalt+D", "Gewählte Spur duplizieren"),
        K::BeatPaint => (
            "Ziehen über Steps",
            "Steps setzen oder löschen (ein Undo Schritt)",
        ),
        K::BeatMenu => (
            "Rechtsklick auf einen Spurnamen",
            "Menü: Leeren, Jeder 2. Step, Jeder 4. Step, Umkehren, Verschieben",
        ),
        K::BeatCursor => ("Pfeiltasten", "Cursor im Grid bewegen"),
        K::BeatToggle => ("Eingabe / X", "Step unter dem Cursor umschalten"),
        K::BeatRow => ("1 bis 9", "Zeile des Cursors wählen"),
        K::BrMove => ("Pfeil hoch / Pfeil runter", "Auswahl bewegen"),
        K::BrFold => ("Pfeil rechts / Pfeil links", "Ordner öffnen oder schließen"),
        K::BrOpen => ("Eingabe", "Auswahl öffnen"),
        K::BrEsc => ("Esc", "Filter leeren"),
        K::BrType => ("Text eingeben", "Liste filtern"),
        K::BrFavorite => ("Rechtsklick auf einen Ordner", "Zu Favoriten hinzufügen"),
        K::BrUnfavorite => ("Rechtsklick auf einen Favoriten", "Aus Favoriten entfernen"),
        K::HiJump => (
            "Klick auf einen Schritt",
            "Zu diesem Zustand zurück oder vor springen",
        ),
        K::HiStep => (
            "Pfeil hoch / Pfeil runter",
            "Einen Schritt rückgängig machen / wiederholen",
        ),
        K::HiEnds => ("Pos1 / Ende", "Zum Ausgangszustand / zum letzten Schritt"),
        K::InDrag => (
            "Ziehen am Effekt",
            "Auf einen freien Platz verschieben, auf einem belegten tauschen (Spurliste, Mixer, auch auf andere Spuren und den Master)",
        ),
        K::InCopy => (
            "Umschalt beim Loslassen",
            "Effekt kopieren statt verschieben, ein belegter Platz wird ersetzt",
        ),
        K::InCancel => ("Esc beim Ziehen", "Zug abbrechen"),
        K::MxSelect => ("Klick auf einen Kanalzug", "Spur auf der Song Seite wählen"),
        K::MxRename => ("Doppelklick auf den Namen", "Spur am Ort umbenennen"),
        K::MxMenu => (
            "Rechtsklick auf einen Kanalzug",
            "Menü mit Umbenennen, Farbe, Stumm, Solo und Zurücksetzen von Fader und Pan",
        ),
        K::MxRenameKeys => (
            "Eingabe / Esc beim Umbenennen",
            "Name übernehmen / abbrechen",
        ),
        K::MxInsertMenu => (
            "Rechtsklick auf einen Insert Platz",
            "Menü: Öffnen, Bypass, Kopieren, Einfügen, Ersetzen, Entfernen (auch in Spurliste, Master Zeile, Master Spalte und Plugin Reihe)",
        ),
        K::MxFader => ("Doppelklick auf Fader", "Fader auf 0 dB zurücksetzen"),
        K::MxPeak => (
            "Klick auf die Peak Zahl",
            "Peak Anzeige und Haltelinien des Kanalzugs zurücksetzen",
        ),
        K::MxClipLamp => (
            "Klick auf die Clip Lampe",
            "Clip-Anzeige des Kanalzugs löschen",
        ),
        K::MxClipCommand => (
            "Befehlspalette: Clip-Anzeigen zurücksetzen",
            "Alle Clip-Anzeigen im Mixer löschen",
        ),
        K::FmClose => (
            "Esc / Tab",
            "Vollbild Mixer schließen, zurück zur Seite davor",
        ),
        K::FmSections => (
            "Klick auf Channels / Inserts / Sends / Routing",
            "Abschnitte der Kanalzüge wählen: alles kompakt, alle Inserts, alle Sends, Send Ziele",
        ),
        K::FmStrip => (
            "Klick auf einen Kanalzug",
            "Spur wählen (wie in der Spurliste)",
        ),
        K::FmRing => (
            "Klick auf den Ring eines Inserts",
            "Bypass des Effekts ein oder aus",
        ),
        K::FmInsert => (
            "Klick auf + bei Inserts / Rechtsklick auf einen Insert",
            "Effekt einsetzen / Menü des Effekts",
        ),
        K::FmSend => (
            "Klick auf + bei Sends / Rechtsklick auf einen Send",
            "Send auf eine Send Spur anlegen / entfernen",
        ),
        K::FmSendWindow => (
            "Klick auf einen Send / auf seinen Ring",
            "Send Fenster mit Ziel, Pegel, Pan und PRE/POST / Send stumm schalten",
        ),
        K::FmSendWheel => ("Mausrad über einem Send", "Send Pegel in 0,5 dB Schritten"),
        K::FmInOut => (
            "Klick auf In / Out",
            "Eingang und Ausgang des Kanalzugs wählen",
        ),
        K::FmMenu => (
            "Rechtsklick auf einen Kanalzug",
            "Menü mit Umbenennen, Farbe, Spur Einstellungen, Duplizieren und Löschen",
        ),
        K::FmPan => (
            "Ziehen / Mausrad / Doppelklick am Pan Regler",
            "Pan ändern (Umschalt fein) / auf Mitte setzen",
        ),
        K::FmFader => (
            "Ziehen / Doppelklick am Fader",
            "Lautstärke ändern (Umschalt fein) / auf 0 dB setzen",
        ),
        K::MoTime => ("Klick auf die Zeitanzeige", "Zeitformat umschalten"),
        K::MoTempo => ("Rechtsklick auf das Tempo", "Popup mit Auto BPM"),
        K::MoSignature => (
            "Rechtsklick auf die Taktart",
            "Popup mit Raster und Einrasten",
        ),
        K::MoTempoWheel => (
            "Mausrad auf dem Tempo",
            "Tempo ändern (mit Umschalt schneller)",
        ),
        K::MoMidiClip => ("Doppelklick auf einen MIDI Clip", "Piano Roll öffnen"),
        K::MoClipSelect => (
            "Umschalt oder Strg und Klick auf einen Clip",
            "Clip zur Auswahl hinzufügen oder aus ihr entfernen",
        ),
        K::MoMarquee => (
            "Ziehen auf leerer Fläche",
            "Rahmen aufziehen und alle Clips darin wählen (mit Umschalt ergänzen)",
        ),
        K::MoFrameTool => (
            "Ziehen mit dem Rahmenwerkzeug",
            "Rahmen aufziehen, auch von einem Clip aus",
        ),
        K::MoRangeTool => (
            "Ziehen mit dem Werkzeug Zeitbereich",
            "Bereich über Spuren wählen (Umschalt erweitert), an den Rändern nachziehen, innen verschieben (Strg kopiert)",
        ),
        K::MoEraser => (
            "Klick oder Ziehen mit dem Radierer",
            "Berührte Clips löschen, ein Undo Schritt (Escape beim Ziehen bricht ab)",
        ),
        K::MoSpot => (
            "Klick auf einen Clip im Modus Position",
            "Startposition in Takt und Zählzeit oder als Zeit eintippen",
        ),
        K::MoLoopClip => (
            "Ziehen am oberen rechten Clip Rand",
            "Inhalt wiederholen (Schleife), unten am Rand wird weiter getrimmt",
        ),
        K::MoScissors => (
            "Klick mit der Schere",
            "Clip an der Maus teilen, eingerastet (mit Alt frei)",
        ),
        K::MoGain => (
            "Ziehen am Gain Griff eines Audio Clips",
            "Clip Gain ändern, bei einer Auswahl für alle gewählten Audio Clips",
        ),
        K::MoGainReset => (
            "Doppelklick auf den Gain Griff",
            "Clip Gain auf 0 dB zurücksetzen",
        ),
        K::MoClipMenu => (
            "Rechtsklick auf einen Clip",
            "Menü: Umbenennen, Ausschneiden, Kopieren, Einfügen, Duplizieren, Stumm, Schleife aufheben, Teilen, Clips verbinden, In neue Spur rendern, Löschen, Farbe, Clip Gain zurücksetzen",
        ),
        K::MoDrop => (
            "Audiodatei ablegen",
            "Neue Spur mit dem Dateinamen (leere Audiospur wird übernommen)",
        ),
        K::MoAltDrop => (
            "Alt beim Ablegen",
            "Clip auf die Spur unter der Maus legen, ohne neue Spur",
        ),
        K::MoRulerLoop => (
            "Ziehen im oberen Streifen des Lineals",
            "Schleifenbereich aufziehen (mit Alt frei), seine Ränder ändern die Länge, die Mitte verschiebt ihn",
        ),
        K::MoRulerLoopClear => (
            "Doppelklick auf den Schleifenbereich",
            "Schleifenbereich löschen",
        ),
        K::MoMarkerClick => (
            "Klick auf einen Marker",
            "Abspielkopf auf den Marker setzen",
        ),
        K::MoMarkerDrag => (
            "Ziehen eines Markers",
            "Marker verschieben (mit Alt frei, Esc bricht ab)",
        ),
        K::MoMarkerRename => ("Doppelklick auf einen Marker", "Marker am Ort umbenennen"),
        K::MoMarkerMenu => (
            "Rechtsklick auf einen Marker",
            "Menü mit Umbenennen, Löschen und Schleife bis zum nächsten Marker",
        ),
        K::MoTrackHead => (
            "Doppelklick auf einen Spurkopf",
            "Spur Einstellungen öffnen",
        ),
        K::MoEmptyTrack => ("Doppelklick auf eine leere Spur", "Clip anlegen"),
        K::MoSectionNew => (
            "Doppelklick auf die leere Sektionsleiste",
            "Sektion anlegen",
        ),
        K::MoSectionRename => ("Doppelklick auf eine Sektion", "Sektion umbenennen"),
        K::MoTrackArrow => ("Klick auf den Pfeil einer Spur", "Spur ein oder ausklappen"),
        K::MoColumnDrag => (
            "Ziehen an einer Spaltengrenze der Spurliste",
            "Breite von Spur, Inserts, Sends oder der ganzen Liste ändern",
        ),
        K::MoColumnReset => (
            "Doppelklick auf eine Spaltengrenze",
            "Breite der Spalte zurücksetzen",
        ),
        K::FxDrag => (
            "Ziehen an einem Regler",
            "Wert ändern, nach oben größer, nach unten kleiner",
        ),
        K::FxFine => (
            "Umschalt beim Ziehen",
            "Feinmodus, ein Zehntel der Änderung",
        ),
        K::FxReset => (
            "Doppelklick auf einen Regler",
            "Regler auf den Standardwert zurücksetzen",
        ),
        K::FxWheel => (
            "Mausrad auf einem Regler",
            "Wert in Stufen ändern, mit Umschalt fein",
        ),
        K::FxResetAll => (
            "Zurücksetzen",
            "Knopf in der Titelleiste, setzt alle Regler des Effekts auf den Standard",
        ),
        K::FxBandValue => (
            "Klick auf einen Wert in Multi 4 oder Multi 6",
            "Wert tippen, Eingabe übernimmt, Esc bricht ab",
        ),
        K::FxBandDrag => (
            "Ziehen in der Anzeige von Multi 4 oder Multi 6",
            "Trennfrequenz, Bereich oder Schwelle stellen, mit Umschalt fein",
        ),
        K::FxBandTab => (
            "Tab / Umschalt+Tab in Multi 4 oder Multi 6",
            "Nächstes oder voriges Band wählen",
        ),
        K::FxClose => ("Esc", "Effektfenster schließen"),
    }
}
