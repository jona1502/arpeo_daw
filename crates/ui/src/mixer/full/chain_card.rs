//! Die Karten der Plugin Reihe: Platz, Name, Bypass, die Kurve oder Anzeige des Effekts in
//! klein und seine wichtigsten Regler, dazu Lücke und "+" Karte (ADR 0097).
//!
//! Kurven und Anzeigen sind die der Effektfenster ([`crate::popup::effect_fx`],
//! [`crate::popup::tone_view`], [`crate::popup::gr_meter`]), die Regler dieselben Ansichten
//! ([`crate::widgets::knob`]) mit MIDI Menü auf dem Rechtsklick. Gezogen wird wie auf den
//! Insert Plätzen ([`crate::fxdrop`], ADR 0091).

use crate::i18n::SongKey;
use crate::i18n::effect_label;
use gpui::{
    AnyElement, AppContext as _, Bounds, ClickEvent, Context, Div, Hsla, InteractiveElement,
    IntoElement, MouseButton, MouseDownEvent, ParentElement, Pixels, SharedString,
    StatefulInteractiveElement, Styled, Window, canvas, div, fill, point, px, size,
};
use rustdaw_model::Slot;

use crate::clip_curve::CLIP_MAX_IN;
use crate::comp_curve::CompShape;
use crate::design::{CHIP_RADIUS, FIELD_RADIUS, FONT_CHIP, FONT_LABEL, FONT_SMALL};
use crate::fx_look::{self, Display, Plan, shown_spec};
use crate::fx_params::{Control, FxKind};
use crate::fx_values::defaults;
use crate::fxdrop::{self, FxDrag, FxOwner, FxSource, FxTarget};
use crate::midi_learn::ControlTarget;
use crate::mixer::full::chain_layout::{
    ADD_W, CARD_PAD, ChainItem, GAP_W, KNOB_CELL_W, card_params, card_width,
};
use crate::mixer::full::chain_panel::{CardKnob, ChainState};
use crate::mixer::full::eq_plot::{EqPlot, PLOT_POINTS, x_frac, y_frac};
use crate::mixer::full::view::{FullMixerEvent, FullMixerView, midi_menu};
use crate::mixer::view::MixerEvent;
use crate::popup::effect_fx::{
    CLIP_TOP, clip_curve_view, comp_curve_view, paint_line, plot_colors, saturation_curve,
};
use crate::popup::effect_logic::InsertOwner;
use crate::popup::gr_meter::GrMeter;
use crate::popup::tone_view::tone_curve_view;
use crate::shell::midi_learn::midi_click;
use crate::song::plugin_choice::vendor_of;
use crate::song::slot_choice::{SlotColumn, slot_label};
use crate::theme::Theme;
use crate::widgets::knob::{KNOB_H, KNOB_TEXT_H, Knob, KnobEvent};

/// Größe einer Karte.
#[derive(Clone, Copy)]
pub(super) struct CardSize {
    pub(super) width: f32,
    pub(super) height: f32,
    /// Flach: ohne Kurve, mit kleinen Reglern.
    pub(super) compact: bool,
}

/// Durchmesser der Regler einer flachen Karte und ihr Rand oben und unten.
const COMPACT_KNOB: f32 = 22.0;
const COMPACT_PAD: f32 = 4.0;
const COMPACT_GAP: f32 = 2.0;
/// Höhe eines Reglers einer flachen Karte.
const COMPACT_KNOB_H: f32 = COMPACT_KNOB + KNOB_TEXT_H;

/// Höhe der Kopfzeile einer Karte.
const TOP_H: f32 = 20.0;
/// Abstand zwischen Kopf, Anzeige und Reglern.
const INNER_GAP: f32 = 4.0;
/// Niedriger ist eine Anzeige nicht mehr zu lesen.
const MIN_DISPLAY_H: f32 = 30.0;
/// So hoch ist die Anzeige der Absenkung.
const METER_H: f32 = 52.0;
/// Durchmesser des Rings für den Bypass.
const RING: f32 = 11.0;
/// Beschriftungen der drei EQ Gains.
const EQ_LABELS: [SongKey; 3] = [SongKey::EqLow, SongKey::EqMid, SongKey::EqHigh];

/// Ob die Art eine Kurve oder eine Absenkung zeigt.
fn shows(state: &mut ChainState, kind: FxKind) -> bool {
    let curve = matches!(
        state.plan(kind).display,
        Display::Compressor | Display::Saturation | Display::Clip | Display::Tone
    );
    kind == FxKind::Eq || curve || kind.reduction_range().is_some()
}

/// Breite eines Teils der Reihe.
pub(super) fn item_width(state: &mut ChainState, slots: &[Slot], item: ChainItem) -> f32 {
    match item {
        ChainItem::Card(slot) => slots
            .get(slot)
            .map_or(0.0, |s| card_width(s, |kind| shows(state, kind))),
        ChainItem::Gap(_) => GAP_W,
        ChainItem::Add(_) => ADD_W,
    }
}

fn target(owner: InsertOwner, slot: usize) -> FxTarget {
    match owner {
        InsertOwner::Track(id) => FxTarget::Slot(id, slot),
        InsertOwner::Master => FxTarget::MasterSlot(slot),
    }
}

/// Öffnet das Fenster des Effekts.
fn open_effect(
    mixer: &mut FullMixerView,
    owner: InsertOwner,
    slot: usize,
    cx: &mut Context<FullMixerView>,
) {
    let event = match owner {
        InsertOwner::Track(track) => MixerEvent::OpenEffect { track, slot },
        InsertOwner::Master => MixerEvent::OpenMasterEffect { slot },
    };
    mixer.emit_mixer(event, cx);
}

/// Rahmen einer Karte, Lücke oder "+".
fn frame(width: f32, height: f32, t: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .w(px(width))
        .h(px(height))
        .overflow_hidden()
        .rounded(px(FIELD_RADIUS))
        .border_1()
        .border_color(Hsla::from(t.border))
}

/// Die schmale Lücke eines freien Platzes: Ziel für gezogene Effekte, ein Klick setzt ein.
pub(super) fn gap(
    mixer: &FullMixerView,
    owner: InsertOwner,
    slot: usize,
    height: f32,
    cx: &mut Context<FullMixerView>,
) -> AnyElement {
    let t = mixer.theme();
    let el = frame(GAP_W, height, &t)
        .id(("chain-gap", slot))
        .debug_selector(move || format!("chain-gap-{slot}"))
        .items_center()
        .pt(px(CARD_PAD))
        .cursor_pointer()
        .text_size(px(FONT_SMALL))
        .text_color(Hsla::from(t.text_dim))
        .hover(move |s| s.bg(Hsla::from(t.control)))
        .child(slot_label(SlotColumn::Inserts, slot))
        .on_click(cx.listener(move |this, e: &ClickEvent, _, cx| {
            this.open_slot_menu(owner, slot, e.position(), cx);
        }))
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                this.insert_right_click(owner, slot, e.position, cx);
            }),
        );
    mixer
        .fx_zone(el, target(owner, slot), false, cx)
        .into_any_element()
}

/// Die "+" Karte am Ende.
pub(super) fn add(
    mixer: &FullMixerView,
    owner: InsertOwner,
    slot: usize,
    height: f32,
    cx: &mut Context<FullMixerView>,
) -> AnyElement {
    let t = mixer.theme();
    let el = frame(ADD_W, height, &t)
        .id("chain-add")
        .debug_selector(move || format!("chain-add-{slot}"))
        .items_center()
        .justify_center()
        .cursor_pointer()
        .text_size(px(FONT_LABEL))
        .text_color(Hsla::from(t.text_muted))
        .hover(move |s| s.bg(Hsla::from(t.control)))
        .child("+")
        .on_click(cx.listener(move |this, e: &ClickEvent, _, cx| {
            this.open_slot_menu(owner, slot, e.position(), cx);
        }))
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                this.insert_right_click(owner, slot, e.position, cx);
            }),
        );
    mixer
        .fx_zone(el, target(owner, slot), false, cx)
        .into_any_element()
}

/// Die Karte des belegten Platzes `slot`.
pub(super) fn card(
    mixer: &mut FullMixerView,
    owner: InsertOwner,
    slot: usize,
    insert: &Slot,
    size: CardSize,
    cx: &mut Context<FullMixerView>,
) -> AnyElement {
    let t = mixer.theme();
    let Slot::Plugin {
        name,
        bypass,
        external,
        ..
    } = insert
    else {
        return div().into_any_element();
    };
    let kind = match external {
        None => FxKind::from_name(name),
        Some(_) => None,
    };
    let body = match kind {
        Some(kind) => builtin_body(mixer, owner, slot, kind, size, cx),
        None => {
            let vendor = external.as_ref().and_then(vendor_of);
            plugin_body(owner, slot, vendor, &t, cx)
        }
    };
    let drag = FxDrag {
        source: FxSource::Slot {
            owner: match owner {
                InsertOwner::Track(id) => FxOwner::Track(id),
                InsertOwner::Master => FxOwner::Master,
            },
            slot,
        },
        label: effect_label(name).to_owned(),
    };
    let bypass = *bypass;
    let ring = Hsla::from(if bypass { t.text_dim } else { t.accent });
    let head = div()
        .id(("chain-head", slot))
        .debug_selector(move || format!("chain-head-{slot}"))
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.0))
        .h(px(TOP_H))
        .child(
            div()
                .flex_none()
                .text_size(px(FONT_SMALL))
                .text_color(Hsla::from(t.text_muted))
                .child(slot_label(SlotColumn::Inserts, slot)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(FONT_CHIP))
                .text_color(Hsla::from(if bypass { t.text_dim } else { t.text }))
                .child(SharedString::from(effect_label(name).to_owned())),
        )
        .child(
            div()
                .id(("chain-ring", slot))
                .debug_selector(move || format!("chain-ring-{slot}"))
                .flex_none()
                .size(px(RING))
                .rounded_full()
                .border_2()
                .border_color(ring)
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.bypass_insert(owner, slot, cx);
                })),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                this.insert_right_click(owner, slot, e.position, cx);
            }),
        );
    let head = fxdrop::drag_source(head, drag, t);
    let (pad, gap) = if size.compact {
        (COMPACT_PAD, COMPACT_GAP)
    } else {
        (CARD_PAD, INNER_GAP)
    };
    let el = frame(size.width, size.height, &t)
        .id(("chain-card", slot))
        .debug_selector(move || format!("chain-card-{slot}"))
        .px(px(CARD_PAD))
        .py(px(pad))
        .gap(px(gap))
        .bg(Hsla::from(t.surface))
        .cursor_pointer()
        .child(head)
        .child(body)
        .on_click(cx.listener(move |this, _, _, cx| open_effect(this, owner, slot, cx)));
    mixer
        .fx_zone(el, target(owner, slot), true, cx)
        .into_any_element()
}

/// Der Rumpf eines Plugins oder unbekannten Effekts: Hersteller und "Öffnen".
fn plugin_body(
    owner: InsertOwner,
    slot: usize,
    vendor: Option<String>,
    t: &Theme,
    cx: &mut Context<FullMixerView>,
) -> AnyElement {
    let tc = *t;
    let vendor = vendor.filter(|v| !v.is_empty()).map(|vendor| {
        div()
            .debug_selector(move || format!("chain-vendor-{slot}"))
            .w_full()
            .truncate()
            .text_size(px(FONT_SMALL))
            .text_color(Hsla::from(tc.text_muted))
            .child(SharedString::from(vendor))
    });
    let open = div()
        .id(("chain-external-open", slot))
        .debug_selector(move || format!("chain-external-open-{slot}"))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(px(24.0))
        .rounded(px(CHIP_RADIUS))
        .border_1()
        .border_color(Hsla::from(tc.border))
        .cursor_pointer()
        .text_size(px(FONT_SMALL))
        .text_color(Hsla::from(tc.text))
        .hover(move |s| s.bg(Hsla::from(tc.control)))
        .child(SongKey::Open.t())
        .on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            open_effect(this, owner, slot, cx);
        }));
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .justify_between()
        .children(vendor)
        .child(div())
        .child(open)
        .into_any_element()
}

/// Anzeige und Regler eines eingebauten Effekts.
fn builtin_body(
    mixer: &mut FullMixerView,
    owner: InsertOwner,
    slot: usize,
    kind: FxKind,
    size: CardSize,
    cx: &mut Context<FullMixerView>,
) -> AnyElement {
    let values = match mixer.chain.values.values(slot, kind) {
        Some(v) if mixer.chain.values.owner == Some(owner) => v.to_vec(),
        _ => defaults(kind),
    };
    // Zwei Ränder, Rahmen, Kopf, Regler und zwei Abstände gehen ab.
    let free = size.height - 2.0 * CARD_PAD - 2.0 - TOP_H - KNOB_H - 2.0 * INNER_GAP;
    let shown = (!size.compact && free >= MIN_DISPLAY_H)
        .then(|| display(mixer, slot, kind, &values, size.width, free, cx))
        .flatten();
    let knobs = card_params(kind)
        .into_iter()
        .enumerate()
        .filter_map(|(n, index)| {
            let place = KnobPlace {
                owner,
                slot,
                kind,
                n,
                index,
                compact: size.compact,
            };
            knob(mixer, place, &values, cx)
        })
        .collect::<Vec<_>>();
    let knob_h = if size.compact { COMPACT_KNOB_H } else { KNOB_H };
    let row = div()
        .flex()
        .flex_none()
        .justify_around()
        .h(px(knob_h))
        .children(knobs);
    let body = div().flex().flex_col().flex_1().min_h_0().justify_end();
    if size.compact {
        return body.child(row).into_any_element();
    }
    body.gap(px(INNER_GAP))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .justify_center()
                .overflow_hidden()
                .children(shown),
        )
        .child(row)
        .into_any_element()
}

/// Die Kurve oder Anzeige des Effekts in der Höhe `h`, `None` ohne eine.
fn display(
    mixer: &mut FullMixerView,
    slot: usize,
    kind: FxKind,
    values: &[f32],
    width: f32,
    h: f32,
    cx: &mut Context<FullMixerView>,
) -> Option<AnyElement> {
    let t = mixer.theme();
    let inner = width - 2.0 * CARD_PAD - 2.0;
    if kind == FxKind::Eq {
        let plot = mixer.chain.curves.entry(slot).or_default();
        plot.update(values);
        return Some(eq_curve(plot, h, &t));
    }
    let value = |i: usize| values.get(i).copied().unwrap_or(0.0);
    let plan = mixer.chain.plan(kind);
    let curve = match plan.display {
        Display::Compressor => {
            let shape = CompShape {
                threshold_db: value(0),
                ratio: value(1),
                knee_db: value(2),
            };
            let side = h.min(inner);
            Some((comp_curve_view(shape, side, &t), side))
        }
        Display::Clip => {
            let w = (h * CLIP_MAX_IN / CLIP_TOP).min(inner);
            Some((clip_curve_view(value(0), value(1), w, h, &t), w))
        }
        Display::Saturation => return Some(saturation_curve(values, h, &t)),
        Display::Tone => {
            // Die Kurve zieht die Ränder ihres Fensters ab, ihre Beschriftungen passen so.
            let width = inner + 2.0 * fx_look::CARD_PAD + 2.0;
            return Some(tone_curve_view(kind, values, width, h, &t));
        }
        _ => None,
    };
    let meter = (h >= METER_H)
        .then(|| meter(mixer, slot, kind, cx))
        .flatten();
    match (curve, meter) {
        (Some((curve, used)), meter) => {
            // Neben der Kurve braucht die Anzeige Platz für ihre Beschriftung.
            let room = inner - used - 8.0;
            let meter = meter.filter(|_| room >= 100.0);
            if meter.is_none() {
                mixer.chain.shown_meters.retain(|s| *s != slot);
            }
            Some(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(8.0))
                    .child(curve)
                    .children(meter.map(|m| div().flex_1().child(m)))
                    .into_any_element(),
            )
        }
        (None, Some(meter)) => Some(meter),
        (None, None) => choice_label(&plan, kind, values).map(|label| {
            div()
                .flex()
                .justify_center()
                .text_size(px(FONT_LABEL))
                .text_color(Hsla::from(t.text))
                .child(label)
                .into_any_element()
        }),
    }
}

/// Die Anzeige der Absenkung des Platzes, `None` bei Effekten ohne.
fn meter(
    mixer: &mut FullMixerView,
    slot: usize,
    kind: FxKind,
    cx: &mut Context<FullMixerView>,
) -> Option<AnyElement> {
    let range = kind.reduction_range()?;
    let theme = mixer.theme();
    let fresh = |cx: &mut Context<FullMixerView>| (kind, cx.new(|_| GrMeter::new(range, theme)));
    let entry = mixer.chain.meters.entry(slot).or_insert_with(|| fresh(cx));
    if entry.0 != kind {
        *entry = fresh(cx);
    }
    let view = entry.1.clone();
    mixer.chain.shown_meters.push(slot);
    Some(view.into_any_element())
}

/// Der gewählte Eintrag der Hauptwahl, etwa "Röhre".
fn choice_label(plan: &Plan, kind: FxKind, values: &[f32]) -> Option<&'static str> {
    let index = plan.choice?;
    let param = kind.param(index)?;
    let Control::Choice { labels, .. } = param.control else {
        return None;
    };
    let value = values.get(index).copied();
    let value = value.unwrap_or_else(|| param.default_value());
    labels.get(param.control.choice_index(value)).copied()
}

/// Die EQ Kurve über die ganze Breite, gerechnet im Puffer der [`EqPlot`].
fn eq_curve(plot: &EqPlot, h: f32, t: &Theme) -> AnyElement {
    let points: [(f32, f32); PLOT_POINTS] = *plot.points();
    let (bg, grid, line) = plot_colors(t);
    canvas(
        |_, _, _| (),
        move |bounds: Bounds<Pixels>, (), window: &mut Window, _| {
            window.paint_quad(fill(bounds, bg));
            let (x0, y0) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
            let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
            let zero = Bounds::new(
                point(px(x0), px(y0 + y_frac(0.0) * h)),
                size(px(w), px(1.0)),
            );
            window.paint_quad(fill(zero, grid));
            let points = points
                .iter()
                .map(|&(hz, db)| (x0 + x_frac(hz) * w, y0 + y_frac(db) * h));
            paint_line(window, points, line);
        },
    )
    .flex_none()
    .w_full()
    .h(px(h))
    .rounded(px(CHIP_RADIUS))
    .into_any_element()
}

/// Wo ein Regler sitzt.
#[derive(Clone, Copy)]
struct KnobPlace {
    owner: InsertOwner,
    slot: usize,
    kind: FxKind,
    /// Der wievielte Regler der Karte.
    n: usize,
    /// Engine Index.
    index: usize,
    compact: bool,
}

/// Ein Regler einer Karte. Ein Rechtsklick weist MIDI zu.
fn knob(
    mixer: &mut FullMixerView,
    place: KnobPlace,
    values: &[f32],
    cx: &mut Context<FullMixerView>,
) -> Option<AnyElement> {
    let KnobPlace {
        owner,
        slot,
        kind,
        n,
        index,
        compact,
    } = place;
    let param = kind.param(index)?;
    let Control::Knob(spec) = param.control else {
        return None;
    };
    let key = (owner, slot);
    let theme = mixer.theme();
    if mixer
        .chain
        .knobs
        .get(&(slot, index))
        .is_none_or(|k| k.kind != kind)
    {
        let label = match kind {
            FxKind::Eq => EQ_LABELS.get(n).map_or(param.name, |key| key.t()),
            _ => mixer.chain.plan(kind).lone_label(index, param.name),
        };
        let start = values.get(index).copied().unwrap_or(spec.default);
        let knob = cx.new(|cx| {
            let mut k = Knob::new(shown_spec(param.name, spec), label, theme);
            k.set_value(start, cx);
            if compact {
                k.dress(COMPACT_KNOB, COMPACT_KNOB_H, label, cx);
            }
            k
        });
        let subscription = cx.subscribe(&knob, move |this, _, event: &KnobEvent, cx| {
            let KnobEvent::Changed(value) = *event;
            this.chain.values.set(slot, index, value);
            cx.emit(FullMixerEvent::FxParam {
                key,
                kind,
                index,
                value,
            });
            cx.notify();
        });
        mixer.chain.knobs.insert(
            (slot, index),
            CardKnob {
                kind,
                knob,
                _subscription: subscription,
            },
        );
    }
    let view = mixer.chain.knobs.get(&(slot, index))?.knob.clone();
    let target = ControlTarget::Effect { key, kind, index };
    let control = midi_click(div().child(view), target, cx, midi_menu);
    Some(
        div()
            .id(("chain-knob", slot * 64 + index))
            .debug_selector(move || format!("chain-knob-{slot}-{index}"))
            .flex()
            .flex_none()
            .justify_center()
            .w(px(KNOB_CELL_W))
            // Regler ziehen und drehen öffnet weder das Fenster noch scrollt es die Reihe.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .child(control)
            .into_any_element(),
    )
}
