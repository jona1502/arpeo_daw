//! Aufträge zum Öffnen von außen (ADR 0099). Sie gehen den Weg von "Öffnen", mit der Frage bei
//! ungespeicherten Änderungen, und nie mitten in einer Aufnahme.

use std::path::Path;

use gpui::Window;

use super::*;
use crate::persist::OpenRequests;

/// So oft schaut die Shell nach einem Auftrag.
const LOOK_EVERY: Duration = Duration::from_millis(200);

impl Shell {
    /// Öffnet, was die app in `requests` legt, solange das Fenster lebt.
    pub(crate) fn watch_open_requests(
        &mut self,
        requests: OpenRequests,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(LOOK_EVERY).await;
                let alive = this.update_in(cx, |shell, window, cx| {
                    shell.take_open_request(&requests, window, cx);
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn take_open_request(
        &mut self,
        requests: &OpenRequests,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Erst nach dem ersten Zeichnen (dort steht die Frage nach der Wiederherstellung an) und
        // nach jedem laufenden Dateivorgang. Bis dahin bleibt der Auftrag liegen.
        let free = self.files.close_hooked && !self.files.busy && self.files.request.is_none();
        if !free || !requests.is_waiting() {
            return;
        }
        let Some(path) = requests.take() else {
            return;
        };
        window.activate_window();
        if self.capturing || self.chrome.recording {
            self.say(
                "Während der Aufnahme wird kein Projekt geöffnet. Erst stoppen, dann noch \
                 einmal öffnen.",
                cx,
            );
        } else if self.project_file() == Some(Path::new(&path)) {
            self.say("Dieses Projekt ist schon offen", cx);
        } else {
            self.file_command(FileCommand::Open(Some(path)), cx);
        }
    }
}
