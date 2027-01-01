//! Wie die Song Seite die Klicks auf die Plätze der Spurzeilen umsetzt ([`SlotHost`]): mit
//! denselben Menüs, Fenstern und Edits für alle Ansichten.

use gpui::{Context, Pixels, Point, Window};
use rustdaw_model::TrackId;

use crate::fxdrop::{FxDrag, FxTarget};
use crate::pages::song::SongEvent;
use crate::pages::song::SongPage;
use crate::popup::effect_logic::InsertOwner;
use crate::song::inserts::{self, ChipAction};
use crate::song::sends::Rect;
use crate::song::slot_widgets::SlotHost;

impl SlotHost for SongPage {
    fn drop_fx(&mut self, target: FxTarget, drag: &FxDrag, copy: bool, cx: &mut Context<Self>) {
        cx.emit(SongEvent::FxDrop {
            target,
            drag: drag.clone(),
            copy,
        });
    }

    fn open_insert_effect(
        &mut self,
        track: TrackId,
        slot: usize,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_effect(track, slot, cx);
    }

    fn open_insert_menu_at(
        &mut self,
        track: TrackId,
        slot: usize,
        at: Point<Pixels>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_insert_menu(track, slot, at, cx);
    }

    fn open_insert_context(
        &mut self,
        track: TrackId,
        slot: usize,
        at: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let owner = InsertOwner::Track(track);
        cx.emit(SongEvent::InsertContext { owner, slot, at });
    }

    fn insert_slot_action(
        &mut self,
        track: TrackId,
        slot: usize,
        action: ChipAction,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(edit) = inserts::action_edit(&self.project, track, slot, action) {
            self.close_insert_menu(cx);
            self.apply_insert(edit, cx);
        }
    }

    fn open_send_window(
        &mut self,
        track: TrackId,
        slot: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_send_popup(track, slot, window, cx);
    }

    fn open_send_menu_at(
        &mut self,
        track: TrackId,
        slot: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let at = Rect {
            x: f32::from(at.x),
            y: f32::from(at.y),
            w: 0.0,
            h: 0.0,
        };
        self.open_send_chip_menu(track, slot, at, window, cx);
    }

    fn open_send_add(
        &mut self,
        track: TrackId,
        slot: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let at = Rect {
            x: f32::from(at.x),
            y: f32::from(at.y),
            w: 0.0,
            h: 0.0,
        };
        self.open_send_menu(track, slot, at, window, cx);
    }

    fn remove_send(&mut self, track: TrackId, slot: usize, cx: &mut Context<Self>) {
        self.remove_send_slot(track, slot, cx);
    }
}
