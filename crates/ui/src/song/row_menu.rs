//! Die Auswahlen der großen Spurzeile (ADR 0086): "Ansicht" und Ausgang.

use gpui::{
    Anchor, AnyElement, Context, Hsla, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, ParentElement, Pixels, Point, StatefulInteractiveElement, Styled, anchored,
    deferred, div, px,
};
use rustdaw_model::{Project, TrackId};

use crate::design::{
    FIELD_RADIUS, FONT_CHIP, INSERT_MENU_ITEM_H, INSERT_MENU_PAD_X, INSERT_MENU_W, MENU_MAX_H,
};
use crate::mixer::output::output_options;
use crate::pages::song::SongPage;
use crate::song::row_view::view_options;
use crate::theme::Theme;
use crate::timeline::plugin_params::PluginParams;

/// Welche Auswahl offen ist.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RowMenu {
    /// "Ansicht" einer Spur.
    View(TrackId),
    /// Ausgang einer Spur.
    Output(TrackId),
}

/// Ein Eintrag: Kennung, Text, gewählt, wählbar.
struct Entry {
    label: String,
    current: bool,
    enabled: bool,
}

/// Die Einträge der Auswahl in der Reihenfolge, die [`SongPage::pick_row_menu`] zählt.
fn entries(
    project: &Project,
    params: &PluginParams,
    menu: RowMenu,
    view: Option<rustdaw_model::AutoTarget>,
) -> Vec<Entry> {
    match menu {
        RowMenu::View(track) => project.track(track).map_or_else(Vec::new, |track| {
            view_options(project, params, track)
                .into_iter()
                .map(|option| Entry {
                    current: option.target == view,
                    enabled: true,
                    label: option.label,
                })
                .collect()
        }),
        RowMenu::Output(track) => output_options(project, track)
            .into_iter()
            .map(|option| Entry {
                current: option.current,
                enabled: option.blocked.is_none(),
                label: option.label,
            })
            .collect(),
    }
}

/// Die offene Auswahl an der Stelle `at`.
pub fn menu(
    project: &Project,
    params: &PluginParams,
    menu: RowMenu,
    at: Point<Pixels>,
    view: Option<rustdaw_model::AutoTarget>,
    theme: &Theme,
    cx: &mut Context<SongPage>,
) -> AnyElement {
    let t = *theme;
    let items = entries(project, params, menu, view)
        .into_iter()
        .enumerate()
        .map(|(i, entry)| {
            let row = div()
                .id(("row-menu-item", i))
                .debug_selector(move || format!("row-menu-item-{i}"))
                .flex()
                .items_center()
                .justify_between()
                .h(px(INSERT_MENU_ITEM_H))
                .px(px(INSERT_MENU_PAD_X))
                .text_size(px(FONT_CHIP))
                .text_color(Hsla::from(if entry.current {
                    t.accent
                } else if entry.enabled {
                    t.text
                } else {
                    t.text_dim
                }))
                .child(div().min_w_0().truncate().child(entry.label));
            if !entry.enabled {
                return row;
            }
            row.cursor_pointer()
                .hover(|s| s.bg(Hsla::from(t.control)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |page, _: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        page.pick_row_menu(i, cx);
                    }),
                )
        })
        .collect::<Vec<_>>();
    let panel = div()
        .id("row-menu")
        .flex()
        .flex_col()
        .w(px(INSERT_MENU_W))
        .max_h(px(MENU_MAX_H))
        .overflow_y_scroll()
        .py_1()
        .occlude()
        .rounded(px(FIELD_RADIUS))
        .border_1()
        .border_color(Hsla::from(t.border_strong))
        .bg(Hsla::from(t.panel))
        .on_mouse_down_out(cx.listener(|page, _: &MouseDownEvent, _, cx| {
            page.close_row_menu(cx);
        }))
        .children(items);
    deferred(
        anchored()
            .position(at)
            .anchor(Anchor::TopLeft)
            .snap_to_window_with_margin(px(8.0))
            .child(panel),
    )
    .with_priority(4)
    .into_any_element()
}
