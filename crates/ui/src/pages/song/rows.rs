//! Die große Spurzeile auf der Song Seite (ADR 0086): Ansicht und Automationsmodus, Ziehen und
//! Tippen von Vol und Pan, Ausgang, Pegel und die Auswahlen der Zeile.
//!
//! Rechnungen und Texte stehen in [`crate::song::big_cells`] und [`crate::song::row_view`], die
//! Zeile selbst in [`crate::song::big_row`].

use super::*;
use crate::design::TRACK_SLIM_ROW_H;
use crate::history::Edit;
use crate::midi_learn::{level_frac, pan_frac};
use crate::mixer::meters::MixerMeters;
use crate::mixer::output::{output_edit, output_options};
use crate::mixer::strip::SetPanEdit;
use crate::popup::effect_logic::Key;
use crate::song::big_cells::{ValueField, drag_value, parse_value};
use crate::song::big_row::BigUi;
use crate::song::playhead::song_length;
use crate::song::row_menu::RowMenu;
use crate::song::row_meter::MeterViews;
use crate::song::row_view::{inline_lanes, mode_of, view_options};
use crate::timeline::autolane::cycle_mode;
use crate::timeline::autolane_edit::add_lane_edit;
use crate::timeline::lane_target::{lanes_of, owner_of};
use rustdaw_model::{AutoMode, AutoTarget};

/// Ein laufender Zug an Vol oder Pan.
#[derive(Clone, Copy)]
struct ValueDrag {
    /// Die Spur, `None` ist der Master.
    owner: Option<TrackId>,
    field: ValueField,
    start: f32,
    start_y: f32,
}

/// Eine laufende Eingabe von Vol oder Pan.
struct Typing {
    owner: Option<TrackId>,
    field: ValueField,
    input: NameInput,
}

/// Sitzungszustand der großen Spurzeilen.
#[derive(Default)]
pub(super) struct RowsState {
    pub(super) views: MeterViews,
    drag: Option<ValueDrag>,
    typing: Option<Typing>,
    pub(super) focus: Option<FocusHandle>,
    /// Die offene Auswahl und ihre Stelle.
    menu: Option<(RowMenu, Point<Pixels>)>,
}

impl RowsState {
    /// Was die Zeilen davon zeichnen.
    pub(super) fn ui(&self, row_h: f32) -> BigUi<'_> {
        BigUi {
            row_h,
            custom: false,
            deviates: (false, false),
            views: &self.views,
            typing: self
                .typing
                .as_ref()
                .zip(self.focus.as_ref())
                .map(|(ty, focus)| (ty.owner, ty.field, ty.input.text(), focus)),
            dragging: self.drag.map(|d| (d.owner, d.field)),
        }
    }

    /// Die Spur, deren Zeile für einen Zug oder eine Eingabe stehen bleiben muss.
    pub(super) fn busy(&self) -> Option<TrackId> {
        self.drag
            .and_then(|d| d.owner)
            .or_else(|| self.typing.as_ref().and_then(|t| t.owner))
    }

    /// Vergisst Zug, Eingabe und Auswahl.
    pub(super) fn reset(&mut self) {
        self.drag = None;
        self.typing = None;
        self.menu = None;
    }
}

impl SongPage {
    /// Gibt der Zeitleiste den Stand des Projekts samt den Kurven der Spurzeilen.
    pub(super) fn push_timeline(&mut self, cx: &mut Context<Self>) {
        self.collapsed.follow_layers(&self.project);
        let hidden = !self.master_shown();
        self.lanes_shown.set_master_hidden(hidden);
        self.lanes_shown.follow_rows(&self.collapsed, &self.project);
        // Eingeklappte Unterspuren fehlen in der Zeitleiste, das Lied endet trotzdem erst mit
        // ihren Clips.
        let floor = if self.lanes_shown.folded_layers().is_empty() {
            Tick::ZERO
        } else {
            song_length(&self.project)
        };
        let hidden: Vec<_> = (self.project.tracks.iter())
            .filter(|t| self.lanes_shown.hides(t))
            .cloned()
            .collect();
        let inline = inline_lanes(&self.project, &self.lanes_shown);
        let snapshot = Arc::new(ordered_project(&self.project, &self.lanes_shown));
        let master = self.master_height();
        self.timeline.update(cx, |timeline, cx| {
            timeline.set_inline_lanes(inline);
            timeline.set_master_lane_h(master, cx);
            timeline.set_song_floor(floor);
            timeline.set_folded(hidden);
            timeline.set_project(snapshot, cx);
        });
    }

    /// Ob die gezeichnete Ansicht die Master Zeile hat.
    pub(super) fn master_shown(&self) -> bool {
        self.shown_view().master()
    }

    /// Ob die Master Zeile die niedrige Form hat.
    pub(super) fn master_is_low(&self) -> bool {
        self.collapsed.is_low() || self.collapsed.is_slim() || self.master.collapsed
    }

    /// Höhe der Master Zeile.
    pub(super) fn master_height(&self) -> f32 {
        if !self.master_shown() {
            0.0
        } else if self.collapsed.is_slim() {
            TRACK_SLIM_ROW_H
        } else if self.master_is_low() {
            TRACK_ROW_H
        } else {
            self.collapsed.master_row_h()
        }
    }

    /// Klappt die Master Zeile auf die niedrige Form und zurück.
    pub(crate) fn toggle_master_collapsed(&mut self, cx: &mut Context<Self>) {
        self.master.collapsed = !self.master.collapsed;
        self.refresh_lane_rows(cx);
        cx.notify();
    }

    /// Wählt die Ansicht der Spurzeile: `None` ist Wellenform oder Noten.
    pub fn set_row_view(
        &mut self,
        track: TrackId,
        target: Option<AutoTarget>,
        cx: &mut Context<Self>,
    ) {
        if self.project.track(track).is_none() {
            return;
        }
        self.lanes_shown.set_view(track, target);
        self.refresh_lane_rows(cx);
        cx.notify();
    }

    /// Das Ziel, dessen Modus die Zeile der Spur (`None` ist der Master) zeigt.
    fn row_target(&self, track: Option<TrackId>) -> Option<AutoTarget> {
        let Some(id) = track else {
            return Some(AutoTarget::MasterVolume);
        };
        let track = self.project.track(id)?;
        Some(
            self.lanes_shown
                .inline_target(track)
                .unwrap_or(AutoTarget::TrackVolume(id)),
        )
    }

    /// Der Automationsmodus der Zeile.
    pub(crate) fn row_automation(&self, track: Option<TrackId>) -> AutoMode {
        self.row_target(track).map_or(AutoMode::Read, |target| {
            mode_of(&self.project, owner_of(target), target)
        })
    }

    /// Schaltet den Automationsmodus der Kurve weiter, die die Zeile zeigt, sonst den der
    /// Lautstärke. Ohne Lane entsteht sie dabei, ein Schritt. `None` ist der Master.
    pub(crate) fn cycle_row_mode(&mut self, track: Option<TrackId>, cx: &mut Context<Self>) {
        let Some(target) = self.row_target(track) else {
            return;
        };
        let owner = owner_of(target);
        let existing = lanes_of(&self.project, owner)
            .iter()
            .find(|l| l.target == target)
            .map(|l| l.id);
        if let Some(lane) = existing {
            self.cycle_lane_mode(owner, lane, cx);
            return;
        }
        let Some(mut edit) = add_lane_edit(&mut self.project, owner, target) else {
            return;
        };
        edit.lane = cycle_mode(&edit.lane);
        edit.apply_project(&mut self.project);
        cx.emit(SongEvent::AddLane(Box::new(edit)));
        self.project_edited(cx);
    }

    /// Der Wert von `field` der Spur oder des Masters.
    fn value_of(&self, owner: Option<TrackId>, field: ValueField) -> Option<f32> {
        let Some(id) = owner else {
            return (field == ValueField::Volume).then_some(self.master.db);
        };
        let track = self.project.track(id)?;
        Some(match field {
            ValueField::Volume => track.volume_db,
            ValueField::Pan => track.pan,
        })
    }

    /// Setzt den Wert im Projekt, ohne ihn zu melden. Meldet den Reglerweg für die Aufnahme von
    /// Automation. Der Master geht wie an seinem Regler direkt an die Shell.
    fn preview_value(
        &mut self,
        owner: Option<TrackId>,
        field: ValueField,
        value: f32,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = owner else {
            self.set_master_volume(value, cx);
            return;
        };
        let Some(track) = self.project.track_mut(id) else {
            return;
        };
        let (target, frac) = match field {
            ValueField::Volume => {
                track.volume_db = value;
                (AutoTarget::TrackVolume(id), level_frac(value))
            }
            ValueField::Pan => {
                track.pan = value;
                (AutoTarget::TrackPan(id), pan_frac(value))
            }
        };
        cx.emit(SongEvent::Touch(target, frac));
        self.project_edited(cx);
    }

    /// Meldet den Schritt von `from` zum jetzigen Wert, das Projekt trägt ihn schon.
    fn report_value(
        &mut self,
        owner: Option<TrackId>,
        field: ValueField,
        from: f32,
        cx: &mut Context<Self>,
    ) {
        let Some(track) = owner.and_then(|id| self.project.track(id)) else {
            return;
        };
        let (id, name) = (track.id, track.name.clone());
        match field {
            ValueField::Volume if track.volume_db != from => {
                let to = track.volume_db;
                cx.emit(SongEvent::Volume(SetVolumeEdit {
                    track: id,
                    name,
                    from,
                    to,
                }));
            }
            ValueField::Pan if track.pan != from => {
                let to = track.pan;
                cx.emit(SongEvent::Pan(SetPanEdit {
                    track: id,
                    name,
                    from,
                    to,
                }));
            }
            _ => {}
        }
    }

    /// Maustaste auf einem Wert bei `y` im Fenster: ein Doppelklick tippt ihn, sonst beginnt
    /// ein Zug.
    pub(crate) fn value_down(
        &mut self,
        owner: Option<TrackId>,
        field: ValueField,
        y: f32,
        clicks: usize,
        // Umschalt wirkt erst beim Ziehen, der Druck selbst ändert nichts.
        _fine: bool,
        cx: &mut Context<Self>,
    ) {
        self.row_control = true;
        let Some(start) = self.value_of(owner, field) else {
            return;
        };
        if clicks >= 2 {
            self.rows.drag = None;
            self.rows.typing = Some(Typing {
                owner,
                field,
                input: NameInput::new(""),
            });
            if self.rows.focus.is_none() {
                self.rows.focus = Some(cx.focus_handle());
            }
            self.value_focus_pending = true;
        } else {
            self.rows.drag = Some(ValueDrag {
                owner,
                field,
                start,
                start_y: y,
            });
        }
        cx.notify();
    }

    /// Die Maus bewegt sich während eines Zugs, nach oben heißt lauter oder weiter rechts.
    pub(crate) fn value_move(&mut self, y: f32, fine: bool, pressed: bool, cx: &mut Context<Self>) {
        let Some(drag) = self.rows.drag else {
            return;
        };
        if !pressed {
            self.value_up(cx);
            return;
        }
        let value = drag_value(drag.field, drag.start, drag.start_y - y, fine);
        if self.value_of(drag.owner, drag.field) != Some(value) {
            self.preview_value(drag.owner, drag.field, value, cx);
        }
    }

    /// Beendet den Zug: ein Schritt der Historie.
    pub(crate) fn value_up(&mut self, cx: &mut Context<Self>) {
        if let Some(drag) = self.rows.drag.take() {
            self.report_value(drag.owner, drag.field, drag.start, cx);
            cx.notify();
        }
    }

    /// Hängt Text an die Eingabe.
    pub(crate) fn type_value(&mut self, text: &str, cx: &mut Context<Self>) {
        if let Some(typing) = &mut self.rows.typing {
            typing.input.push_text(text);
            cx.notify();
        }
    }

    /// Übernimmt die Eingabe, ein nicht lesbarer Text ändert nichts.
    pub(crate) fn commit_value(&mut self, cx: &mut Context<Self>) {
        let Some(typing) = self.rows.typing.take() else {
            return;
        };
        self.release_focus = true;
        cx.notify();
        let value = parse_value(typing.field, typing.input.text());
        let from = self.value_of(typing.owner, typing.field);
        if let (Some(value), Some(from)) = (value, from)
            && value != from
        {
            self.preview_value(typing.owner, typing.field, value, cx);
            self.report_value(typing.owner, typing.field, from, cx);
        }
    }

    /// Bricht die Eingabe ab, der Wert bleibt.
    fn cancel_value(&mut self, cx: &mut Context<Self>) {
        if self.rows.typing.take().is_some() {
            self.release_focus = true;
            cx.notify();
        }
    }

    /// Eine Taste im Eingabefeld eines Werts.
    pub(crate) fn on_value_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        let m = &k.modifiers;
        match rename_key(&k.key, k.key_char.as_deref(), m.control, m.alt, m.platform) {
            RenameKey::Commit => self.commit_value(cx),
            RenameKey::Cancel => self.cancel_value(cx),
            RenameKey::Backspace => {
                if let Some(typing) = &mut self.rows.typing {
                    typing.input.backspace();
                    cx.notify();
                }
            }
            RenameKey::Type(text) => self.type_value(&text, cx),
            RenameKey::Ignore => {}
        }
    }

    /// Öffnet "Ansicht" der Spur, beim Master ("Automation") sein Menü.
    pub(crate) fn open_view_menu(
        &mut self,
        owner: Option<TrackId>,
        at: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        match owner {
            Some(track) => self.open_row_menu(RowMenu::View(track), at, cx),
            None => self.open_master_auto_menu(at, cx),
        }
    }

    /// Öffnet die Auswahl des Ausgangs.
    pub(crate) fn open_output_menu(
        &mut self,
        track: TrackId,
        at: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.open_row_menu(RowMenu::Output(track), at, cx);
    }

    fn open_row_menu(&mut self, menu: RowMenu, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.menu = OpenMenu::None;
        self.master.menu = None;
        self.lane_menu = None;
        self.rows.menu = Some((menu, at));
        cx.notify();
    }

    /// Schließt "Ansicht" oder die Auswahl des Ausgangs.
    pub(crate) fn close_row_menu(&mut self, cx: &mut Context<Self>) {
        if self.rows.menu.take().is_some() {
            cx.notify();
        }
    }

    /// Wählt den Eintrag `index` der offenen Auswahl.
    pub(crate) fn pick_row_menu(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some((menu, _)) = self.rows.menu.take() else {
            return;
        };
        cx.notify();
        match menu {
            RowMenu::View(id) => {
                let target = self
                    .project
                    .track(id)
                    .map(|t| view_options(&self.project, &self.plugin_params, t))
                    .and_then(|options| options.into_iter().nth(index))
                    .map(|option| option.target);
                if let Some(target) = target {
                    self.set_row_view(id, target, cx);
                }
            }
            RowMenu::Output(id) => {
                let to = output_options(&self.project, id)
                    .into_iter()
                    .nth(index)
                    .map(|option| option.target);
                // Ohne Änderung oder bei einer Schleife gibt es keinen Edit.
                if let Some(to) = to
                    && output_edit(&self.project, id, to).is_some()
                {
                    cx.emit(SongEvent::Output {
                        track: id,
                        output: to,
                    });
                }
            }
        }
    }

    /// Die offene Auswahl der Zeile.
    pub(super) fn row_menu_view(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let (menu, at) = self.rows.menu?;
        let view = match menu {
            RowMenu::View(id) | RowMenu::Output(id) => self.lanes_shown.chosen_view(id),
        };
        Some(crate::song::row_menu::menu(
            &self.project,
            &self.plugin_params,
            menu,
            at,
            view,
            &self.theme,
            cx,
        ))
    }

    /// Die Pegel der Spurzeilen.
    pub fn meters(&self) -> &MixerMeters {
        &self.rows.views.levels
    }

    /// Übernimmt die Pegel der Engine. Neu gezeichnet werden nur die Balken, die sich ändern.
    pub(super) fn feed_meters(&mut self, events: &[Event], cx: &mut Context<Self>) {
        let mut any = false;
        for event in events {
            if matches!(event, Event::Level { .. }) {
                self.rows.views.levels.apply(event);
                any = true;
            }
        }
        if any {
            self.rows.views.refresh(&self.project, self.theme, cx);
        }
    }

    /// Gibt den Latenzzeilen die Werte der Engine, neu gezeichnet werden nur geänderte.
    pub fn sync_latency(
        &mut self,
        ms: &dyn Fn(Key) -> f32,
        project_ms: Option<f32>,
        cx: &mut Context<Self>,
    ) {
        let (views, project) = (&self.rows.views.latency, &self.project);
        views.sync(project, self.theme, &self.monitored, ms, project_ms, cx);
    }

    /// Was die Latenzzeile der Spur (`None` ist der Master) gerade zeigt.
    #[cfg(test)]
    pub(crate) fn latency_of(
        &self,
        owner: Option<TrackId>,
        cx: &gpui::App,
    ) -> Option<crate::song::latency::ChainLatency> {
        let view = self.rows.views.latency.get(owner)?;
        Some(view.read(cx).data().clone())
    }

    /// Lässt die Pegel um `dt` Sekunden fallen.
    pub fn tick_meters(&mut self, dt: f32, cx: &mut Context<Self>) {
        if self.rows.views.levels.tick(dt) {
            self.rows.views.refresh(&self.project, self.theme, cx);
        }
    }

    /// Der Platz mit offenem Insert Menü.
    #[cfg(test)]
    pub(crate) fn open_insert_slot(&self) -> Option<(TrackId, usize)> {
        match self.menu {
            OpenMenu::Insert(menu) => Some((menu.track, menu.slot)),
            _ => None,
        }
    }
}
