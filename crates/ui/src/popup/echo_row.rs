//! Die Reihe der Notenwerte über den Reglern von Delay und Bandecho (ADR 0066).
//!
//! Ein Klick setzt den Regler "Zeit" auf den Notenwert beim Tempo am Abspielkopf, demselben, das
//! die Transportleiste zeigt. Die Rechnung steht in [`crate::echo_sync`].

use std::time::Instant;

use gpui::{
    AnyElement, AppContext as _, Context, Entity, FontWeight, Hsla, InteractiveElement,
    IntoElement, MouseButton, MouseDownEvent, ParentElement, Render, Styled, WeakEntity, Window,
    div, prelude::FluentBuilder, px,
};

use crate::design::{FIELD_RADIUS, FONT_CHIP};
use crate::echo_sync::{NOTES, Note, State, state};
use crate::fx_look::SIMPLE_ROW_H;
use crate::fx_params::{Control, FxKind};
use crate::mixer::view::NameTip;
use crate::popup::effect_logic::Key;
use crate::popup::fx_layout::{IDLE_OPACITY, on_accent, small};
use crate::shell::Shell;
use crate::theme::Theme;
use crate::widgets::floating::Floating;
use crate::widgets::knob::Knob;

/// Breite eines Knopfs in Pixeln.
const BUTTON_W: f32 = 48.0;
const TIP: &str = "Setzt die Zeit einmal im aktuellen Tempo. Sie folgt dem Tempo nicht von selbst.";

/// Die Notenwerte eines Effektfensters.
pub struct EchoRow {
    shell: WeakEntity<Shell>,
    key: Key,
    kind: FxKind,
    /// Engine Index und Regler "Zeit".
    index: usize,
    knob: Entity<Knob>,
    /// Bereich des Reglers in Millisekunden.
    range: (f32, f32),
    theme: Theme,
}

impl EchoRow {
    /// `None`, wenn der Effekt keinen Regler "Zeit" hat. `knobs` sind die Regler je Engine Index.
    pub fn new(
        key: Key,
        kind: FxKind,
        knobs: &[Option<Entity<Knob>>],
        theme: Theme,
        cx: &mut Context<Shell>,
    ) -> Option<Entity<Self>> {
        let (index, spec) = (0..kind.param_count()).find_map(|index| {
            let param = kind.param(index)?;
            match param.control {
                Control::Knob(spec) if param.name == "Zeit" => Some((index, spec)),
                _ => None,
            }
        })?;
        let knob = knobs.get(index)?.clone()?;
        let shell = cx.entity().downgrade();
        Some(cx.new(|_| Self {
            shell,
            key,
            kind,
            index,
            knob,
            range: (spec.min, spec.max),
            theme,
        }))
    }

    /// Wechselt das Theme.
    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }

    /// Setzt die Zeit auf `ms`, auf demselben Weg wie der Drehregler.
    fn pick(&mut self, ms: f32, cx: &mut Context<Self>) {
        let (key, kind, index) = (self.key, self.kind, self.index);
        self.knob.update(cx, |k, cx| k.set_value(ms, cx));
        // Ohne Shell gibt es auch kein Fenster mehr.
        self.shell
            .update(cx, |shell, cx| {
                shell.set_effect_param(key, kind, index, ms, cx);
            })
            .ok();
    }

    fn button(&self, at: usize, note: Note, state: State, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let on = matches!(state, State::On(_));
        let (bg, border, text) = if on {
            (Hsla::from(t.accent), Hsla::from(t.accent), on_accent(&t))
        } else {
            (
                Hsla::from(t.control),
                Hsla::from(t.border),
                Hsla::from(t.text),
            )
        };
        let button = div()
            .id(("echo-note", at))
            .debug_selector(move || format!("echo-note-{at}"))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w(px(BUTTON_W))
            .h(px(SIMPLE_ROW_H))
            .rounded(px(FIELD_RADIUS))
            .border_1()
            .border_color(border)
            .bg(bg)
            .text_size(px(FONT_CHIP))
            .font_weight(FontWeight::MEDIUM)
            .text_color(text);
        let label = div()
            .when(on, |d| d.debug_selector(move || format!("echo-on-{at}")))
            .child(note.label);
        match state {
            State::Outside => button.opacity(IDLE_OPACITY),
            State::Free(ms) | State::On(ms) => button.cursor_pointer().on_mouse_down(
                MouseButton::Left,
                cx.listener(move |row, _: &MouseDownEvent, _, cx| row.pick(ms, cx)),
            ),
        }
        .child(label)
        .into_any_element()
    }
}

impl Render for EchoRow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Die Reihe zeichnet nach der Shell, die dann wieder lesbar ist.
        let (bpm, value) = self.shell.upgrade().map_or((0.0, 0.0), |shell| {
            let shell = shell.read(cx);
            let page = shell.song_page.read(cx);
            let bpm = page.tempo_at(page.playhead_at(Instant::now(), cx));
            let values = shell.effects.values().values(self.key, self.kind);
            (bpm, values.get(self.index).copied().unwrap_or(0.0))
        });
        let (min, max) = self.range;
        let buttons: Vec<_> = NOTES
            .iter()
            .enumerate()
            .map(|(at, &note)| {
                let state = state(note, bpm, value, min, max);
                self.button(at, note, state, cx)
            })
            .collect();
        let t = self.theme;
        div()
            .id("echo-row")
            .debug_selector(|| "echo-row".into())
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .w_full()
            .h(px(SIMPLE_ROW_H))
            .hint(move || NameTip(TIP.into(), t))
            .child(small("Im Takt", &t))
            .children(buttons)
    }
}
