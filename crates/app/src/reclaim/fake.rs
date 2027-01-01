//! Ein nachgebauter cpal Stream und eine Probe, die merkt, in welchem Thread sie fällt.
//!
//! Wie bei cpal gehört der Callback dem Thread des Streams und fällt dort, wenn er endet. Der
//! Drop des Streams hält den Thread an und wartet auf ihn.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::{JoinHandle, ThreadId};

pub(crate) struct FakeStream {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    audio: ThreadId,
}

impl FakeStream {
    /// Startet den nachgebauten Audio Thread. Er ruft `callback`, bis der Stream fällt.
    pub(crate) fn play(mut callback: impl FnMut() + Send + 'static) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let seen = Arc::clone(&stop);
        let (ran, first) = channel();
        let thread = std::thread::Builder::new()
            .name("fake_alsa".to_owned())
            .spawn(move || {
                callback();
                let _ = ran.send(());
                while !seen.load(Ordering::Acquire) {
                    std::thread::park_timeout(std::time::Duration::from_millis(1));
                    callback();
                }
            })
            .expect("Thread startet");
        first.recv().expect("der Callback läuft");
        Self {
            stop,
            audio: thread.thread().id(),
            thread: Some(thread),
        }
    }

    pub(crate) fn audio_thread(&self) -> ThreadId {
        self.audio
    }

    /// Das Gerät ist weg: der Thread endet von selbst, der Stream bleibt bestehen.
    pub(crate) fn unplug(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            thread.join().expect("Thread endet");
        }
    }
}

impl Drop for FakeStream {
    fn drop(&mut self) {
        self.unplug();
    }
}

/// Meldet beim Fallen den Thread.
pub(crate) struct Probe(Sender<ThreadId>);

impl Drop for Probe {
    fn drop(&mut self) {
        let _ = self.0.send(std::thread::current().id());
    }
}

pub(crate) fn probe() -> (Probe, Receiver<ThreadId>) {
    let (dropped, at) = channel();
    (Probe(dropped), at)
}

/// Ein laufender Stream mit der Probe als Zustand seines Callbacks, dazu sein Audio Thread und
/// wo die Probe fällt.
pub(crate) fn held() -> (super::Held, ThreadId, Receiver<ThreadId>) {
    let (state, dropped) = probe();
    let (held, audio) = super::hold(state, |mut parked| {
        let stream = FakeStream::play(move || {
            assert!(parked.get().is_some());
        });
        let audio = stream.audio_thread();
        Ok::<_, ()>((stream, audio))
    })
    .expect("baut");
    (held, audio, dropped)
}
