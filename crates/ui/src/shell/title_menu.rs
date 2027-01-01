//! Bedienung der Menüs in der Titelleiste: Auswahl, Untermenüs, Tastatur und die Prüfung, ob die
//! zuletzt benutzten Projekte noch da sind.

use crate::i18n::{CommonKey, WindowsKey};
use std::cell::Cell;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui::{AppContext, Context, PromptButton, PromptLevel, Window};

use super::{FileCommand, Shell};
use crate::chrome::menu::{Menu, MenuItem, Submenu};
use crate::chrome::recent_menu;
use crate::chrome::submenu::{MenuNav, Rect, SubAction, SubEntry, step};
use crate::commands::{EDIT_REDO, EDIT_UNDO, UPDATE_CHECK};

/// Zustand zu den Menüs der Titelleiste.
#[derive(Default)]
pub(crate) struct TitleMenu {
    /// Auswahl und offenes Untermenü.
    pub(crate) nav: MenuNav,
    /// Für welches Menü `nav` gilt.
    menu: Option<Menu>,
    /// Gemerkte Projekte, die es nicht mehr gibt.
    missing: HashSet<PathBuf>,
    /// Prüfungen, die noch laufen.
    checking: HashSet<PathBuf>,
    /// Fläche des Menüs, beim Zeichnen gemerkt.
    pub(crate) panel: Rc<Cell<Rect>>,
    /// Oberkante der Zeile des Untermenüs.
    pub(crate) opener_top: Rc<Cell<f32>>,
    /// Fläche des Untermenüs.
    pub(crate) sub: Rc<Cell<Rect>>,
}

impl Shell {
    /// Passt die Auswahl an das offene Menü an. Beim Öffnen von File werden die Projekte im
    /// Hintergrund geprüft.
    pub(crate) fn sync_title_menu(&mut self, cx: &mut Context<Self>) {
        let open = self.chrome.open_menu;
        if self.title_menu.menu == open {
            return;
        }
        self.title_menu.menu = open;
        self.title_menu.nav = MenuNav::default();
        self.title_menu.sub.set(Rect::default());
        if open == Some(Menu::File) {
            self.check_recent(cx);
        }
    }

    /// Je Datei ein eigener Auftrag, damit ein hängendes Netzlaufwerk die anderen nicht
    /// aufhält. Eine noch laufende Prüfung wird nicht wiederholt.
    fn check_recent(&mut self, cx: &mut Context<Self>) {
        for file in self.chrome.recent.clone() {
            if !self.title_menu.checking.insert(file.clone()) {
                continue;
            }
            let store = self.project_store();
            cx.spawn(async move |this, cx| {
                let probe = file.clone();
                let exists = cx
                    .background_spawn(async move { store.exists(&probe) })
                    .await;
                // Schlägt das fehl, ist die Shell weg.
                this.update(cx, |shell, cx| {
                    let menu = &mut shell.title_menu;
                    menu.checking.remove(&file);
                    if exists {
                        menu.missing.remove(&file);
                    } else {
                        menu.missing.insert(file);
                    }
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
    }

    /// Die Einträge eines Untermenüs.
    pub(crate) fn submenu_entries(&self, submenu: Submenu) -> Vec<SubEntry> {
        match submenu {
            Submenu::OpenRecent => {
                recent_menu::entries(&self.chrome.recent, &self.title_menu.missing)
            }
        }
    }

    /// Das Untermenü, dessen Zeile offen ist.
    pub(crate) fn open_submenu(&self) -> Option<Submenu> {
        let menu = self.chrome.open_menu?;
        match menu.items().get(self.title_menu.nav.open?)? {
            MenuItem::Submenu(submenu) => Some(*submenu),
            _ => None,
        }
    }

    /// Meldet die Maus über der Zeile `row` des Menüs.
    pub(crate) fn pointer_on_menu_row(
        &mut self,
        row: usize,
        submenu: bool,
        at: (f32, f32),
        cx: &mut Context<Self>,
    ) {
        let sub = self.title_menu.nav.open.map(|_| self.title_menu.sub.get());
        let before = (self.title_menu.nav.selected, self.title_menu.nav.open);
        if let Some((token, delay)) = self.title_menu.nav.pointer(row, submenu, at, sub) {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(delay).await;
                this.update(cx, |shell, cx| {
                    if shell.title_menu.nav.expire(token) {
                        cx.notify();
                    }
                })
                .ok();
            })
            .detach();
        }
        if before != (self.title_menu.nav.selected, self.title_menu.nav.open) {
            cx.notify();
        }
    }

    /// Die mit der Tastatur wählbaren Zeilen des Menüs.
    fn menu_rows(&self, menu: Menu) -> Vec<usize> {
        menu.items()
            .iter()
            .enumerate()
            .filter(|(_, item)| match item {
                MenuItem::Command(EDIT_UNDO) => self.state.history().undo_label().is_some(),
                MenuItem::Command(EDIT_REDO) => self.state.history().redo_label().is_some(),
                MenuItem::Command(UPDATE_CHECK) => self.updates_active(),
                MenuItem::Command(_) => true,
                MenuItem::Submenu(s) => !self.submenu_entries(*s).is_empty(),
                MenuItem::Disabled(_) | MenuItem::Separator => false,
            })
            .map(|(ix, _)| ix)
            .collect()
    }

    /// Tasten, solange ein Menü der Titelleiste offen ist. `true`, wenn die Taste ihm gehört.
    pub(super) fn title_menu_key(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.sync_title_menu(cx);
        let Some(menu) = self.chrome.open_menu else {
            return false;
        };
        // Die Tasten gelten im Untermenü erst, wenn dort eine Zeile gewählt ist. Ein nur mit
        // der Maus geöffnetes betritt erst "rechts".
        let entered = self.title_menu.nav.sub_selected.is_some();
        let entries = self
            .open_submenu()
            .filter(|_| entered)
            .map(|s| self.submenu_entries(s));
        match key {
            "up" | "down" => {
                let down = key == "down";
                if let Some(entries) = &entries {
                    let rows: Vec<usize> = entries
                        .iter()
                        .enumerate()
                        .filter(|(_, e)| matches!(e, SubEntry::Row(_)))
                        .map(|(ix, _)| ix)
                        .collect();
                    let nav = &mut self.title_menu.nav;
                    nav.sub_selected = step(nav.sub_selected, &rows, down);
                } else {
                    let rows = self.menu_rows(menu);
                    let nav = &mut self.title_menu.nav;
                    nav.close_sub();
                    nav.selected = step(nav.selected, &rows, down);
                }
            }
            "left" => {
                self.title_menu.nav.close_sub();
            }
            "right" => {
                if entries.is_none() {
                    self.open_selected_submenu(menu);
                }
            }
            "enter" => {
                if let Some(entries) = entries {
                    let at = self.title_menu.nav.sub_selected;
                    if let Some(SubEntry::Row(row)) = at.and_then(|ix| entries.get(ix)) {
                        self.run_sub_action(row.action.clone(), window, cx);
                    }
                } else if !self.open_selected_submenu(menu)
                    && let Some(MenuItem::Command(id)) = self
                        .title_menu
                        .nav
                        .selected
                        .filter(|ix| self.menu_rows(menu).contains(ix))
                        .and_then(|ix| menu.items().get(ix))
                {
                    self.chrome.close_menu();
                    self.run_command(*id, cx);
                }
            }
            _ => return false,
        }
        cx.notify();
        true
    }

    fn open_selected_submenu(&mut self, menu: Menu) -> bool {
        let Some(at) = self.title_menu.nav.selected else {
            return false;
        };
        let Some(MenuItem::Submenu(submenu)) = menu.items().get(at) else {
            return false;
        };
        let entries = self.submenu_entries(*submenu);
        if entries.is_empty() {
            return false;
        }
        let first = entries.iter().position(|e| matches!(e, SubEntry::Row(_)));
        self.title_menu.nav.open_by_key(at, first);
        true
    }

    /// Führt einen Eintrag eines Untermenüs aus und schließt das Menü.
    pub(crate) fn run_sub_action(
        &mut self,
        action: SubAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.chrome.close_menu();
        match action {
            SubAction::OpenRecent(file) => {
                self.file_command(FileCommand::Open(Some(file)), cx);
            }
            SubAction::MissingRecent(file) => {
                cx.spawn_in(window, async move |this, cx| {
                    offer_removal(&this, &file, cx).await;
                })
                .detach();
            }
            SubAction::ClearRecent => self.set_recent(Vec::new()),
        }
        cx.notify();
    }

    fn set_recent(&mut self, recent: Vec<PathBuf>) {
        self.prefs.set_recent_projects(&recent);
        self.chrome.recent = recent;
    }
}

/// Meldet die fehlende Datei und nimmt sie auf Wunsch aus der Liste. Dateien bleiben unberührt.
pub(super) async fn offer_removal(
    this: &gpui::WeakEntity<Shell>,
    file: &Path,
    cx: &mut gpui::AsyncWindowContext,
) {
    let answer = cx
        .prompt(
            PromptLevel::Warning,
            WindowsKey::FileNotFound.t(),
            Some(&file.display().to_string()),
            &[
                PromptButton::ok(WindowsKey::RemoveFromList.t()),
                PromptButton::cancel(CommonKey::Cancel.t()),
            ],
        )
        .await;
    if !matches!(answer, Ok(0)) {
        return;
    }
    this.update(cx, |shell, cx| {
        let rest = shell
            .chrome
            .recent
            .iter()
            .filter(|p| *p != file)
            .cloned()
            .collect();
        shell.set_recent(rest);
        cx.notify();
    })
    .ok();
}
