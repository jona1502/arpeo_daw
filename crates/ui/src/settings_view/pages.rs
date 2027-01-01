//! Die Zeilen der Reiter, die das Fenster selbst zeichnet.

use std::path::PathBuf;

use gpui::{
    Context, Hsla, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, px,
};

use super::controls::{Item, check, chip, heading, line, list, note, path_cell, row, swatch};
use super::{SettingsEvent, SettingsWindow};
use crate::audio_settings::AudioPage;
use crate::chrome::popup::{click_volume_label, count_in_label, grid_choices};
use crate::settings::{
    AUDIO_LOG_CHOICES, Change, audio_log_label, bpm_answer_choices, slot_choice_label, theme_label,
};
use crate::settings_tabs::{Tab, text as words};
use crate::song::publish::{ClickSettings, CountIn};
use crate::song::slot_choice::SlotColumn;
use crate::song::track_view::TrackViewMode;
use crate::theme::{Accent, Theme, ThemeMode};
use crate::update::Mode;

impl SettingsWindow {
    /// Die Zeilen des Reiters. Leer für "Shortcuts", der hat seine eigene Ansicht.
    pub(super) fn items(&self, t: &Theme, cx: &mut Context<Self>) -> Vec<Item> {
        match self.tab {
            Tab::General => self.general(t, cx),
            Tab::Appearance => self.appearance(t, cx),
            Tab::Audio => self.audio_items(t, cx),
            Tab::Midi => self.midi_items(t, cx),
            Tab::Editing => self.editing(t, cx),
            Tab::Recording => self.recording(t, cx),
            Tab::Plugins => self.plugin_items(t, cx),
            Tab::Shortcuts => Vec::new(),
        }
    }

    /// Ob die Suche zu dieser Zeile gesprungen ist.
    fn marked(&self, id: &str) -> bool {
        self.highlight == Some(id)
    }

    /// Eine Zeile mit einem Kästchen. `change` bekommt den neuen Wert.
    fn check_item(
        &self,
        (id, control): (&'static str, &'static str),
        label: &str,
        on: bool,
        change: fn(bool) -> Change,
        t: &Theme,
        cx: &mut Context<Self>,
    ) -> Item {
        let control = check(control, on, t)
            .on_click(cx.listener(move |this, _, _, cx| this.change(change(!on), cx)))
            .into_any_element();
        row(id, label, vec![control], self.marked(id), t)
    }

    /// Eine Zeile mit Knöpfen zur Wahl: je Wahl Beschriftung und Änderung.
    fn choice_item(
        &self,
        id: &'static str,
        control: &'static str,
        label: &str,
        choices: Vec<(String, bool, Change)>,
        t: &Theme,
        cx: &mut Context<Self>,
    ) -> Item {
        let chips = choices
            .into_iter()
            .enumerate()
            .map(|(ix, (text, on, change))| {
                chip((control, ix), &text, on, t)
                    .on_click(cx.listener(move |this, _, _, cx| this.change(change.clone(), cx)))
                    .into_any_element()
            })
            .collect();
        row(id, label, chips, self.marked(id), t)
    }

    fn general(&self, t: &Theme, cx: &mut Context<Self>) -> Vec<Item> {
        let mut items = vec![heading(words::UPDATES, t)];
        let version = self.updates.as_ref().map_or_else(
            || env!("CARGO_PKG_VERSION").to_owned(),
            |info| info.version.clone(),
        );
        let mode = self.updates.as_ref().map_or(Mode::Off, |info| info.mode);
        if mode == Mode::Active {
            items.push(self.check_item(
                ("general-update-check", "settings-update-check"),
                "Beim Start nach Updates suchen",
                self.settings.update_check,
                Change::UpdateCheck,
                t,
                cx,
            ));
        }
        let mut controls = vec![div().child(version).into_any_element()];
        match mode {
            Mode::Active => controls.push(
                chip("settings-update-now", "Nach Updates suchen", false, t)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(SettingsEvent::CheckUpdates)))
                    .into_any_element(),
            ),
            Mode::PackageManager => controls
                .push(note("Updates kommen über den Paketmanager (pacman).", t).into_any_element()),
            Mode::Off => controls.push(note(words::NO_UPDATER, t).into_any_element()),
        }
        items.push(row(
            "general-version",
            "Version",
            controls,
            self.marked("general-version"),
            t,
        ));

        items.push(heading(words::BROWSER, t));
        let favorites = if self.settings.favorites.is_empty() {
            note(
                "Keine Favoriten. Im Browser per Rechtsklick auf einen Ordner anlegen.",
                t,
            )
            .into_any_element()
        } else {
            let lines = self
                .settings
                .favorites
                .iter()
                .enumerate()
                .map(|(ix, path)| {
                    line()
                        .child(path_cell(path.display().to_string()))
                        .child(
                            chip(("settings-fav-remove", ix), "Entfernen", false, t).on_click(
                                cx.listener(move |this, _, window, cx| {
                                    window.focus(&this.focus, cx);
                                    this.change(Change::RemoveFavorite(ix), cx)
                                }),
                            ),
                        )
                        .into_any_element()
                })
                .collect();
            list(lines)
        };
        items.push(row(
            "general-favorites",
            "Favoriten im Browser",
            vec![favorites],
            self.marked("general-favorites"),
            t,
        ));
        items
    }

    fn appearance(&self, t: &Theme, cx: &mut Context<Self>) -> Vec<Item> {
        let s = &self.settings;
        let themes = [ThemeMode::Dark, ThemeMode::Light]
            .map(|mode| {
                (
                    theme_label(mode).to_owned(),
                    s.theme == mode,
                    Change::Theme(mode),
                )
            })
            .to_vec();
        let accents = [Accent::Orange, Accent::Green]
            .into_iter()
            .enumerate()
            .map(|(ix, accent)| {
                let color = Theme::new(s.theme, accent).accent;
                swatch(
                    ("settings-accent", ix),
                    accent,
                    color,
                    s.accent == accent,
                    t,
                )
                .on_click(
                    cx.listener(move |this, _, _, cx| this.change(Change::Accent(accent), cx)),
                )
                .into_any_element()
            })
            .collect();
        let modes = TrackViewMode::ALL
            .map(|mode| {
                (
                    mode.label().to_owned(),
                    s.track_mode == mode,
                    Change::TrackMode(mode),
                )
            })
            .to_vec();
        let slots = |column: SlotColumn, current: bool, change: fn(bool) -> Change| {
            [false, true]
                .map(|all| {
                    (
                        slot_choice_label(column, all).to_owned(),
                        current == all,
                        change(all),
                    )
                })
                .to_vec()
        };
        vec![
            heading(words::LOOK, t),
            self.choice_item("appearance-theme", "settings-theme", "Theme", themes, t, cx),
            row(
                "appearance-accent",
                "Akzentfarbe",
                accents,
                self.marked("appearance-accent"),
                t,
            ),
            heading(words::TRACK_LIST, t),
            self.choice_item(
                "appearance-track-mode",
                "settings-track-mode",
                "Inserts und Sends zeigen als",
                modes,
                t,
                cx,
            ),
            self.check_item(
                ("appearance-insert-column", "settings-insert-column"),
                "Spalte INSERTS",
                s.insert_column,
                Change::InsertColumn,
                t,
                cx,
            ),
            self.check_item(
                ("appearance-send-column", "settings-send-column"),
                "Spalte SENDS",
                s.send_column,
                Change::SendColumn,
                t,
                cx,
            ),
            self.choice_item(
                "appearance-inserts",
                "settings-insert-slots",
                "Insert Plätze in der Spurliste",
                slots(
                    SlotColumn::Inserts,
                    s.insert_slots_all,
                    Change::InsertSlotsAll,
                ),
                t,
                cx,
            ),
            self.choice_item(
                "appearance-sends",
                "settings-send-slots",
                "Send Plätze in der Spurliste",
                slots(SlotColumn::Sends, s.send_slots_all, Change::SendSlotsAll),
                t,
                cx,
            ),
            heading(words::VIEW, t),
            self.check_item(
                ("appearance-overview", "settings-overview"),
                "Übersichtsleiste unter der Zeitleiste",
                s.overview_strip,
                Change::OverviewStrip,
                t,
                cx,
            ),
            self.check_item(
                ("appearance-advanced-effects", "settings-advanced-effects"),
                "Alle Regler in Effektfenstern",
                s.advanced_effects,
                Change::AdvancedEffects,
                t,
                cx,
            ),
        ]
    }

    /// Die Audio Ansicht als ein Stück, darunter der Logger.
    fn audio_items(&self, t: &Theme, cx: &mut Context<Self>) -> Vec<Item> {
        let logs = AUDIO_LOG_CHOICES
            .map(|minutes| {
                (
                    audio_log_label(minutes),
                    self.settings.audio_log == minutes,
                    Change::AudioLog(minutes),
                )
            })
            .to_vec();
        vec![
            heading(words::DEVICE, t),
            self.audio_item(AudioPage::Audio, t),
            heading(words::LOGGER, t),
            self.choice_item(
                "audio-log",
                "settings-audio-log",
                "Audio Logger (Master, im Speicher)",
                logs,
                t,
                cx,
            ),
        ]
    }

    /// Der Platz der Audio Ansicht, ohne sie (noch) nichts als ein Hinweis.
    fn audio_item(&self, page: AudioPage, t: &Theme) -> Item {
        let element = match &self.audio {
            Some(view) => div().flex_none().w_full().child(view.clone()),
            None => div()
                .flex_none()
                .text_size(px(crate::design::FONT_CHIP))
                .text_color(Hsla::from(t.text_muted))
                .child("Kein Audio System angebunden."),
        };
        let ids: &[&str] = match page {
            AudioPage::Audio => &[
                "audio-output",
                "audio-input",
                "audio-channels",
                "audio-rate",
                "audio-buffer",
                "audio-latency",
                "audio-dropouts",
            ],
            AudioPage::Midi => &["midi-input"],
        };
        Item {
            // Die Zeilen darin hebt die Ansicht selbst hervor, gerollt wird bis zum Block.
            id: self.highlight.filter(|id| ids.contains(id)),
            element: element.into_any_element(),
        }
    }

    fn midi_items(&self, t: &Theme, cx: &mut Context<Self>) -> Vec<Item> {
        let assignments = if self.midi.is_empty() {
            note(words::NO_ASSIGNMENT, t).into_any_element()
        } else {
            let lines =
                self.midi
                    .iter()
                    .enumerate()
                    .map(|(ix, entry)| {
                        let target = entry.target;
                        line()
                            .child(div().flex_1().min_w_0().child(entry.name.clone()))
                            .child(note(entry.control.clone(), t))
                            .child(
                                chip(("settings-midi-release", ix), words::RELEASE, false, t)
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        window.focus(&this.focus, cx);
                                        cx.emit(SettingsEvent::ReleaseMidi(target));
                                    })),
                            )
                            .into_any_element()
                    })
                    .collect();
            list(lines)
        };
        vec![
            heading(words::MIDI_DEVICE, t),
            self.audio_item(AudioPage::Midi, t),
            heading(words::ASSIGNMENTS, t),
            row(
                "midi-assignments",
                "MIDI Zuweisungen",
                vec![assignments],
                self.marked("midi-assignments"),
                t,
            ),
        ]
    }

    fn editing(&self, t: &Theme, cx: &mut Context<Self>) -> Vec<Item> {
        let s = &self.settings;
        let grids = grid_choices()
            .into_iter()
            .map(|snap| (snap.label(), s.grid == snap, Change::Grid(snap)))
            .collect();
        let answers = bpm_answer_choices()
            .map(|(answer, label)| {
                (
                    label.to_owned(),
                    s.bpm_answer == answer,
                    Change::BpmAnswer(answer),
                )
            })
            .to_vec();
        vec![
            heading(words::GRID, t),
            self.choice_item(
                "editing-grid",
                "settings-grid",
                "Standard-Raster",
                grids,
                t,
                cx,
            ),
            self.check_item(
                ("editing-snap", "settings-snap-on"),
                "Einrasten standardmäßig an",
                s.snap_on,
                Change::SnapOn,
                t,
                cx,
            ),
            heading(words::IMPORT, t),
            self.check_item(
                ("editing-auto-bpm", "settings-auto-bpm"),
                "Auto BPM standardmäßig an",
                s.auto_bpm,
                Change::AutoBpm,
                t,
                cx,
            ),
            self.choice_item(
                "editing-bpm-answer",
                "settings-answer",
                "BPM automatisch erkennen?",
                answers,
                t,
                cx,
            ),
            self.check_item(
                ("editing-warp-import", "settings-warp-import"),
                "Loops beim Import ans Projekt Tempo anpassen",
                s.warp_import,
                Change::WarpImport,
                t,
                cx,
            ),
            heading(words::CLIPS, t),
            self.check_item(
                ("editing-crossfade", "settings-auto-crossfade"),
                "Überlappende Clips automatisch überblenden",
                s.auto_crossfade,
                Change::AutoCrossfade,
                t,
                cx,
            ),
            self.check_item(
                ("editing-audition", "settings-note-audition"),
                "Noten anhören",
                s.note_audition,
                Change::NoteAudition,
                t,
                cx,
            ),
        ]
    }

    fn recording(&self, t: &Theme, cx: &mut Context<Self>) -> Vec<Item> {
        let click = self.settings.click;
        let counts = CountIn::ALL
            .map(|choice| {
                (
                    count_in_label(choice).to_owned(),
                    click.count_in == choice,
                    Change::CountIn(choice),
                )
            })
            .to_vec();
        let volumes = ClickSettings::VOLUMES
            .map(|db| {
                (
                    click_volume_label(db),
                    click.volume_db == db,
                    Change::ClickVolume(db),
                )
            })
            .to_vec();
        vec![
            heading(words::TAKES, t),
            self.check_item(
                ("recording-layers", "settings-record-layers"),
                "Aufnahme über Material legt eine Unterspur an",
                self.settings.record_layers,
                Change::RecordLayers,
                t,
                cx,
            ),
            heading(words::CLICK, t),
            self.choice_item(
                "recording-count-in",
                "settings-count-in",
                "Vorzählen",
                counts,
                t,
                cx,
            ),
            self.check_item(
                ("recording-count-in-play", "settings-count-in-play"),
                "Auch beim Abspielen",
                click.count_in_play,
                Change::CountInPlay,
                t,
                cx,
            ),
            self.choice_item(
                "recording-click-volume",
                "settings-click-volume",
                "Metronom Lautstärke",
                volumes,
                t,
                cx,
            ),
            self.check_item(
                ("recording-click-accent", "settings-click-accent"),
                "Akzent auf der Eins",
                click.accent,
                Change::ClickAccent,
                t,
                cx,
            ),
        ]
    }

    /// Der Reiter "Plugins": Suchordner, Scan, gefundene und gesperrte Plugins.
    fn plugin_items(&self, t: &Theme, cx: &mut Context<Self>) -> Vec<Item> {
        let muted = Hsla::from(t.text_muted);
        let defaults = self
            .plugins
            .defaults()
            .iter()
            .map(|dir| {
                line()
                    .child(path_cell(dir.display().to_string()))
                    .child(note("automatisch", t))
                    .into_any_element()
            })
            .collect();
        let own = if self.settings.plugin_dirs.is_empty() {
            note("Keine eigenen Ordner.", t).into_any_element()
        } else {
            let lines = self
                .settings
                .plugin_dirs
                .iter()
                .enumerate()
                .map(|(ix, dir)| {
                    line()
                        .child(path_cell(dir.display().to_string()))
                        .child(
                            chip(("settings-plugin-dir-remove", ix), "Entfernen", false, t)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    window.focus(&this.focus, cx);
                                    this.change(Change::RemovePluginDir(ix), cx)
                                })),
                        )
                        .into_any_element()
                })
                .collect();
            list(lines)
        };
        let add = chip("settings-plugin-dir-add", "Ordner hinzufügen …", false, t)
            .on_click(cx.listener(|this, _, _, cx| this.pick_plugin_dir(cx)))
            .into_any_element();
        let rescan = chip(
            "settings-plugin-rescan",
            if self.plugins.scanning() {
                "Scannt …"
            } else {
                "Neu scannen"
            },
            false,
            t,
        )
        .on_click(cx.listener(|this, _, _, cx| this.rescan(cx)))
        .into_any_element();

        let found = if self.plugins.plugins().is_empty() {
            note("Keine Plugins gefunden.", t).into_any_element()
        } else {
            let lines = self
                .plugins
                .plugins()
                .iter()
                .map(|entry| {
                    let vendor = if entry.vendor.is_empty() {
                        String::new()
                    } else {
                        format!("{} · ", entry.vendor)
                    };
                    line()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .child(format!("{} ", entry.name))
                                .child(div().text_color(muted).child(format!(
                                    "{vendor}{} · {}",
                                    entry.kind.label(),
                                    entry.format.label()
                                ))),
                        )
                        .child(
                            div()
                                .w(px(140.0))
                                .flex_none()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_color(muted)
                                .child(entry.path.display().to_string()),
                        )
                        .into_any_element()
                })
                .collect();
            list(lines)
        };
        let blocked = if self.plugins.blocked().is_empty() {
            note("Keine.", t).into_any_element()
        } else {
            let lines =
                self.plugins
                    .blocked()
                    .iter()
                    .enumerate()
                    .map(|(ix, entry)| {
                        let path: PathBuf = entry.path.clone();
                        line()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .child(path.display().to_string())
                                    .child(div().text_color(muted).child(entry.reason.clone())),
                            )
                            .child(
                                chip(("settings-plugin-unblock", ix), "Freigeben", false, t)
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        window.focus(&this.focus, cx);
                                        this.unblock(&path, cx);
                                    })),
                            )
                            .into_any_element()
                    })
                    .collect();
            list(lines)
        };
        vec![
            heading(words::FOLDERS, t),
            row(
                "plugins-default-dirs",
                "Standardordner",
                vec![list(defaults)],
                self.marked("plugins-default-dirs"),
                t,
            ),
            row(
                "plugins-own-dirs",
                "Eigene Ordner",
                vec![list(vec![own, div().flex().child(add).into_any_element()])],
                self.marked("plugins-own-dirs"),
                t,
            ),
            heading(words::PLUGINS, t),
            row(
                "plugins-scan",
                "Suche",
                vec![rescan, note(self.plugins.status(), t).into_any_element()],
                self.marked("plugins-scan"),
                t,
            ),
            row(
                "plugins-found",
                &format!("Gefundene Plugins ({})", self.plugins.plugins().len()),
                vec![found],
                self.marked("plugins-found"),
                t,
            ),
            row(
                "plugins-blocked",
                &format!("Gesperrt ({})", self.plugins.blocked().len()),
                vec![blocked],
                self.marked("plugins-blocked"),
                t,
            ),
        ]
    }
}
