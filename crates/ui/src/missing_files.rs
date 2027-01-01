//! Das Fenster "Fehlende Dateien" als gpui Ansicht (ADR 0083).
//!
//! Modal wie [`crate::export_dialog`]. Die Ansicht hält je Datei, was gefunden wurde. Dateiwahl,
//! Suche, Lesen und das Übernehmen erledigt die Shell. Escape bricht die Suche ab oder schließt,
//! Enter übernimmt.

use crate::i18n::{CommonKey, WindowsKey, WindowsMsg};
use std::path::PathBuf;

use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, FontWeight, Hsla, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, ParentElement, Render, StatefulInteractiveElement,
    Styled, Window, div, px,
};
use rustdaw_model::AssetId;

use crate::design::{
    FIELD_RADIUS, FONT_CHIP, FONT_LABEL, FONT_POPUP_TITLE, POPUP_PAD_X, POPUP_RADIUS,
};
use crate::relink::{Mismatch, MissingFile, mismatch};
use crate::song::import::{AudioInfo, Skip};
use crate::theme::Theme;

const WINDOW_W: f32 = 640.0;
const BUTTON_H: f32 = 30.0;
/// Platz um die Liste in einem niedrigen Fenster: Titel, Hinweise, Knöpfe und Ränder.
const AROUND_LIST: f32 = 170.0;

/// Was das Fenster seinem Besitzer meldet.
#[derive(Clone, Debug, PartialEq)]
pub enum MissingEvent {
    /// Eine Datei für diese Zeile wählen.
    ChooseFile(usize),
    /// Einen von mehreren Fundorten nehmen.
    PickCandidate(usize, PathBuf),
    /// Einen Ordner wählen und darin suchen.
    ChooseFolder,
    /// Die laufende Suche abbrechen.
    CancelSearch,
    /// Das Gefundene übernehmen.
    Apply,
    /// Fenster schließen, ohne etwas zu ändern.
    Close,
}

/// Was für eine Zeile gefunden wurde.
#[derive(Clone, Debug, PartialEq)]
pub enum RowState {
    /// Noch nichts.
    Open,
    /// Mehrere Dateien mit dem Namen, der Nutzer wählt.
    Candidates(Vec<PathBuf>),
    /// Passt.
    /// Fundort und was dort liegt.
    Found {
        /// Der neue Ort.
        path: PathBuf,
        /// Was dort liegt.
        info: AudioInfo,
    },
    /// Passt nicht zum Projekt, gilt erst nach Bestätigung.
    Warn {
        /// Der neue Ort.
        path: PathBuf,
        /// Was dort liegt.
        info: AudioInfo,
        /// Die Abweichung.
        reason: Mismatch,
        /// Ob der Nutzer sie trotzdem will.
        accepted: bool,
    },
}

/// Was beim Lesen eines Fundorts herauskam.
#[derive(Clone, Debug)]
pub enum Outcome {
    /// Ein Fundort, gelesen.
    One(PathBuf, Result<AudioInfo, Skip>),
    /// Mehrere Fundorte, noch nicht gelesen.
    Several(Vec<PathBuf>),
}

/// Eine Zeile der Liste.
#[derive(Clone, Debug)]
pub struct Row {
    /// Die fehlende Datei.
    pub file: MissingFile,
    /// Was für sie gefunden wurde.
    pub state: RowState,
    /// Der Ort der letzten Wahl, wenn er sich nicht lesen ließ.
    pub unreadable: Option<PathBuf>,
}

/// Die Meldung unter der Liste, der Text entsteht beim Zeichnen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Note {
    /// So viele Dateien fand die Ordnersuche, sie hat nicht alles durchsucht, wenn `truncated`.
    Found {
        /// Zahl der Funde.
        count: usize,
        /// Ob die Suche vorzeitig endete.
        truncated: bool,
    },
    /// Übernehmen geht erst nach Aufnahme oder Dateivorgang.
    Busy,
}

impl Note {
    /// Der Text in der gewählten Sprache.
    pub fn text(self) -> String {
        match self {
            Note::Found {
                count,
                truncated: false,
            } => WindowsMsg::Found { count }.text(),
            Note::Found {
                count,
                truncated: true,
            } => WindowsMsg::FoundNotAll { count }.text(),
            Note::Busy => WindowsKey::RelinkBusy.t().to_owned(),
        }
    }
}

impl Row {
    /// Die Datei, die beim Übernehmen gilt.
    fn chosen(&self) -> Option<(&PathBuf, &AudioInfo)> {
        match &self.state {
            RowState::Found { path, info }
            | RowState::Warn {
                path,
                info,
                accepted: true,
                ..
            } => Some((path, info)),
            _ => None,
        }
    }

    /// Ob eine Ordnersuche hier noch etwas tun soll.
    fn wants_search(&self) -> bool {
        matches!(self.state, RowState::Open | RowState::Candidates(_))
    }
}

/// Das Fenster "Fehlende Dateien".
pub struct MissingDialog {
    rows: Vec<Row>,
    searching: bool,
    note: Option<Note>,
    theme: Theme,
    focus: FocusHandle,
}

impl MissingDialog {
    /// Das Fenster mit einer Zeile je fehlender Datei.
    pub fn new(files: Vec<MissingFile>, theme: Theme, cx: &mut Context<Self>) -> Self {
        let rows = files
            .into_iter()
            .map(|file| Row {
                file,
                state: RowState::Open,
                unreadable: None,
            })
            .collect();
        Self {
            rows,
            searching: false,
            note: None,
            theme,
            focus: cx.focus_handle(),
        }
    }

    /// Die Zeilen der Liste.
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// Der alte Ort der Zeile `row` und die der übrigen offenen Zeilen.
    pub(crate) fn choice(&self, row: usize) -> Option<(PathBuf, Vec<(usize, PathBuf)>)> {
        let old = self.rows.get(row)?.file.path.clone();
        let others = self.open_rows().into_iter().filter(|(i, _)| *i != row);
        Some((old, others.collect()))
    }

    /// Die noch offenen Zeilen mit ihrem alten Ort.
    pub(crate) fn open_rows(&self) -> Vec<(usize, PathBuf)> {
        let rows = self.rows.iter().enumerate();
        rows.filter(|(_, r)| r.wants_search())
            .map(|(i, r)| (i, r.file.path.clone()))
            .collect()
    }

    /// Was zu übernehmen ist: je Datei die alten Kennungen, der neue Ort und was dort liegt.
    pub(crate) fn chosen(&self) -> Vec<(Vec<AssetId>, PathBuf, AudioInfo)> {
        self.rows
            .iter()
            .filter_map(|r| {
                let (path, info) = r.chosen()?;
                Some((r.file.assets.clone(), path.clone(), info.clone()))
            })
            .collect()
    }

    /// Ob "Übernehmen" etwas tun würde.
    pub fn can_apply(&self) -> bool {
        !self.searching && self.rows.iter().any(|r| r.chosen().is_some())
    }

    pub(crate) fn set_searching(&mut self, searching: bool, cx: &mut Context<Self>) {
        self.searching = searching;
        if searching {
            self.note = None;
        }
        cx.notify();
    }

    pub(crate) fn set_note(&mut self, note: Note, cx: &mut Context<Self>) {
        self.note = Some(note);
        cx.notify();
    }

    /// Das Ergebnis einer Ordnersuche.
    pub(crate) fn take_search(
        &mut self,
        outcomes: Vec<(usize, Outcome)>,
        truncated: bool,
        cx: &mut Context<Self>,
    ) {
        // Inzwischen von Hand Gewähltes bleibt.
        let outcomes: Vec<_> = outcomes
            .into_iter()
            .filter(|(row, _)| self.rows.get(*row).is_some_and(Row::wants_search))
            .collect();
        let found = outcomes.len();
        self.note = Some(Note::Found {
            count: found,
            truncated,
        });
        self.take_outcomes(outcomes, cx);
    }

    pub(crate) fn take_outcomes(
        &mut self,
        outcomes: Vec<(usize, Outcome)>,
        cx: &mut Context<Self>,
    ) {
        for (index, outcome) in outcomes {
            let Some(row) = self.rows.get_mut(index) else {
                continue;
            };
            row.unreadable = None;
            match outcome {
                Outcome::Several(paths) => row.state = RowState::Candidates(paths),
                Outcome::One(path, Ok(info)) => {
                    row.state = match mismatch(&row.file, info.duration_seconds) {
                        Some(reason) => RowState::Warn {
                            path,
                            info,
                            reason,
                            accepted: false,
                        },
                        None => RowState::Found { path, info },
                    };
                }
                Outcome::One(path, Err(_)) => {
                    row.unreadable = Some(path);
                }
            }
        }
        cx.notify();
    }

    /// Eine Datei trotz Abweichung nehmen.
    pub fn accept(&mut self, row: usize, cx: &mut Context<Self>) {
        if let Some(RowState::Warn { accepted, .. }) = self.rows.get_mut(row).map(|r| &mut r.state)
        {
            *accepted = true;
            cx.notify();
        }
    }

    /// Der Knopf "Übernehmen".
    pub fn apply(&mut self, cx: &mut Context<Self>) {
        if self.can_apply() {
            cx.emit(MissingEvent::Apply);
        }
    }

    /// Der Knopf "Schließen".
    pub fn close(&mut self, cx: &mut Context<Self>) {
        cx.emit(MissingEvent::Close);
    }

    fn on_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "escape" if self.searching => cx.emit(MissingEvent::CancelSearch),
            "escape" => self.close(cx),
            "enter" => self.apply(cx),
            _ => {}
        }
    }
}

impl EventEmitter<MissingEvent> for MissingDialog {}

impl Focusable for MissingDialog {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

fn button(
    id: impl Into<String>,
    label: &str,
    primary: bool,
    t: &Theme,
) -> gpui::Stateful<gpui::Div> {
    let id: String = id.into();
    let selector = id.clone();
    let base = div()
        .id(gpui::SharedString::from(id))
        .debug_selector(move || selector)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .px(px(12.0))
        .h(px(BUTTON_H))
        .rounded(px(FIELD_RADIUS))
        .text_size(px(FONT_LABEL))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .child(label.to_owned());
    if primary {
        base.bg(Hsla::from(t.accent))
            .text_color(Hsla::from(t.on_accent))
    } else {
        base.bg(Hsla::from(t.control))
            .border_1()
            .border_color(Hsla::from(t.border_strong))
            .text_color(Hsla::from(t.text))
    }
}

/// Eine einzeilige, am Ende gekürzte Angabe.
fn line(text: String, color: Hsla) -> gpui::Div {
    div()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .text_size(px(FONT_CHIP))
        .text_color(color)
        .child(text)
}

impl MissingDialog {
    fn row(&self, index: usize, row: &Row, cx: &mut Context<Self>) -> gpui::Div {
        let t = self.theme;
        let muted = Hsla::from(t.text_muted);
        let accent = Hsla::from(t.accent);
        let text = Hsla::from(t.text);
        let folder = row
            .file
            .path
            .parent()
            .map_or_else(String::new, |p| p.display().to_string());
        let mut info = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .text_size(px(FONT_LABEL))
                    .font_weight(FontWeight::MEDIUM)
                    .child(row.file.name()),
            )
            .child(line(WindowsMsg::WasIn { folder: &folder }.text(), muted))
            .child(line(row.file.usage.label(), muted));
        match &row.state {
            RowState::Open => {}
            RowState::Candidates(paths) => {
                info = info.child(line(WindowsKey::SeveralHits.t().into(), accent));
                for (n, path) in paths.iter().enumerate() {
                    let picked = path.clone();
                    info = info.child(
                        line(path.display().to_string(), text)
                            .cursor_pointer()
                            .hover(|s| s.bg(Hsla::from(t.control)))
                            .debug_selector(move || format!("missing-hit-{index}-{n}"))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |_, _, _, cx| {
                                    cx.emit(MissingEvent::PickCandidate(index, picked.clone()));
                                }),
                            ),
                    );
                }
            }
            RowState::Found { path, .. } => {
                info = info.child(line(
                    WindowsMsg::FoundAt {
                        path: &path.display().to_string(),
                    }
                    .text(),
                    text,
                ));
            }
            RowState::Warn {
                path,
                reason,
                accepted,
                ..
            } => {
                let word = if *accepted {
                    WindowsKey::InUse.t()
                } else {
                    WindowsKey::DoesNotFit.t()
                };
                info = info
                    .child(line(format!("{word}: {}", path.display()), text))
                    .child(line(reason.text(), accent));
            }
        }
        if let Some(path) = &row.unreadable {
            let note = WindowsMsg::NotReadable {
                path: &path.display().to_string(),
            };
            info = info.child(line(note.text(), accent));
        }
        let mut actions = div().flex().flex_none().gap(px(6.0));
        if matches!(
            row.state,
            RowState::Warn {
                accepted: false,
                ..
            }
        ) {
            actions = actions.child(
                button(
                    format!("missing-accept-{index}"),
                    WindowsKey::UseAnyway.t(),
                    false,
                    &t,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| this.accept(index, cx)),
                ),
            );
        }
        actions = actions.child(
            button(
                format!("missing-file-{index}"),
                WindowsKey::ChooseFile.t(),
                false,
                &t,
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |_, _, _, cx| cx.emit(MissingEvent::ChooseFile(index))),
            ),
        );
        div()
            .flex()
            .items_start()
            .gap(px(10.0))
            .py(px(6.0))
            .border_b_1()
            .border_color(Hsla::from(t.border_strong))
            .child(info)
            .child(actions)
    }
}

impl Render for MissingDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let room = (window.viewport_size().height - px(AROUND_LIST)).max(px(120.0));
        let mut list = div()
            .id("missing-list")
            .flex()
            .flex_col()
            .max_h(room)
            .overflow_y_scroll();
        for (index, row) in self.rows.iter().enumerate() {
            list = list.child(self.row(index, row, cx));
        }
        let note = if self.searching {
            Some(WindowsKey::Searching.t().to_owned())
        } else {
            self.note.map(Note::text)
        };
        let search = if self.searching {
            button("missing-stop", WindowsKey::StopSearch.t(), false, &t).on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _, _, cx| cx.emit(MissingEvent::CancelSearch)),
            )
        } else {
            button("missing-folder", WindowsKey::SearchFolder.t(), false, &t).on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _, _, cx| cx.emit(MissingEvent::ChooseFolder)),
            )
        };
        let ready = self.can_apply();
        let apply = button("missing-apply", WindowsKey::Apply.t(), ready, &t).on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| this.apply(cx)),
        );
        let buttons = div().flex().justify_between().child(search).child(
            div()
                .flex()
                .gap(px(10.0))
                .child(
                    button("missing-close", CommonKey::Close.t(), false, &t).on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| this.close(cx)),
                    ),
                )
                .child(if ready { apply } else { apply.opacity(0.5) }),
        );
        let panel = div()
            .id("missing-dialog")
            .key_context("MissingDialog")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event, _window, cx| this.on_key(event, cx)))
            .occlude()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .w(px(WINDOW_W))
            .p(px(POPUP_PAD_X))
            .rounded(px(POPUP_RADIUS))
            .border_1()
            .border_color(Hsla::from(t.border_strong))
            .bg(Hsla::from(t.panel))
            .shadow_lg()
            .text_color(Hsla::from(t.text))
            .child(
                div()
                    .text_size(px(FONT_POPUP_TITLE))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(WindowsKey::MissingFilesTitle.t()),
            )
            .child(line(
                WindowsKey::MissingNote.t().into(),
                Hsla::from(t.text_muted),
            ))
            .child(list)
            .children(note.map(|n| line(n, Hsla::from(t.accent))))
            .child(buttons);
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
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
                    .bg(Hsla::from(t.background).opacity(0.55))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| window.focus(&this.focus, cx)),
                    ),
            )
            .child(panel)
    }
}
