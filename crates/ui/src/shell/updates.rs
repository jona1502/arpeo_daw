//! Updates in der Shell: erste Frage, Suche im Hintergrund, Marke und Fortschritt in der
//! Titelleiste, Dialog und Neustart. Der Ablauf selbst steht ohne gpui in [`crate::update`].

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use gpui::{
    AnyElement, AsyncWindowContext, FontWeight, KeyDownEvent, PromptButton, PromptLevel, WeakEntity,
};

use super::lost_takes::{finish_recordings, show_lost};
use super::project::confirm_leave;
use super::*;
use crate::design::{FIELD_RADIUS, FONT_CHIP, FONT_POPUP_TITLE, POPUP_RADIUS};
use crate::mixer::view::NameTip;
use crate::settings_view::UpdateInfo;
use crate::update::{
    Blockers, Mode, NoUpdater, Offer, Outcome, Phase, UpdateError, UpdateFlow, Updater,
    block_reason, check_due, notes_lines, size_text,
};
use crate::widgets::floating::Floating;

/// Breite des Dialogs.
const DIALOG_W: f32 = 520.0;
/// Höchste Höhe der Neuerungen, darüber scrollen sie.
const NOTES_MAX_H: f32 = 260.0;
/// Höhe der Knöpfe.
const BUTTON_H: f32 = 28.0;

/// Eine Meldung, die auf ihr Fenster wartet.
struct Notice {
    level: PromptLevel,
    title: String,
    detail: String,
    /// Erst zeigen, wenn nichts läuft: sie kommt nicht auf einen Klick hin.
    quiet: bool,
}

/// Was die Shell zum Updater hält.
pub(super) struct UpdateHost {
    port: Arc<dyn Updater>,
    mode: Mode,
    pub(super) flow: UpdateFlow,
    /// Der Fokus des offenen Dialogs.
    dialog: Option<FocusHandle>,
    open_requested: bool,
    /// Die Frage nach der Suche wurde in dieser Sitzung gestellt.
    asked: bool,
    /// Die Suche beim Start ist erledigt oder nicht fällig.
    auto_done: bool,
    notices: VecDeque<Notice>,
    shown_percent: Option<u8>,
}

impl Default for UpdateHost {
    fn default() -> Self {
        Self {
            port: Arc::new(NoUpdater),
            mode: Mode::Off,
            flow: UpdateFlow::default(),
            dialog: None,
            open_requested: false,
            asked: false,
            auto_done: false,
            notices: VecDeque::new(),
            shown_percent: None,
        }
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl Shell {
    /// Setzt den Updater (siehe [`Updater`]).
    pub fn set_updater(&mut self, port: Arc<dyn Updater>, cx: &mut Context<Self>) {
        let mode = port.mode();
        self.chrome.update_version = (mode == Mode::Active).then(|| port.current_version());
        self.updates = UpdateHost {
            port,
            mode,
            ..UpdateHost::default()
        };
        if mode == Mode::Active {
            self.recall_update(cx);
        }
        cx.notify();
    }

    /// Die Marke vom letzten Lauf steht gleich wieder da, ohne Anfrage.
    fn recall_update(&mut self, cx: &mut Context<Self>) {
        let port = self.updates.port.clone();
        let work = cx.background_spawn(async move { port.remembered() });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            this.update(cx, |shell, cx| {
                match result {
                    Ok(Some(offer)) => {
                        let skipped = shell.prefs.update_skipped();
                        shell.updates.flow.remembered(offer, skipped.as_deref());
                    }
                    Ok(None) => {}
                    Err(error) => shell.report_update_error(&error, true),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Ob es Befehle zum Suchen gibt.
    pub(super) fn updates_active(&self) -> bool {
        self.updates.mode == Mode::Active
    }

    /// Was die Einstellungen über Updates zeigen.
    pub(super) fn update_info(&self) -> Option<UpdateInfo> {
        (self.updates.mode != Mode::Off).then(|| UpdateInfo {
            mode: self.updates.mode,
            version: self.updates.port.current_version(),
        })
    }

    /// Die Antwort auf die Suche beim Start wurde in den Einstellungen geändert.
    pub(super) fn update_consent_changed(&mut self, on: bool) {
        if on {
            self.updates.auto_done = false;
        }
    }

    /// Ob nichts läuft, das eine Frage von selbst stören würde.
    fn quiet_for_updates(&self) -> bool {
        !self.state.transport.playing
            && !self.state.play_waiting()
            && !self.chrome.recording
            && !self.capturing
            && !self.modal_open()
            && !self.is_file_command_running()
            && !self.file_request_waiting()
            && !self.lost_dialog_open()
    }

    fn question_due(&self) -> bool {
        self.updates_active()
            && !self.updates.asked
            && self.prefs.update_check().is_none()
            && self.quiet_for_updates()
    }

    fn notice_due(&self) -> bool {
        let quiet = self.quiet_for_updates();
        self.updates
            .notices
            .front()
            .is_some_and(|n| !n.quiet || quiet)
    }

    /// Ein Takt: die Suche beim Start, Fortschritt und wartende Fenster. `true`, wenn neu zu
    /// zeichnen ist.
    pub(super) fn update_tick(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.updates_active() {
            return false;
        }
        if !self.updates.auto_done && self.prefs.update_check() == Some(true) {
            self.updates.auto_done = true;
            if check_due(now_secs(), self.prefs.update_checked_at()) {
                self.start_update_check(false, cx);
            }
        }
        let percent = self.updates.flow.percent();
        let moved = std::mem::replace(&mut self.updates.shown_percent, percent) != percent;
        moved
            || self.question_due()
            || self.notice_due()
            || (self.updates.open_requested && !self.modal_open())
    }

    /// Sucht im Hintergrund. `manual`: der Nutzer hat es verlangt und bekommt eine Antwort.
    pub(super) fn start_update_check(&mut self, manual: bool, cx: &mut Context<Self>) {
        if !self.updates_active() {
            return;
        }
        if !self.updates.flow.start_check(manual) {
            if manual {
                match self.updates.flow.phase() {
                    Phase::Ready { .. } => self.updates.open_requested = true,
                    Phase::Downloading { .. } => self.say("Das Update wird schon geladen", cx),
                    _ => self.say("Die Suche läuft schon", cx),
                }
            }
            cx.notify();
            return;
        }
        self.prefs.set_update_checked_at(now_secs());
        if manual {
            self.say("Suche nach Updates …", cx);
        }
        let port = self.updates.port.clone();
        let work = cx.background_spawn(async move { port.check() });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            this.update(cx, |shell, cx| shell.on_update_checked(result, cx))
                .ok();
        })
        .detach();
    }

    fn on_update_checked(
        &mut self,
        result: Result<Option<Offer>, UpdateError>,
        cx: &mut Context<Self>,
    ) {
        let manual = self.updates.flow.check_is_manual();
        let skipped = self.prefs.update_skipped();
        match self.updates.flow.checked(result, skipped.as_deref()) {
            Outcome::Show => {
                self.status = None;
                self.updates.open_requested = true;
            }
            Outcome::UpToDate => {
                self.status = None;
                let version = self.updates.port.current_version();
                self.updates.notices.push_back(Notice {
                    level: PromptLevel::Info,
                    title: "Arpeo ist aktuell".to_owned(),
                    detail: format!("Version {version} ist die neueste."),
                    quiet: false,
                });
            }
            Outcome::Failed(error) => {
                self.status = None;
                // Von selbst nur einmal je Version.
                if !manual && let UpdateError::ManualInstall(version) = &error {
                    self.prefs.set_update_skipped(version);
                }
                self.report_update_error(&error, !manual);
            }
            _ => {}
        }
        cx.notify();
    }

    fn report_update_error(&mut self, error: &UpdateError, quiet: bool) {
        let level = if *error == UpdateError::Signature {
            PromptLevel::Critical
        } else {
            PromptLevel::Warning
        };
        self.updates.notices.push_back(Notice {
            level,
            title: error.title().to_owned(),
            detail: error.detail(),
            quiet,
        });
    }

    /// Lädt die angebotene Version im Hintergrund.
    pub(super) fn start_update_download(&mut self, cx: &mut Context<Self>) {
        let Some((offer, progress)) = self.updates.flow.start_download() else {
            return;
        };
        let port = self.updates.port.clone();
        let work = cx.background_spawn(async move { port.download(&offer, &progress) });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            this.update(cx, |shell, cx| {
                match shell.updates.flow.downloaded(result) {
                    Outcome::Staged => {
                        shell.say("Update geladen, oben „Neu starten“", cx);
                    }
                    Outcome::Cancelled => shell.say("Download abgebrochen", cx),
                    // Der Nutzer arbeitet inzwischen weiter.
                    Outcome::Failed(error) => shell.report_update_error(&error, true),
                    _ => {}
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Bricht den Download ab.
    pub(super) fn cancel_update(&mut self, cx: &mut Context<Self>) {
        self.updates.flow.cancel();
        cx.notify();
    }

    fn skip_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(version) = self.updates.flow.skip() {
            self.prefs.set_update_skipped(&version);
        }
        self.close_update_dialog(window, cx);
    }

    /// Was gerade läuft. `saving` sagt, ob ein Dateivorgang zählt: der Neustart selbst ist einer.
    fn update_blockers(&self, saving: bool, cx: &App) -> Blockers {
        let page = self.song_page.read(cx);
        Blockers {
            playing: self.state.transport.playing
                || self.state.play_waiting()
                || page.pad_playing(),
            recording: self.chrome.recording || self.capturing,
            pending_take: self.recording_in_flight(cx) || self.lost_takes_waiting(),
            exporting: self.is_exporting(),
            job: page.is_busy_besides_recordings(),
            saving,
        }
    }

    /// Warum der Neustart gerade gesperrt ist.
    pub(super) fn restart_reason(&self, cx: &App) -> Option<&'static str> {
        let saving = self.is_saving() || self.is_file_command_running();
        block_reason(&self.update_blockers(saving, cx))
    }

    fn request_restart(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.restart_reason(cx).is_some() {
            return;
        }
        self.close_update_dialog(window, cx);
        self.file_command(FileCommand::Restart, cx);
    }

    /// Teil von `render`: die erste Frage, wartende Meldungen und der Dialog.
    pub(super) fn run_update_requests(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.updates_active() || window.has_active_prompt() {
            return;
        }
        if self.question_due() {
            self.ask_for_update_check(window, cx);
        } else if self.notice_due()
            && let Some(notice) = self.updates.notices.pop_front()
        {
            // Die Antwort braucht niemand, der Dialog bleibt bis zum Klick.
            drop(window.prompt(
                notice.level,
                &notice.title,
                Some(&notice.detail),
                &[PromptButton::ok("OK")],
                cx,
            ));
        } else if self.updates.open_requested && !self.modal_open() {
            self.updates.open_requested = false;
            self.remember_focus(window, cx);
            let focus = cx.focus_handle();
            window.focus(&focus, cx);
            self.updates.dialog = Some(focus);
        }
    }

    fn ask_for_update_check(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.updates.asked = true;
        let answer = window.prompt(
            PromptLevel::Info,
            "Beim Start nach Updates suchen?",
            Some(
                "Bei der Suche fragt Arpeo bei GitHub nach neuen Versionen. GitHub sieht dabei \
                 deine IP-Adresse und den Zeitpunkt; Arpeo sendet keine Kennung und keine \
                 Nutzungsdaten.",
            ),
            &[PromptButton::ok("Ja, suchen"), PromptButton::cancel("Nein")],
            cx,
        );
        cx.spawn(async move |this, cx| {
            let Ok(answer) = answer.await else {
                return;
            };
            this.update(cx, |shell, cx| {
                shell.prefs.set_update_check(answer == 0);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Ob der Dialog offen ist.
    pub(super) fn updates_dialog_open(&self) -> bool {
        self.updates.dialog.is_some()
    }

    /// Der Fokus des offenen Dialogs.
    pub(super) fn update_dialog_focus(&self) -> Option<FocusHandle> {
        self.updates.dialog.clone()
    }

    fn close_update_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.updates.dialog.take().is_some() {
            self.restore_focus(window, cx);
            cx.notify();
        }
    }

    /// Marke und Fortschritt in der Titelleiste, `None` wenn es nichts zu zeigen gibt.
    pub(super) fn update_mark(&self, t: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let row = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .px(px(8.0))
            .text_size(px(FONT_CHIP));
        let open = cx.listener(|shell, _: &gpui::ClickEvent, _window, cx| {
            shell.updates.open_requested = true;
            cx.notify();
        });
        match self.updates.flow.phase() {
            Phase::Idle => None,
            Phase::Available(offer) => Some(
                row.child(
                    button(
                        "update-mark",
                        &format!("Update {}", offer.version),
                        true,
                        true,
                        t,
                    )
                    .on_click(open),
                )
                .into_any_element(),
            ),
            Phase::Downloading { .. } => {
                let percent = self.updates.flow.percent().unwrap_or(0);
                let text = if self.updates.flow.cancelling() {
                    "Wird abgebrochen …".to_owned()
                } else {
                    format!("Update {percent} %")
                };
                Some(
                    row.child(
                        div()
                            .debug_selector(|| "update-progress".into())
                            .child(text),
                    )
                    .when(!self.updates.flow.cancelling(), |row| {
                        row.child(
                            button("update-cancel", "Abbrechen", false, true, t).on_click(
                                cx.listener(|shell, _, _window, cx| shell.cancel_update(cx)),
                            ),
                        )
                    })
                    .into_any_element(),
                )
            }
            Phase::Ready { offer, .. } => {
                let tip = match self.restart_reason(cx) {
                    Some(reason) => reason.to_owned(),
                    None => format!("Version {} ist geladen", offer.version),
                };
                let t2 = *t;
                Some(
                    row.child(
                        button("update-mark", "Neu starten", true, true, t)
                            .hint(move || NameTip(tip.clone().into(), t2))
                            .on_click(open),
                    )
                    .into_any_element(),
                )
            }
        }
    }

    fn on_update_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        if event.is_held {
            return;
        }
        match event.keystroke.key.as_str() {
            "escape" => self.close_update_dialog(window, cx),
            "enter" => match self.updates.flow.phase() {
                Phase::Available(_) => {
                    self.close_update_dialog(window, cx);
                    self.start_update_download(cx);
                }
                Phase::Ready { .. } => self.request_restart(window, cx),
                _ => {}
            },
            _ => {}
        }
    }

    /// Der Dialog zur angebotenen oder geladenen Version.
    pub(super) fn update_dialog(
        &self,
        t: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let focus = self.updates.dialog.as_ref()?;
        let current = self.updates.port.current_version();
        let (title, offer, ready) = match self.updates.flow.phase() {
            Phase::Available(offer) => ("Update verfügbar", offer, false),
            Phase::Ready { offer, .. } => ("Update geladen", offer, true),
            _ => return None,
        };
        let muted = Hsla::from(t.text_muted);
        let later = button("update-later", "Später", false, true, t)
            .on_click(cx.listener(|shell, _, window, cx| shell.close_update_dialog(window, cx)));
        let reason = if ready { self.restart_reason(cx) } else { None };
        let mut actions = div().flex().flex_none().justify_end().gap(px(8.0));
        if ready {
            actions = actions.child(later).child(
                button("update-restart", "Neu starten", true, reason.is_none(), t).on_click(
                    cx.listener(|shell, _, window, cx| shell.request_restart(window, cx)),
                ),
            );
        } else {
            actions = actions
                .child(
                    button("update-skip", "Version überspringen", false, true, t).on_click(
                        cx.listener(|shell, _, window, cx| shell.skip_update(window, cx)),
                    ),
                )
                .child(later)
                .child(
                    button(
                        "update-download",
                        "Herunterladen und installieren",
                        true,
                        true,
                        t,
                    )
                    .on_click(cx.listener(|shell, _, window, cx| {
                        shell.close_update_dialog(window, cx);
                        shell.start_update_download(cx);
                    })),
                );
        }
        // Eine leere Zeile behält ihre Höhe.
        let lines = notes_lines(&offer.notes).into_iter().map(|line| {
            div().child(if line.is_empty() {
                " ".to_owned()
            } else {
                line
            })
        });
        let panel = div()
            .id("update-dialog")
            .debug_selector(|| "update-dialog".into())
            .key_context("Update")
            .track_focus(focus)
            .on_key_down(
                cx.listener(|shell, event, window, cx| shell.on_update_key(event, window, cx)),
            )
            .occlude()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .w(px(DIALOG_W))
            .max_h_full()
            .p(px(20.0))
            .rounded(px(POPUP_RADIUS))
            .border_1()
            .border_color(Hsla::from(t.border_strong))
            .bg(Hsla::from(t.panel))
            .shadow_lg()
            .text_size(px(FONT_CHIP))
            .text_color(Hsla::from(t.text))
            .child(
                div()
                    .flex_none()
                    .text_size(px(FONT_POPUP_TITLE))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(div().flex_none().child(format!(
                "Arpeo {} · {} (jetzt {current})",
                offer.version,
                size_text(offer.size)
            )))
            .when(
                offer.project_format > self.updates.port.project_format(),
                |d| {
                    d.child(
                    div()
                        .debug_selector(|| "update-format".into())
                        .flex_none()
                        .p(px(8.0))
                        .rounded(px(FIELD_RADIUS))
                        .border_1()
                        .border_color(Hsla::from(t.meter_warn))
                        .child(format!(
                            "Neues Projektformat: Projekte, die Version {} speichert, kann deine \
                             jetzige Version nicht mehr öffnen.",
                            offer.version
                        )),
                )
                },
            )
            .child(div().flex_none().text_color(muted).child("Neuerungen"))
            .child(
                div()
                    .id("update-notes")
                    .debug_selector(|| "update-notes".into())
                    .min_h_0()
                    .max_h(px(NOTES_MAX_H))
                    .overflow_y_scroll()
                    .child(div().flex().flex_col().children(lines)),
            )
            .children(ready.then(|| {
                div()
                    .flex_none()
                    .text_color(muted)
                    .child("Zum Installieren startet Arpeo neu und öffnet dasselbe Projekt wieder.")
            }))
            .children(reason.map(|reason| {
                div()
                    .debug_selector(|| "update-reason".into())
                    .flex_none()
                    .child(reason)
            }))
            .child(actions);
        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .py(px(12.0))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .occlude()
                        .bg(Hsla::from(t.background).opacity(0.55)),
                )
                .child(panel),
        )
    }
}

/// Ein Knopf, `primary` hervorgehoben, ohne `enabled` grau und ohne Zeiger.
fn button(
    id: &'static str,
    label: &str,
    primary: bool,
    enabled: bool,
    t: &Theme,
) -> gpui::Stateful<gpui::Div> {
    let (bg, fg, border) = match (primary, enabled) {
        (_, false) => (t.control, t.text_dim, t.border),
        (true, true) => (t.accent, t.on_accent, t.accent),
        (false, true) => (t.control, t.text, t.border_strong),
    };
    div()
        .id(id)
        .debug_selector(move || id.to_owned())
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(px(BUTTON_H))
        .px(px(12.0))
        .rounded(px(FIELD_RADIUS))
        .border_1()
        .border_color(Hsla::from(border))
        .bg(Hsla::from(bg))
        .text_color(Hsla::from(fg))
        .when(enabled, |d| d.cursor_pointer())
        .child(label.to_owned())
}

/// Der Neustart als Befehl: Aufnahmen abwarten, nach dem Speichern fragen, installieren und
/// erst dann neu starten. Bricht der Nutzer ab, bleibt die geladene Version liegen.
pub(super) async fn restart(this: &WeakEntity<Shell>, cx: &mut AsyncWindowContext) {
    if !finish_recordings(this, cx, "Trotzdem neu starten").await {
        return;
    }
    show_lost(this, cx).await;
    loop {
        if !confirm_leave(this, cx).await {
            return;
        }
        let Ok((agreed, staged, port)) = this.update(cx, |shell, cx| {
            (
                shell.current_document(cx),
                shell.updates.flow.to_install(),
                shell.updates.port.clone(),
            )
        }) else {
            return;
        };
        if let Some(staged) = staged {
            // Während der Frage kann wieder etwas begonnen haben.
            if !may_go_on(this, cx) {
                return;
            }
            this.update(cx, |shell, cx| shell.say("Update wird installiert …", cx))
                .ok();
            let result = cx
                .background_spawn(async move { port.install(&staged) })
                .await;
            let done = this.update(cx, |shell, cx| match shell.updates.flow.installed(result) {
                Outcome::Failed(error) => {
                    shell.report_update_error(&error, false);
                    cx.notify();
                    None
                }
                _ => Some(shell.current_document(cx) == agreed),
            });
            match done {
                Ok(Some(true)) => {}
                // Während des Installierens geändert: noch einmal fragen.
                Ok(Some(false)) => continue,
                _ => return,
            }
        }
        if !may_go_on(this, cx) {
            return;
        }
        this.update_in(cx, |shell, window, cx| {
            let port = shell.updates.port.clone();
            match port.restart(shell.project_file()) {
                Ok(()) => shell.close_for_restart(window),
                Err(error) => {
                    shell.updates.flow.restart_failed();
                    shell.report_update_error(&error, false);
                    cx.notify();
                }
            }
        })
        .ok();
        return;
    }
}

/// Ob nichts läuft, das den Neustart sperrt. Sonst steht der Grund in der Titelleiste.
fn may_go_on(this: &WeakEntity<Shell>, cx: &mut AsyncWindowContext) -> bool {
    this.update(cx, |shell, cx| {
        let reason = block_reason(&shell.update_blockers(false, cx));
        if let Some(reason) = reason {
            shell.say(reason, cx);
        }
        reason.is_none()
    })
    .unwrap_or(false)
}
