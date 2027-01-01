//! Die zwei Kanalzüge neben der Spurliste (ADR 0103): links die gewählte Spur, rechts der
//! Master. Sie sind eine zweite [`FullMixerView`] in diesem Modus, mit denselben Fadern, Menüs,
//! Effekten und Ereignissen wie der Vollbild Mixer.
//!
//! Inserts und Sends scrollen zwischen dem Kopf und dem festen Fuß aus Automationsmodus, Pan,
//! Pegelwert, Fader und Knöpfen, der so auch in niedrigen Fenstern sichtbar bleibt.

use crate::i18n::SongKey;
use std::cell::Cell;
use std::rc::Rc;

use rustdaw_model::AutoMode;

use super::*;
use crate::listen::{self, Listen};
use crate::song::layer_row;
use crate::song::track_view::INSPECTOR_W;
use crate::timeline::autolane::mode_label;

/// Text statt der Sends einer Send Spur.
const NO_SENDS: SongKey = SongKey::SendTrackHasNoSends;
/// Überschrift der Insert Plätze.
const INSERTS: SongKey = SongKey::Inserts;
/// Feld für den Eingang des Masters.
const MASTER_IN: SongKey = SongKey::Stereo;

/// Kleinste und größte Höhe der Fader Bahn.
const FADER: (f32, f32) = (48.0, 160.0);
/// Höhe des Felds mit dem Automationsmodus.
const MODE_H: f32 = 20.0;
/// Höhe des festen Teils ohne Fader: Kopf, Modus, Pan, Wert, Knöpfe und Abstände.
const FIXED_H: f32 =
    HEADER_H + MODE_H + PAN_BLOCK_H + READOUT_H + BUTTONS_H + SCALE_ROOM + 5.0 * ROW_GAP + 16.0;
/// Abstand unter dem Fader, dort steht die unterste Zahl der Skala.
const SCALE_ROOM: f32 = 8.0;
/// So viel bleibt den Listen, bevor der Fader wächst.
const LISTS_H: f32 = 110.0;

/// Zustand, den nur die Kanalzüge neben der Spurliste brauchen.
pub(super) struct Inspector {
    /// Automationsmodus der gezeigten Spur und des Masters, wie die Spurzeile ihn zeigt.
    automation: (AutoMode, AutoMode),
    /// Höhe im letzten Bild, daraus folgt die Fader Bahn.
    height: Rc<Cell<f32>>,
}

/// Höhe der Fader Bahn bei `height` für die ganzen Kanalzüge, 0 vor dem ersten Bild.
fn fader_height(height: f32) -> f32 {
    let free = height - FIXED_H - LISTS_H;
    if height > 0.0 {
        free.clamp(FADER.0, FADER.1)
    } else {
        FADER.0
    }
}

impl FullMixerView {
    /// Die Kanalzüge neben der Spurliste.
    pub fn inspector(theme: Theme) -> Self {
        Self {
            inspector: Some(Inspector {
                automation: (AutoMode::Read, AutoMode::Read),
                height: Rc::default(),
            }),
            ..Self::new(theme)
        }
    }

    /// Die Spur des linken Kanalzugs: die gewählte, sonst die erste der Liste.
    pub fn shown_track(&self) -> Option<TrackId> {
        self.selected
            .filter(|id| self.project.track(*id).is_some())
            .or_else(|| {
                let all = visible_strips(&self.project, OutputFilter::default());
                shown_strips(&self.project, all, &self.folded)
                    .first()
                    .copied()
            })
    }

    /// Übernimmt die Automationsmodi der gezeigten Spur und des Masters.
    pub(crate) fn set_automation(
        &mut self,
        track: AutoMode,
        master: AutoMode,
        cx: &mut Context<Self>,
    ) {
        if let Some(inspector) = &mut self.inspector
            && inspector.automation != (track, master)
        {
            inspector.automation = (track, master);
            cx.notify();
        }
    }

    pub(super) fn render_inspector(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme;
        let Some((modes, height)) = self
            .inspector
            .as_ref()
            .map(|i| (i.automation, i.height.clone()))
        else {
            return div().into_any_element();
        };
        let project = self.project.clone();
        let shown = self.shown_track();
        self.shown = sections(MixerTab::default());
        self.fader_h = fader_height(height.get());
        self.master_fader_h = self.fader_h;
        self.sync_meter_views(shown.as_slice(), cx);
        let track = shown
            .and_then(|id| project.track(id))
            .map(|track| self.inspector_strip(track, modes.0, cx));
        let master = self.inspector_master(modes.1, cx);
        let menu = self.menu_element(cx);
        let strip_menu = self.strip_menu_element(cx);
        let send_panel = self.send_panel_element(window, cx);
        let measure = {
            let page = cx.entity().downgrade();
            canvas(
                move |bounds, _, cx| {
                    let h = f32::from(bounds.size.height);
                    if height.replace(h) != h {
                        // Erst nach dem Zeichnen, sonst ginge die Meldung verloren.
                        let page = page.clone();
                        cx.defer(move |cx| {
                            page.update(cx, |_, cx| cx.notify()).ok();
                        });
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full()
        };
        div()
            .debug_selector(|| "inspector".into())
            .relative()
            .flex()
            .w(px(INSPECTOR_W))
            .h_full()
            .bg(Hsla::from(t.surface))
            .text_color(Hsla::from(t.text))
            .child(measure)
            .children(menu)
            .children(strip_menu)
            .children(send_panel)
            .children(track)
            .child(master)
            .into_any_element()
    }

    /// Rahmen eines Kanalzugs: Kopf oben, die Listen rollen, der Fuß bleibt unten.
    fn inspector_frame(&self) -> gpui::Div {
        let t = self.theme;
        div()
            .flex()
            .flex_col()
            .flex_none()
            .items_center()
            .gap(px(ROW_GAP))
            .w(px(INSPECTOR_W / 2.0))
            .h_full()
            .py(px(4.0))
            .overflow_hidden()
            .border_r_1()
            .border_color(Hsla::from(t.border))
    }

    fn inspector_strip(&self, track: &Track, mode: AutoMode, cx: &mut Context<Self>) -> AnyElement {
        let id = track.id;
        let layer = track.parent.is_some();
        let meter = self.meter_views.get(&Some(id)).cloned();
        let lists = div()
            .id("inspector-lists")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .w_full()
            .items_center()
            .gap(px(ROW_GAP))
            .overflow_y_scroll()
            .child(self.input_box(track, FIELD_W, cx))
            .child(if layer {
                self.layer_output(id).into_any_element()
            } else {
                self.output_box(id, cx)
            })
            .map(|d| {
                if layer {
                    return d.child(
                        div()
                            .debug_selector(|| "inspector-hint".into())
                            .w(px(FIELD_W))
                            .child(layer_row::hint(&self.project, id, &self.theme)),
                    );
                }
                let owner = SlotOwner::Track(id);
                d.child(self.strip_inserts(owner, &track.inserts, cx))
                    .child(if can_have_sends(track) {
                        self.send_list(track, self.shown_all(), cx)
                            .into_any_element()
                    } else {
                        div()
                            .debug_selector(|| "inspector-no-sends".into())
                            .w(px(FIELD_W))
                            .text_size(px(FONT_SMALL))
                            .text_color(Hsla::from(self.theme.text_muted))
                            .child(NO_SENDS.t())
                            .into_any_element()
                    })
            });
        let buttons = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.0))
            .h(px(BUTTONS_H))
            .child(self.flag_button(track, TrackFlag::Mute, cx))
            .child(self.flag_button(track, TrackFlag::Solo, cx))
            .child(self.flag_button(track, TrackFlag::RecArm, cx))
            .when(crate::monitor::has_monitor_button(track), |row| {
                row.child(self.monitor_button(track, cx))
            });
        let frame = self
            .inspector_frame()
            .id(("inspector-strip", id.0 as usize))
            .debug_selector(move || format!("inspector-strip-{}", id.0))
            .relative();
        self.fx_zone(frame, FxTarget::Track(id), false, cx)
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    this.open_strip_menu(id, e.position, cx);
                }),
            )
            .child(self.header(
                Some(rgb_hsla(track.color)),
                self.strip_name(track, cx),
                None,
                true,
            ))
            .child(lists)
            .child(self.mode_field(Some(id), mode, cx))
            .child(self.pan(track, cx))
            .child(self.value_box(db_label(track.volume_db)))
            .child(
                div()
                    .mb(px(SCALE_ROOM))
                    .child(self.fader_block(FaderKey::Track(id), meter, cx)),
            )
            .children(self.inputs.meter(id).map(|m| div().w(px(FIELD_W)).child(m)))
            .child(buttons)
            .into_any_element()
    }

    /// Die Insert Plätze eines Kanalzugs: bis zum letzten belegten und ein "+" darunter, beim
    /// Ziehen alle, damit man auf jeden Platz ablegen kann.
    fn strip_inserts(&self, owner: SlotOwner, slots: &[Slot], cx: &mut Context<Self>) -> gpui::Div {
        let mut items = insert_rows_of(slots, Rows::All);
        let used = |row: &InsertRow| matches!(row, InsertRow::Plugin { .. });
        let plus = items.iter().rposition(used).map_or(0, |last| last + 1);
        if !cx.has_active_drag() {
            items.truncate(plus + 1);
        }
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w_full()
            .child(
                div()
                    .debug_selector(|| "inspector-inserts-title".into())
                    .h(px(SECTION_LABEL_H))
                    .px(px(10.0))
                    .text_size(px(FONT_SMALL))
                    .text_color(Hsla::from(self.theme.text_muted))
                    .child(INSERTS.t()),
            )
            .child(self.insert_column(owner, items, Some(plus), FIELD_W, cx))
    }

    /// Alle Zeilen, die Listen rollen selbst.
    fn shown_all(&self) -> Sections {
        Sections {
            inserts: Rows::All,
            sends: Rows::All,
            ..self.shown
        }
    }

    fn inspector_master(&self, mode: AutoMode, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let device = self.audio.parts().into_iter().next().unwrap_or_default();
        let field = |tag: &'static str, value: String| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(4.0))
                .w(px(FIELD_W))
                .h(px(IO_H))
                .px(px(6.0))
                .rounded(px(CHIP_RADIUS))
                .border_1()
                .border_color(Hsla::from(t.border))
                .text_size(px(FONT_SMALL))
                .text_color(Hsla::from(t.text_muted))
                .when(!tag.is_empty(), |d| d.child(tag))
                .child(div().flex_1().min_w_0().truncate().child(value))
        };
        let lists = div()
            .id("inspector-master-lists")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .w_full()
            .items_center()
            .gap(px(ROW_GAP))
            .overflow_y_scroll()
            .child(field("", MASTER_IN.t().to_owned()))
            .child(field(SongKey::OutShort.t(), device))
            .child(self.strip_inserts(SlotOwner::Master, &self.project.master_inserts, cx));
        let Listen { mono, dim } = listen::current(cx);
        let buttons = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.0))
            .w(px(FIELD_W))
            .h(px(BUTTONS_H))
            .child(
                self.master_button(
                    "fm-master-mono",
                    SongKey::Mono.t(),
                    mono.then_some("fm-master-mono-on"),
                )
                .h(px(FLAG_BUTTON))
                .on_click(|_, _, cx| listen::change(cx, |l| l.mono = !l.mono)),
            )
            .child(
                self.master_button(
                    "fm-master-dim",
                    SongKey::Dim.t(),
                    dim.then_some("fm-master-dim-on"),
                )
                .h(px(FLAG_BUTTON))
                .on_click(|_, _, cx| listen::change(cx, |l| l.dim = !l.dim)),
            );
        let frame = self
            .inspector_frame()
            .id("inspector-master")
            .debug_selector(|| "inspector-master".into());
        self.fx_zone(frame, FxTarget::Master, false, cx)
            .child(
                self.header(
                    None,
                    div()
                        .flex_1()
                        .text_size(px(FONT_LABEL))
                        .child(SongKey::Master.t())
                        .into_any_element(),
                    None,
                    true,
                ),
            )
            .child(lists)
            .child(self.mode_field(None, mode, cx))
            // Leer, damit Pegelwert und Fader neben denen der Spur stehen.
            .child(blank(PAN_BLOCK_H))
            .child(self.value_box(db_label(self.master_db)))
            .child(div().mb(px(SCALE_ROOM)).child(self.fader_block(
                FaderKey::Master,
                self.meter_view(None),
                cx,
            )))
            .child(buttons)
            .into_any_element()
    }

    /// Das Feld mit dem Automationsmodus, ein Klick schaltet weiter wie in der Spurzeile.
    fn mode_field(
        &self,
        owner: Option<TrackId>,
        mode: AutoMode,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let t = self.theme;
        let key = owner.map_or_else(|| "master".to_owned(), |id| id.0.to_string());
        let color = match mode {
            AutoMode::Read => t.status_ok,
            AutoMode::Off => t.text_muted,
            AutoMode::Touch | AutoMode::Latch | AutoMode::Write => t.rec,
        };
        let id = format!("inspector-mode-{key}");
        div()
            .id(SharedString::from(id.clone()))
            .debug_selector(move || id)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w(px(FIELD_W))
            .h(px(MODE_H))
            .rounded(px(CHIP_RADIUS))
            .bg(Hsla::from(t.control))
            .cursor_pointer()
            .text_size(px(FONT_SMALL))
            .text_color(Hsla::from(color))
            .child(mode_label(mode))
            .on_click(cx.listener(move |_, _, _, cx| {
                cx.emit(FullMixerEvent::CycleAutomation(owner));
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fader_takes_what_the_lists_leave_within_its_limits() {
        assert_eq!(fader_height(0.0), FADER.0);
        assert_eq!(fader_height(200.0), FADER.0);
        assert_eq!(fader_height(5000.0), FADER.1);
        assert_eq!(fader_height(FIXED_H + LISTS_H + 100.0), 100.0);
    }
}
