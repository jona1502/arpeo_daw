//! Verteilt die Frames des Abgriffs an die laufende Aufnahme des Masters (ADR 0030).
//!
//! Eine Aufnahme beginnt am Frame, das die Oberfläche bei ihrer Bitte genannt hat
//! (`PositionReader::anchor` der Engine), nicht erst dann, wenn der Capture Thread die Bitte
//! bearbeitet. Dafür behält der Zulauf die zuletzt gelesenen Frames: was der Thread seit der
//! Bitte schon abgeholt hat, kommt aus diesem Vorlauf in die Datei.

use crate::i18n::CoreMsg;
use rustdaw_engine::TAP_FRAMES;

use crate::capture::History;
use crate::record;

struct Take {
    sink: record::InputSink,
    recording: record::Recording,
    /// Erstes Frame, das in die Datei gehört.
    from: u64,
}

/// Vorlauf und laufende Aufnahme.
#[derive(Default)]
pub(crate) struct TakeFeed {
    /// Die letzten Frames, erst ab dem ersten Abgriff angelegt.
    recent: Option<History>,
    /// Nummer des Frames nach dem neuesten, gezählt wie `MasterTap::next_frame`.
    next: u64,
    /// Noch vor uns liegende Lücke: erstes verworfenes Frame und Anzahl.
    gap: Option<(u64, u64)>,
    take: Option<Take>,
}

impl TakeFeed {
    /// Ein neuer Abgriff (andere Engine), dessen nächstes Frame die Nummer `next` hat. Eine
    /// laufende Aufnahme nimmt ab hier alles.
    pub(crate) fn reset(&mut self, next: u64) {
        self.recent = Some(History::new(TAP_FRAMES));
        self.next = next;
        self.gap = None;
        if let Some(take) = &mut self.take {
            take.from = 0;
        }
    }

    /// Nimmt die nächsten gelesenen Frames (verschachtelt, stereo).
    pub(crate) fn push(&mut self, mut frames: &[f32]) {
        if let Some((at, len)) = self.gap {
            let before = usize::try_from(at.saturating_sub(self.next)).unwrap_or(usize::MAX);
            if let Some((head, rest)) = frames.split_at_checked(before.saturating_mul(2)) {
                self.gap = None;
                self.accept(head);
                self.resync(at.saturating_add(len));
                frames = rest;
            }
        }
        self.accept(frames);
    }

    fn accept(&mut self, frames: &[f32]) {
        let first = self.next;
        self.next = first.saturating_add((frames.len() / 2) as u64);
        if let Some(recent) = &mut self.recent {
            recent.push(frames);
        }
        if let Some(take) = &mut self.take {
            let skip = usize::try_from(take.from.saturating_sub(first)).unwrap_or(usize::MAX);
            if let Some(rest) = frames.get(skip.saturating_mul(2)..) {
                take.sink.push(rest);
            }
        }
    }

    /// Der Abgriff hat `len` Frames verworfen, nach den `after` Frames, die er noch hält.
    pub(crate) fn lose(&mut self, after: usize, len: u64) {
        match &mut self.gap {
            Some((_, pending)) => *pending = pending.saturating_add(len),
            None => self.gap = Some((self.next.saturating_add(after as u64), len)),
        }
    }

    /// Springt über verworfene Frames zum Frame `next`. Der Vorlauf hängt dann nicht mehr
    /// zusammen und wird geleert, eine laufende Aufnahme zählt und füllt die Lücke.
    fn resync(&mut self, next: u64) {
        if next != self.next {
            if let Some(take) = &mut self.take {
                let lost = next.saturating_sub(self.next.max(take.from));
                take.sink.lose(samples(lost));
            }
            self.next = next;
            if let Some(recent) = &mut self.recent {
                recent.clear();
            }
        }
    }

    /// Nur für Tests: die Nummer des Frames, bis zu dem alles gelesen und, läuft eine Aufnahme,
    /// auch geschrieben ist.
    #[cfg(all(test, feature = "gui"))]
    pub(crate) fn settled_frame(&self) -> u64 {
        let queued = self.take.as_ref().map_or(0, |t| t.sink.queued() / 2);
        self.next.saturating_sub(queued as u64)
    }

    /// Beginnt die Aufnahme ab Frame `from`. Bereits gelesene Frames ab dort kommen aus dem
    /// Vorlauf, was er nicht mehr hat, gilt als verloren und wird Stille: so passt die Datei zur
    /// Zeitleiste.
    pub(crate) fn begin(
        &mut self,
        mut sink: record::InputSink,
        recording: record::Recording,
        from: u64,
    ) {
        let back = usize::try_from(self.next.saturating_sub(from)).unwrap_or(usize::MAX);
        if let Some(recent) = &self.recent {
            let kept = back.min(recent.frames());
            sink.lose(samples((back - kept).min(TAP_FRAMES) as u64));
            let (a, b) = recent.slices();
            let skip = 2 * (recent.frames() - kept);
            sink.push(a.get(skip..).unwrap_or_default());
            sink.push(b.get(skip.saturating_sub(a.len())..).unwrap_or_default());
        }
        self.take = Some(Take {
            sink,
            recording,
            from,
        });
    }

    /// Ob eine Aufnahme läuft.
    pub(crate) fn taking(&self) -> bool {
        self.take.is_some()
    }

    /// Beendet die Aufnahme und schließt die Datei.
    pub(crate) fn finish(&mut self) -> Result<record::Finished, String> {
        let take = self
            .take
            .take()
            .ok_or_else(|| CoreMsg::NoMasterRecording.text())?;
        drop(take.sink);
        take.recording.finish()
    }
}

/// Verschachtelte Samples in `frames` Stereo Frames.
fn samples(frames: u64) -> usize {
    usize::try_from(frames.saturating_mul(2)).unwrap_or(usize::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frames(from: usize, n: usize) -> Vec<f32> {
        (2 * from..2 * (from + n)).map(|i| i as f32).collect()
    }

    fn writer(name: &str) -> (std::path::PathBuf, record::InputSink, record::Recording) {
        let path = std::env::temp_dir().join(format!("arpeo-feed-{}-{name}", std::process::id()));
        let format = record::Format {
            channels: 2,
            sample_rate: 48_000,
        };
        let (sink, recording) = record::start(&path, format, 4_096).unwrap();
        (path, sink, recording)
    }

    fn written(feed: &mut TakeFeed, path: &std::path::Path) -> Vec<f32> {
        finished(feed, path).0
    }

    /// Die Samples der Datei und die als verloren gezählten.
    fn finished(feed: &mut TakeFeed, path: &std::path::Path) -> (Vec<f32>, u64) {
        let done = feed.finish().unwrap();
        let mut reader = hound::WavReader::open(path).unwrap();
        let samples = reader.samples::<f32>().map(Result::unwrap).collect();
        let _ = std::fs::remove_file(path);
        (samples, done.dropped)
    }

    #[test]
    fn a_start_before_a_gap_is_filled_with_silence() {
        let mut feed = TakeFeed::default();
        feed.reset(0);
        feed.push(&frames(0, 10));
        // Der Ring hat die Frames 10 bis 19 verworfen: der Vorlauf davor gilt nicht mehr.
        feed.resync(20);
        feed.push(&frames(20, 5));
        let (path, sink, recording) = writer("gap");
        feed.begin(sink, recording, 17);
        let mut want = vec![0.0; 2 * 3];
        want.extend(frames(20, 5));
        // Die Stille ersetzt drei Frames zu zwei Samples.
        assert_eq!(finished(&mut feed, &path), (want, 6));
    }

    #[test]
    fn a_start_in_the_future_skips_up_to_it() {
        let mut feed = TakeFeed::default();
        feed.reset(100);
        let (path, sink, recording) = writer("future");
        feed.begin(sink, recording, 104);
        feed.push(&frames(100, 3));
        feed.push(&frames(103, 3));
        assert_eq!(written(&mut feed, &path), frames(104, 2));
    }

    #[test]
    fn a_running_take_continues_with_a_new_tap() {
        let mut feed = TakeFeed::default();
        feed.reset(0);
        let (path, sink, recording) = writer("swap");
        feed.begin(sink, recording, 2);
        feed.push(&frames(0, 4));
        feed.reset(0);
        feed.push(&frames(0, 2));
        let mut want = frames(2, 2);
        want.extend(frames(0, 2));
        assert_eq!(written(&mut feed, &path), want);
    }
}
