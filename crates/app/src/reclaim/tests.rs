use super::fake::{FakeStream, held, probe};
use super::*;
use crate::input_buffer::open_with_fallback;
use std::sync::mpsc::TryRecvError;
use std::thread::ThreadId;

fn here() -> ThreadId {
    std::thread::current().id()
}

#[test]
fn ending_a_stream_frees_the_state_on_the_owning_thread() {
    let (held, audio, dropped) = held();
    assert_eq!(dropped.try_recv(), Err(TryRecvError::Empty));
    drop(held);
    let at = dropped
        .try_recv()
        .expect("freigegeben, sobald der Stream weg ist");
    assert_ne!(at, audio, "im Audio Thread freigegeben");
    assert_eq!(at, here());
}

#[test]
fn a_stream_that_cannot_be_built_frees_the_state_on_the_caller() {
    let (state, dropped) = probe();
    let built = hold(state, |parked| {
        drop(parked);
        Err::<((), ()), _>("abgelehnt")
    });
    assert_eq!(built.err(), Some("abgelehnt"));
    assert_eq!(dropped.try_recv(), Ok(here()));
}

#[test]
fn a_stream_that_does_not_start_frees_the_state_on_the_caller() {
    let (state, dropped) = probe();
    let built = hold(state, |mut parked| {
        // Wie ein `play`, das scheitert: der Stream lebt schon und endet wieder.
        let stream = FakeStream::play(move || {
            parked.get();
        });
        drop(stream);
        Err::<((), ()), _>("startet nicht")
    });
    assert!(built.is_err());
    assert_eq!(dropped.try_recv(), Ok(here()));
}

#[test]
fn an_unplugged_device_keeps_the_state_until_the_stream_is_released() {
    let (state, dropped) = probe();
    let (held, _) = hold(state, |mut parked| {
        let mut stream = FakeStream::play(move || {
            parked.get();
        });
        stream.unplug();
        Ok::<_, ()>((stream, ()))
    })
    .expect("baut");
    assert_eq!(
        dropped.try_recv(),
        Err(TryRecvError::Empty),
        "der endende Audio Thread hat den Zustand freigegeben"
    );
    drop(held);
    assert_eq!(dropped.try_recv(), Ok(here()));
}

#[test]
fn the_input_relay_does_not_free_the_state_in_the_audio_thread() {
    // Der Eingang reicht den Callback zusätzlich durch eine `Relay`, mit und ohne zweiten
    // Versuch.
    for refused in [false, true] {
        let (state, dropped) = probe();
        let (held, audio) = hold(state, |parked| {
            open_with_fallback(parked, 128, |frames, mut relay| {
                if refused && frames > 0 {
                    return Err("abgelehnt");
                }
                let stream = FakeStream::play(move || {
                    assert!(relay.get().and_then(Parked::get).is_some());
                });
                Ok(stream)
            })
            .map(|(stream, _)| {
                let audio = stream.audio_thread();
                (stream, audio)
            })
        })
        .expect("baut");
        assert_eq!(dropped.try_recv(), Err(TryRecvError::Empty));
        drop(held);
        let at = dropped.try_recv().expect("freigegeben");
        assert_ne!(at, audio, "im Audio Thread freigegeben");
        assert_eq!(at, here());
    }
}
