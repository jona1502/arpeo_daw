//! Aufnahmen, deren Datei noch aussteht oder nicht ins Projekt kam: Schließen und Wechseln warten
//! auf sie, und was nicht hineinging, steht mit seinem Pfad in einem Dialog, bis er bestätigt ist.

use crate::i18n::{CommonKey, WindowsKey, WindowsMsg};
use std::path::Path;

use gpui::{AsyncWindowContext, PromptButton, PromptLevel, WeakEntity};

use super::*;

/// So lange wartet Schließen oder Wechseln, bevor der Nutzer gefragt wird.
pub(super) const RECORDING_WAIT: Duration = Duration::from_secs(5);

const RECORDING_POLL: Duration = Duration::from_millis(50);

/// Dateien, aus denen nichts wurde.
struct Lost {
    why: String,
    paths: Vec<PathBuf>,
}

type Reveal = Rc<dyn Fn(&Path, &mut App)>;

/// Die noch nicht bestätigten Meldungen.
pub(super) struct LostTakes {
    queue: Vec<Lost>,
    /// Es wird noch auf weitere Meldungen gewartet.
    collecting: bool,
    /// Der Dialog ist offen.
    showing: bool,
    /// Zeigt eine Datei im Dateimanager.
    reveal: Reveal,
}

impl Default for LostTakes {
    fn default() -> Self {
        Self {
            queue: Vec::new(),
            collecting: false,
            showing: false,
            reveal: Rc::new(|path, cx| cx.reveal_path(path)),
        }
    }
}

impl Shell {
    #[cfg(test)]
    pub(super) fn set_reveal(&mut self, reveal: impl Fn(&Path, &mut App) + 'static) {
        self.lost.reveal = Rc::new(reveal);
    }

    /// Aus den Dateien `paths` wurde nichts, `why` sagt warum.
    pub(super) fn lose_take(&mut self, why: &str, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.lost.queue.push(Lost {
            why: why.to_owned(),
            paths,
        });
        cx.notify();
    }

    /// Ob der Dialog offen ist.
    pub(super) fn lost_dialog_open(&self) -> bool {
        self.lost.showing
    }

    /// Ob es eine Meldung gibt, die noch niemand gesehen hat.
    pub(super) fn lost_takes_waiting(&self) -> bool {
        !self.lost.queue.is_empty()
    }

    /// Teil von `render`: öffnet den Dialog, sobald nichts mehr aufgenommen oder gelesen wird
    /// und keine andere Frage offen ist. Auf ausstehende Dateien wartet er kurz, so sammeln
    /// sich ihre Meldungen in einem.
    pub(super) fn show_lost_takes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.lost.collecting || !self.may_show_lost(window, cx) {
            return;
        }
        self.lost.collecting = true;
        cx.spawn_in(window, async move |this, cx| {
            wait_for_recordings(&this, cx).await;
            let ready = this.update_in(cx, |shell, window, cx| {
                shell.lost.collecting = false;
                let ready = shell.may_show_lost(window, cx);
                shell.lost.showing |= ready;
                ready
            });
            if matches!(ready, Ok(true)) {
                show_lost(&this, cx).await;
            }
        })
        .detach();
    }

    /// Ob es eine Meldung gibt und gerade nichts im Weg steht.
    fn may_show_lost(&self, window: &Window, cx: &App) -> bool {
        let busy = self.capturing
            || self.is_file_command_running()
            || window.has_active_prompt()
            || self.song_page.read(cx).is_reading_recording();
        !busy && !self.lost.showing && !self.lost.queue.is_empty()
    }

    /// Ob noch eine Datei einer Aufnahme kommt oder gelesen wird, auf die jemand wartet.
    pub(super) fn recording_in_flight(&self, cx: &App) -> bool {
        self.layer_takes.iter().any(|p| !p.abandoned)
            || self.song_page.read(cx).is_reading_recording()
    }

    /// Der Nutzer wartet nicht länger. Kommt die Datei noch, landet sie wie sonst.
    fn give_up_recordings(&mut self, cx: &mut Context<Self>) {
        for pending in &mut self.layer_takes {
            pending.abandoned = true;
        }
        self.song_page.update(cx, |page, _| page.abandon_reading());
    }

    /// Was beim Warten im Dialog steht.
    fn in_flight_detail(&self, cx: &App) -> String {
        let reading = self.song_page.read(cx).reading_paths();
        if reading.is_empty() {
            WindowsKey::TakeNotArrived.t().to_owned()
        } else {
            let paths: Vec<String> = reading.iter().map(|p| p.display().to_string()).collect();
            WindowsMsg::NotYetRead {
                paths: &paths.join("\n"),
            }
            .text()
        }
    }
}

/// Zeigt die gesammelten Meldungen, bis keine mehr da ist.
pub(super) async fn show_lost(this: &WeakEntity<Shell>, cx: &mut AsyncWindowContext) {
    loop {
        let next = this.update(cx, |shell, _| {
            let lost = std::mem::take(&mut shell.lost.queue);
            shell.lost.showing = !lost.is_empty();
            (lost, shell.lost.reveal.clone())
        });
        let Ok((lost, reveal)) = next else {
            return;
        };
        let Some(first) = lost.iter().find_map(|l| l.paths.first().cloned()) else {
            break;
        };
        let detail: Vec<String> = lost
            .iter()
            .map(|l| {
                let paths: Vec<String> = l.paths.iter().map(|p| p.display().to_string()).collect();
                format!("{}:\n{}", l.why, paths.join("\n"))
            })
            .collect();
        let detail = detail.join("\n\n");
        loop {
            let answer = cx.prompt(
                PromptLevel::Warning,
                WindowsKey::TakeNotInProject.t(),
                Some(&detail),
                &[
                    PromptButton::ok(CommonKey::Ok.t()),
                    PromptButton::new(WindowsKey::OpenFolder.t()),
                ],
            );
            // Nach "Ordner öffnen" bleibt der Pfad stehen, bis OK gedrückt ist.
            if !matches!(answer.await, Ok(1)) {
                break;
            }
            if cx.update(|_, cx| reveal(&first, cx)).is_err() {
                return;
            }
        }
    }
    this.update(cx, |shell, cx| {
        shell.lost.showing = false;
        cx.notify();
    })
    .ok();
}

/// Wartet höchstens [`RECORDING_WAIT`] auf ausstehende Aufnahmen. `true`, wenn keine mehr
/// aussteht.
async fn wait_for_recordings(this: &WeakEntity<Shell>, cx: &mut AsyncWindowContext) -> bool {
    // Beginnt inzwischen eine neue Aufnahme, gibt es auf nichts mehr zu warten.
    let waiting = |cx: &mut AsyncWindowContext| {
        this.read_with(cx, |shell, cx| {
            !shell.capturing && shell.recording_in_flight(cx)
        })
        .unwrap_or(false)
    };
    let mut waited = Duration::ZERO;
    while waiting(cx) && waited < RECORDING_WAIT {
        cx.background_executor().timer(RECORDING_POLL).await;
        waited += RECORDING_POLL;
    }
    !waiting(cx)
}

/// Wartet vor dem Schließen oder Wechseln auf ausstehende Aufnahmen. Kommt nach
/// [`RECORDING_WAIT`] noch nichts, darf der Nutzer mit `go_on` trotzdem weiter: das Programm
/// hängt nie. `false`, wenn er abbricht.
pub(super) async fn finish_recordings(
    this: &WeakEntity<Shell>,
    cx: &mut AsyncWindowContext,
    go_on: &'static str,
) -> bool {
    loop {
        this.update(cx, |shell, cx| {
            if shell.recording_in_flight(cx) {
                shell.say(WindowsKey::TakeFinishing.t(), cx);
            }
        })
        .ok();
        let arrived = wait_for_recordings(this, cx).await;
        // Während des Wartens begonnen: erst stoppen.
        let recording = this.update(cx, |shell, cx| {
            if shell.capturing {
                shell.say(WindowsKey::StopRecordingFirst.t(), cx);
            }
            shell.capturing
        });
        if !matches!(recording, Ok(false)) {
            return false;
        }
        if arrived {
            return true;
        }
        let Ok(detail) = this.read_with(cx, |shell, cx| shell.in_flight_detail(cx)) else {
            return false;
        };
        let answer = cx.prompt(
            PromptLevel::Warning,
            WindowsKey::TakeNotReady.t(),
            Some(&detail),
            &[
                PromptButton::ok(WindowsKey::KeepWaiting.t()),
                PromptButton::new(go_on),
                PromptButton::cancel(CommonKey::Cancel.t()),
            ],
        );
        match answer.await {
            Ok(0) => {}
            Ok(1) => {
                this.update(cx, |shell, cx| shell.give_up_recordings(cx))
                    .ok();
                return true;
            }
            _ => return false,
        }
    }
}
