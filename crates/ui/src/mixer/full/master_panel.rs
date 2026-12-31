//! Die feste Master Spalte rechts im Vollbild Mixer: Audiogerät, Lautheit, Fader mit breitem
//! Stereo Pegel, alle zehn Master Plätze, Spektrum und Export.
//!
//! Die Höhen rechnet [`heights`]: reicht der Platz nicht für alle zehn Plätze, scrollt deren
//! Liste, mehr Platz geht an den Fader und das Spektrum.

use gpui::{
    AnyElement, Context, Hsla, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};
use rustdaw_model::Slot;

use super::view::{FaderKey, FullMixerEvent, FullMixerView, LoudnessTip, SlotOwner};
use crate::design::{CHIP_RADIUS, FONT_CHIP, FONT_LABEL, FONT_SMALL, TITLEBAR_H, TRANSPORT_H};
use crate::fxdrop::FxTarget;
use crate::master_loudness::{LoudnessView, true_peak_over};
use crate::mixer::full::filter::Rows;
use crate::mixer::full::layout::{INSERT_ROW_H, ROW_GAP, SUBBAR_H, list_height};
use crate::mixer::full::rows::{db_label, lufs_text, true_peak_text};
use crate::mixer::layout::slot_letter;
use crate::theme::Theme;
use crate::widgets::floating::Floating;

/// Breite der Spalte.
pub const MASTER_W: f32 = 300.0;
/// Breite eines Balkens im Stereo Pegel.
pub const METER_W: f32 = 14.0;
/// Innenabstand.
const PAD: f32 = 12.0;
/// Kopfzeile.
const HEAD_H: f32 = 22.0;
/// Abstand zwischen den Blöcken.
const GAP: f32 = 10.0;
/// Feld mit einem Messwert.
const FIELD_H: f32 = 46.0;
/// Abstand zwischen den Messwerten.
const FIELD_GAP: f32 = 6.0;
/// Breite der Messwerte links vom Fader.
const FIELD_W: f32 = 140.0;
/// Feld mit dem Master Pegel in dB.
const DB_H: f32 = 24.0;
/// Überschrift eines Blocks.
const TITLE_H: f32 = 18.0;
/// Kleinste und größte Höhe des Spektrums.
const SPECTRUM_H: (f32, f32) = (72.0, 160.0);
/// Knopf Export.
const EXPORT_H: f32 = 28.0;
/// Breite der Buchstaben vor den Plätzen.
const LETTER_W: f32 = 14.0;
/// Kleinste und größte Fader Bahn, die kleinste ist so hoch wie die drei Messwerte.
const FADER_H: (f32, f32) = (3.0 * FIELD_H + 2.0 * FIELD_GAP, 420.0);
/// So viele Plätze bleiben immer zu sehen.
const MIN_SLOTS: usize = 3;

/// Die Höhen der wachsenden Teile.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MasterHeights {
    /// Fader Bahn und Pegel.
    pub fader: f32,
    /// Sichtbarer Teil der zehn Plätze.
    pub plugins: f32,
    /// Spektrum.
    pub spectrum: f32,
}

/// Höhe der Spalte bei einem Fenster der Höhe `viewport_h`.
pub fn panel_height(viewport_h: f32) -> f32 {
    let h = viewport_h - TITLEBAR_H - TRANSPORT_H - SUBBAR_H;
    if h.is_finite() { h.max(0.0) } else { 0.0 }
}

/// Aufteilung der Spalte: erst alle zehn Plätze, dann der Fader, dann das Spektrum.
pub fn heights(panel_h: f32) -> MasterHeights {
    // Ränder, Kopf, Feld dB, zwei Überschriften, Export und die Abstände dazwischen.
    let fixed = 2.0 * PAD + HEAD_H + DB_H + 2.0 * TITLE_H + EXPORT_H + 4.0 * GAP + FIELD_GAP;
    let rest = panel_h - fixed - SPECTRUM_H.0;
    let all = list_height(Rows::All, INSERT_ROW_H);
    let least = list_height(Rows::Compact(MIN_SLOTS), INSERT_ROW_H);
    let plugins = (rest - FADER_H.0).max(least).min(all);
    let fader = (rest - plugins).max(FADER_H.0).min(FADER_H.1);
    let spectrum = (SPECTRUM_H.0 + rest - plugins - fader).clamp(SPECTRUM_H.0, SPECTRUM_H.1);
    MasterHeights {
        fader,
        plugins,
        spectrum,
    }
}

/// Der Platz, hinter dem das Spektrum abgegriffen wird: der letzte belegte. Ohne Master Effekt
/// hat die Engine dort keinen Abgriff (ADR 0050).
pub fn spectrum_slot(master_inserts: &[Slot]) -> Option<usize> {
    master_inserts.iter().rposition(|s| *s != Slot::Empty)
}

impl FullMixerView {
    /// Die Spalte bei einer Höhe `panel_h`.
    pub(super) fn master_panel(&self, panel_h: f32, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme();
        let h = heights(panel_h);
        let panel = div()
            .id("full-mixer-master")
            .debug_selector(|| "full-mixer-master".into())
            .flex()
            .flex_col()
            .flex_none()
            .w(px(MASTER_W))
            .h_full()
            .p(px(PAD))
            .gap(px(GAP))
            .overflow_y_scroll()
            .border_l_1()
            .border_color(Hsla::from(t.border))
            .bg(Hsla::from(t.surface))
            .text_color(Hsla::from(t.text));
        self.fx_zone(panel, FxTarget::Master, false, cx)
            .child(self.master_head())
            .child(self.master_levels(h.fader, cx))
            .child(self.master_plugins(h.plugins, cx))
            .child(self.master_spectrum_block())
            .child(self.master_buttons(cx))
            .into_any_element()
    }

    /// "Master" und rechts das Audiogerät mit Rate und Puffer.
    fn master_head(&self) -> impl IntoElement {
        let t = self.theme();
        let device = self.audio().parts().join(" \u{b7} ");
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .h(px(HEAD_H))
            .child(
                div()
                    .flex_none()
                    .size(px(13.0))
                    .rounded(px(3.0))
                    .bg(Hsla::from(t.text)),
            )
            .child(div().flex_none().text_size(px(FONT_LABEL)).child("Master"))
            .child(
                div()
                    .debug_selector(|| "fm-master-device".into())
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .justify_end()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_size(px(FONT_SMALL))
                    .text_color(Hsla::from(t.text_muted))
                    .child(device),
            )
    }

    /// Die Messwerte links, Fader und Pegel rechts, darunter der Pegel in dB.
    fn master_levels(&self, fader_h: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme();
        let LoudnessView {
            integrated_lufs,
            short_term_lufs,
            true_peak_dbtp,
            ..
        } = self.loudness();
        let fields = div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(FIELD_GAP))
            .child(self.master_field(
                "fm-master-lufs",
                "LUFS (I)",
                lufs_text(integrated_lufs),
                false,
                cx,
            ))
            .child(self.master_field(
                "fm-master-short",
                "LUFS (S)",
                lufs_text(short_term_lufs),
                false,
                cx,
            ))
            .child(self.master_field(
                "fm-master-peak",
                "True Peak",
                true_peak_text(true_peak_dbtp),
                true_peak_over(true_peak_dbtp),
                cx,
            ));
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(FIELD_GAP))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .justify_between()
                    .h(px(fader_h))
                    .child(fields)
                    .child(self.fader_block(FaderKey::Master, self.meter_view(None), cx)),
            )
            .child(
                div()
                    .debug_selector(|| "fm-master-db".into())
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .h(px(DB_H))
                    .rounded(px(CHIP_RADIUS))
                    .border_1()
                    .border_color(Hsla::from(t.border))
                    .text_size(px(FONT_CHIP))
                    .child(db_label(self.master_db())),
            )
    }

    /// Feld mit Titel und Wert. Ein Klick setzt die Messung zurück.
    fn master_field(
        &self,
        id: &'static str,
        title: &'static str,
        value: String,
        alarm: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let t = self.theme();
        let color = if alarm { t.meter_clip } else { t.text };
        div()
            .id(id)
            .debug_selector(move || id.into())
            .flex()
            .flex_col()
            .flex_none()
            .justify_center()
            .w(px(FIELD_W))
            .h(px(FIELD_H))
            .px(px(12.0))
            .rounded(px(CHIP_RADIUS))
            .border_1()
            .border_color(Hsla::from(t.border))
            .cursor_pointer()
            .hover(move |s| s.border_color(Hsla::from(t.border_strong)))
            .child(
                div()
                    .text_size(px(FONT_SMALL))
                    .line_height(px(14.0))
                    .text_color(Hsla::from(t.text_muted))
                    .child(title),
            )
            .child(
                div()
                    .text_size(px(FONT_LABEL + 4.0))
                    .line_height(px(22.0))
                    .text_color(Hsla::from(color))
                    .child(value),
            )
            .hint(move || LoudnessTip(t))
            .on_click(cx.listener(|_, _, _, cx| cx.emit(FullMixerEvent::ResetLoudness)))
    }

    /// Die zehn Plätze A bis J, bei wenig Platz mit Scrollen.
    fn master_plugins(&self, height: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme();
        let slots = &self.project().master_inserts;
        let letters = div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(LETTER_W))
            .gap(px(ROW_GAP))
            .children((0..slots.len()).map(|slot| {
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(px(INSERT_ROW_H))
                    .text_size(px(FONT_SMALL))
                    .text_color(Hsla::from(t.text_muted))
                    .child(slot_letter(slot).to_string())
            }));
        let width = MASTER_W - 2.0 * PAD - LETTER_W - 6.0;
        div()
            .flex()
            .flex_col()
            .flex_none()
            .child(title("Plugins", None, &t))
            .child(
                div()
                    .id("fm-master-plugins")
                    .debug_selector(|| "fm-master-plugins".into())
                    .flex()
                    .flex_none()
                    .items_start()
                    .gap(px(6.0))
                    .h(px(height))
                    .overflow_y_scroll()
                    .child(letters)
                    .child(self.insert_list(SlotOwner::Master, slots, Rows::All, width, cx)),
            )
    }

    /// Das Spektrum, oder ohne Master Effekt der Grund, warum keines da ist.
    fn master_spectrum_block(&self) -> impl IntoElement {
        let t = self.theme();
        let slots = &self.project().master_inserts;
        let after = spectrum_slot(slots).map(|slot| match &slots[slot] {
            Slot::Plugin { name, .. } => format!("nach {} {name}", slot_letter(slot)),
            Slot::Empty => String::new(),
        });
        let body: AnyElement = match (&after, self.spectrum()) {
            (Some(_), Some(view)) => div().w_full().child(view).into_any_element(),
            _ => div()
                .flex()
                .items_center()
                .justify_center()
                .h(px(SPECTRUM_H.0))
                .rounded(px(CHIP_RADIUS))
                .border_1()
                .border_color(Hsla::from(t.border))
                .text_size(px(FONT_SMALL))
                .text_color(Hsla::from(t.text_dim))
                .child("Braucht ein Plugin auf dem Master")
                .into_any_element(),
        };
        div()
            .debug_selector(|| "fm-master-spectrum".into())
            .flex()
            .flex_col()
            .flex_none()
            .child(title("Spektrum", after, &t))
            .child(body)
    }

    fn master_buttons(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme();
        div()
            .id("fm-master-export")
            .debug_selector(|| "fm-master-export".into())
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .h(px(EXPORT_H))
            .rounded(px(CHIP_RADIUS))
            .bg(Hsla::from(t.control))
            .cursor_pointer()
            .hover(move |s| s.bg(Hsla::from(t.border)))
            .text_size(px(FONT_CHIP))
            .child("Export …")
            .on_click(cx.listener(|_, _, _, cx| cx.emit(FullMixerEvent::Export)))
    }
}

/// Überschrift eines Blocks, rechts wahlweise ein Zusatz.
fn title(text: &'static str, extra: Option<String>, t: &Theme) -> impl IntoElement {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .h(px(TITLE_H))
        .text_size(px(FONT_CHIP))
        .child(text)
        .children(extra.map(|extra| {
            div()
                .min_w_0()
                .truncate()
                .text_size(px(FONT_SMALL))
                .text_color(Hsla::from(t.text_dim))
                .child(extra)
        }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tall_column_shows_every_slot_and_grows_fader_and_spectrum() {
        let all = list_height(Rows::All, INSERT_ROW_H);
        let normal = heights(panel_height(1000.0));
        assert_eq!(normal.plugins, all);
        assert!(normal.fader > FADER_H.0);
        assert_eq!(normal.spectrum, SPECTRUM_H.0);
        let tall = heights(panel_height(1400.0));
        assert_eq!((tall.plugins, tall.fader), (all, FADER_H.1));
        assert!(tall.spectrum > SPECTRUM_H.0);
    }

    #[test]
    fn a_short_column_scrolls_the_slots_and_keeps_the_fader() {
        let panel = panel_height(720.0);
        let h = heights(panel);
        assert_eq!(h.fader, FADER_H.0);
        assert!(h.plugins < list_height(Rows::All, INSERT_ROW_H));
        assert!(h.plugins >= list_height(Rows::Compact(MIN_SLOTS), INSERT_ROW_H));
        let none = heights(0.0);
        assert_eq!(none.fader, FADER_H.0);
        assert_eq!(heights(f32::NAN).fader, FADER_H.0);
        assert_eq!(panel_height(10.0), 0.0);
    }

    #[test]
    fn the_spectrum_sits_behind_the_last_master_effect() {
        let mut slots = vec![Slot::Empty; 10];
        assert_eq!(spectrum_slot(&slots), None);
        slots[1] = Slot::built_in("EQ");
        slots[6] = Slot::built_in("Limiter");
        assert_eq!(spectrum_slot(&slots), Some(6));
    }
}
