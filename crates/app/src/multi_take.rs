//! Aufnahme je Eingang (ADR 0082): aus einem Block des Geräts wird je gewähltem Eingang eine
//! eigene Datei. Spuren mit demselben Eingang teilen sich eine.
//!
//! **Ausrichtung.** Alle Dateien bekommen denselben Block im selben Callback, jede hat ihren
//! eigenen Ring ([`crate::record`]). Was in einen Ring nicht passt, wird dort als Stille
//! nachgeholt, spätestens beim Stopp. Deshalb steht dasselbe Frame in jeder Datei an derselben
//! Stelle, auch wenn ein Schreiber nicht nachkommt.
//!
//! Hat keine Spur eine eigene Wahl, entsteht wie vor ADR 0082 eine Datei `rec-<sekunden>.wav`
//! für alle scharfen Spuren ([`Plan::split`]).

use crate::i18n::{CoreMsg, input_label};
use std::borrow::Cow;
use std::path::{Path, PathBuf};

use rustdaw_model::TrackId;

use crate::input_channels::{Extractor, InputChannels};
use crate::record::{self, Format, InputSink, Recording, ring_capacity};

/// Frames, die der Extraktor im Callback auf einmal bearbeitet (der Puffer entsteht vorab,
/// größere Blöcke gehen in Stücken).
pub const EXTRACT_FRAMES: usize = 4096;

/// Darunter gilt ein Kanal als ohne Signal (-70 dB).
const SILENT: f32 = 3.2e-4;
/// Ab hier gilt die andere Seite als deutlich belegt (-40 dB).
const PRESENT: f32 = 0.01;
/// So lang muss eine Aufnahme sein, damit eine tote Seite auffällt.
const ONE_SIDE_SECONDS: u64 = 2;
/// Längster Spurname im Dateinamen.
const STEM_CHARS: usize = 80;

/// Eine Spur, die aufnehmen soll.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wanted {
    /// Die Spur.
    pub track: TrackId,
    /// Name der Spur.
    pub name: String,
    /// Ihr Eingang, `None` nimmt die globale Wahl.
    pub input: Option<InputChannels>,
    /// Kleinste freie laufende Nummer ihres Namens.
    pub number: u32,
}

impl Wanted {
    fn shown_name(&self) -> Cow<'_, str> {
        match self.name.trim() {
            "" => CoreMsg::TrackName.text().into(),
            name => name.into(),
        }
    }

    /// Name des Clips, etwa "Lead Vocal 03".
    fn clip_name(&self) -> String {
        format!("{} {:02}", self.shown_name(), self.number)
    }
}

/// Der Eingang, von dem eine Spur mit der Wahl `choice` wirklich kommt: ihre Wahl, wenn das
/// Gerät mit `count` Eingängen sie hat, sonst `global`.
#[must_use]
pub fn resolve_input(
    choice: Option<InputChannels>,
    global: InputChannels,
    count: u16,
) -> InputChannels {
    choice.filter(|c| c.needed() <= count).unwrap_or(global)
}

/// Bis hierher gilt die genannte Zahl der Eingänge als die des Geräts. Mehr melden ALSA
/// Zusatzgeräte, die jede Kanalzahl annehmen.
const MAX_WHOLE_DEVICE: u16 = 32;

/// Mit so vielen Kanälen muss der Stream öffnen. Ohne eigene Wahl einer Spur genug für die
/// globale Wahl. Mit eigener Wahl alle `count` Eingänge des Geräts: bei weniger Kanälen im
/// Stream als am Gerät mischt PipeWire sie womöglich zusammen.
#[must_use]
pub fn needed_channels(
    global: InputChannels,
    choices: impl IntoIterator<Item = Option<InputChannels>>,
    count: u16,
) -> u16 {
    let mut need = global.needed();
    for choice in choices.into_iter().flatten() {
        let whole = count <= MAX_WHOLE_DEVICE;
        let wanted = if whole { count } else { choice.needed() };
        if choice.needed() <= count {
            need = need.max(wanted);
        }
    }
    need
}

/// Eine geplante Datei.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanePlan {
    /// Ihre Kanäle am Gerät.
    pub input: InputChannels,
    /// Die Spuren, die sie bekommen.
    pub tracks: Vec<Wanted>,
    /// Wohin sie geschrieben wird.
    pub path: PathBuf,
}

/// Welche Dateien eine Aufnahme schreibt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    /// Ob jede Datei ihre eigenen Spuren hat. Sonst gehört die eine auf alle scharfen.
    pub split: bool,
    /// Die Dateien.
    pub lanes: Vec<LanePlan>,
    /// Was der Nutzer wissen muss: fehlende Eingänge.
    pub notes: Vec<String>,
}

/// Der Spurname als Teil eines Dateinamens.
fn file_stem(name: &str) -> String {
    let safe: String = name
        .chars()
        .take(STEM_CHARS)
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    match safe.trim_matches(|c: char| c == '.' || c.is_whitespace()) {
        "" => CoreMsg::TrackName.text(),
        stem => stem.to_owned(),
    }
}

/// `<Spur> <Nummer>.wav` in `dir`, weder vorhanden noch in `taken`, sonst mit `-2`, `-3`.
fn free_path(dir: &Path, wanted: &Wanted, taken: &[LanePlan]) -> PathBuf {
    let stem = format!("{} {:02}", file_stem(&wanted.name), wanted.number);
    let free = |p: &PathBuf| !p.exists() && taken.iter().all(|lane| lane.path != *p);
    let first = dir.join(format!("{stem}.wav"));
    if free(&first) {
        return first;
    }
    (2u32..)
        .map(|n| dir.join(format!("{stem}-{n}.wav")))
        .find(free)
        .unwrap_or(first)
}

/// Plant die Dateien in `dir` für die Spuren `tracks` an einem Gerät mit `count` Eingängen und
/// der globalen Wahl `global`, wie sie auf dem Gerät gilt. `unix_secs` benennt die gemeinsame Datei ohne eigene Wahl.
#[must_use]
pub fn plan(
    dir: &Path,
    tracks: Vec<Wanted>,
    global: InputChannels,
    count: u16,
    unix_secs: u64,
) -> Plan {
    if tracks.iter().all(|t| t.input.is_none()) {
        let lane = LanePlan {
            input: global,
            tracks,
            path: record::unique_path(dir, unix_secs),
        };
        return Plan {
            split: false,
            lanes: vec![lane],
            notes: Vec::new(),
        };
    }
    let mut lanes: Vec<LanePlan> = Vec::new();
    let mut notes = Vec::new();
    for wanted in tracks {
        let input = resolve_input(wanted.input, global, count);
        if let Some(lost) = wanted.input.filter(|&c| c != input) {
            notes.push(
                CoreMsg::ChannelMissing {
                    track: &wanted.shown_name(),
                    input: &input_label(lost),
                    other: &input_label(input),
                }
                .text(),
            );
        }
        match lanes.iter_mut().find(|lane| lane.input == input) {
            Some(lane) => lane.tracks.push(wanted),
            None => {
                let path = free_path(dir, &wanted, &lanes);
                lanes.push(LanePlan {
                    input,
                    tracks: vec![wanted],
                    path,
                });
            }
        }
    }
    Plan {
        split: true,
        lanes,
        notes,
    }
}

/// Die Seite des Audio Threads: verteilt jeden Block auf die Ringe der Dateien. Keine
/// Allokation, keine Sperre, keine Ausgabe, kein Panic.
pub struct MultiSink {
    lanes: Vec<(Extractor, InputSink)>,
}

impl MultiSink {
    /// Füllt `frames` verlorene Frames in jeder Datei mit Stille, siehe `InputSink::lose`.
    pub fn lose(&mut self, frames: usize) {
        for (extract, sink) in &mut self.lanes {
            sink.lose(frames.saturating_mul(extract.width()));
        }
    }

    /// Legt einen Block des Geräts (alle Kanäle, interleaved) in jeden Ring.
    pub fn push(&mut self, data: &[f32]) {
        for (extract, sink) in &mut self.lanes {
            extract.for_each_block(data, |block| {
                sink.push(block);
            });
        }
    }
}

struct Lane {
    input: InputChannels,
    tracks: Vec<Wanted>,
    recording: Recording,
}

/// Die Seite der Oberfläche: die laufenden Dateien.
pub struct MultiRecording {
    split: bool,
    lanes: Vec<Lane>,
    problems: Vec<String>,
}

/// Neue Spitzen einer Datei für die wachsende Wellenform.
#[derive(Clone, Debug, PartialEq)]
pub struct LaneLive {
    /// Ihre Spuren, leer für alle scharfen.
    pub tracks: Vec<TrackId>,
    /// Die neuen Paare (Minimum, Maximum).
    pub peaks: Vec<(f32, f32)>,
    /// Paare, die verloren gingen, weil die Oberfläche zu spät kam.
    pub lost: u64,
    /// Rate der Datei.
    pub sample_rate: u32,
}

/// Was in einer Datei ankam.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heard {
    /// Signal, nichts Auffälliges.
    Signal,
    /// Die ganze Zeit kein Signal.
    Silence,
    /// Stereo, aber über Sekunden nur auf einer Seite.
    OneSide {
        /// Die belegte Seite, 0 links, 1 rechts.
        side: u16,
        /// Ihr Eingang als Mono Wahl.
        input: InputChannels,
    },
}

/// Die fertige Datei einer Spur.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrackTake {
    /// Die Spur.
    pub track: TrackId,
    /// Name des Clips.
    pub name: String,
    /// Die Datei, geteilt mit allen Spuren desselben Eingangs.
    pub path: PathBuf,
    /// Was am Eingang ankam.
    pub heard: Heard,
}

/// Ergebnis einer beendeten Aufnahme.
#[derive(Debug)]
pub struct Outcome {
    /// Je Spur ihre Datei, leer, wenn die eine Datei auf alle scharfen Spuren gehört.
    pub files: Vec<TrackTake>,
    /// Die erste geschriebene Datei, `None`, wenn keine gelang.
    pub path: Option<PathBuf>,
    /// Verlorene Samples über alle Dateien (in den Dateien als Stille).
    pub dropped: u64,
    /// Fehlende Eingänge und gescheiterte Dateien, mit dem Namen der Spur.
    pub problems: Vec<String>,
}

/// Die Namen der Spuren einer Datei für eine Meldung.
fn names(tracks: &[Wanted]) -> String {
    let names: Vec<_> = tracks.iter().map(Wanted::shown_name).collect();
    names.join(", ")
}

/// Legt die Dateien an und startet ihre Schreiber. `device_channels` sind die Kanäle der Blöcke,
/// die [`MultiSink::push`] bekommt. Ein Fehler nur, wenn keine Datei entstand.
pub fn start(
    plan: Plan,
    rate: u32,
    device_channels: u16,
) -> Result<(MultiSink, MultiRecording), String> {
    let frames = ring_capacity(rate, 1);
    start_with_ring(plan, rate, device_channels, frames)
}

/// [`start`] mit Ringen für `ring_frames` Frames.
pub fn start_with_ring(
    plan: Plan,
    rate: u32,
    device_channels: u16,
    ring_frames: usize,
) -> Result<(MultiSink, MultiRecording), String> {
    let split = plan.split;
    let mut problems = plan.notes;
    let mut sinks = Vec::new();
    let mut lanes = Vec::new();
    for lane in plan.lanes {
        let channels = lane.input.out_channels();
        let format = Format {
            channels,
            sample_rate: rate,
        };
        let started = if lane.input.needed() > device_channels {
            Err(CoreMsg::DeviceLacksInput {
                input: &input_label(lane.input),
            }
            .text())
        } else {
            let capacity = ring_frames.saturating_mul(usize::from(channels));
            record::start(&lane.path, format, capacity)
        };
        match started {
            Ok((sink, recording)) => {
                let extract = Extractor::new(lane.input, device_channels, EXTRACT_FRAMES);
                sinks.push((extract, sink));
                lanes.push(Lane {
                    input: lane.input,
                    tracks: lane.tracks,
                    recording,
                });
            }
            Err(why) if split => problems.push(
                CoreMsg::TrackFileFailed {
                    track: &names(&lane.tracks),
                    why: &why,
                }
                .text(),
            ),
            Err(why) => problems.push(why),
        }
    }
    if lanes.is_empty() {
        return Err(problems.join(". "));
    }
    Ok((
        MultiSink { lanes: sinks },
        MultiRecording {
            split,
            lanes,
            problems,
        },
    ))
}

impl MultiRecording {
    /// Die seit dem letzten Aufruf berechneten Spitzen, je Datei.
    pub fn drain_live(&mut self) -> Vec<LaneLive> {
        let split = self.split;
        self.lanes
            .iter_mut()
            .map(|lane| {
                let mut peaks = Vec::new();
                let lost = lane.recording.drain_peaks(&mut peaks);
                let tracks = lane.tracks.iter().filter(|_| split);
                LaneLive {
                    tracks: tracks.map(|t| t.track).collect(),
                    peaks: peaks.into_iter().map(|p| (p.min, p.max)).collect(),
                    lost,
                    sample_rate: lane.recording.format().sample_rate,
                }
            })
            .collect()
    }

    /// Schließt alle Dateien. Scheitert eine, bleiben die anderen. Der Aufrufer sorgt dafür, dass
    /// der Stream vorher gestoppt ist und [`MultiSink`] nicht mehr lebt: erst dann ist bekannt,
    /// wie viel Stille am Ende noch fehlt.
    pub fn finish(self) -> Outcome {
        let split = self.split;
        let mut out = Outcome {
            files: Vec::new(),
            path: None,
            dropped: 0,
            problems: self.problems,
        };
        for lane in self.lanes {
            let rate = lane.recording.format().sample_rate;
            let levels = lane.recording.levels();
            out.dropped = out.dropped.saturating_add(lane.recording.dropped());
            match lane.recording.finish() {
                Ok(done) => {
                    let heard = heard(lane.input, levels.peaks(), done.frames, rate);
                    for wanted in lane.tracks.iter().filter(|_| split) {
                        out.files.push(TrackTake {
                            track: wanted.track,
                            name: wanted.clip_name(),
                            path: done.path.clone(),
                            heard,
                        });
                    }
                    out.path.get_or_insert(done.path);
                }
                Err(why) if split => out.problems.push(
                    CoreMsg::TrackRecordFailed {
                        track: &names(&lane.tracks),
                        why: &why,
                    }
                    .text(),
                ),
                Err(why) => out.problems.push(why),
            }
        }
        out
    }
}

/// Was aus den Spitzen der beiden Seiten folgt.
fn heard(input: InputChannels, [left, right]: [f32; 2], frames: u64, rate: u32) -> Heard {
    let (first, stereo) = match input {
        InputChannels::Mono(c) => (c, false),
        InputChannels::Stereo(c) => (c, true),
    };
    if left < SILENT && (!stereo || right < SILENT) {
        return Heard::Silence;
    }
    let side = match (left < SILENT, right < SILENT) {
        (false, true) if left >= PRESENT => 0,
        (true, false) if right >= PRESENT => 1,
        _ => return Heard::Signal,
    };
    if !stereo || frames < ONE_SIDE_SECONDS * u64::from(rate) {
        return Heard::Signal;
    }
    Heard::OneSide {
        side,
        input: InputChannels::Mono(first.saturating_add(side)),
    }
}

#[cfg(test)]
#[path = "multi_take_tests.rs"]
mod tests;
