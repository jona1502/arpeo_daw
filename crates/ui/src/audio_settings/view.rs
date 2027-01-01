//! Die Audio und MIDI Einstellungen als Inhalt des Einstellungsfensters (ADR 0101).
//!
//! Die Ansicht zeichnet nur und meldet Eingaben als [`AudioSettingsEvent`], den Zustand führt das
//! [`SettingsModel`]. Beide Seiten, [`AudioPage::Audio`] und [`AudioPage::Midi`], teilen sich
//! eine Auswahl und "Anwenden".

use crate::i18n::SettingsKey;
use gpui::prelude::FluentBuilder;
use gpui::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight, Hsla,
    InteractiveElement, IntoElement, ParentElement, Render, StatefulInteractiveElement, Styled,
    Window, div, px,
};

use super::devices::{AudioSelection, DeviceList, StreamTiming};
use super::model::{MessageKind, SettingsModel};
use crate::design::{DROPDOWN_H, FIELD_RADIUS, FONT_CHIP, FONT_LABEL};
use crate::layer;
use crate::settings_tabs::label;
use crate::theme::Theme;
use crate::widgets::dropdown::{Dropdown, DropdownEvent};

/// Breite der Beschriftungen links in Pixeln, wie auf den übrigen Reitern.
pub const LABEL_W: f32 = 200.0;
/// Abstand zwischen Beschriftung und Auswahlfeld in Pixeln.
pub const LABEL_GAP: f32 = 12.0;
/// Breite der Auswahlfelder in Pixeln.
const FIELD_W: f32 = 400.0;
/// Höhe der Knöpfe in Pixeln.
const BUTTON_H: f32 = 28.0;
/// Breite der Knöpfe in Pixeln.
const BUTTON_W: f32 = 108.0;

/// Welche Zeilen die Ansicht zeigt.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AudioPage {
    /// Ausgabe, Eingang, Rate, Puffer und Messwerte.
    #[default]
    Audio,
    /// Der MIDI Eingang.
    Midi,
}

/// Was die Ansicht meldet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AudioSettingsEvent {
    /// "Anwenden" mit der gewählten Auswahl. Die Ansicht wartet auf [`AudioSettings::applied`]
    /// oder [`AudioSettings::failed`].
    Apply(AudioSelection),
    /// "Neu suchen": die Geräteliste erneut abfragen. Die Antwort kommt über
    /// [`AudioSettings::set_devices`].
    Refresh,
}

/// Die Audio Einstellungen.
pub struct AudioSettings {
    page: AudioPage,
    /// Während einer Aufnahme ist "Anwenden" gesperrt.
    locked: bool,
    /// Die Zeile, zu der die Suche gesprungen ist.
    highlight: Option<&'static str>,
    model: SettingsModel,
    theme: Theme,
    focus: FocusHandle,
    output: Entity<Dropdown>,
    input: Entity<Dropdown>,
    channels: Entity<Dropdown>,
    midi: Entity<Dropdown>,
    rate: Entity<Dropdown>,
    buffer: Entity<Dropdown>,
}

impl AudioSettings {
    /// Neues Fenster. `current` ist, was läuft, `dropouts` der Zähler der Aussetzer. Die
    /// Geräteliste kommt später über [`AudioSettings::set_devices`], bis dahin steht "Geräte
    /// werden gesucht".
    pub fn new(
        current: AudioSelection,
        dropouts: Option<u32>,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut model = SettingsModel::new(current);
        model.set_dropouts(dropouts);
        let field = |cx: &mut Context<Self>| {
            cx.new(|_| {
                Dropdown::new(Vec::new(), None, theme)
                    .with_width(FIELD_W)
                    .with_keyboard()
                    .on_layer(layer::MODAL)
            })
        };
        let (output, input, channels, midi, rate, buffer) = (
            field(cx),
            field(cx),
            field(cx),
            field(cx),
            field(cx),
            field(cx),
        );
        cx.subscribe(&output, |this, _, event: &DropdownEvent, cx| {
            let DropdownEvent::Selected(ix) = *event;
            if this.model.choose_output(ix) {
                this.sync(cx);
            }
        })
        .detach();
        cx.subscribe(&input, |this, _, event: &DropdownEvent, cx| {
            let DropdownEvent::Selected(ix) = *event;
            if this.model.choose_input(ix) {
                this.sync(cx);
            }
        })
        .detach();
        cx.subscribe(&channels, |this, _, event: &DropdownEvent, cx| {
            let DropdownEvent::Selected(ix) = *event;
            if this.model.choose_channels(ix) {
                this.sync(cx);
            }
        })
        .detach();
        cx.subscribe(&midi, |this, _, event: &DropdownEvent, cx| {
            let DropdownEvent::Selected(ix) = *event;
            if this.model.choose_midi(ix) {
                this.sync(cx);
            }
        })
        .detach();
        cx.subscribe(&rate, |this, _, event: &DropdownEvent, cx| {
            let DropdownEvent::Selected(ix) = *event;
            if this.model.choose_rate(ix) {
                this.sync(cx);
            }
        })
        .detach();
        cx.subscribe(&buffer, |this, _, event: &DropdownEvent, cx| {
            let DropdownEvent::Selected(ix) = *event;
            if this.model.choose_buffer(ix) {
                this.sync(cx);
            }
        })
        .detach();
        Self {
            page: AudioPage::default(),
            locked: false,
            highlight: None,
            model,
            theme,
            focus: cx.focus_handle(),
            output,
            input,
            channels,
            midi,
            rate,
            buffer,
        }
    }

    /// Baut die Einträge der Auswahlfelder neu, nach dem Wechsel der Sprache.
    pub fn relabel(&mut self, cx: &mut Context<Self>) {
        self.sync(cx);
    }

    /// Zeigt die Zeilen der Seite.
    pub fn set_page(&mut self, page: AudioPage, cx: &mut Context<Self>) {
        if self.page != page {
            self.page = page;
            cx.notify();
        }
    }

    /// Sperrt oder öffnet "Anwenden".
    pub fn set_locked(&mut self, locked: bool, cx: &mut Context<Self>) {
        if self.locked != locked {
            self.locked = locked;
            cx.notify();
        }
    }

    /// Hebt die Zeile mit der Kennung aus [`crate::settings_tabs::ENTRIES`] hervor.
    pub fn set_highlight(&mut self, id: Option<&'static str>, cx: &mut Context<Self>) {
        if self.highlight != id {
            self.highlight = id;
            cx.notify();
        }
    }

    /// Wählt ein Ausgabegerät wie über das Auswahlfeld.
    #[cfg(test)]
    pub(crate) fn buffer_items(&self, cx: &App) -> Vec<String> {
        self.buffer.read(cx).state().items().to_vec()
    }

    #[cfg(test)]
    pub(crate) fn pick_output(&mut self, ix: usize, cx: &mut Context<Self>) {
        if self.model.choose_output(ix) {
            self.sync(cx);
        }
    }

    /// Die Antwort auf die Geräteabfrage.
    pub fn set_devices(&mut self, result: Result<DeviceList, String>, cx: &mut Context<Self>) {
        self.model.set_devices(result);
        self.sync(cx);
    }

    /// Die Ausgabe läuft jetzt mit dieser Auswahl.
    pub fn applied(&mut self, selection: AudioSelection, cx: &mut Context<Self>) {
        self.model.applied_ok(selection);
        self.sync(cx);
    }

    /// Anwenden ist gescheitert, die alte Ausgabe läuft weiter.
    pub fn failed(&mut self, text: String, cx: &mut Context<Self>) {
        self.model.apply_failed(text);
        cx.notify();
    }

    /// Setzt die Messung des laufenden Streams und zeichnet nur bei einer Änderung neu.
    pub fn set_timing(&mut self, timing: Option<StreamTiming>, cx: &mut Context<Self>) {
        if self.model.set_timing(timing) {
            cx.notify();
        }
    }

    /// Setzt den Zähler der Aussetzer und zeichnet nur bei einer Änderung neu.
    pub fn set_dropouts(&mut self, dropouts: Option<u32>, cx: &mut Context<Self>) {
        if self.model.set_dropouts(dropouts) {
            cx.notify();
        }
    }

    /// Wechselt das Theme, auch in den Auswahlfeldern.
    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        self.theme = theme;
        for dropdown in [
            &self.output,
            &self.input,
            &self.channels,
            &self.midi,
            &self.rate,
            &self.buffer,
        ] {
            dropdown.update(cx, |d, cx| d.set_theme(theme, cx));
        }
        cx.notify();
    }

    /// Übernimmt die Listen des Modells in die Auswahlfelder.
    fn sync(&mut self, cx: &mut Context<Self>) {
        let m = &self.model;
        let fields = [
            (&self.output, m.output_items(), m.output_selected()),
            (&self.input, m.input_items(), m.input_selected()),
            (&self.channels, m.channel_items(), m.channel_selected()),
            (&self.midi, m.midi_items(), m.midi_selected()),
            (&self.rate, m.rate_items(), m.rate_selected()),
            (&self.buffer, m.buffer_items(), m.buffer_selected()),
        ];
        for (dropdown, items, selected) in fields {
            dropdown.update(cx, |d, cx| {
                d.set_items(items, cx);
                d.set_selected(selected, cx);
            });
        }
        cx.notify();
    }

    fn apply(&mut self, cx: &mut Context<Self>) {
        if !self.locked
            && let Some(selection) = self.model.begin_apply()
        {
            cx.emit(AudioSettingsEvent::Apply(selection));
            cx.notify();
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.model.begin_refresh() {
            cx.emit(AudioSettingsEvent::Refresh);
            cx.notify();
        }
    }

    fn toggle_advanced(&mut self, cx: &mut Context<Self>) {
        let on = !self.model.shows_advanced();
        if self.model.set_show_advanced(on) {
            self.sync(cx);
        }
    }
}

impl EventEmitter<AudioSettingsEvent> for AudioSettings {}

impl Focusable for AudioSettings {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// Eine Zeile: Beschriftung links mit optionalem Hinweis darunter, Inhalt rechts.
fn row(
    id: &'static str,
    label: &'static str,
    hint: Option<&'static str>,
    highlight: Option<&'static str>,
    t: &Theme,
    content: impl IntoElement,
) -> gpui::Div {
    let mut text = div()
        .debug_selector(|| format!("audio-label-{id}"))
        .flex()
        .flex_col()
        .w(px(LABEL_W))
        .flex_none()
        .child(
            div()
                .text_size(px(FONT_CHIP))
                .text_color(Hsla::from(t.text_muted))
                .child(label),
        );
    if let Some(hint) = hint {
        text = text.child(
            div()
                .text_size(px(FONT_CHIP))
                .text_color(Hsla::from(t.text_dim))
                .child(hint),
        );
    }
    let marked = highlight == Some(id);
    let mark = Hsla::from(t.control);
    div()
        .debug_selector(|| format!("settings-row-{id}"))
        .flex()
        .items_center()
        .gap(px(LABEL_GAP))
        .min_h(px(DROPDOWN_H))
        .rounded(px(FIELD_RADIUS))
        .when(marked, |d| d.bg(mark))
        .child(text)
        .child(
            div()
                .debug_selector(|| format!("audio-field-{id}"))
                .child(content),
        )
}

/// Ein Knopf, aktiv mit Akzent oder gedämpft. Per Tab erreichbar.
fn button(
    id: &'static str,
    label: &str,
    primary: bool,
    enabled: bool,
    t: &Theme,
) -> gpui::Stateful<gpui::Div> {
    let focus = Hsla::from(t.text_muted);
    let base = div()
        .id(id)
        .debug_selector(|| id.into())
        .tab_index(0)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .w(px(BUTTON_W))
        .h(px(BUTTON_H))
        .rounded(px(FIELD_RADIUS))
        .text_size(px(FONT_LABEL))
        .font_weight(FontWeight::MEDIUM)
        .border_1()
        .child(label.to_owned());
    let base = match (primary, enabled) {
        (true, true) => base
            .bg(Hsla::from(t.accent))
            .border_color(Hsla::from(t.accent))
            .text_color(Hsla::from(t.on_accent))
            .cursor_pointer(),
        (true, false) => base
            .bg(Hsla::from(t.control))
            .border_color(Hsla::from(t.border))
            .text_color(Hsla::from(t.text_dim)),
        (false, true) => base
            .bg(Hsla::from(t.control))
            .border_color(Hsla::from(t.border_strong))
            .text_color(Hsla::from(t.text))
            .cursor_pointer(),
        (false, false) => base
            .bg(Hsla::from(t.control))
            .border_color(Hsla::from(t.border))
            .text_color(Hsla::from(t.text_dim)),
    };
    base.focus(move |style| style.border_color(focus))
}

impl Render for AudioSettings {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let m = &self.model;
        let mark = self.highlight;
        let text = Hsla::from(t.text);
        let apply_label = if m.is_busy() {
            SettingsKey::Applying.t()
        } else {
            SettingsKey::Apply.t()
        };
        let status = if m.is_loading() {
            Some((
                MessageKind::Info,
                SettingsKey::SearchingDevices.t().to_owned(),
            ))
        } else {
            m.message().map(|msg| (msg.kind, msg.text()))
        };
        let status = status.map(|(kind, text)| {
            let color = match kind {
                MessageKind::Info => t.text_muted,
                MessageKind::Error => t.rec,
            };
            div()
                .w_full()
                .text_size(px(FONT_CHIP))
                .text_color(Hsla::from(color))
                .child(text)
        });
        // Ein Auswahlfeld mit einer gedämpften Zeile darunter, etwa auf welchem Gerät es spielt.
        let field_with_line = |field: Entity<Dropdown>, line: Option<String>| {
            div()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .w(px(FIELD_W))
                .child(field)
                .children(line.map(|line| {
                    div()
                        .text_size(px(FONT_CHIP))
                        .text_color(Hsla::from(t.text_muted))
                        .child(line)
                }))
        };
        let rows = div().flex().flex_col().gap(px(10.0));
        let rows = match self.page {
            AudioPage::Midi => rows.child(row(
                "midi-input",
                label("midi-input"),
                Some(SettingsKey::MidiPlays.t()),
                mark,
                &t,
                field_with_line(self.midi.clone(), m.midi_text()),
            )),
            AudioPage::Audio => {
                let advanced_label = if m.shows_advanced() {
                    SettingsKey::HideAlsa.t()
                } else {
                    SettingsKey::ShowAlsa.t()
                };
                let advanced = m.has_advanced().then(|| {
                    div()
                        .id("audio-settings-advanced")
                        .tab_index(0)
                        .text_size(px(FONT_CHIP))
                        .text_color(Hsla::from(t.text_dim))
                        .focus(|style| style.underline())
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_advanced(cx)))
                        .child(advanced_label)
                });
                let value = |s: String| {
                    div()
                        .w(px(FIELD_W))
                        .text_size(px(FONT_LABEL))
                        .text_color(text)
                        .child(s)
                };
                let dropouts = div()
                    .flex()
                    .flex_col()
                    .w(px(FIELD_W))
                    .child(
                        div()
                            .text_size(px(FONT_LABEL))
                            .text_color(text)
                            .child(m.dropout_text()),
                    )
                    .child(
                        div()
                            .text_size(px(FONT_CHIP))
                            .text_color(Hsla::from(t.text_dim))
                            .child(SettingsKey::DropoutsNote.t()),
                    );
                rows.child(row(
                    "audio-output",
                    label("audio-output"),
                    None,
                    mark,
                    &t,
                    field_with_line(self.output.clone(), m.playing_text()),
                ))
                .child(row(
                    "audio-input",
                    label("audio-input"),
                    Some(SettingsKey::ForRecording.t()),
                    mark,
                    &t,
                    field_with_line(self.input.clone(), m.input_device_text()),
                ))
                .child(row(
                    "audio-channels",
                    label("audio-channels"),
                    Some(SettingsKey::MonoCentered.t()),
                    mark,
                    &t,
                    field_with_line(self.channels.clone(), m.input_channels_text()),
                ))
                .children(advanced.map(|toggle| div().pl(px(LABEL_W + LABEL_GAP)).child(toggle)))
                .child(row(
                    "audio-rate",
                    label("audio-rate"),
                    None,
                    mark,
                    &t,
                    self.rate.clone(),
                ))
                .child(row(
                    "audio-buffer",
                    label("audio-buffer"),
                    None,
                    mark,
                    &t,
                    self.buffer.clone(),
                ))
                .child(row(
                    "audio-latency",
                    label("audio-latency"),
                    Some(SettingsKey::FromBuffer.t()),
                    mark,
                    &t,
                    value(m.latency_text()),
                ))
                .child(row(
                    "audio-measured",
                    SettingsKey::Measured.t(),
                    Some(SettingsKey::MeasuredNote.t()),
                    mark,
                    &t,
                    value(m.timing_text()),
                ))
                .child(row(
                    "audio-dropouts",
                    label("audio-dropouts"),
                    None,
                    mark,
                    &t,
                    dropouts,
                ))
            }
        };
        let locked = self.locked.then(|| {
            div()
                .debug_selector(|| "audio-settings-locked".into())
                .w_full()
                .text_size(px(FONT_CHIP))
                .text_color(Hsla::from(t.rec))
                .child(SettingsKey::Locked.t())
        });
        let buttons = div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .pl(px(LABEL_W + LABEL_GAP))
            .child(
                button(
                    "audio-settings-apply",
                    apply_label,
                    true,
                    m.can_apply() && !self.locked,
                    &t,
                )
                .on_click(cx.listener(|this, _, _, cx| this.apply(cx))),
            )
            .child(
                button(
                    "audio-settings-refresh",
                    SettingsKey::Refresh.t(),
                    false,
                    !m.is_loading(),
                    &t,
                )
                .on_click(cx.listener(|this, _, _, cx| this.refresh(cx))),
            );

        div()
            .id("audio-settings")
            .debug_selector(|| "audio-settings".into())
            .track_focus(&self.focus)
            .flex()
            .flex_col()
            .flex_none()
            .w_full()
            .gap(px(10.0))
            .text_color(text)
            .child(rows)
            .children(locked)
            .children(status)
            .child(buttons)
    }
}

#[cfg(test)]
#[path = "view_tests.rs"]
mod tests;
