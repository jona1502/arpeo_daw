//! Das Einstellungsfenster als gpui Ansicht (ADR 0101): Suche oben, Reiter links, Inhalt rechts.
//!
//! Modal: ein abgedunkelter Hintergrund fängt Klicks ab, ein Klick daneben und Escape schließen.
//! Die Ansicht zeichnet nur: Werte und Änderungen stehen in [`crate::settings`], die Ansicht
//! schreibt jede Änderung gleich in den Speicher und meldet sie als [`SettingsEvent`], damit die
//! Shell sie sofort anwendet. Audio und MIDI zeigt die [`AudioSettings`] Ansicht, die Kürzel die
//! [`ShortcutsPage`].

mod controls;
mod pages;

use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight, Hsla,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, ParentElement, PathPromptOptions,
    Render, ScrollHandle, StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::audio_settings::{AudioPage, AudioSettings};
use crate::commands::default_registry;
use crate::design::{FIELD_RADIUS, FONT_CHIP, FONT_LABEL, FONT_POPUP_TITLE, POPUP_RADIUS};
use crate::i18n::{CommonKey, SettingsKey};
use crate::midi_learn::ControlTarget;
use crate::plugin_settings::{PluginPort, PluginSettings};
use crate::prefs::Preferences;
use crate::settings::{Change, Settings};
use crate::settings_tabs::{Entry, Tab, find};
use crate::shortcuts_view::ShortcutsPage;
use crate::theme::Theme;
use crate::update::Mode;
use crate::widgets::caret::typed;
use controls::chip;

/// Breite des Fensters in Pixeln.
const WINDOW_W: f32 = 860.0;
/// Höhe des Fensters, bei weniger Platz weniger.
const WINDOW_H: f32 = 640.0;
/// Abstand zum oberen und unteren Rand des Hauptfensters, wenn der Platz knapp ist.
const WINDOW_MARGIN: f32 = 12.0;
/// Breite der Liste der Reiter.
const SIDEBAR_W: f32 = 170.0;
/// Höhe eines Reiters in der Liste.
const TAB_H: f32 = 30.0;
/// Breite des Suchfelds.
const SEARCH_W: f32 = 300.0;
/// Abstand, in dem das Fenster nach dem Ergebnis eines Plugin Scans fragt.
const SCAN_POLL: Duration = Duration::from_millis(250);

/// Was das Fenster seinem Besitzer meldet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingsEvent {
    /// Das Fenster soll schließen (Escape, Klick daneben oder "Schließen").
    Dismiss,
    /// Ein Wert wurde geändert und ist schon gespeichert. Die Shell wendet ihn an.
    Changed(Change),
    /// Ein anderer Reiter ist zu sehen.
    ShowTab(Tab),
    /// Der Knopf "Nach Updates suchen" wurde gedrückt.
    CheckUpdates,
    /// Die MIDI Zuweisung dieses Reglers lösen.
    ReleaseMidi(ControlTarget),
}

/// Eine MIDI Zuweisung, wie das Fenster sie zeigt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MidiRow {
    /// Der Regler.
    pub target: ControlTarget,
    /// Sein Name, etwa "Bass · Pan".
    pub name: String,
    /// Der Controller, etwa "CC 21, Kanal 1".
    pub control: String,
}

/// Was der Bereich "Updates" zeigt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateInfo {
    /// Aktiv oder über den Paketmanager.
    pub mode: Mode,
    /// Die laufende Version.
    pub version: String,
}

/// Das Fenster: die Werte, der Speicher, der gezeigte Reiter und das Theme.
pub struct SettingsWindow {
    settings: Settings,
    prefs: Rc<dyn Preferences>,
    plugins: PluginSettings,
    /// Ohne Updater `None`.
    updates: Option<UpdateInfo>,
    /// Ob schon ein Timer auf das Ergebnis des Scans wartet.
    polling: bool,
    theme: Theme,
    focus: FocusHandle,
    search: FocusHandle,
    tab: Tab,
    /// Was im Suchfeld steht.
    query: String,
    /// Der gewählte Treffer der Suche.
    selected: usize,
    /// Die Zeile, zu der die Suche gesprungen ist.
    highlight: Option<&'static str>,
    /// Beim nächsten Zeichnen bis zur Zeile rollen.
    reveal: bool,
    scroll: ScrollHandle,
    audio: Option<Entity<AudioSettings>>,
    shortcuts: Entity<ShortcutsPage>,
    midi: Vec<MidiRow>,
}

impl SettingsWindow {
    /// Neues Fenster mit den Werten aus `prefs` und der Plugin Suche `plugins`, auf dem Reiter
    /// "General".
    pub fn new(
        prefs: Rc<dyn Preferences>,
        plugins: Rc<dyn PluginPort>,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            settings: Settings::load(&*prefs),
            prefs,
            plugins: PluginSettings::new(plugins),
            updates: None,
            polling: false,
            theme,
            focus: cx.focus_handle(),
            search: cx.focus_handle().tab_stop(true),
            tab: Tab::default(),
            query: String::new(),
            selected: 0,
            highlight: None,
            reveal: false,
            scroll: ScrollHandle::new(),
            audio: None,
            shortcuts: cx.new(|cx| ShortcutsPage::new(&default_registry(), theme, cx)),
            midi: Vec::new(),
        }
    }

    /// Zeigt den Bereich "Updates".
    pub fn with_updates(mut self, updates: Option<UpdateInfo>) -> Self {
        self.updates = updates;
        self
    }

    /// Öffnet auf dem Reiter.
    pub fn with_tab(mut self, tab: Tab) -> Self {
        self.tab = tab;
        self
    }

    /// Was der Bereich "Updates" zeigt.
    pub fn update_info(&self) -> Option<&UpdateInfo> {
        self.updates.as_ref()
    }

    /// Der gezeigte Reiter.
    pub fn tab(&self) -> Tab {
        self.tab
    }

    /// Was im Suchfeld steht.
    pub fn query(&self) -> &str {
        &self.query
    }

    /// Die Zeile, zu der die Suche gesprungen ist.
    pub fn highlighted(&self) -> Option<&'static str> {
        self.highlight
    }

    /// Der Filter der Kürzelübersicht.
    #[cfg(test)]
    pub(crate) fn shortcut_query(&self, cx: &App) -> String {
        self.shortcuts.read(cx).query().to_owned()
    }

    /// Gibt dem Suchfeld den Fokus, auf "Shortcuts" dem Filter der Übersicht.
    pub fn focus_start(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.tab == Tab::Shortcuts {
            let filter = self.shortcuts.read(cx).focus_handle(cx);
            window.focus(&filter, cx);
        } else {
            window.focus(&self.search, cx);
        }
    }

    /// Wechselt den Reiter. Die Suche und die Hervorhebung enden.
    pub fn show_tab(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        self.query.clear();
        self.selected = 0;
        self.set_highlight(None, cx);
        if self.tab != tab {
            self.tab = tab;
            self.scroll = ScrollHandle::new();
            self.sync_audio_page(cx);
            if tab == Tab::Shortcuts {
                self.focus_start(window, cx);
            }
            cx.emit(SettingsEvent::ShowTab(tab));
        }
        cx.notify();
    }

    /// Die Ansicht für Audio und MIDI.
    pub fn set_audio(&mut self, audio: Entity<AudioSettings>, cx: &mut Context<Self>) {
        self.audio = Some(audio);
        self.sync_audio_page(cx);
        let highlight = self.highlight;
        self.set_highlight(highlight, cx);
        cx.notify();
    }

    /// Die gezeigten MIDI Zuweisungen.
    pub fn set_midi_rows(&mut self, rows: Vec<MidiRow>, cx: &mut Context<Self>) {
        self.midi = rows;
        cx.notify();
    }

    fn sync_audio_page(&mut self, cx: &mut Context<Self>) {
        let page = match self.tab {
            Tab::Midi => AudioPage::Midi,
            _ => AudioPage::Audio,
        };
        if let Some(audio) = &self.audio {
            audio.update(cx, |audio, cx| audio.set_page(page, cx));
        }
    }

    fn set_highlight(&mut self, id: Option<&'static str>, cx: &mut Context<Self>) {
        self.highlight = id;
        if let Some(audio) = &self.audio {
            audio.update(cx, |audio, cx| audio.set_highlight(id, cx));
        }
    }

    /// Springt aus der Suche zur Einstellung.
    fn jump(&mut self, entry: &Entry, window: &mut Window, cx: &mut Context<Self>) {
        self.show_tab(entry.tab, window, cx);
        self.set_highlight(Some(entry.id), cx);
        self.reveal = true;
        if self.tab != Tab::Shortcuts {
            window.focus(&self.focus, cx);
        }
        cx.notify();
    }

    /// Scannt neu und wartet auf das Ergebnis, ohne zu blockieren.
    fn rescan(&mut self, cx: &mut Context<Self>) {
        self.plugins.rescan(&self.settings.plugin_dirs);
        self.watch_scan(cx);
        cx.notify();
    }

    /// Gibt eine gesperrte Datei frei und wartet auf den folgenden Scan.
    fn unblock(&mut self, path: &Path, cx: &mut Context<Self>) {
        let dirs = self.settings.plugin_dirs.clone();
        if self.plugins.unblock(path, &dirs) {
            self.watch_scan(cx);
            cx.notify();
        }
    }

    /// Fragt im Takt nach dem Ergebnis, bis kein Scan mehr läuft. Höchstens ein Timer.
    fn watch_scan(&mut self, cx: &mut Context<Self>) {
        if self.polling || !self.plugins.scanning() {
            return;
        }
        self.polling = true;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(SCAN_POLL).await;
                let alive = this
                    .update(cx, |this, cx| {
                        if this.plugins.poll() {
                            cx.notify();
                        }
                        let scanning = this.plugins.scanning();
                        if !scanning {
                            this.polling = false;
                        }
                        scanning
                    })
                    .unwrap_or(false);
                if !alive {
                    break;
                }
            }
        })
        .detach();
    }

    /// Öffnet die Ordnerauswahl und nimmt den gewählten Ordner als eigenen Plugin Ordner auf.
    fn pick_plugin_dir(&mut self, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(SettingsKey::PickFolder.t().into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(dirs))) = chosen.await {
                for dir in dirs {
                    this.update(cx, |this, cx| this.change(Change::AddPluginDir(dir), cx))
                        .ok();
                }
            }
        })
        .detach();
    }

    /// Setzt das Theme, damit das Fenster zum Modus der Shell passt.
    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        self.theme = theme;
        self.shortcuts.update(cx, |shortcuts, cx| {
            shortcuts.set_theme(theme);
            cx.notify();
        });
        cx.notify();
    }

    /// Nach dem Wechsel der Sprache: gecachte Texte neu bauen und alle Fenster neu zeichnen.
    fn relabel(&mut self, cx: &mut Context<Self>) {
        if let Some(audio) = &self.audio {
            audio.update(cx, |audio, cx| audio.relabel(cx));
        }
        cx.refresh_windows();
    }

    /// Wendet die Änderung an, schreibt sie und meldet sie.
    fn change(&mut self, change: Change, cx: &mut Context<Self>) {
        if self.settings.apply(&change, &*self.prefs) {
            if matches!(change, Change::Theme(_) | Change::Accent(_)) {
                let theme = Theme::new(self.settings.theme, self.settings.accent);
                self.set_theme(theme, cx);
            }
            if matches!(change, Change::Language(_)) {
                self.relabel(cx);
            }
            let folders_changed =
                matches!(change, Change::AddPluginDir(_) | Change::RemovePluginDir(_));
            cx.emit(SettingsEvent::Changed(change));
            if folders_changed {
                self.rescan(cx);
            }
            cx.notify();
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let stroke = &event.keystroke;
        if closes_window(&stroke.key, stroke.modifiers.control) {
            // Escape leert erst die Suche.
            if stroke.key == "escape" && !self.query.is_empty() {
                self.query.clear();
                self.selected = 0;
                cx.notify();
            } else {
                cx.emit(SettingsEvent::Dismiss);
            }
        } else if stroke.key == "f1" {
            if self.tab == Tab::Shortcuts {
                cx.emit(SettingsEvent::Dismiss);
            } else {
                self.show_tab(Tab::Shortcuts, window, cx);
            }
        } else if stroke.key == "tab" {
            if stroke.modifiers.shift {
                window.focus_prev(cx);
            } else {
                window.focus_next(cx);
            }
        }
    }

    fn on_search_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let stroke = &event.keystroke;
        let m = &stroke.modifiers;
        let hits = find(&self.query);
        match stroke.key.as_str() {
            "escape" | "f1" | "tab" => return,
            "backspace" => {
                self.query.pop();
                self.selected = 0;
            }
            "up" => self.selected = self.selected.saturating_sub(1),
            "down" => self.selected = (self.selected + 1).min(hits.len().saturating_sub(1)),
            "enter" => {
                if let Some(entry) = hits.get(self.selected) {
                    self.jump(entry, window, cx);
                }
            }
            _ => {
                if m.control || m.alt || m.platform {
                    return;
                }
                if let Some(text) = &stroke.key_char {
                    self.query.extend(text.chars().filter(|c| !c.is_control()));
                    self.selected = 0;
                }
            }
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn header(&self, t: &Theme, cx: &mut Context<Self>) -> gpui::Div {
        let focus = Hsla::from(t.accent);
        let query = if self.query.is_empty() {
            div()
                .text_color(Hsla::from(t.text_muted))
                .child(SettingsKey::SearchHint.t())
        } else {
            div().child(typed(self.query.clone()))
        };
        let search = div()
            .id("settings-search")
            .debug_selector(|| "settings-search".into())
            .track_focus(&self.search)
            .on_key_down(
                cx.listener(|this, event, window, cx| this.on_search_key(event, window, cx)),
            )
            .flex()
            .items_center()
            .w(px(SEARCH_W))
            .h(px(controls::BUTTON_H))
            .px(px(10.0))
            .rounded(px(FIELD_RADIUS))
            .border_1()
            .border_color(Hsla::from(t.border_strong))
            .focus(move |style| style.border_color(focus))
            .text_size(px(FONT_CHIP))
            .cursor_text()
            .child(query);
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(16.0))
            .px(px(20.0))
            .py(px(12.0))
            .border_b_1()
            .border_color(Hsla::from(t.border))
            .child(
                div()
                    .debug_selector(|| "settings-title".into())
                    .flex_none()
                    .text_size(px(FONT_POPUP_TITLE))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(SettingsKey::Title.t()),
            )
            .child(div().flex_1())
            .child(search)
            .child(
                chip("settings-close", CommonKey::Close.t(), false, t)
                    // Zuletzt in der Reihenfolge der Tabstopps.
                    .tab_index(1)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(SettingsEvent::Dismiss))),
            )
    }

    fn sidebar(&self, t: &Theme, cx: &mut Context<Self>) -> gpui::Div {
        let mut list = div()
            .debug_selector(|| "settings-sidebar".into())
            .flex()
            .flex_col()
            .flex_none()
            .w(px(SIDEBAR_W))
            .gap(px(2.0))
            .p(px(8.0))
            .border_r_1()
            .border_color(Hsla::from(t.border));
        for tab in Tab::ALL {
            let on = tab == self.tab;
            let hover = Hsla::from(t.control);
            let focus = Hsla::from(t.accent);
            list = list.child(
                div()
                    .id(("settings-tab", tab as usize))
                    .debug_selector(|| format!("settings-tab-{}", tab.id()))
                    .tab_index(0)
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(px(TAB_H))
                    .px(px(10.0))
                    .rounded(px(FIELD_RADIUS))
                    .border_1()
                    .border_color(Hsla::from(t.panel).opacity(0.0))
                    .focus(move |style| style.border_color(focus))
                    .text_size(px(FONT_LABEL))
                    .cursor_pointer()
                    .hover(move |style| style.bg(hover))
                    .when_selected(on, t)
                    .child(tab.label())
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.show_tab(tab, window, cx)),
                    ),
            );
        }
        list
    }

    fn results(&self, t: &Theme, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let hits = find(&self.query);
        let mut list = div()
            .id("settings-results")
            .flex()
            .flex_col()
            .size_full()
            .gap(px(2.0))
            .overflow_y_scroll();
        if hits.is_empty() {
            return list.child(
                div()
                    .debug_selector(|| "settings-no-result".into())
                    .text_size(px(FONT_CHIP))
                    .text_color(Hsla::from(t.text_muted))
                    .child(SettingsKey::NoResult.t()),
            );
        }
        for (ix, entry) in hits.into_iter().enumerate() {
            let on = ix == self.selected;
            let hover = Hsla::from(t.control);
            list = list.child(
                div()
                    .id(("settings-result", ix))
                    .debug_selector(|| format!("settings-result-{}", entry.id))
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .h(px(TAB_H))
                    .px(px(10.0))
                    .rounded(px(FIELD_RADIUS))
                    .text_size(px(FONT_CHIP))
                    .cursor_pointer()
                    .hover(move |style| style.bg(hover))
                    .when_selected(on, t)
                    .child(entry.label.t())
                    .child(
                        div()
                            .text_color(Hsla::from(t.text_muted))
                            .child(entry.tab.label()),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| this.jump(entry, window, cx))),
            );
        }
        list
    }

    /// Der Inhalt rechts: Treffer der Suche, die Kürzel oder die Zeilen des Reiters.
    fn content(&mut self, t: &Theme, cx: &mut Context<Self>) -> gpui::AnyElement {
        if !self.query.is_empty() {
            return self.results(t, cx).into_any_element();
        }
        if self.tab == Tab::Shortcuts {
            self.reveal = false;
            return div()
                .size_full()
                .child(self.shortcuts.clone())
                .into_any_element();
        }
        let items = self.items(t, cx);
        if std::mem::take(&mut self.reveal)
            && let Some(ix) = items
                .iter()
                .position(|item| item.id.is_some() && item.id == self.highlight)
        {
            self.scroll.scroll_to_item(ix);
        }
        div()
            .id("settings-rows")
            .flex()
            .flex_col()
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .children(items.into_iter().map(|item| item.element))
            .into_any_element()
    }
}

/// Die Hervorhebung des gewählten Reiters oder Treffers.
trait Selected: Styled + Sized {
    fn when_selected(self, on: bool, t: &Theme) -> Self {
        if on {
            self.bg(Hsla::from(t.control))
                .text_color(Hsla::from(t.accent))
        } else {
            self.text_color(Hsla::from(t.text))
        }
    }
}

impl<E: Styled> Selected for E {}

/// Ob die Taste das Fenster schließt. Das Fenster liegt außerhalb des Kontexts "Shell", das
/// Kürzel Strg+Komma erreicht die Shell hier nicht, also schließt es das Fenster selbst.
fn closes_window(key: &str, control: bool) -> bool {
    key == "escape" || (control && key == ",")
}

impl EventEmitter<SettingsEvent> for SettingsWindow {}

impl Focusable for SettingsWindow {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for SettingsWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let header = self.header(&t, cx);
        let sidebar = self.sidebar(&t, cx);
        let content = self.content(&t, cx);
        let panel = div()
            .id("settings-window")
            .debug_selector(|| "settings-window".into())
            .key_context("Settings")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event, window, cx| this.on_key(event, window, cx)))
            .occlude()
            .flex()
            .flex_col()
            .w(px(WINDOW_W))
            .h(px(WINDOW_H))
            .max_h_full()
            .rounded(px(POPUP_RADIUS))
            .border_1()
            .border_color(Hsla::from(t.border_strong))
            .bg(Hsla::from(t.panel))
            .shadow_lg()
            .text_color(Hsla::from(t.text))
            .child(header)
            .child(
                div().flex().flex_1().min_h_0().child(sidebar).child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .min_h_0()
                        .px(px(20.0))
                        .py(px(8.0))
                        .child(
                            div()
                                .debug_selector(|| "settings-content".into())
                                .size_full()
                                .child(content),
                        ),
                ),
            );

        // Der Hintergrund fängt Klicks ab, ein Klick darauf schließt das Fenster.
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .py(px(WINDOW_MARGIN))
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .occlude()
                    .bg(Hsla::from(t.background).opacity(0.55))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|_, _, _, cx| cx.emit(SettingsEvent::Dismiss)),
                    ),
            )
            .child(panel)
    }
}

#[cfg(test)]
#[path = "settings_view_tests.rs"]
mod layout_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_and_ctrl_comma_close_the_window() {
        assert!(closes_window("escape", false));
        assert!(closes_window(",", true));
    }

    #[test]
    fn other_keys_leave_the_window_open() {
        assert!(!closes_window(",", false));
        assert!(!closes_window("a", true));
        assert!(!closes_window("enter", false));
    }
}
