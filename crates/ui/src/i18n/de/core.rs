//! Deutsch: Texte der app und der unteren Schichten.

use crate::i18n::CoreMsg;

pub(crate) fn msg(msg: CoreMsg<'_>) -> String {
    use CoreMsg as M;
    match msg {
        M::AudioConfNotKeyValue { line } => {
            format!("audio.conf Zeile {line}: kein Schlüssel=Wert, übergangen")
        }
        M::AudioConfNeedsNumber { line, key } => {
            format!("audio.conf Zeile {line}: \"{key}\" braucht eine Zahl größer 0, übergangen")
        }
        M::AudioConfUnknownChannels { line, value } => format!(
            "audio.conf Zeile {line}: \"input_channels\" kennt \"{value}\" nicht, übergangen"
        ),
        M::AudioConfUnreadable { path, why } => format!("audio.conf ({path}) nicht lesbar: {why}"),
        M::PipeWireUnavailable { reason } => {
            format!("PipeWire nicht abfragbar ({reason}), nur Systemstandard und ALSA Geräte")
        }
        M::SystemDefault => "Systemstandard".to_owned(),
        M::SystemDefaultNamed { name } => format!("Systemstandard ({name})"),
        M::InputNotFound { wanted, chosen } => {
            format!("Eingabegerät \"{wanted}\" nicht gefunden, Standard \"{chosen}\" gewählt")
        }
        M::OutputRestarted { device } => format!(
            "Die Ausgabe \"{device}\" hing nach einem Fehler des Treibers und wurde neu gestartet"
        ),
        M::ChoiceNotSaved { why } => format!("Auswahl nicht gespeichert: {why}"),
        M::PreviousChangeRunning => "Die vorherige Änderung läuft noch".to_owned(),
        M::AudioThreadUnreachable => "der Audio Thread ist nicht erreichbar".to_owned(),
        M::OutputStuck { device, why } => {
            format!("Die Ausgabe \"{device}\" hängt und ließ sich nicht neu starten ({why})")
        }
        M::BufferFallback { failed, next } => {
            format!("Puffer {failed} läuft hier nicht, zurück auf {next}")
        }
        M::NoF32Format => {
            "das Gerät nutzt kein f32 Format, bitte PipeWire oder PulseAudio ALSA Plugin nutzen"
                .to_owned()
        }
        M::RateUnsupported { rate } => format!("{rate} Hz wird vom Gerät nicht unterstützt"),
        M::BufferUnsupported {
            buffer,
            rate,
            lo,
            hi,
        } => format!(
            "Puffer {buffer} wird bei {rate} Hz nicht unterstützt, möglich sind {lo} bis {hi}"
        ),
        M::NoMatchingConfig => "keine passende Konfiguration".to_owned(),
        M::NodeNotFound { node } => {
            format!("Gerät \"{node}\" ist nicht angeschlossen oder PipeWire kennt es nicht")
        }
        M::NoOutputDevice => "kein Ausgabegerät gefunden".to_owned(),
        M::NoInputDevice => "kein Eingabegerät gefunden".to_owned(),
        M::DevicesUnavailable { why } => format!("Geräte nicht abrufbar: {why}"),
        M::DeviceNotFound { name } => format!("Gerät \"{name}\" nicht gefunden"),
        M::DeviceNotAvailable => "Gerät nicht verfügbar".to_owned(),
        M::ConfigUnsupported => "das Gerät unterstützt diese Konfiguration nicht".to_owned(),
        M::ConfigsUnavailable { why } => format!("Konfigurationen nicht abrufbar: {why}"),
        M::StreamNotStarted { why } => format!("Stream startet nicht: {why}"),
        M::NoInputChannels => "keine Eingänge".to_owned(),
        M::NoAttempts => "keine Versuche".to_owned(),
        M::DefaultDevice => "Standardgerät".to_owned(),
        M::OutputNotPossible { what, why } => format!("Ausgabe \"{what}\" nicht möglich ({why})"),
        M::PipeWireNoList => "pw-dump liefert keine Liste".to_owned(),
        M::ToolNotFound { program } => format!("{program} nicht gefunden"),
        M::ToolNoAnswer { program } => format!("{program} antwortet nicht"),
        M::ToolNotStarted { program, why } => format!("{program} startet nicht: {why}"),
        M::ToolOutputUnreadable { program } => format!("{program}: Ausgabe nicht lesbar"),
        M::ToolExited { program, status } => format!("{program} endete mit {status}"),
        M::ToolNotUtf8 { program } => format!("{program} liefert kein UTF-8"),
        M::LatencyAfterRecording => {
            "Die Latenz schaltet erst nach der Aufnahme um, sonst läge die Aufnahme versetzt"
                .to_owned()
        }
        M::NoRecordFolder => "kein Ordner für Aufnahmen (HOME fehlt)".to_owned(),
        M::CaptureThreadFailed => "Mitschnitt Thread startet nicht".to_owned(),
        M::MasterRecordingRunning => "Aufnahme des Masters läuft schon".to_owned(),
        M::NoMasterTap => "kein Abgriff des Masters".to_owned(),
        M::AudioLoggerOff => "Audio Logger ist aus".to_owned(),
        M::AudioLoggerEmpty => "Audio Logger hat noch nichts mitgeschnitten".to_owned(),
        M::NoMasterRecording => "keine Aufnahme des Masters".to_owned(),
        M::WriterNotStarted { why } => format!("Schreiber startet nicht: {why}"),
        M::WriterCrashed => "Schreiber abgestürzt".to_owned(),
        M::SamplesLost { dropped } => format!("{dropped} Samples verloren, dort ist Stille"),
        M::InputStreamError => {
            "der Eingabestream meldete einen Fehler, die Aufnahme kann Lücken haben".to_owned()
        }
        M::RecordingWarning { what } => format!("Aufnahme: {what}"),
        M::TrackName => "Spur".to_owned(),
        M::ChannelMissing {
            track,
            input,
            other,
        } => format!("{track}: {input} fehlt am Gerät, aufgenommen wird {other}"),
        M::DeviceLacksInput { input } => format!("das Gerät hat {input} nicht"),
        M::TrackFileFailed { track, why } => format!("{track}: Datei nicht anlegbar ({why})"),
        M::TrackRecordFailed { track, why } => format!("{track}: Aufnahme gescheitert ({why})"),
        M::MonoInput { channel } => format!("Mono Eingang {channel}"),
        M::StereoInput { left, right } => format!("Stereo {left}+{right}"),
        M::NoMidiSystem => "kein MIDI System".to_owned(),
        M::MidiInputOff => "MIDI Eingang aus".to_owned(),
        M::MidiInputLost { name } => format!("MIDI Eingang getrennt: {name}"),
        M::MidiInputNotFound { name } => format!("MIDI Eingang nicht gefunden: {name}"),
        M::MidiInputConnected { name } => format!("MIDI Eingang verbunden: {name}"),
        M::MidiInputNotOpened { name, why } => {
            format!("MIDI Eingang nicht geöffnet: {name} ({why})")
        }
        M::PortNotFound => "Port nicht gefunden".to_owned(),
        M::NoInstrumentTrack => "keine Instrumentenspur mit Noten".to_owned(),
        M::MidiChannelTrack { stem, channel } => format!("{stem} Kanal {channel}"),
        M::ForeignControllerFile { name } => {
            format!("Fremde MIDI Zuweisungen liegen jetzt in {name}")
        }
        M::TooManyOldFiles => "zu viele alte Dateien".to_owned(),
        M::ControllerNotRead { why } => format!("MIDI Zuweisungen nicht gelesen: {why}"),
        M::FileTooLarge => "die Datei ist zu groß".to_owned(),
        M::ControllerSkipped { count } => {
            format!("{count} MIDI Zuweisungen sind unbekannt und fehlen")
        }
        M::FromNewerVersion => "die Datei stammt von einer neueren Version".to_owned(),
        M::VersionMissing => "die Version fehlt".to_owned(),
        M::ListMissing => "die Liste fehlt".to_owned(),
        M::ChainNoun => "Kette".to_owned(),
        M::EffectPresetNoun => "Effekt Preset".to_owned(),
        M::EffectsMissing => "Effekte fehlen".to_owned(),
        M::EffectCount { count, max } => format!("{count} Effekte statt 1 bis {max}"),
        M::EffectWithoutName => "Effekt ohne Namen".to_owned(),
        M::UnknownEffect { name } => format!("den Effekt {name} gibt es nicht"),
        M::BypassNotSwitch { name } => format!("{name}: Bypass ist kein Schalter"),
        M::EffectMissing => "Effekt fehlt".to_owned(),
        M::BelongsTo { name } => format!("gehört zu {name}"),
        M::BadFileName { name } => format!("„{name}“ taugt nicht als Dateiname"),
        M::FilesTooMany { count } => format!("{count} Dateien zu viel"),
        M::NameNotAllowed => "Name nicht erlaubt".to_owned(),
        M::NotAFile => "keine Datei".to_owned(),
        M::NotText => "kein Text".to_owned(),
        M::TooLarge => "zu groß".to_owned(),
        M::Damaged { why } => format!("beschädigt ({why})"),
        M::NotSavedAs { what } => format!("nicht als {what} gespeichert"),
        M::FromNewerArpeo => "aus einem neueren Arpeo".to_owned(),
        M::PresetVersionMissing => "Version fehlt".to_owned(),
        M::ValuesMissing => "Werte fehlen".to_owned(),
        M::NotANumber { name } => format!("{name} ist keine Zahl"),
        M::Cancelled => "Abgebrochen".to_owned(),
        M::NothingToRender => "Die Spur hat nichts zu rendern".to_owned(),
        M::RangeTooLong => "Der Bereich ist zu lang".to_owned(),
        M::RangeEmpty => "Der Bereich ist leer".to_owned(),
        M::NoLoopRange => "Es ist kein Loop Bereich gesetzt".to_owned(),
        M::SongEmpty => "Der Song ist leer".to_owned(),
        M::TooManyStemTracks => "Zu viele Spuren für Stems".to_owned(),
        M::CommandQueueFull => "Befehlswarteschlange voll".to_owned(),
        M::PlanQueueFull => "Plan Warteschlange voll".to_owned(),
        M::TrackNotFound => "Spur nicht gefunden".to_owned(),
        M::PluginNotOffline { name } => {
            format!("Plugin „{name}“ wird offline nicht gerendert, daher nicht einfrierbar")
        }
        M::ClipNoFile { name } => format!("Clip „{name}“ hat keine Datei"),
        M::SamplerNoFile => "Der Sampler hat keine Datei".to_owned(),
        M::FileUnreadable { path, why } => format!("Datei {path} nicht lesbar: {why}"),
        M::FilesLoadTooLong => "Dateien laden zu lange".to_owned(),
        M::NoRenderFolder => "kein Ordner für gerenderte Dateien".to_owned(),
        M::NoComputedFolder => "kein Ordner für gerechnete Dateien".to_owned(),
        M::NoStretchFolder => "kein Ordner für gedehnte Dateien".to_owned(),
        M::InvalidStretchRatio => "ungültiges Dehnungsverhältnis".to_owned(),
        M::ClipNotComputed { name, why } => {
            format!("Clip „{name}“ lässt sich nicht berechnen: {why}")
        }
        M::NoFreeFileName => "kein freier Dateiname".to_owned(),
        M::NoSuchChannelPage { channel } => format!("{channel}: diese Seite gibt es nicht"),
        M::ZeroRate => "Abtastrate 0".to_owned(),
        M::NoAudio => "kein Audio".to_owned(),
        M::NoAudioInRange => "kein Audio im Bereich".to_owned(),
        M::NoClearTone => "kein klarer Ton".to_owned(),
        M::NoTempo => "kein Tempo".to_owned(),
        M::NoBeats => "keine Schläge".to_owned(),
        M::NoLoaderThread => "kein Lader Thread".to_owned(),
        M::DecoderAborted => "Dekoder abgebrochen".to_owned(),
        M::ProgramNotStarted { program, why } => format!("{program} startet nicht: {why}"),
        M::FileIncomplete => "Datei unvollständig".to_owned(),
        M::DiskFull => "Auf der Platte ist kein Platz mehr".to_owned(),
        M::FailedSilently => "ist ohne Meldung gescheitert".to_owned(),
        M::Mp3NeedsLame => "MP3 braucht das Paket lame: sudo pacman -S lame".to_owned(),
        M::RateNotOffered { rate } => format!("Abtastrate {rate} wird nicht angeboten"),
        M::WritingStep { step } => format!("{step} wird geschrieben"),
        M::RateUnmeasurable => "Abtastrate nicht messbar".to_owned(),
        M::NoStemTrack => "Keine Spur für die Stems gewählt".to_owned(),
        M::StemStep {
            number,
            count,
            name,
        } => format!("Stem {number} von {count}: {name}"),
        M::NotWritable { path, why } => format!("{path} nicht beschreibbar: {why}"),
        M::FlacNoFloat => "FLAC kennt kein 32 Bit Fließkomma".to_owned(),
        M::NoFreeBackupName => "kein freier Name für die Sicherung".to_owned(),
        M::SidechainNotConnected { why } => {
            format!("Sidechain oder Ausgänge nicht verbunden: {why}")
        }
        M::PluginNotBound { name } => format!("Plugin „{name}“ ist nicht angebunden"),
        M::PluginCrashedRendering { name } => {
            format!("Plugin „{name}“ ist beim Rendern abgestürzt")
        }
        M::PluginHungRendering { name } => format!("Plugin „{name}“ hängt beim Rendern"),
        M::PluginNotStarted { name, why } => format!("Plugin „{name}“ startet nicht: {why}"),
        M::PluginStateRejected { name, why } => {
            format!("Plugin „{name}“ nimmt seinen Zustand nicht an: {why}")
        }
        M::PluginFailed { name, why } => format!("Plugin „{name}“: {why}"),
        M::LoadingState { why } => format!("beim Laden des Zustands: {why}"),
        M::StateNotApplied { why } => format!("Zustand nicht übernommen: {why}"),
        M::PresetNotLoaded { why } => format!("Preset nicht geladen: {why}"),
        M::WindowNotOpened { why } => format!("Fenster nicht geöffnet: {why}"),
        M::ScanUnfinished => "Scan wurde nicht fertig".to_owned(),
        M::HostInvalid { why } => format!("ungültig: {why}"),
        M::HostSpawn { why } => format!("Plugin Prozess nicht startbar: {why}"),
        M::HostUnsupported { why } => format!("Plugin nicht unterstützt: {why}"),
        M::HostFailed { why } => format!("Plugin Prozess meldet: {why}"),
        M::HostExited => "Plugin Prozess beendet".to_owned(),
        M::HostTimeout => "Plugin Prozess antwortet nicht".to_owned(),
        M::HostProtocol { why } => format!("Plugin Prozess unlesbar: {why}"),
        M::PluginNoStateSave => "Plugin sichert keinen Zustand".to_owned(),
        M::PluginNoStateLoad => "Plugin lädt keinen Zustand".to_owned(),
        M::PluginNoSuchPreset => "Preset gibt es nicht".to_owned(),
        M::PluginNoPresetLoad => "Plugin lädt keine Presets".to_owned(),
        M::PluginNoPresets => "Plugin hat keine Presets".to_owned(),
        M::PluginPresetRejected => "Plugin lehnt das Preset ab".to_owned(),
        M::PluginPresetForeign => "Preset ist nicht für dieses Plugin".to_owned(),
        M::PluginPresetDamaged => "Preset ist beschädigt".to_owned(),
        M::PluginUnnamedPreset => "Ohne Namen".to_owned(),
        M::PluginNoWindow => "Plugin hat kein Fenster".to_owned(),
        M::PluginNeedsX11 => "Plugin Fenster brauchen X11 oder XWayland".to_owned(),
        M::PluginWindowRefused => "Plugin öffnet sein Fenster nicht".to_owned(),
        M::PluginDialogOpen => "Im Plugin ist noch ein Dialog offen".to_owned(),
        M::PluginNoAudioOutput => "kein Audio Ausgang".to_owned(),
        M::PluginStateTooLarge => "Zustand zu groß".to_owned(),
        M::PluginStateUnreadable => "Zustand nicht lesbar".to_owned(),
        M::PluginStateDamaged => "Zustand ist beschädigt".to_owned(),
        M::PluginLv2Features => "braucht Funktionen von LV2, die Arpeo nicht kennt".to_owned(),
        M::PluginLinuxOnly => "fremde Plugins laufen bisher nur unter Linux".to_owned(),
        M::PluginOn => "An".to_owned(),
        M::PluginOff => "Aus".to_owned(),
        M::NotWritableFile { why } => format!("Datei nicht schreibbar: {why}"),
        M::EncodingFailed { why } => format!("Kodieren fehlgeschlagen: {why}"),
        M::ChannelLengths => "Kanäle sind unterschiedlich lang".to_owned(),
        M::InvalidRate => "ungültige Abtastrate".to_owned(),
        M::IoNotReadable { why } => format!("Datei nicht lesbar: {why}"),
        M::IoUnsupported => "Format nicht unterstützt".to_owned(),
        M::IoDecode { why } => format!("Dekodieren fehlgeschlagen: {why}"),
        M::IoRate { min, max } => format!("ungültige Abtastrate (erlaubt: {min} bis {max} Hz)"),
        M::IoResample { why } => format!("Resampling fehlgeschlagen: {why}"),
        M::IoTooLong { frames } => {
            format!("Datei zu lang oder beschädigt (mehr als {frames} Frames, Obergrenze)")
        }
        M::IoOutOfMemory => "nicht genug Speicher für die Datei".to_owned(),
        M::MidiNot => "keine MIDI Datei".to_owned(),
        M::MidiTruncated => "die MIDI Datei ist abgeschnitten".to_owned(),
        M::MidiBroken { what } => format!("die MIDI Datei ist beschädigt ({what})"),
        M::MidiZeroTicks => "0 Ticks pro Viertel".to_owned(),
        M::MidiLongNumber => "Zahl mit mehr als vier Byte".to_owned(),
        M::MidiStatusByte => "Status statt Datenbyte".to_owned(),
        M::MidiNoStatus => "Datenbyte ohne Status".to_owned(),
        M::MidiFormat2 => "MIDI Format 2 wird nicht unterstützt, nur 0 und 1".to_owned(),
        M::MidiFormatUnknown { format } => format!("unbekanntes MIDI Format {format}"),
        M::MidiSmpte => "MIDI Dateien mit SMPTE Zeitbasis werden nicht unterstützt".to_owned(),
        M::MidiTooLarge { megabytes } => format!("größer als {megabytes} MB"),
        M::MidiTooManyNotes { max } => format!("mehr als {max} Noten"),
        M::MidiTooManyTracks { max } => format!("mehr als {max} Spuren mit Noten"),
        M::MidiTooManyChanges { max } => format!("mehr als {max} Wechsel von Tempo oder Taktart"),
        M::MidiTooLong { max } => format!("länger als {max} Viertel"),
        M::MidiResolution { ticks } => {
            format!("{ticks} Ticks pro Viertel gehen in keine MIDI Datei")
        }
        M::RouteTrackMissing => "Spur fehlt".to_owned(),
        M::RouteTargetMissing => "Ziel fehlt".to_owned(),
        M::RouteOwnTrack => "eigene Spur".to_owned(),
        M::RouteNotBus => "kein Bus".to_owned(),
        M::RouteNoAudio => "nimmt kein Audio".to_owned(),
        M::RouteCycle => "Kreis".to_owned(),
        M::RouteSubTrack => "Unterspur".to_owned(),
        M::Untitled => "Unbenannt".to_owned(),
        M::ProjectFileIo { why } => format!("Projektdatei: {why}"),
        M::ProjectFileTooLarge => "Die Projektdatei ist zu groß".to_owned(),
        M::NotAProject => "Das ist keine Projektdatei von Arpeo".to_owned(),
        M::ProjectNewer { found, supported } => format!(
            "Das Projekt stammt aus einer neueren Version von Arpeo (Format {found}, lesbar bis {supported}). Bitte Arpeo aktualisieren."
        ),
        M::ProjectDamaged { why } => format!("Die Projektdatei ist beschädigt: {why}"),
        M::ProjectInvalid { why } => format!("Die Projektdatei ist ungültig: {why}"),
        M::PathLeavesFolder { path } => format!("Pfad verlässt den Projekt Ordner: {path}"),
        M::ChordsNotList => "Akkorde sind keine Liste".to_owned(),
        M::DuplicateTrack { id } => format!("Spur Kennung {id} ist doppelt"),
        M::DuplicateClip { id } => format!("Clip Kennung {id} ist doppelt"),
        M::DuplicateSection { id } => format!("Abschnitt Kennung {id} ist doppelt"),
        M::DuplicateLane { id } => format!("Lane Kennung {id} ist doppelt"),
        M::DuplicateAsset { id } => format!("Datei Kennung {id} ist doppelt"),
        M::DuplicateMarker { id } => format!("Marker Kennung {id} ist doppelt"),
        M::DuplicateChord { id } => format!("Akkord Kennung {id} ist doppelt"),
        M::DuplicatePad { id } => format!("Pad Kennung {id} ist doppelt"),
        M::DuplicateTake { id } => format!("Take Kennung {id} ist doppelt"),
        M::DuplicateTakeGroup { id } => format!("Take Gruppe {id} ist doppelt"),
        M::RoutingCycle { id } => format!("Kreis im Routing bei Spur {id}"),
        M::IdTooLarge { id } => format!("Kennung {id} ist zu groß"),
        M::NotFinite { what } => format!("keine endliche Zahl: {what}"),
        M::OutOfRange { what } => format!("außerhalb des Bereichs: {what}"),
        M::RepairOutput { track } => format!("Ausgang von Spur {track} auf den Master gelegt"),
        M::RepairParent { track } => format!("Unterspur {track} aufgeräumt"),
        M::RepairSend { slot, track } => format!("Send {slot} von Spur {track} ohne Ziel entfernt"),
        M::RepairLane { id } => format!("Automation Lane {id} ohne Ziel entfernt"),
        M::RepairNote { id } => format!("Noten in Clip {id} begrenzt"),
        M::RepairChord { id } => format!("Akkord {id} begrenzt"),
        M::RepairChords => "überlappende Akkorde zugeschnitten".to_owned(),
        M::RepairKeys => "Tonart Wechsel aufgeräumt".to_owned(),
        M::RepairChordName { tick } => format!("unlesbaren Akkord bei Tick {tick} verworfen"),
        M::RepairPad { id } => format!("Scratch Pad {id} aufgeräumt"),
        M::RepairActivePad => "das gewählte Scratch Pad fehlt".to_owned(),
        M::RepairWarp { id } => format!("Original Tempo von Clip {id} begrenzt"),
        M::RepairClipLoop { id } => format!("Schleife von Clip {id} berichtigt"),
        M::RepairTranspose { id } => format!("Tonhöhe von Clip {id} begrenzt"),
        M::RepairWarpMarkers { id } => format!("Warp Marker von Clip {id} aufgeräumt"),
        M::RepairClipLane { id } => format!("Automation in Clip {id} aufgeräumt"),
        M::RepairComp { id } => format!("Comp der Take Gruppe {id} zugeschnitten"),
        M::RepairCompOf { id } => format!("Clip {id} gehört zu keiner Take Gruppe mehr"),
        M::RepairMarker { id } => format!("doppelten Marker {id} entfernt"),
        M::RepairFrozen { track } => format!("Spur {track} ist nicht mehr eingefroren"),
        M::RepairInstrument { track } => {
            format!("unbekanntes Instrument von Spur {track} durch die Vorgabe ersetzt")
        }
        M::RepairLoopRange => "ungültige Schleife entfernt".to_owned(),
        M::RepairInsertValues => "Reglerwerte ohne Insert verworfen".to_owned(),
        M::AudioNotAdopted { why } => format!("Audiodateien nicht übernommen: {why}"),
        M::FolderInSession => {
            "Der Projekt Ordner darf nicht im Sitzungs Ordner liegen oder ihn enthalten".to_owned()
        }
        M::BackupFailed { why } => format!("Der bisherige Stand ließ sich nicht sichern: {why}"),
        M::BackupHasNoFolder => "Die Sicherung liegt in keinem Projekt Ordner".to_owned(),
        M::ChooseProjectName => "Bitte einen Namen für das Projekt wählen".to_owned(),
        M::IsFileNotFolder { path } => format!("{path} ist eine Datei, kein Ordner"),
        M::IsFolder { path } => format!("{path} ist ein Ordner"),
        M::OverwriteQuestion { folder, name } => {
            format!("In {folder} gibt es „{name}“ schon. Überschreiben?")
        }
        M::FolderHasProject { folder, name } => {
            format!("Im Ordner {folder} liegt schon das Projekt „{name}“. Trotzdem hier speichern?")
        }
        M::ProjectFolderGone { folder } => format!(
            "Der Projekt Ordner {folder} ist nicht mehr da. Bitte „Speichern unter …“ wählen."
        ),
        M::ProjectFolderNotCreated { why } => format!("Projekt Ordner nicht angelegt: {why}"),
        M::NotYetSafe { why } => format!(
            "Die Projektdatei ist geschrieben, aber noch nicht sicher auf der Platte: {why}. Bitte noch einmal speichern."
        ),
        M::DoesNotExist { path } => format!("{path} gibt es nicht"),
        M::NotExactlyOneProject { folder } => {
            format!("In {folder} liegt nicht genau eine Projektdatei")
        }
        M::NoLongerThere { path } => format!("{path} ist nicht mehr da"),
        M::BackupTooLarge => "Die Sicherung ist zu groß".to_owned(),
        M::IsNotAFile { path } => format!("{path} ist keine Datei"),
        M::FileWithoutName => "Datei ohne Namen".to_owned(),
        M::NoFreeNameIn { name, folder } => format!("kein freier Name für {name} in {folder}"),
        M::CopyDiffers { path } => format!("Kopie von {path} weicht ab"),
        M::IsNotAFolder { path } => format!("{path} ist kein Ordner"),
        M::UpdateCancelled => "Abgebrochen".to_owned(),
        M::ProgramMissing { name } => format!("Das Programm {name} fehlt"),
        M::AddressNotAllowed { url } => format!("Adresse nicht erlaubt: {url}"),
        M::TooManyRedirects => "Zu viele Umleitungen".to_owned(),
        M::ResponseTooLarge => "Die Antwort ist größer als erlaubt".to_owned(),
        M::GithubRateLimited => "GitHub nimmt gerade keine Anfragen an".to_owned(),
        M::GithubStatus { code } => format!("GitHub antwortet mit {code}"),
        M::NoConnection { why } => format!("Keine Verbindung: {why}"),
        M::OtherInstallRunning => "Gerade läuft eine andere Installation von Arpeo".to_owned(),
        M::PreparedMissing => {
            "Die vorbereitete Version fehlt, bitte noch einmal versuchen".to_owned()
        }
        M::NoPreviousVersion => "Es gibt keine Vorversion von Arpeo".to_owned(),
        M::NotInstalled { path, why } => format!("{path} wird nicht installiert: {why}"),
        M::NotAnArchive { name } => {
            format!("das ist kein entpacktes Archiv, der Ordner müsste {name} heißen")
        }
        M::FolderNotArchive => "dieser Ordner ist kein Archiv".to_owned(),
        M::ArchiveInsideTarget => {
            "Archiv und Ziel dürfen nicht ineinander liegen, bitte woanders entpacken".to_owned()
        }
        M::NotPartOfArpeo { path } => format!(
            "{path} gehört nicht zu Arpeo und wird nicht überschrieben. Bitte verschiebe oder lösche es und versuche es noch einmal."
        ),
        M::MissingOrNotExecutable { path } => format!("{path} fehlt oder ist nicht ausführbar"),
        M::MissingLibraries { list } => format!("Es fehlen Bibliotheken des Systems:\n{list}"),
        M::WrongVersionName { said, version } => {
            format!("Die neue Version nennt sich „{said}“ statt {version}")
        }
        M::NewVersionFails { why } => format!("Die neue Version startet nicht: {why}"),
        M::NoAnswer => "keine Antwort".to_owned(),
        M::PathNotUtf8 => "Der Pfad ist kein gültiges UTF-8".to_owned(),
        M::BadVersion => "keine gültige Versionsnummer".to_owned(),
        M::ManifestFileName => "der Dateiname passt nicht zur Version".to_owned(),
        M::ImpossibleSize => "unmögliche Größe".to_owned(),
        M::ManifestVersionField => "Version".to_owned(),
        M::Checksum => "Prüfsumme".to_owned(),
        M::TooManyFiles => "zu viele Dateien".to_owned(),
        M::PathNotAllowed { path } => format!("Pfad nicht erlaubt: {path}"),
        M::TotalTooLarge => "zusammen zu groß".to_owned(),
        M::UpdatesOff => "Updates sind aus.".to_owned(),
        M::FolderNotDirectory => "er ist kein Ordner".to_owned(),
        M::FolderOtherOwner => "er gehört einem anderen Nutzer".to_owned(),
        M::FolderOthersWrite => {
            "andere dürfen dort schreiben (abstellen mit chmod go-w)".to_owned()
        }
        M::UpdateFolderUnused { folder, why } => {
            format!("Arpeo benutzt den Ordner {folder} nicht für Updates: {why}.")
        }
        M::OfferOutdated => "Das Angebot ist veraltet, bitte noch einmal suchen.".to_owned(),
        M::OtherDownloading => "Ein anderes Arpeo lädt das Update gerade.".to_owned(),
        M::DownloadAborted => "Laden abgebrochen.".to_owned(),
        M::NoUpdatePrepared => "Es ist kein Update vorbereitet.".to_owned(),
        M::NewVersionDidNotStart { failed, current } => {
            format!("Arpeo {failed} ließ sich nicht starten. Es läuft wieder Arpeo {current}.")
        }
        M::UpdatesNotSetUp => "Die Suche nach Updates ist nicht eingerichtet".to_owned(),
        M::VersionListUnreadable { why } => {
            format!("Die Liste der Versionen ist nicht lesbar: {why}")
        }
        M::TagMismatch => "die Version passt nicht zum Tag".to_owned(),
        M::UnpackFolderNotEmpty => "Der Ordner zum Entpacken ist nicht leer".to_owned(),
        M::UnpackFailed { why } => format!("Entpacken ging nicht: {why}"),
        M::UnpackedTooLarge => "Das Update ist entpackt zu groß".to_owned(),
        M::UnexpectedContent { what } => format!("Unerwarteter Inhalt im Update: {what}"),
        M::MissingInUpdate { what } => format!("Im Update fehlt {what}"),
        M::UpdateMismatch { what } => format!("{what} im Update passt nicht zum Manifest"),
        M::ZstdNoOutput => "zstd ohne Ausgabe".to_owned(),
        M::ZstdBroken => "zstd meldet ein kaputtes Archiv".to_owned(),
        M::BadHeaderChecksum => "falsche Prüfsumme im Kopf".to_owned(),
        M::UnknownArchiveFormat => "unbekanntes Format".to_owned(),
        M::NameNotUtf8 => "Name ohne UTF-8".to_owned(),
        M::EntryNotAFile { name } => format!("{name} ist keine Datei"),
        M::UnreadableSize => "unlesbare Größe".to_owned(),
        M::TruncatedArchive => "abgeschnittenes Archiv".to_owned(),
        M::DataAfterEnd => "Daten nach dem Ende".to_owned(),
        M::AFile => "eine Datei".to_owned(),
        M::NoUpdateKey => "kein Schlüssel zum Prüfen von Updates hinterlegt".to_owned(),
        M::ManifestTooLarge => "Manifest oder Signatur sind zu groß".to_owned(),
        M::BadSignature => {
            "Die Signatur des Updates ist falsch. Es wird nicht installiert.".to_owned()
        }
        M::InvalidManifest { why } => format!("Das Manifest des Updates ist ungültig: {why}"),
        M::ManualInstall { version } => format!(
            "Version {version} lässt sich nicht automatisch installieren. Bitte einmal von Hand installieren."
        ),
        M::NotNewer { found, current } => format!("Version {found} ist nicht neuer als {current}"),
        M::ArchiveWrongSize => "Das geladene Archiv hat die falsche Größe".to_owned(),
        M::ArchiveWrongChecksum => "Das geladene Archiv hat die falsche Prüfsumme".to_owned(),
        M::NotARegularFile => "keine normale Datei".to_owned(),
        M::ArchiveFolderUnknown => "Der Ordner des Archivs ist unbekannt".to_owned(),
        M::InstallNeedsAbsolute => "--install braucht einen absoluten Pfad".to_owned(),
        M::RollbackNeedsInstall => {
            "--rollback geht nur nach einer Installation mit install.sh".to_owned()
        }
        M::VersionActiveAgain { version } => format!("Arpeo {version} ist wieder aktiv."),
        M::OwnPathUnknown => "Der eigene Pfad ist unbekannt".to_owned(),
        M::RestartFailed { why } => format!("Neustart gescheitert: {why}"),
    }
}
