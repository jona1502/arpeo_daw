//! Zeitbereich in der Zeitleiste: Aufziehen, Ränder nachziehen, Verschieben, Menü und die
//! Aktionen. Die Regeln stehen ohne gpui in [`super::super::timerange`] (ADR 0084).

use super::*;
use crate::i18n::SongKey;
use crate::timeline::edit::EDGE_GRAB_PX;
use crate::timeline::family;
use crate::timeline::group::GroupClipEdit;
use crate::timeline::looprange::LoopRange;
use crate::timeline::timerange::{
    Change, Edge, RangeOp, Refusal, TimeRange, copy_range, delete_range, duplicate_range,
    move_range_in, paste_range_in, range_tracks, split_range,
};

/// Wie weit der Zeiger sich bewegen muss, bevor ein Bereich aufgezogen oder verschoben wird.
const RANGE_THRESHOLD_PX: f32 = 3.0;

/// Wo der Zeiger am Bereich steht.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RangeZone {
    Edge(Edge),
    Body,
}

/// Ein laufender Zug mit dem Werkzeug Zeitbereich.
#[derive(Clone, Debug)]
pub(super) enum RangeDrag {
    /// Ein neuer Bereich wird aufgezogen (oder mit Umschalt erweitert).
    Select {
        anchor: (Tick, TrackId),
        /// Die zuletzt überfahrene Spur: sie bleibt über Lane und Take Zeilen stehen.
        last: TrackId,
        down: (f32, f32),
        active: bool,
        before: Option<TimeRange>,
    },
    /// Ein Rand wird nachgezogen.
    Edge { edge: Edge, before: TimeRange },
    /// Der Inhalt wird verschoben. Bis zum Loslassen ändert sich nur die Vorschau.
    Move {
        grab_tick: f64,
        grab_row: usize,
        down: (f32, f32),
        active: bool,
        start: Tick,
        shift: isize,
    },
}

impl TimelineView {
    /// Der gewählte Zeitbereich.
    pub fn time_range(&self) -> Option<&TimeRange> {
        self.time_range.as_ref()
    }

    /// Verwirft Bereich und Zug, etwa weil wieder Clips gewählt werden.
    pub(super) fn drop_time_range(&mut self) {
        self.time_range = None;
        self.range_drag = None;
    }

    /// Die Spur der Zeile bei `y`, wenn dort Clips liegen können, mit ihrem Platz unter diesen
    /// Spuren.
    fn range_row_at(&self, y: f32) -> Option<(usize, TrackId)> {
        let header = self.header_h();
        if !y.is_finite() || y < header {
            return None;
        }
        let index = row_at(
            y - header,
            self.project.tracks.len(),
            &*self.rows,
            self.scroll_y,
        )?;
        let id = self.project.tracks.get(index)?.id;
        let row = range_tracks(&self.project).iter().position(|t| *t == id)?;
        Some((row, id))
    }

    /// Wo `(x, y)` am Bereich liegt, `None` daneben. Die Ränder sind höchstens ein Drittel der
    /// Breite, damit die Mitte greifbar bleibt.
    pub(super) fn range_zone_at(&self, x: f32, y: f32) -> Option<RangeZone> {
        let range = self.time_range.as_ref()?;
        let (_, track) = self.range_row_at(y)?;
        if !range.tracks.contains(&track) {
            return None;
        }
        let x0 = self.viewport.tick_to_x(range.start) as f32;
        let x1 = self.viewport.tick_to_x(range.end) as f32;
        let grab = EDGE_GRAB_PX.min((x1 - x0) / 3.0);
        if (x - x0).abs() <= grab {
            Some(RangeZone::Edge(Edge::Start))
        } else if (x - x1).abs() <= grab {
            Some(RangeZone::Edge(Edge::End))
        } else {
            (x > x0 && x < x1).then_some(RangeZone::Body)
        }
    }

    fn range_snap(&self, alt: bool, raw: f64) -> Tick {
        let raw = Tick(raw.round().max(0.0) as u64);
        snap_at(&self.project, self.edit_mode.clip_snap(self.snap, alt), raw)
    }

    /// Mausdruck mit dem Werkzeug Zeitbereich: Rand nachziehen, Inhalt verschieben, mit
    /// Umschalt erweitern oder einen neuen Bereich beginnen.
    pub(super) fn range_down(
        &mut self,
        x: f32,
        y: f32,
        modifiers: gpui::Modifiers,
        cx: &mut Context<Self>,
    ) {
        let raw = self.viewport.x_to_tick_f64(f64::from(x));
        let row = self.range_row_at(y);
        if !modifiers.shift {
            match (self.range_zone_at(x, y), self.time_range.clone(), row) {
                (Some(RangeZone::Edge(edge)), Some(before), _) => {
                    self.range_drag = Some(RangeDrag::Edge { edge, before });
                    return;
                }
                (Some(RangeZone::Body), Some(before), Some((grab_row, _))) => {
                    self.range_drag = Some(RangeDrag::Move {
                        grab_tick: raw,
                        grab_row,
                        down: (x, y),
                        active: false,
                        start: before.start,
                        shift: 0,
                    });
                    return;
                }
                _ => {}
            }
        }
        let before = self.time_range.take();
        let Some((_, track)) = row else {
            return;
        };
        let tick = self.range_snap(modifiers.alt, raw);
        // Ein Bereich und eine Clip Auswahl stehen nie nebeneinander.
        if !self.selection.is_empty() {
            self.selection.clear();
            cx.emit(TimelineEvent::Select(None));
        }
        self.chord_sel.clear();
        self.lane_sel = None;
        // Umschalt erweitert: der Anker ist die fernere Ecke des bisherigen Bereichs.
        let anchor = before.as_ref().filter(|_| modifiers.shift).map(|r| {
            let far_start = tick.0.abs_diff(r.start.0) > tick.0.abs_diff(r.end.0);
            let at = if far_start { r.start } else { r.end };
            let first = r.tracks.first().copied().unwrap_or(track);
            let last = r.tracks.last().copied().unwrap_or(track);
            (at, if first == track { last } else { first })
        });
        self.time_range = anchor.and_then(|a| TimeRange::between(&self.project, a, (tick, track)));
        self.range_drag = Some(RangeDrag::Select {
            anchor: anchor.unwrap_or((tick, track)),
            last: track,
            down: (x, y),
            active: anchor.is_some(),
            before,
        });
    }

    /// Mausbewegung bei laufendem Zug. Ist die Taste schon los, bricht er ab.
    pub(super) fn on_range_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        if event.pressed_button != Some(MouseButton::Left) {
            self.cancel_range_drag();
            cx.notify();
            return;
        }
        let (x, y) = self.local(event.position);
        let raw = self.viewport.x_to_tick_f64(f64::from(x));
        let alt = event.modifiers.alt;
        let row = self.range_row_at(y);
        let moved = |down: (f32, f32)| (x - down.0).hypot(y - down.1) >= RANGE_THRESHOLD_PX;
        let Some(mut drag) = self.range_drag.take() else {
            return;
        };
        match &mut drag {
            RangeDrag::Select {
                anchor,
                last,
                down,
                active,
                ..
            } => {
                *active |= moved(*down);
                if *active {
                    let tick = self.range_snap(alt, raw);
                    if let Some((_, track)) = row {
                        *last = track;
                    }
                    self.time_range = TimeRange::between(&self.project, *anchor, (tick, *last));
                }
            }
            RangeDrag::Edge { edge, before } => {
                let tick = self.range_snap(alt, raw);
                // Ohne Dauer bleibt der letzte Stand.
                if let Some(range) = before.with_edge(*edge, tick) {
                    self.time_range = Some(range);
                }
            }
            RangeDrag::Move {
                grab_tick,
                grab_row,
                down,
                active,
                start,
                shift,
            } => {
                *active |= moved(*down);
                if let Some(range) = self.time_range.as_ref().filter(|_| *active) {
                    let wanted = range.start.0 as f64 + (raw - *grab_tick);
                    *start = self.range_snap(alt, wanted);
                    if let Some((row, _)) = row {
                        // Der Bereich bleibt ganz in der Spurliste.
                        let rows = range_tracks(&self.project);
                        let first = range
                            .tracks
                            .first()
                            .and_then(|id| rows.iter().position(|t| t == id))
                            .unwrap_or(0);
                        let lowest = -(first as isize);
                        let highest = rows.len() as isize - (first + range.tracks.len()) as isize;
                        *shift = (row as isize - *grab_row as isize).clamp(lowest, highest.max(0));
                    }
                }
            }
        }
        self.range_drag = Some(drag);
        cx.notify();
    }

    /// Loslassen: ein Klick ohne Zug hebt den Bereich auf oder lässt ihn, ein Verschieben wird
    /// ein Edit (mit `copy` eine Kopie).
    pub(super) fn finish_range_drag(&mut self, copy: bool, cx: &mut Context<Self>) {
        match self.range_drag.take() {
            Some(RangeDrag::Move {
                active: true,
                start,
                shift,
                ..
            }) => {
                let Some(range) = self.time_range.clone() else {
                    return;
                };
                let mut counter = (*self.project).clone();
                let range = family::with_layers(&self.ops, &range);
                let families = self.families();
                let change = move_range_in(
                    &self.ops,
                    &families,
                    &range,
                    start,
                    shift,
                    copy,
                    &mut || counter.next_clip_id(),
                );
                self.apply_range_change(change, cx);
            }
            Some(RangeDrag::Select { active: false, .. }) => self.time_range = None,
            _ => {}
        }
        cx.notify();
    }

    /// Bricht den Zug ab und stellt den Bereich von vorher wieder her. `true`, wenn einer lief.
    pub(super) fn cancel_range_drag(&mut self) -> bool {
        match self.range_drag.take() {
            Some(RangeDrag::Select { before, .. }) => self.time_range = before,
            Some(RangeDrag::Edge { before, .. }) => self.time_range = Some(before),
            Some(RangeDrag::Move { .. }) => {}
            None => return false,
        }
        true
    }

    /// Der Bereich, an dem eine Aktion jetzt wirken darf.
    fn range_for_action(&self) -> Option<TimeRange> {
        self.time_range
            .clone()
            .filter(|_| self.range_drag.is_none())
    }

    /// Meldet den Edit oder die Ablehnung. `true`, wenn nichts abgelehnt wurde.
    fn apply_range_edit(
        &mut self,
        edit: Result<Option<GroupClipEdit>, Refusal>,
        cx: &mut Context<Self>,
    ) -> bool {
        match edit {
            Ok(edit) => {
                if let Some(edit) = edit {
                    self.emit_group_edit(edit, cx);
                }
                true
            }
            Err(refusal) => {
                cx.emit(TimelineEvent::Status(refusal.message()));
                false
            }
        }
    }

    /// Wie [`Self::apply_range_edit`], danach liegt der Bereich an der neuen Stelle.
    fn apply_range_change(
        &mut self,
        change: Result<Option<Change>, Refusal>,
        cx: &mut Context<Self>,
    ) {
        match change {
            Ok(Some(change)) => {
                self.time_range = Some(family::visible(&self.ops, change.range));
                self.emit_group_edit(change.edit, cx);
            }
            Ok(None) => {}
            Err(refusal) => cx.emit(TimelineEvent::Status(refusal.message())),
        }
        cx.notify();
    }

    fn range_delete_edit(
        &self,
        range: &TimeRange,
        op: RangeOp,
    ) -> Result<Option<GroupClipEdit>, Refusal> {
        let mut counter = (*self.project).clone();
        delete_range(
            &self.ops,
            &family::with_layers(&self.ops, range),
            op,
            self.edit_mode.ripples(),
            &mut || counter.next_clip_id(),
        )
    }

    /// Löscht den Inhalt des Bereichs. `false` ohne Bereich.
    pub(super) fn range_delete(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(range) = self.range_for_action() else {
            return false;
        };
        let edit = self.range_delete_edit(&range, RangeOp::Delete);
        self.apply_range_edit(edit, cx);
        cx.notify();
        true
    }

    /// Kopiert den Bereich. `false` ohne Bereich. Ein leerer Bereich lässt die Zwischenablage
    /// wie sie ist.
    pub(super) fn range_copy(&mut self) -> bool {
        let Some(range) = self.range_for_action() else {
            return false;
        };
        let range = family::with_layers(&self.ops, &range);
        if let Some(board) = copy_range(&self.ops, &range) {
            self.clipboard = board;
        }
        true
    }

    /// Schneidet den Bereich aus, ein Undo Schritt. `false` ohne Bereich.
    pub(super) fn range_cut(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(range) = self.range_for_action() else {
            return false;
        };
        let edit = self.range_delete_edit(&range, RangeOp::Cut);
        // Was nicht gelöscht werden darf, kommt auch nicht in die Zwischenablage.
        if edit.is_ok() {
            self.range_copy();
        }
        self.apply_range_edit(edit, cx);
        cx.notify();
        true
    }

    /// Dupliziert den Bereich direkt dahinter. `false` ohne Bereich.
    pub(super) fn range_duplicate(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(range) = self.range_for_action() else {
            return false;
        };
        let mut counter = (*self.project).clone();
        let range = family::with_layers(&self.ops, &range);
        let change = duplicate_range(&self.ops, &range, &mut || counter.next_clip_id());
        self.apply_range_change(change, cx);
        true
    }

    /// Teilt an beiden Rändern. `false` ohne Bereich.
    pub(super) fn range_split(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(range) = self.range_for_action() else {
            return false;
        };
        let mut counter = (*self.project).clone();
        let range = family::with_layers(&self.ops, &range);
        let edit = split_range(&self.ops, &range, &mut || counter.next_clip_id());
        self.apply_range_edit(edit, cx);
        cx.notify();
        true
    }

    /// Macht aus dem Bereich die Schleife und schaltet sie ein.
    pub fn range_to_loop(&mut self, cx: &mut Context<Self>) {
        let Some(range) = self.range_for_action() else {
            return;
        };
        self.loop_range = LoopRange::new(range.start, range.end);
        self.sync_loop_clock();
        // Den Schalter hält die Shell, sie schaltet die Zeitleiste mit ein.
        if !self.looping {
            cx.emit(TimelineEvent::ToggleLoop);
        }
        cx.notify();
    }

    /// Fügt einen kopierten Bereich am Abspielkopf ein.
    pub(super) fn paste_time_range(&mut self, track: Option<TrackId>, cx: &mut Context<Self>) {
        let mut counter = (*self.project).clone();
        let change = paste_range_in(
            &self.ops,
            &self.families(),
            &self.clipboard,
            self.playhead,
            self.snap,
            track,
            &mut || counter.next_clip_id(),
        );
        match change {
            Ok(Some(change)) => {
                let ids = change.edit.new_clip_ids();
                let range = (self.tool == Tool::TimeRange)
                    .then(|| family::visible(&self.ops, change.range));
                self.emit_group_edit(change.edit, cx);
                // Mit dem Werkzeug Zeitbereich liegt er auf dem Eingefügten, sonst sind die
                // neuen Clips gewählt.
                match range {
                    Some(range) => {
                        self.selection.clear();
                        cx.emit(TimelineEvent::Select(None));
                        self.time_range = Some(range);
                    }
                    None => self.select_clips(&ids, cx),
                }
            }
            Ok(None) => {}
            Err(refusal) => cx.emit(TimelineEvent::Status(refusal.message())),
        }
        cx.notify();
    }

    /// Die Flächen des Bereichs ab `start`, um `shift` Spuren versetzt, je Spurzeile.
    fn range_rects_at(&self, range: &TimeRange, start: Tick, shift: isize) -> Vec<Rect> {
        let x0 = self.viewport.tick_to_x(start) as f32;
        let end = Tick(start.0.saturating_add(range.length().0));
        let x1 = self.viewport.tick_to_x(end) as f32;
        let rows = range_tracks(&self.project);
        range
            .tracks
            .iter()
            .filter_map(|id| {
                let row = rows.iter().position(|t| t == id)?;
                let target = rows.get(row.checked_add_signed(shift)?)?;
                let index = self.project.tracks.iter().position(|t| t.id == *target)?;
                let top = self.header_h() + row_top(index, &*self.rows, self.scroll_y);
                Some(Rect::new(x0, top, x1 - x0, (&*self.rows).height(index)))
            })
            .collect()
    }

    /// Die Flächen des Bereichs für das Zeichnen.
    pub(super) fn range_rects(&self) -> Vec<Rect> {
        self.time_range
            .as_ref()
            .map_or_else(Vec::new, |r| self.range_rects_at(r, r.start, 0))
    }

    /// Die Flächen am Ziel eines laufenden Verschiebens.
    pub(super) fn range_ghost_rects(&self) -> Vec<Rect> {
        match (&self.range_drag, &self.time_range) {
            (
                Some(RangeDrag::Move {
                    active: true,
                    start,
                    shift,
                    ..
                }),
                Some(range),
            ) => self.range_rects_at(range, *start, *shift),
            _ => Vec::new(),
        }
    }

    /// Ein Eintrag des Menüs eines Bereichs.
    fn on_range_menu(&mut self, item: RangeMenuItem, cx: &mut Context<Self>) {
        self.menu = None;
        match item {
            RangeMenuItem::Cut => {
                self.range_cut(cx);
            }
            RangeMenuItem::Copy => {
                self.range_copy();
            }
            RangeMenuItem::Paste => cx.emit(TimelineEvent::PasteRequest),
            RangeMenuItem::Duplicate => {
                self.range_duplicate(cx);
            }
            RangeMenuItem::Split => {
                self.range_split(cx);
            }
            RangeMenuItem::Loop => self.range_to_loop(cx),
            RangeMenuItem::Delete => {
                self.range_delete(cx);
            }
        }
        cx.notify();
    }

    /// Das Kontextmenü eines Bereichs.
    pub(super) fn render_range_menu(
        &self,
        at: Point<Pixels>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let t = self.theme;
        let mut menu = div()
            .debug_selector(|| "range-menu".into())
            .min_w(px(CLIP_MENU_W))
            .whitespace_nowrap()
            .py(px(4.0))
            .bg(Hsla::from(t.panel))
            .border_1()
            .border_color(Hsla::from(t.border_strong))
            .rounded(px(6.0))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        let items = RangeMenuItem::ALL
            .into_iter()
            .filter(|i| *i != RangeMenuItem::Paste || !self.clipboard.is_empty());
        for (ix, item) in items.enumerate() {
            menu = menu.child(
                div()
                    .id(("range-menu", ix))
                    .flex()
                    .items_center()
                    .h(px(MENU_ROW_H))
                    .px(px(10.0))
                    .text_size(px(FONT_LABEL))
                    .text_color(Hsla::from(t.text))
                    .hover(|s| s.bg(Hsla::from(t.control)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.on_range_menu(item, cx);
                        }),
                    )
                    .child(
                        div()
                            .debug_selector(|| format!("range-menu-{ix}"))
                            .flex_none()
                            .child(item.label()),
                    ),
            );
        }
        menu_at(at, menu)
    }
}

/// Ein Eintrag des Menüs eines Bereichs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RangeMenuItem {
    Cut,
    Copy,
    Paste,
    Duplicate,
    Split,
    Loop,
    Delete,
}

impl RangeMenuItem {
    const ALL: [Self; 7] = [
        Self::Cut,
        Self::Copy,
        Self::Paste,
        Self::Duplicate,
        Self::Split,
        Self::Loop,
        Self::Delete,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Cut => SongKey::Cut.t(),
            Self::Copy => SongKey::Copy2.t(),
            Self::Paste => SongKey::PasteAtPlayhead.t(),
            Self::Duplicate => SongKey::Duplicate.t(),
            Self::Split => SongKey::SplitAtEdges.t(),
            Self::Loop => SongKey::RangeAsLoop.t(),
            Self::Delete => SongKey::Delete.t(),
        }
    }
}
