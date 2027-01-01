//! Das Menü eines Insert Platzes (ADR 0091): Rechtsklick in Spurliste, Master Zeile, beiden
//! Mixern, Plugin Reihe und Spur Einstellungen. Die Ansichten melden nur Platz und Stelle, das Menü
//! und die Zwischenablage gehören der Shell, damit es überall dasselbe ist.

use crate::i18n::{CommonKey, WindowsKey, WindowsMsg};
use std::time::Instant;

use gpui::{
    Anchor, AnyElement, Context, Hsla, InteractiveElement, IntoElement, MouseDownEvent,
    ParentElement, Pixels, Point, StatefulInteractiveElement, Styled, anchored, deferred, div, px,
};
use rustdaw_model::{PluginRef, Slot, TrackKind};

use super::Shell;
use crate::design::{
    FIELD_RADIUS, FONT_CHIP, INSERT_MENU_ITEM_H, INSERT_MENU_PAD_X, INSERT_MENU_W,
};
use crate::fx_params::FxKind;
use crate::fxdrop::only_midi;
use crate::history::InsertState;
use crate::mixer::move_effect::{accepts, paste_edit};
use crate::popup::effect_logic::{self, InsertOwner, Key};
use crate::song::effect_menu::EffectMenu;
use crate::song::plugin_choice;
use crate::widgets::floating::hide_hints;

/// Das offene Menü an einem Platz.
struct OpenInsertMenu {
    key: Key,
    at: Point<Pixels>,
    /// Der Inhalt beim Öffnen. Ändert er sich, etwa durch Undo, geht das Menü zu.
    seen: Slot,
    /// "Ersetzen…" zeigt statt der Einträge die Effektauswahl.
    picking: bool,
}

/// Der kopierte Effekt. Ein Plugin hat eine eigene Instanz, die nie spielt und nur den Zustand
/// beim Kopieren hält.
struct Clipboard {
    slot: Slot,
    /// Reglerwerte eines eingebauten Effekts.
    values: Option<InsertState>,
}

/// Menü und Zwischenablage der Insert Plätze. Die Zwischenablage gilt für die Sitzung.
#[derive(Default)]
pub(super) struct InsertMenuHost {
    open: Option<OpenInsertMenu>,
    clip: Option<Clipboard>,
}

impl InsertMenuHost {
    /// Der Platz des offenen Menüs.
    #[cfg(test)]
    pub(super) fn target(&self) -> Option<Key> {
        self.open.as_ref().map(|m| m.key)
    }

    /// Ein anderes Projekt: das Menü geht zu, die Kopie verliert ihre Kabel auf alte Spuren.
    pub(super) fn leave_project(&mut self) {
        self.open = None;
        if let Some(clip) = &mut self.clip
            && let Slot::Plugin {
                sidechain,
                external,
                ..
            } = &mut clip.slot
        {
            *sidechain = None;
            if let Some(PluginRef { cables, .. }) = external {
                **cables = Default::default();
            }
        }
    }
}

impl Shell {
    fn slot_at(&self, (owner, slot): Key, cx: &Context<Self>) -> Option<Slot> {
        let project = self.song_page.read(cx).project();
        let slots = match owner {
            InsertOwner::Track(id) => &project.track(id)?.inserts,
            InsertOwner::Master => &project.master_inserts,
        };
        slots.get(slot).cloned()
    }

    /// Rechtsklick auf den Platz `key` an der Stelle `at`. Ein freier Platz öffnet das Menü nur,
    /// wenn etwas kopiert ist. Alle anderen Menüs gehen zu.
    pub(crate) fn open_insert_context(
        &mut self,
        key: Key,
        at: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.chrome.close_menu();
        self.chrome.close_popup();
        self.song_page.update(cx, |page, cx| {
            page.close_dropdowns(cx);
            page.close_insert_menu(cx);
        });
        self.mixer.update(cx, |mixer, cx| mixer.close_menus(cx));
        for view in self.mixer_views() {
            view.update(cx, |mixer, cx| mixer.close_menu(cx));
        }
        self.track_settings.close_insert_menu();
        let free_without_copy = |slot: &Slot| *slot == Slot::Empty && self.inserts.clip.is_none();
        self.inserts.open = self
            .slot_at(key, cx)
            .filter(|slot| !free_without_copy(slot))
            .map(|seen| OpenInsertMenu {
                key,
                at,
                seen,
                picking: false,
            });
        cx.notify();
    }

    /// Escape: schließt das Menü. Die Effektauswahl hat den Fokus und behandelt Escape selbst.
    pub(super) fn escape_insert_menu(&mut self, cx: &mut Context<Self>) -> bool {
        let open = self.inserts.open.as_ref().is_some_and(|m| !m.picking);
        if open {
            self.close_insert_context(cx);
        }
        open
    }

    fn close_insert_context(&mut self, cx: &mut Context<Self>) {
        self.inserts.open = None;
        cx.notify();
    }

    /// Entfernt den Effekt im Platz `key` wie [`Shell::effect_remove`] und meldet ihn in der
    /// Statuszeile.
    fn remove_insert(&mut self, key: Key, cx: &mut Context<Self>) {
        let info = effect_logic::info(self.song_page.read(cx).project(), key);
        let Some(name) = info.map(|i| i.effect) else {
            return;
        };
        self.effect_remove(key, cx);
        self.status = Some((
            WindowsMsg::Removed { name: &name }.text().into(),
            Instant::now(),
        ));
        cx.notify();
    }

    /// Merkt den Effekt im Platz `key` samt Werten, Bypass und Plugin Zustand.
    fn copy_insert(&mut self, key: Key, cx: &mut Context<Self>) {
        let info = effect_logic::info(self.song_page.read(cx).project(), key);
        let (Some(name), Some(slot)) = (info.map(|i| i.effect), self.slot_at(key, cx)) else {
            return;
        };
        let values = self.values_of(key, cx);
        let slot = plugin_choice::copy_slot(&slot);
        // Sofort: der Stand beim Kopieren gilt, nicht der beim nächsten Melden des Songs.
        for (from, to) in plugin_choice::take_copies() {
            self.plugin_instances.copy_state(from, &to);
        }
        if let Some(plugin) = slot.external() {
            self.plugin_instances.hold(plugin.instance);
        }
        self.inserts.clip = Some(Clipboard { slot, values });
        self.say(WindowsMsg::Copied { name: &name }.text(), cx);
    }

    fn paste_insert(&mut self, key: Key, cx: &mut Context<Self>) {
        let Some(clip) = &self.inserts.clip else {
            return;
        };
        if !accepts(self.song_page.read(cx).project(), key.0, &clip.slot) {
            let why = only_midi(&clip.slot);
            self.say(why, cx);
            return;
        }
        let values = clip.values.clone();
        let slot = plugin_choice::copy_slot(&clip.slot);
        self.put_slot(key, slot, values, cx);
    }

    /// "Ersetzen…": der gewählte Effekt `index` kommt mit seinen Standardwerten in den Platz.
    fn replace_insert(&mut self, key: Key, index: usize, cx: &mut Context<Self>) {
        let Some(slot) = plugin_choice::choice(index).map(|c| c.slot()) else {
            return;
        };
        if !accepts(self.song_page.read(cx).project(), key.0, &slot) {
            return;
        }
        let kind = match &slot {
            Slot::Plugin {
                name,
                external: None,
                ..
            } => FxKind::from_name(name),
            _ => None,
        };
        // Ein nie belegter Platz hat die Standardwerte.
        let values = kind.map(|kind| InsertState {
            key,
            kind,
            values: self
                .effects
                .values()
                .values((InsertOwner::Master, usize::MAX), kind),
        });
        self.put_slot(key, slot, values, cx);
        self.show_inserted(key, cx);
    }

    /// Setzt `slot` mit den Werten `values` in den Platz `key`, ein Undo Schritt.
    fn put_slot(
        &mut self,
        key: Key,
        slot: Slot,
        values: Option<InsertState>,
        cx: &mut Context<Self>,
    ) {
        let Some(mut edit) = paste_edit(self.song_page.read(cx).project(), key, slot) else {
            return;
        };
        let before = self.values_of(key, cx);
        edit.keep_values(before, values.map(|s| InsertState { key, ..s }));
        self.song_page.update(cx, |page, cx| {
            page.edit_project(cx, |p| crate::history::Edit::apply_project(&edit, p))
        });
        self.after_effect_move(&edit, cx);
        self.state.record(edit);
        cx.notify();
    }

    /// Das offene Menü, ganz im Fenster.
    pub(super) fn insert_menu(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        // Auch über dem Ansichtsmenü der Spurliste liegt kein Hinweis.
        let view_menu = self.song_page.read(cx).view_menu_open();
        hide_hints(self.inserts.open.is_some() || view_menu, cx);
        let menu = self.inserts.open.as_ref()?;
        let (key, at, picking) = (menu.key, menu.at, menu.picking);
        if self.slot_at(key, cx).as_ref() != Some(&menu.seen) {
            self.inserts.open = None;
            hide_hints(false, cx);
            return None;
        }
        let panel = if picking {
            self.insert_picker(key, at, cx)
        } else {
            self.insert_entries(key, cx)
        };
        Some(
            deferred(
                anchored()
                    .position(at)
                    .anchor(Anchor::TopLeft)
                    .snap_to_window_with_margin(px(8.0))
                    .child(panel),
            )
            .with_priority(5)
            .into_any_element(),
        )
    }

    fn insert_picker(&self, key: Key, at: Point<Pixels>, cx: &mut Context<Self>) -> AnyElement {
        let midi = key.0.track().is_some_and(|id| {
            let project = self.song_page.read(cx).project();
            project.track(id).is_some_and(|t| t.kind == TrackKind::Midi)
        });
        EffectMenu::new(
            format!("insert-context-picker-{key:?}"),
            midi,
            &self.theme,
            cx.listener(move |shell, index: &usize, _, cx| {
                shell.close_insert_context(cx);
                shell.replace_insert(key, *index, cx);
            }),
            cx.listener(|shell, _: &(), _, cx| shell.close_insert_context(cx)),
        )
        .with_chains(cx.listener(move |shell, _: &(), _, cx| {
            shell.close_insert_context(cx);
            shell.request_chains(key.0, at, cx);
        }))
        .into_any_element()
    }

    fn insert_entries(&self, key: Key, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let row = || {
            div()
                .flex()
                .flex_none()
                .items_center()
                .h(px(INSERT_MENU_ITEM_H))
                .px(px(INSERT_MENU_PAD_X))
        };
        let entry = |id: &'static str, label: &'static str| {
            row()
                .id(id)
                .debug_selector(move || id.into())
                .cursor_pointer()
                .hover(|s| s.bg(Hsla::from(t.control)))
                .child(label)
        };
        // Jeder Eintrag schließt das Menü und wirkt dann.
        macro_rules! act {
            ($entry:expr, $act:expr) => {
                $entry.on_click(cx.listener(move |shell, _, _, cx| {
                    shell.close_insert_context(cx);
                    let act: fn(&mut Shell, Key, &mut Context<Shell>) = $act;
                    act(shell, key, cx);
                }))
            };
        }
        let mut panel = div()
            .id("insert-context")
            .debug_selector(|| "insert-context".into())
            .flex()
            .flex_col()
            .w(px(INSERT_MENU_W))
            .py_1()
            .occlude()
            .rounded(px(FIELD_RADIUS))
            .border_1()
            .border_color(Hsla::from(t.border_strong))
            .bg(Hsla::from(t.panel))
            .text_size(px(FONT_CHIP))
            .text_color(Hsla::from(t.text))
            .on_mouse_down_out(cx.listener(|shell, _: &MouseDownEvent, _, cx| {
                shell.close_insert_context(cx);
            }));
        let paste = self.inserts.clip.is_some().then(|| {
            act!(
                entry("insert-context-paste", WindowsKey::Paste.t()),
                |s, key, cx| { s.paste_insert(key, cx) }
            )
        });
        let info = effect_logic::info(self.song_page.read(cx).project(), key);
        let Some(info) = info else {
            return panel.children(paste).into_any_element();
        };
        let bypass = match self.slot_at(key, cx) {
            Some(Slot::Plugin { bypass: true, .. }) => WindowsKey::Unbypass.t(),
            _ => WindowsKey::Bypass.t(),
        };
        panel = panel
            .child(
                row()
                    .text_color(Hsla::from(t.text_muted))
                    .child(div().truncate().child(info.effect)),
            )
            .child(act!(
                entry("insert-context-open", WindowsKey::Open.t()),
                |s, key, cx| {
                    s.effects.request(key);
                    cx.notify();
                }
            ))
            .child(act!(
                entry("insert-context-bypass", bypass),
                |s, key, cx| { s.effect_bypass(key, cx) }
            ))
            .child(act!(
                entry("insert-context-copy", WindowsKey::Copy.t()),
                |s, key, cx| { s.copy_insert(key, cx) }
            ))
            .children(paste)
            .child(
                entry("insert-context-replace", WindowsKey::Replace.t()).on_click(cx.listener(
                    |shell, _, _, cx| {
                        if let Some(menu) = &mut shell.inserts.open {
                            menu.picking = true;
                            cx.notify();
                        }
                    },
                )),
            )
            .child(div().my_1().h(px(1.0)).bg(Hsla::from(t.border)))
            .child(act!(
                entry("insert-context-remove", CommonKey::Remove.t()),
                |s, key, cx| { s.remove_insert(key, cx) }
            ));
        panel.into_any_element()
    }
}
