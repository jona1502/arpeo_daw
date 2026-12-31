//! Das Fenster "Tonhöhe" (ADR 0088): öffnen, Antwort an die Song Seite geben.

use gpui::{AppContext, Context, Entity, Focusable, Subscription, Window};
use rustdaw_model::ClipId;

use super::Shell;
use crate::transpose_dialog::{TransposeDialog, TransposeDialogEvent};

/// Das offene Fenster und der Wunsch danach.
#[derive(Default)]
pub(super) struct Transpose {
    /// Die Clips und ihre Vorgabe, bis das Fenster mit dem nächsten Bild aufgeht.
    pub request: Option<(Vec<ClipId>, i32)>,
    /// Das Fenster.
    pub dialog: Option<(Entity<TransposeDialog>, Subscription)>,
}

impl Shell {
    /// Öffnet das Fenster mit Fokus darin.
    pub(super) fn open_transpose_dialog(
        &mut self,
        (clips, cents): (Vec<ClipId>, i32),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let theme = self.theme;
        let dialog = cx.new(|cx| TransposeDialog::new(cents, theme, cx));
        let sub = cx.subscribe_in(
            &dialog,
            window,
            move |shell, _dialog, event: &TransposeDialogEvent, window, cx| {
                if shell.transpose.dialog.take().is_some() {
                    shell.restore_focus(window, cx);
                }
                if let TransposeDialogEvent::Accept(cents) = *event {
                    shell.song_page.update(cx, |page, cx| {
                        page.set_transpose(&clips, cents, cx);
                    });
                }
                cx.notify();
            },
        );
        self.remember_focus(window, cx);
        let focus = dialog.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        self.transpose.dialog = Some((dialog, sub));
        cx.notify();
    }
}
