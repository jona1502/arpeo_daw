//! Die Plugin Reihe unten im Vollbild Mixer: die Effekte des gewählten Kanals (Spur, Send Spur
//! oder Master), je Effekt eine Karte von links nach rechts in Reihenfolge der Plätze (ADR 0097).
//!
//! Hier stehen Zustand, Kopfzeile, Griff und Reihe, die Karten zeichnet
//! [`crate::mixer::full::chain_card`], die Maße [`crate::mixer::full::chain_layout`]. Die
//! Regler schreiben wie das Effektfenster in die Effektwerte der Sitzung
//! ([`FullMixerEvent::FxParam`]), die Shell gibt dem Mixer eine Kopie der Werte des gezeigten
//! Kanals zurück ([`FullMixerView::set_chain_values`]). Der Mixer zeichnet bei jedem Meter Takt
//! neu, deshalb entstehen Regler, Kurven und Anzeigen nur für sichtbare Karten und bleiben bis
//! zum Wechsel des Kanals.

use crate::i18n::{SongKey, SongMsg};
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AnyElement, AppContext as _, ClickEvent, Context, DispatchPhase, Entity, Hsla,
    InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ParentElement, Pixels, ScrollHandle, SharedString, Size, StatefulInteractiveElement, Styled,
    Subscription, canvas, div, point, px,
};
use rustdaw_model::{Slot, TrackId};

use crate::assets::{Icon, icon};
use crate::design::{CHIP_RADIUS, FONT_LABEL, FONT_SMALL, ICON_S};
use crate::fx_chains::CHAINS_ENTRY;
use crate::fx_look::Plan;
use crate::fx_params::FxKind;
use crate::fx_values::FxValues;
use crate::mixer::full::chain_card;
use crate::mixer::full::chain_layout::{
    CARD_GAP, COMPACT_HEAD_H, COMPACT_ROW_PAD, ChainItem, DEFAULT_H, FULL_H, HANDLE_H, HEAD_H,
    ROW_PAD, clamp_height, items, plugin_count, visible,
};
use crate::mixer::full::eq_plot::EqPlot;
use crate::mixer::full::view::{FullMixerEvent, FullMixerView};
use crate::mixer::view::MixerEvent;
use crate::popup::effect_logic::{InsertOwner, Key};
use crate::popup::gr_meter::GrMeter;
use crate::song::latency::{self, LatencyLine};
use crate::song::track_list::rgb_hsla;
use crate::theme::Theme;
use crate::widgets::knob::Knob;

/// Reglerwerte der eingebauten Effekte eines Kanals, wie die Shell sie dem Mixer gibt.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChainValues {
    /// Der Kanal.
    pub owner: Option<InsertOwner>,
    /// Je Platz mit eingebautem Effekt: Platz, Art und Werte.
    pub slots: Vec<(usize, FxKind, Vec<f32>)>,
}

impl ChainValues {
    /// Die Kopie der Werte der Plätze `slots` von `owner`.
    pub fn of(owner: InsertOwner, slots: &[Slot], values: &FxValues) -> Self {
        let slots = slots.iter().enumerate().filter_map(|(slot, s)| {
            let Slot::Plugin {
                name,
                external: None,
                ..
            } = s
            else {
                return None;
            };
            let kind = FxKind::from_name(name)?;
            Some((slot, kind, values.values((owner, slot), kind)))
        });
        Self {
            owner: Some(owner),
            slots: slots.collect(),
        }
    }

    /// Die Werte des Platzes, wenn dort ein Effekt der Art `kind` liegt.
    pub fn values(&self, slot: usize, kind: FxKind) -> Option<&[f32]> {
        self.slots
            .iter()
            .find(|(s, k, _)| *s == slot && *k == kind)
            .map(|(_, _, v)| v.as_slice())
    }

    /// Setzt einen Wert der Kopie, damit die Anzeige nicht auf die Antwort der Shell wartet.
    pub(super) fn set(&mut self, slot: usize, index: usize, value: f32) {
        let values = self.slots.iter_mut().find(|(s, _, _)| *s == slot);
        if let Some(v) = values.and_then(|(_, _, v)| v.get_mut(index)) {
            *v = value;
        }
    }
}

/// Platz der Latenz im Kopf.
const LATENCY_W: f32 = 92.0;

/// Ein Regler einer Karte.
pub(super) struct CardKnob {
    pub(super) kind: FxKind,
    pub(super) knob: Entity<Knob>,
    pub(super) _subscription: Subscription,
}

/// Zustand der Reihe, den der Mixer über Bilder hinweg hält.
pub struct ChainState {
    /// Aufgeklappt, die Shell merkt es sich.
    open: bool,
    /// Gewünschte Höhe, die Shell merkt sie sich.
    height: f32,
    /// Ob der Master statt der gewählten Spur gezeigt wird.
    pub(super) master: bool,
    pub(super) values: ChainValues,
    /// Wem Regler, Kurven und Anzeigen gehören, in welchem Theme und ob flach sie gebaut sind.
    pub(super) built_for: Option<(InsertOwner, Theme, bool)>,
    /// Die Latenz des Kanals im Kopf, angelegt beim ersten Stand der Engine, und wessen sie ist.
    latency: Option<(InsertOwner, Entity<LatencyLine>)>,
    /// Die Fensterhöhe, in der zuletzt an der Oberkante gezogen wurde.
    dragged_at: Option<f32>,
    pub(super) knobs: HashMap<(usize, usize), CardKnob>,
    pub(super) curves: HashMap<usize, EqPlot>,
    pub(super) meters: HashMap<usize, (FxKind, Entity<GrMeter>)>,
    /// Die Plätze, deren Absenkung gerade zu sehen ist.
    pub(super) shown_meters: Vec<usize>,
    /// Aufbau der Effektfenster je Art, er sagt, welche Anzeige eine Karte hat.
    plans: HashMap<FxKind, Rc<Plan>>,
    scroll: ScrollHandle,
    /// Laufendes Ziehen an der Oberkante: Zeiger und Höhe beim Beginn.
    resize: Option<(f32, f32)>,
}

impl Default for ChainState {
    fn default() -> Self {
        Self {
            open: true,
            height: DEFAULT_H,
            master: false,
            values: ChainValues::default(),
            built_for: None,
            latency: None,
            dragged_at: None,
            knobs: HashMap::new(),
            curves: HashMap::new(),
            meters: HashMap::new(),
            shown_meters: Vec::new(),
            plans: HashMap::new(),
            scroll: ScrollHandle::new(),
            resize: None,
        }
    }
}

impl ChainState {
    /// Der Aufbau des Fensters der Art `kind`, nur einmal gebaut.
    pub(super) fn plan(&mut self, kind: FxKind) -> Rc<Plan> {
        let plan = self.plans.entry(kind);
        plan.or_insert_with(|| Rc::new(Plan::of(kind))).clone()
    }
}

/// Was die Kopfzeile nennt.
struct Channel {
    owner: InsertOwner,
    name: SharedString,
    color: Option<Hsla>,
    slots: Vec<Slot>,
}

impl FullMixerView {
    /// Der Kanal der Reihe: der Master nach einem Klick auf ihn, sonst die gewählte Spur.
    pub fn chain_owner(&self) -> Option<InsertOwner> {
        if self.chain.master {
            return Some(InsertOwner::Master);
        }
        // Eine Unterspur klingt durch die Kette ihrer Hauptspur.
        self.selected_track()
            .map(|t| InsertOwner::Track(t.parent.unwrap_or(t.id)))
    }

    /// Ob die Reihe aufgeklappt ist.
    pub fn chain_open(&self) -> bool {
        self.chain.open
    }

    /// Übernimmt die gemerkten Einstellungen. Meldet nichts.
    pub fn set_chain_prefs(&mut self, open: bool, height: f32, cx: &mut Context<Self>) {
        self.chain.open = open;
        self.chain.height = height;
        self.chain.dragged_at = None;
        cx.notify();
    }

    /// Übernimmt die Werte des gezeigten Kanals und stellt die Regler darauf.
    pub fn set_chain_values(&mut self, values: ChainValues, cx: &mut Context<Self>) {
        if self.chain.values == values {
            return;
        }
        self.chain.values = values;
        if self.chain.built_for.map(|(owner, ..)| owner) == self.chain.values.owner {
            for (&(slot, index), card) in &self.chain.knobs {
                let values = self.chain.values.values(slot, card.kind);
                if let Some(&value) = values.and_then(|v| v.get(index)) {
                    card.knob.update(cx, |k, cx| k.set_value(value, cx));
                }
            }
        }
        cx.notify();
    }

    /// Gibt den sichtbaren Anzeigen der Absenkung den Wert, den `read` für ihren Platz liefert.
    /// Zugeklappt fragt nichts.
    pub fn tick_chain(&mut self, read: impl Fn(Key) -> f32, dt: f32, cx: &mut Context<Self>) {
        let Some(owner) = self.chain_owner().filter(|_| self.chain.open) else {
            return;
        };
        for slot in &self.chain.shown_meters {
            if let Some((_, meter)) = self.chain.meters.get(slot) {
                meter.update(cx, |m, cx| m.tick(read((owner, *slot)), dt, cx));
            }
        }
    }

    /// Gibt dem Kopf die Latenz der Effekte des gezeigten Kanals.
    pub fn sync_latency(
        &mut self,
        ms: &dyn Fn(Key) -> f32,
        project_ms: Option<f32>,
        cx: &mut Context<Self>,
    ) {
        let Some(owner) = self.chain_owner() else {
            return;
        };
        let project = self.project_rc();
        let (slots, live) = match owner {
            InsertOwner::Master => (&project.master_inserts[..], false),
            InsertOwner::Track(id) => {
                let Some(track) = project.track(id) else {
                    return;
                };
                let live = track.rec_arm || self.is_monitored(id);
                (&track.inserts[..], live)
            }
        };
        let data = latency::read(slots, owner, ms, project_ms, live);
        let theme = self.theme();
        let line = match &self.chain.latency {
            Some((of, line)) if *of == owner => line.clone(),
            _ => {
                let line = cx.new(|_| LatencyLine::new(theme, "latency-chain".into()).at_start());
                self.chain.latency = Some((owner, line.clone()));
                cx.notify();
                line
            }
        };
        line.update(cx, |line, cx| line.set(data, theme, cx));
    }

    /// Zeigt den Master in der Reihe, bis wieder eine Spur gewählt wird.
    pub(super) fn chain_select_master(&mut self, cx: &mut Context<Self>) {
        if !self.chain.master {
            self.chain.master = true;
            cx.notify();
        }
    }

    /// Höhe der Reihe in einem Fenster der Höhe `viewport_h`.
    fn chain_height(&self, viewport_h: f32) -> f32 {
        if self.chain.open {
            let dragged = self.chain.dragged_at == Some(viewport_h);
            clamp_height(self.chain.height, viewport_h, dragged)
        } else {
            HEAD_H
        }
    }

    /// Der Regler des Platzes `slot` zum Engine Index `index`.
    #[cfg(test)]
    pub(crate) fn chain_knob(&self, slot: usize, index: usize, cx: &gpui::App) -> Option<f32> {
        let card = self.chain.knobs.get(&(slot, index))?;
        Some(card.knob.read(cx).value())
    }

    /// Die gezeigte Absenkung des Platzes `slot`, `None` ohne sichtbare Anzeige.
    #[cfg(test)]
    pub(crate) fn chain_reduction(&self, slot: usize, cx: &gpui::App) -> Option<f32> {
        if !self.chain.open || !self.chain.shown_meters.contains(&slot) {
            return None;
        }
        let (_, meter) = self.chain.meters.get(&slot)?;
        Some(meter.read(cx).reading().db())
    }

    fn chain_channel(&self) -> Option<Channel> {
        let project = self.project_rc();
        match self.chain_owner()? {
            InsertOwner::Master => Some(Channel {
                owner: InsertOwner::Master,
                name: SongKey::Master.t().into(),
                color: None,
                slots: project.master_inserts.to_vec(),
            }),
            InsertOwner::Track(id) => {
                let track = project.track(id)?;
                Some(Channel {
                    owner: InsertOwner::Track(id),
                    name: track.name.clone().into(),
                    color: Some(rgb_hsla(track.color)),
                    slots: track.inserts.to_vec(),
                })
            }
        }
    }

    /// Vergisst Regler, Kurven und Anzeigen, wenn Kanal oder Theme wechseln, und beginnt bei
    /// einem neuen Kanal wieder links.
    fn chain_rebuild(&mut self, owner: InsertOwner, compact: bool) {
        let theme = self.theme();
        let built = (owner, theme, compact);
        if self.chain.built_for == Some(built) {
            return;
        }
        if self.chain.built_for.map(|(o, ..)| o) != Some(owner) {
            self.chain.scroll.set_offset(point(px(0.0), px(0.0)));
        }
        self.chain.built_for = Some(built);
        self.chain.knobs.clear();
        self.chain.curves.clear();
        self.chain.meters.clear();
    }

    fn toggle_chain(&mut self, cx: &mut Context<Self>) {
        self.chain.open = !self.chain.open;
        cx.emit(FullMixerEvent::ChainOpen(self.chain.open));
        cx.notify();
    }

    fn resize_chain(&mut self, y: f32, viewport_h: f32, cx: &mut Context<Self>) {
        let Some((start_y, start_h)) = self.chain.resize else {
            return;
        };
        self.chain.dragged_at = Some(viewport_h);
        let height = clamp_height(start_h + start_y - y, viewport_h, true);
        if height != self.chain.height {
            self.chain.height = height;
            cx.notify();
        }
    }

    fn end_chain_resize(&mut self, cx: &mut Context<Self>) {
        if self.chain.resize.take().is_some() {
            cx.emit(FullMixerEvent::ChainHeight(self.chain.height));
            cx.notify();
        }
    }

    /// Die Reihe in einem Fenster der Größe `viewport` samt ihrer Höhe, die den Kanalzügen
    /// darüber fehlt. Die einzige Schnittstelle zum Aufbau des Mixers.
    pub(super) fn chain_area(
        &mut self,
        viewport: Size<Pixels>,
        cx: &mut Context<Self>,
    ) -> (f32, AnyElement) {
        let height = self.chain_height(f32::from(viewport.height));
        let width = f32::from(viewport.width);
        (height, self.chain_panel(height, width, cx))
    }

    fn chain_panel(&mut self, height: f32, window_w: f32, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme();
        let channel = self.chain_channel();
        self.chain.shown_meters.clear();
        let panel = div()
            .id("chain-panel")
            .debug_selector(|| "chain-panel".into())
            .flex()
            .flex_col()
            .flex_none()
            .w_full()
            .h(px(height))
            .overflow_hidden()
            .border_color(Hsla::from(t.border))
            .bg(Hsla::from(t.background))
            .text_color(Hsla::from(t.text));
        if !self.chain.open {
            // Ohne Griff trennt eine Linie, sie zählt zur Höhe.
            return panel
                .border_t_1()
                .child(self.chain_head(channel.as_ref(), HEAD_H - 1.0, cx))
                .into_any_element();
        }
        let compact = height < FULL_H;
        let head_h = if compact { COMPACT_HEAD_H } else { HEAD_H };
        let body_h = height - HANDLE_H - head_h;
        let body = match channel.as_ref() {
            Some(channel) => self.chain_cards(channel, body_h, compact, window_w, cx),
            None => div()
                .debug_selector(|| "chain-hint".into())
                .px(px(12.0))
                .py(px(8.0))
                .text_size(px(FONT_SMALL))
                .text_color(Hsla::from(t.text_dim))
                .child(SongKey::PickChannelForFx.t())
                .into_any_element(),
        };
        panel
            .child(self.chain_handle(cx))
            .child(self.chain_head(channel.as_ref(), head_h, cx))
            .child(body)
            .into_any_element()
    }

    /// Die Oberkante zum Ziehen.
    fn chain_handle(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme();
        let entity = cx.entity();
        let dragging = self.chain.resize.is_some();
        div()
            .debug_selector(|| "chain-handle".into())
            .relative()
            .flex_none()
            .w_full()
            .h(px(HANDLE_H))
            .cursor_ns_resize()
            .bg(Hsla::from(if dragging { t.accent } else { t.surface }))
            .hover(move |s| s.bg(Hsla::from(t.border_strong)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &MouseDownEvent, window, cx| {
                    let height = this.chain_height(f32::from(window.viewport_size().height));
                    this.chain.resize = Some((f32::from(e.position.y), height));
                    cx.notify();
                }),
            )
            // Auch vor dem nächsten Bild losgelassen: erst das Bild meldet den Zug am Fenster an.
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.end_chain_resize(cx)),
            )
            .child(
                canvas(
                    |_, _, _| (),
                    move |_, (), window, _| {
                        if !dragging {
                            return;
                        }
                        let moved = entity.clone();
                        window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                            if phase != DispatchPhase::Bubble {
                                return;
                            }
                            let viewport_h = f32::from(window.viewport_size().height);
                            moved.update(cx, |this, cx| {
                                if e.pressed_button == Some(MouseButton::Left) {
                                    this.resize_chain(f32::from(e.position.y), viewport_h, cx);
                                } else {
                                    this.end_chain_resize(cx);
                                }
                            });
                        });
                        let released = entity.clone();
                        window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                            if phase == DispatchPhase::Bubble {
                                released.update(cx, |this, cx| this.end_chain_resize(cx));
                            }
                        });
                    },
                )
                .absolute()
                .size_full(),
            )
    }

    /// Kopfzeile: Farbe, Name, Zahl der Plugins, "Ketten …" und der Pfeil zum Zuklappen.
    fn chain_head(
        &self,
        channel: Option<&Channel>,
        head_h: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let t = self.theme();
        let button = |id: &'static str| {
            div()
                .id(id)
                .debug_selector(move || id.into())
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .h(px(24.0))
                .px(px(8.0))
                .rounded(px(CHIP_RADIUS))
                .cursor_pointer()
                .text_size(px(FONT_SMALL))
                .text_color(Hsla::from(t.text_muted))
                .hover(move |s| s.bg(Hsla::from(t.control)))
        };
        let mut head = div()
            .debug_selector(|| "chain-header".into())
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.0))
            .h(px(head_h))
            .px(px(12.0));
        if let Some(channel) = channel {
            let owner = channel.owner;
            let count = plugin_count(&channel.slots);
            let key = match owner {
                InsertOwner::Track(TrackId(id)) => id.to_string(),
                InsertOwner::Master => "master".to_owned(),
            };
            let unit = if count == 1 {
                SongKey::Plugin.t()
            } else {
                SongKey::Plugins.t()
            };
            head = head
                .child(
                    div()
                        .flex_none()
                        .size(px(12.0))
                        .rounded(px(3.0))
                        .bg(channel.color.unwrap_or(Hsla::from(t.text))),
                )
                .child(
                    div()
                        .debug_selector(move || format!("chain-owner-{key}"))
                        .min_w_0()
                        .truncate()
                        .text_size(px(FONT_LABEL))
                        .child(channel.name.clone()),
                )
                .child(
                    div()
                        .debug_selector(move || format!("chain-count-{count}"))
                        .flex_none()
                        .text_size(px(FONT_SMALL))
                        .text_color(Hsla::from(t.text_muted))
                        .child(format!("{count} {unit}")),
                )
                .children(self.chain_layer_note(owner))
                .children(self.chain_latency(owner, cx))
                .child(div().flex_1())
                .child(
                    button("chain-chains")
                        .child(CHAINS_ENTRY)
                        .on_click(cx.listener(move |this, e: &ClickEvent, _, cx| {
                            let at = e.position();
                            this.emit_mixer(MixerEvent::OpenChains { owner, at }, cx);
                        })),
                );
        } else {
            head = head.child(div().flex_1());
        }
        let arrow = if self.chain.open {
            Icon::ChevronDown
        } else {
            Icon::ChevronRight
        };
        head.child(
            button("chain-toggle")
                .child(
                    icon(arrow)
                        .size(px(ICON_S))
                        .text_color(Hsla::from(t.text_muted)),
                )
                .on_click(cx.listener(|this, _, _, cx| this.toggle_chain(cx))),
        )
    }

    /// "für Vocal 2" im Kopf, wenn eine Unterspur der Hauptspur gewählt ist.
    fn chain_layer_note(&self, owner: InsertOwner) -> Option<impl IntoElement> {
        let t = self.theme();
        let layer = self
            .selected_track()
            .filter(|track| track.parent.map(InsertOwner::Track) == Some(owner))?;
        let id = layer.id;
        Some(
            div()
                .debug_selector(move || format!("chain-layer-{}", id.0))
                .min_w_0()
                .truncate()
                .text_size(px(FONT_SMALL))
                .text_color(Hsla::from(t.text_muted))
                .child(
                    SongMsg::ForSubTrack {
                        a0: &layer.name.to_string(),
                    }
                    .text(),
                ),
        )
    }

    /// "· Lat 2,9 ms" im Kopf, nur mit Effekten und dem Stand der Engine.
    fn chain_latency(&self, owner: InsertOwner, cx: &Context<Self>) -> Option<impl IntoElement> {
        let t = self.theme();
        let (of, line) = self.chain.latency.as_ref()?;
        if *of != owner || line.read(cx).data().label().is_none() {
            return None;
        }
        Some(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(4.0))
                .text_size(px(FONT_SMALL))
                .text_color(Hsla::from(t.text_muted))
                .child("\u{b7}")
                .child(div().w(px(LATENCY_W)).child(line.clone())),
        )
    }

    /// Die Reihe der Karten. Nur die sichtbaren werden gezeichnet, die anderen halten ihre
    /// Breite frei.
    fn chain_cards(
        &mut self,
        channel: &Channel,
        body_h: f32,
        compact: bool,
        window_w: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let owner = channel.owner;
        self.chain_rebuild(owner, compact);
        let parts = items(&channel.slots);
        let widths: Vec<f32> = parts
            .iter()
            .map(|&item| chain_card::item_width(&mut self.chain, &channel.slots, item))
            .collect();
        let total: f32 = widths.iter().map(|w| w + CARD_GAP).sum::<f32>() - CARD_GAP;
        let measured = f32::from(self.chain.scroll.bounds().size.width);
        let view = if measured > 0.0 { measured } else { window_w };
        // Nach dem Schrumpfen der Reihe klemmt gpui den Versatz erst beim Zeichnen.
        let end = (total + 2.0 * ROW_PAD - view).max(0.0);
        let scrolled = (-f32::from(self.chain.scroll.offset().x)).clamp(0.0, end);
        let seen = visible(&widths, scrolled - ROW_PAD, view);
        let card_h = body_h - if compact { COMPACT_ROW_PAD } else { ROW_PAD };
        let children: Vec<AnyElement> = parts
            .into_iter()
            .zip(&widths)
            .enumerate()
            .map(|(i, (item, &width))| match item {
                _ if !seen.contains(&i) => div().flex_none().w(px(width)).into_any_element(),
                ChainItem::Card(slot) => {
                    let size = chain_card::CardSize {
                        width,
                        height: card_h,
                        compact,
                    };
                    chain_card::card(self, owner, slot, &channel.slots[slot], size, cx)
                }
                ChainItem::Gap(slot) => chain_card::gap(self, owner, slot, card_h, cx),
                ChainItem::Add(slot) => chain_card::add(self, owner, slot, card_h, cx),
            })
            .collect();
        div()
            .id("chain-cards")
            .debug_selector(|| "chain-cards".into())
            .flex()
            .flex_none()
            .w_full()
            .h(px(body_h))
            .gap(px(CARD_GAP))
            .px(px(ROW_PAD))
            .overflow_x_scroll()
            .track_scroll(&self.chain.scroll)
            .children(children)
            .into_any_element()
    }
}
