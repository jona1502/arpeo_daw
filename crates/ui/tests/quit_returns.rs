//! Der Neustart nach einem Update verlässt sich darauf, dass `Application::run` zurückkehrt, wenn
//! das letzte Fenster zugeht. Läuft ohne Anzeige über die Headless Verbindung von gpui, mit
//! derselben Ereignisschleife wie unter Wayland und X11.

#![cfg(target_os = "linux")]

use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;

use gpui::{App, AppContext, Context, Empty, IntoElement, QuitMode, Render, Window, WindowOptions};

struct Nothing;

impl Render for Nothing {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

#[test]
fn run_returns_after_the_last_window_closes() {
    let (done, waiting) = channel::<()>();
    // Hängt `run`, bricht der Test ab, statt ewig zu warten.
    std::thread::spawn(move || {
        if waiting.recv_timeout(Duration::from_secs(30)) == Err(RecvTimeoutError::Timeout) {
            eprintln!("Application::run kehrt nicht zurück");
            std::process::abort();
        }
    });
    gpui_platform::headless()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(|cx: &mut App| {
            let window = cx.open_window(WindowOptions::default(), |_, cx| cx.new(|_| Nothing));
            cx.spawn(async move |cx| {
                let window = window.await.expect("Fenster");
                window
                    .update(cx, |_, window, _| window.remove_window())
                    .expect("Fenster lebt");
            })
            .detach();
        });
    done.send(()).expect("Wächter wartet");
}
