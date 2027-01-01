//! Aufklappmenü unter einem Menünamen der Titelleiste.

use std::cell::Cell;
use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{
    Bounds, Context, Div, Hsla, InteractiveElement, IntoElement, MouseDownEvent, MouseMoveEvent,
    ParentElement, Pixels, StatefulInteractiveElement, Styled, anchored, canvas, deferred, div,
    point, px,
};

use super::menu::{Menu, MenuItem};
use super::submenu::{MenuNav, Rect, SubEntry, SubRow, place};
use crate::assets::{Icon, icon};
use crate::commands::{
    CommandId, CommandRegistry, EDIT_REDO, EDIT_UNDO, TRANSPORT_TOGGLE_PUNCH, UPDATE_CHECK,
};
use crate::design::{FIELD_RADIUS, FONT_STATUS, TITLEBAR_H};
use crate::mixer::view::NameTip;
use crate::shell::Shell;
use crate::shortcuts::key_text;
use crate::theme::Theme;
use crate::widgets::floating::Floating;

/// Höhe einer Zeile im Menü.
const ROW_H: f32 = 30.0;
/// Mindestbreite des Menüs.
const MIN_W: f32 = 260.0;
/// Breite eines Untermenüs, Namen und Ordner werden darauf gekürzt.
const SUB_W: f32 = 340.0;
/// Höhe einer zweizeiligen Zeile im Untermenü.
const SUB_ROW_H: f32 = 40.0;

/// Was das Menü über Undo und Redo wissen muss: Beschriftung des nächsten Schritts, sonst
/// ist der Eintrag grau.
#[derive(Clone, Debug, Default)]
pub struct HistoryLabels {
    /// Beschreibung des nächsten Undo Schritts.
    pub undo: Option<String>,
    /// Beschreibung des nächsten Redo Schritts.
    pub redo: Option<String>,
}

/// Was das Menü über Auswahl und Untermenü braucht.
pub struct MenuView<'a> {
    /// Auswahl und offenes Untermenü.
    pub nav: &'a MenuNav,
    /// Einträge des offenen Untermenüs, sonst leer.
    pub submenu: Vec<SubEntry>,
    /// Ob es zuletzt benutzte Projekte gibt.
    pub has_recent: bool,
    /// Fläche des Menüs, hier gemerkt.
    pub panel: Rc<Cell<Rect>>,
    /// Oberkante der Zeile des Untermenüs, hier gemerkt.
    pub opener_top: Rc<Cell<f32>>,
    /// Fläche des Untermenüs, hier gemerkt.
    pub sub: Rc<Cell<Rect>>,
    /// Breite des Fensters.
    pub view_width: f32,
    /// Ob Punch an ist, für das Häkchen.
    pub punch: bool,
    /// Die laufende Version, nur mit aktivem Updater: dann gibt es den Menüeintrag.
    pub update_version: Option<&'a str>,
}

/// Zeichnet das Menü, absolut unter dem Namen. Ein Klick außerhalb unter der Titelleiste schließt
/// es, ein Klick auf einen Befehl führt ihn aus und schließt es.
pub fn view(
    menu: Menu,
    registry: &CommandRegistry,
    labels: &HistoryLabels,
    theme: &Theme,
    state: MenuView<'_>,
    cx: &mut Context<Shell>,
) -> gpui::Anchored {
    let t = *theme;
    let mut submenu = None;
    let rows: Vec<_> = menu
        .items()
        .iter()
        .enumerate()
        // Ohne aktiven Updater gibt es den Eintrag nicht.
        .filter(|(_, item)| {
            state.update_version.is_some() || **item != MenuItem::Command(UPDATE_CHECK)
        })
        .map(|(ix, item)| {
            let lit = state.nav.selected == Some(ix);
            match *item {
                MenuItem::Separator => separator(&t).into_any_element(),
                MenuItem::Disabled(label) => {
                    hovering(row(ix, label.to_owned(), false, false, &t), ix, false, cx)
                        .into_any_element()
                }
                MenuItem::Submenu(sub) => {
                    let enabled = state.has_recent;
                    let open = state.nav.open == Some(ix);
                    let arrow = icon(Icon::ChevronRight)
                        .size(px(12.0))
                        .text_color(Hsla::from(t.text_dim));
                    let item = row(ix, sub.label().to_owned(), enabled, lit, &t)
                        .debug_selector(|| "menu-open-recent".into())
                        .relative()
                        .child(arrow)
                        .child(measure(state.opener_top.clone(), |b| f32::from(b.top())));
                    if open {
                        submenu = Some(submenu_panel(&state, &t, cx));
                    }
                    let item = hovering(item, ix, enabled, cx);
                    if enabled {
                        item.on_click(cx.listener(move |shell, _, _window, cx| {
                            shell.title_menu.nav.click_submenu(ix);
                            cx.notify();
                        }))
                        .into_any_element()
                    } else {
                        item.into_any_element()
                    }
                }
                MenuItem::Command(id) => {
                    let info = registry.get(id);
                    let title = menu.entry_label(id, info.map_or(id.as_str(), |i| i.title()));
                    let keys = match (id, state.update_version) {
                        // Die laufende Version steht daneben.
                        (UPDATE_CHECK, Some(version)) => version.to_owned(),
                        _ => info
                            .and_then(|i| i.default_keys.first())
                            .map(|k| key_text(k))
                            .unwrap_or_default(),
                    };
                    let (label, enabled) = match id {
                        EDIT_UNDO => match &labels.undo {
                            Some(what) => (format!("{title}: {what}"), true),
                            None => (title.to_owned(), false),
                        },
                        EDIT_REDO => match &labels.redo {
                            Some(what) => (format!("{title}: {what}"), true),
                            None => (title.to_owned(), false),
                        },
                        _ => (checked_label(id, title, state.punch), true),
                    };
                    let item = row(ix, label, enabled, lit, &t)
                        .child(div().text_color(Hsla::from(t.text_dim)).child(keys));
                    let item = hovering(item, ix, false, cx);
                    if enabled {
                        item.on_click(cx.listener(move |shell, _, _window, cx| {
                            shell.chrome.close_menu();
                            shell.run_command(id, cx);
                            cx.notify();
                        }))
                        .into_any_element()
                    } else {
                        item.into_any_element()
                    }
                }
            }
        })
        .collect();
    let sub_area = state.sub.clone();
    let has_sub = submenu.is_some();
    let panel = frame(&t)
        .id("menu-dropdown")
        .debug_selector(|| "menu-dropdown".into())
        .relative()
        .min_w(px(MIN_W))
        .on_mouse_down_out(
            cx.listener(move |shell, event: &MouseDownEvent, _window, cx| {
                let at = (f32::from(event.position.x), f32::from(event.position.y));
                // Klicks in der Titelleiste regeln die Namen selbst, sonst schlösse das Menü
                // vor dem Umschalten und ginge sofort wieder auf. Das Untermenü gehört dazu.
                if at.1 > TITLEBAR_H && !(has_sub && sub_area.get().contains(at)) {
                    shell.chrome.close_menu();
                    cx.notify();
                }
            }),
        )
        .children(rows)
        .child(measure(state.panel.clone(), rect))
        .children(submenu);
    // Ohne `position` hängt `anchored` an seinem Platz im Baum, den die Titelleiste an die
    // Unterkante des Menünamens legt. Es bleibt mit Rand im Fenster, auch am rechten Rand.
    anchored()
        .anchor(gpui::Anchor::TopLeft)
        .snap_to_window_with_margin(px(8.0))
        .child(panel)
}

/// Beschriftung eines Befehls. Der Punch Schalter bekommt ein Häkchen, solange er an ist.
fn checked_label(id: CommandId, title: &str, punch: bool) -> String {
    if punch && id == TRANSPORT_TOGGLE_PUNCH {
        format!("\u{2713} {title}")
    } else {
        title.to_owned()
    }
}

/// Das Untermenü neben der Zeile, die es geöffnet hat, ohne Platz rechts links daneben.
fn submenu_panel(state: &MenuView<'_>, t: &Theme, cx: &mut Context<Shell>) -> gpui::Deferred {
    let (x, _) = place(state.panel.get(), SUB_W, state.view_width - 8.0);
    let t = *t;
    let rows: Vec<_> = state
        .submenu
        .iter()
        .enumerate()
        .map(|(ix, entry)| match entry {
            SubEntry::Separator => separator(&t).into_any_element(),
            SubEntry::Row(entry) => {
                let lit = state.nav.sub_selected == Some(ix);
                sub_row(ix, entry, lit, &t, cx).into_any_element()
            }
        })
        .collect();
    let panel = frame(&t)
        .id("menu-submenu")
        .debug_selector(|| "menu-submenu".into())
        .relative()
        .w(px(SUB_W))
        .on_mouse_move(cx.listener(|shell, _: &MouseMoveEvent, _window, _cx| {
            let nav = &mut shell.title_menu.nav;
            nav.enter_submenu(nav.sub_selected);
        }))
        .children(rows)
        .child(measure(state.sub.clone(), rect));
    // 5 px: Rand und Innenabstand, die erste Zeile steht so auf Höhe des Eintrags.
    let top = state.opener_top.get() - 5.0;
    deferred(
        anchored()
            .position(point(px(x), px(top)))
            .snap_to_window_with_margin(px(8.0))
            .child(panel),
    )
    .with_priority(5)
}

/// Eine Zeile des Untermenüs: Name, darunter der Ordner.
fn sub_row(
    ix: usize,
    entry: &SubRow,
    lit: bool,
    t: &Theme,
    cx: &mut Context<Shell>,
) -> gpui::Stateful<Div> {
    let t = *t;
    let action = entry.action.clone();
    let fg = if entry.dimmed { t.text_dim } else { t.text };
    let mut row = div()
        .id(("submenu-row", ix))
        .debug_selector(move || format!("submenu-row-{ix}"))
        .flex()
        .flex_col()
        .justify_center()
        .min_w(px(0.0))
        .h(px(if entry.detail.is_empty() {
            ROW_H
        } else {
            SUB_ROW_H
        }))
        .px(px(12.0))
        .mx(px(4.0))
        .rounded(px(4.0))
        .cursor_pointer()
        .text_color(Hsla::from(fg))
        .when(lit, |d| d.bg(Hsla::from(t.control)))
        .child(div().truncate().child(entry.label.clone()));
    if !entry.detail.is_empty() {
        row = row.child(
            div()
                .truncate()
                .text_color(Hsla::from(t.text_dim))
                .child(entry.detail.clone()),
        );
    }
    if let Some(hint) = entry.hint.clone() {
        row = row.hint(move || NameTip(hint.clone().into(), t));
    }
    row.on_mouse_move(cx.listener(move |shell, _: &MouseMoveEvent, _window, cx| {
        cx.stop_propagation();
        let before = shell.title_menu.nav.sub_selected;
        shell.title_menu.nav.enter_submenu(Some(ix));
        if before != Some(ix) {
            cx.notify();
        }
    }))
    .on_click(cx.listener(move |shell, _, window, cx| {
        shell.run_sub_action(action.clone(), window, cx);
    }))
}

/// Rahmen von Menü und Untermenü.
fn frame(t: &Theme) -> Div {
    div()
        .py(px(4.0))
        .rounded(px(FIELD_RADIUS))
        .bg(Hsla::from(t.panel))
        .border_1()
        .border_color(Hsla::from(t.border_strong))
        .shadow_lg()
        .occlude()
        .text_size(px(FONT_STATUS))
}

fn separator(t: &Theme) -> Div {
    div()
        .h(px(1.0))
        .my(px(4.0))
        .mx(px(8.0))
        .bg(Hsla::from(t.border))
}

fn rect(b: Bounds<Pixels>) -> Rect {
    Rect {
        left: f32::from(b.left()),
        top: f32::from(b.top()),
        right: f32::from(b.right()),
        bottom: f32::from(b.bottom()),
    }
}

/// Merkt sich beim Zeichnen die Fläche des Elternelements.
fn measure<T: Copy + PartialEq + 'static>(
    cell: Rc<Cell<T>>,
    read: impl Fn(Bounds<Pixels>) -> T + 'static,
) -> impl IntoElement {
    canvas(
        move |bounds, window, _| {
            let value = read(bounds);
            if cell.replace(value) != value {
                // Wer die Fläche braucht, zeichnet damit noch einmal.
                window.request_animation_frame();
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// Meldet die Maus über einer Zeile, für Auswahl und Untermenü.
fn hovering(
    row: gpui::Stateful<Div>,
    ix: usize,
    submenu: bool,
    cx: &mut Context<Shell>,
) -> gpui::Stateful<Div> {
    row.on_mouse_move(
        cx.listener(move |shell, event: &MouseMoveEvent, _window, cx| {
            let at = (f32::from(event.position.x), f32::from(event.position.y));
            shell.pointer_on_menu_row(ix, submenu, at, cx);
        }),
    )
}

/// Eine Zeile mit Beschriftung links, rechts hängt der Aufrufer Kürzel oder Pfeil an. Ohne
/// `enabled` grau.
fn row(ix: usize, label: String, enabled: bool, lit: bool, t: &Theme) -> gpui::Stateful<Div> {
    let fg = if enabled { t.text } else { t.text_dim };
    let lit_bg = Hsla::from(t.control);
    div()
        .id(("menu-item", ix))
        .debug_selector(|| format!("menu-entry-{label}"))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(24.0))
        .h(px(ROW_H))
        .px(px(12.0))
        .mx(px(4.0))
        .rounded(px(4.0))
        .text_color(Hsla::from(fg))
        .when(enabled, |d| d.cursor_pointer())
        .when(enabled && lit, |d| d.bg(lit_bg))
        .child(label)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_punch_entry_carries_a_check_mark_only_while_on() {
        let label = |on| checked_label(TRANSPORT_TOGGLE_PUNCH, "Punch", on);
        assert_eq!(label(false), "Punch");
        assert_eq!(label(true), "\u{2713} Punch");
        assert_eq!(checked_label(EDIT_UNDO, "Undo", true), "Undo");
    }
}
