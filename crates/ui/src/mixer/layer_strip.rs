//! Kanalzüge von Unterspuren (ADR 0096), für beide Mixer: schmal, direkt neben der Hauptspur
//! und durch eine Leiste in deren Farbe mit ihr verbunden.

use crate::i18n::{SongKey, SongMsg};
use gpui::{
    Div, Hsla, InteractiveElement, ParentElement, SharedString, Stateful, Styled, div,
    prelude::FluentBuilder, px,
};
use rustdaw_model::{Project, TrackId};

use crate::assets::{Icon, icon};
use crate::design::{CHIP_RADIUS, FONT_SMALL, ICON_S};
use crate::mixer::view::NameTip;
use crate::song::layer_view::{fold_label, layer_count, split_number};
use crate::song::track_list::rgb_hsla;
use crate::theme::Theme;
use crate::widgets::floating::Floating;

/// Breite eines Unterspur Zugs im Vollbild Mixer.
pub const FULL_LAYER_W: f32 = 92.0;
/// Breite eines Unterspur Zugs im unteren Mixer.
pub const DOCK_LAYER_W: f32 = 76.0;
/// Höhe der Leiste, die eine Familie verbindet.
const FAMILY_BAR_H: f32 = 3.0;

/// Die Farbe der Hauptspur, wenn der Zug zu einer Familie gehört.
#[must_use]
pub fn family_color(project: &Project, track: TrackId) -> Option<Hsla> {
    let root = project.family_root(track);
    (layer_count(project, root) > 0)
        .then(|| project.track(root).map(|t| rgb_hsla(t.color)))
        .flatten()
}

/// Die Leiste am oberen Rand der Züge einer Familie.
pub fn family_bar(color: Hsla) -> Div {
    div()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .h(px(FAMILY_BAR_H))
        .bg(color)
}

/// Der Name einer Unterspur im schmalen Zug: gekürzt wird vor der Nummer. `selector` kennzeichnet
/// die Nummer für Tests.
pub fn layer_name(name: &str, selector: String) -> Div {
    let (stem, number) = split_number(name);
    div()
        .flex()
        .min_w_0()
        .child(div().min_w_0().truncate().child(stem.to_owned()))
        .when(!number.is_empty(), |d| {
            d.child(
                div()
                    .debug_selector(move || selector.clone())
                    .flex_none()
                    .whitespace_nowrap()
                    .child(number.to_owned()),
            )
        })
}

/// "über Vocal" in einer Zeile, rechts gekürzt, voll im Hinweis.
pub fn over_line(text: String, selector: String, t: &Theme) -> Stateful<Div> {
    let tc = *t;
    let tip = SharedString::from(text.clone());
    div()
        .id(SharedString::from(selector.clone()))
        .debug_selector(move || selector.clone())
        .min_w_0()
        .truncate()
        .text_size(px(FONT_SMALL))
        .text_color(Hsla::from(t.text_dim))
        .hint(move || NameTip(tip.clone(), tc))
        .child(text)
}

/// Der Pfeil am Zug der Hauptspur, eingeklappt mit der Zahl ihrer Unterspuren. Den Klick hängt
/// der Mixer an. `None` ohne Unterspuren.
pub fn fold_mark(
    project: &Project,
    track: TrackId,
    folded: bool,
    t: &Theme,
) -> Option<Stateful<Div>> {
    let count = layer_count(project, track);
    if count == 0 {
        return None;
    }
    let tc = *t;
    let tip = SharedString::from(if folded {
        SongMsg::ExpandSubTracks {
            count: &count.to_string(),
        }
        .text()
    } else {
        SongKey::CollapseSubTracks.t().to_owned()
    });
    let label = fold_label(count, folded);
    Some(
        div()
            // Der Zustand gehört zur Kennung: sonst bliebe nach dem Klick der alte Hinweis stehen.
            .id(format!("layer-strip-fold-{}-{folded}", track.0))
            .debug_selector(move || format!("layer-strip-fold-{}", track.0))
            .flex()
            .flex_none()
            .items_center()
            .h(px(16.0))
            .px(px(1.0))
            .rounded(px(CHIP_RADIUS))
            .border_1()
            .border_color(Hsla::from(t.border_strong))
            .cursor_pointer()
            .text_size(px(FONT_SMALL))
            .text_color(Hsla::from(t.text))
            .hover(|s| s.bg(Hsla::from(tc.control)))
            .hint(move || NameTip(tip.clone(), tc))
            .child(
                icon(if folded {
                    Icon::ChevronRight
                } else {
                    Icon::ChevronDown
                })
                .size(px(ICON_S))
                .text_color(Hsla::from(t.text_muted)),
            )
            .when(folded, |d| {
                d.child(
                    div()
                        .debug_selector(move || format!("layer-strip-count-{}", track.0))
                        .child(label),
                )
            }),
    )
}
