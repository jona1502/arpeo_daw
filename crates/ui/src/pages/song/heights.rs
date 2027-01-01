//! Zeilenhöhen je Spur ziehen, zurücksetzen und merken (ADR 0094). Die Höhen stehen in
//! [`Collapsed`], aus der Spurliste und Zeitleiste ihr Layout bauen.

use super::*;
use crate::design::{TRACK_BIG_ROW_H, TRACK_ROW_H, TRACK_TALL_ROW_H};
use crate::song::row_grip::{GRIP_ABOVE, GRIP_H, grip};
use crate::song::row_size::{RowSizes, snap_height};
use crate::song::slot_choice::SlotChoices;
use crate::song::track_layout::LAYER_ROW_H;
use crate::song::track_list::{ListRow, list_rows_with};
use crate::timeline::rows::RowHeights;

/// Die Höhen, an denen der Zug sanft einrastet. Eingeklappt (28) zählt nicht dazu, sonst wäre
/// das Minimum nicht zu erreichen.
const MARKS: [f32; 4] = [TRACK_ROW_H, LAYER_ROW_H, TRACK_BIG_ROW_H, TRACK_TALL_ROW_H];

/// Ein laufender Zug an der Unterkante einer Zeile.
pub(super) struct HeightDrag {
    /// Die Spur, `None` ist der Master.
    owner: Option<TrackId>,
    start_y: f32,
    start_h: f32,
    /// Oberkante der Zeile ab der Master Zeile: dort bleibt sie beim Ziehen, auch wenn der
    /// Master mitwächst.
    anchor: Option<f32>,
    /// Höhen und Einklappen vor dem Zug, jede Bewegung rechnet von hier.
    before: Collapsed,
    master_collapsed: bool,
    moved: bool,
}

impl SongPage {
    /// Maustaste auf der Greifzone bei `y`: ein Doppelklick setzt die übliche Höhe, sonst
    /// beginnt ein Zug. `all` (Umschalt) gilt für alle Spuren.
    pub(crate) fn row_grip_down(
        &mut self,
        owner: Option<TrackId>,
        y: f32,
        clicks: usize,
        all: bool,
        cx: &mut Context<Self>,
    ) {
        if self.compact {
            return;
        }
        if clicks >= 2 {
            self.cancel_height_drag(cx);
            self.reset_height(owner, all, cx);
            return;
        }
        let start_h = match owner {
            Some(id) => self.collapsed.row_h(id),
            None => self.master_height(),
        };
        let anchor = owner.and_then(|id| {
            let index = row_index(&self.project, &self.lanes_shown, id)?;
            let rows = row_layout(&self.project, &self.collapsed, &self.lanes_shown);
            Some(self.master_height() + (&rows).top(index) - self.scroll.y())
        });
        self.drag = None;
        self.height_drag = Some(HeightDrag {
            owner,
            start_y: y,
            start_h,
            anchor,
            before: self.collapsed.clone(),
            master_collapsed: self.master.collapsed,
            moved: false,
        });
        cx.notify();
    }

    /// Die Maus bewegt sich während eines Zugs.
    pub(crate) fn height_drag_move(
        &mut self,
        y: f32,
        all: bool,
        pressed: bool,
        cx: &mut Context<Self>,
    ) {
        if !pressed {
            self.height_drag_end(cx);
            return;
        }
        let Some(drag) = &mut self.height_drag else {
            return;
        };
        let dy = y - drag.start_y;
        // Ein bloßer Klick ändert nichts, auch keine eingeklappte Spur.
        if !dy.is_finite() || (!drag.moved && dy.abs() < 1.0) {
            return;
        }
        drag.moved = true;
        let height = snap_height(drag.start_h + dy, &MARKS);
        let (owner, anchor) = (drag.owner, drag.anchor);
        let mut collapsed = drag.before.clone();
        let mut master_collapsed = drag.master_collapsed;
        if all {
            collapsed.set_all_heights(&self.project, Some(height));
            master_collapsed = false;
        } else {
            collapsed.set_height(owner, Some(height));
            if owner.is_none() {
                master_collapsed = false;
            }
        }
        self.apply_heights(collapsed, master_collapsed, owner, anchor, cx);
    }

    /// Beendet den Zug und meldet geänderte Höhen.
    pub(crate) fn height_drag_end(&mut self, cx: &mut Context<Self>) {
        let Some(drag) = self.height_drag.take() else {
            return;
        };
        self.release_scroll(cx);
        self.report_heights(drag.before.sizes(), cx);
        cx.notify();
    }

    /// Bricht einen Zug ab, die Höhen bleiben, wie sie sind.
    pub(super) fn cancel_height_drag(&mut self, cx: &mut Context<Self>) {
        if self.height_drag.take().is_some() {
            self.release_scroll(cx);
            cx.notify();
        }
    }

    /// Setzt die übliche Höhe und klappt auf, `all` für alle Spuren und den Master.
    pub fn reset_height(&mut self, owner: Option<TrackId>, all: bool, cx: &mut Context<Self>) {
        let before = self.collapsed.sizes().clone();
        let mut collapsed = self.collapsed.clone();
        let mut master_collapsed = self.master.collapsed;
        if all {
            collapsed.set_all_heights(&self.project, None);
            master_collapsed = false;
        } else {
            collapsed.set_height(owner, None);
            if owner.is_none() {
                master_collapsed = false;
            }
        }
        self.apply_heights(collapsed, master_collapsed, owner, None, cx);
        self.release_scroll(cx);
        self.report_heights(&before, cx);
    }

    /// Die gezogenen Höhen und die Wahl der Plätze je Zeile zum Merken, siehe
    /// [`RowSizes::encode`] und [`SlotChoices::encode`].
    pub fn row_heights_spec(&self) -> String {
        let sizes = self.collapsed.sizes().encode(&self.project);
        let choices = self.collapsed.choices().encode(&self.project);
        match (sizes.is_empty(), choices.is_empty()) {
            (false, false) => format!("{sizes},{choices}"),
            (false, true) => sizes,
            _ => choices,
        }
    }

    /// Übernimmt gemerkte Höhen, etwa nach dem Öffnen. Meldet nichts.
    pub fn set_row_heights(&mut self, spec: &str, cx: &mut Context<Self>) {
        self.cancel_height_drag(cx);
        self.collapsed.set_sizes(RowSizes::decode(spec));
        self.collapsed.set_choices(SlotChoices::decode(spec));
        self.refresh_lane_rows(cx);
        cx.notify();
    }

    fn report_heights(&mut self, before: &RowSizes, cx: &mut Context<Self>) {
        if self.collapsed.sizes() != before {
            cx.emit(SongEvent::RowHeights);
        }
    }

    fn release_scroll(&mut self, cx: &mut Context<Self>) {
        self.timeline
            .update(cx, |timeline, cx| timeline.set_scroll_hold(None, cx));
        let y = self.timeline.read(cx).scroll_y();
        self.scroll.from_timeline(y);
    }

    /// Übernimmt neue Höhen. Die Zeile bei `anchor` bleibt an ihrer Stelle, auch wenn Zeilen
    /// darüber wachsen oder die Liste kürzer wird.
    fn apply_heights(
        &mut self,
        collapsed: Collapsed,
        master_collapsed: bool,
        owner: Option<TrackId>,
        anchor: Option<f32>,
        cx: &mut Context<Self>,
    ) {
        if collapsed == self.collapsed && master_collapsed == self.master.collapsed {
            return;
        }
        let folded =
            !collapsed.same_folds(&self.collapsed) || master_collapsed != self.master.collapsed;
        self.collapsed = collapsed;
        self.master.collapsed = master_collapsed;
        let index = owner.and_then(|id| row_index(&self.project, &self.lanes_shown, id));
        let want = match (index, anchor) {
            (Some(index), Some(anchor)) => {
                let rows = row_layout(&self.project, &self.collapsed, &self.lanes_shown);
                (self.master_height() + (&rows).top(index) - anchor).max(0.0)
            }
            _ => self.scroll.y(),
        };
        self.timeline
            .update(cx, |timeline, cx| timeline.set_scroll_hold(Some(want), cx));
        // Nur das Einklappen ändert, was die Zeitleiste zeigt, sonst reichen die Höhen: so
        // bleibt das Ziehen auch mit vielen Spuren flüssig.
        if folded {
            self.refresh_lane_rows(cx);
        } else {
            let master = self.master_height();
            self.timeline
                .update(cx, |timeline, cx| timeline.set_master_lane_h(master, cx));
            self.sync_rows(cx);
        }
        self.timeline
            .update(cx, |timeline, cx| timeline.set_scroll_y(want, cx));
        let y = self.timeline.read(cx).scroll_y();
        self.scroll.from_timeline(y);
        cx.notify();
    }

    /// Die Zeile, an der gerade gezogen wird.
    fn dragged_row(&self) -> Option<Option<TrackId>> {
        self.height_drag.as_ref().map(|d| d.owner)
    }

    /// Die Greifzonen der sichtbaren Spurzeilen, `offset` ist der Versatz der Zeilen nach
    /// oben im Elternelement.
    pub(super) fn row_grips(
        &self,
        prefix: &str,
        offset: f32,
        view_h: f32,
        cx: &mut Context<Self>,
    ) -> Vec<gpui::Stateful<gpui::Div>> {
        if self.compact || self.collapsed.is_slim() {
            return Vec::new();
        }
        let theme = self.theme;
        let dragged = self.dragged_row();
        let scroll = self.scroll.y();
        let rows = row_layout(&self.project, &self.collapsed, &self.lanes_shown);
        list_rows_with(&self.project, &self.lanes_shown)
            .into_iter()
            .enumerate()
            .filter_map(|(index, row)| {
                let ListRow::Track(track) = row else {
                    return None;
                };
                let bottom = (&rows).top(index) + (&rows).height(index);
                let seen = bottom - scroll;
                if !(-GRIP_H..=view_h + GRIP_H).contains(&seen) {
                    return None;
                }
                let id = track.id;
                Some(grip(
                    format!("{prefix}-{}", id.0),
                    Some(id),
                    bottom - offset - GRIP_ABOVE,
                    dragged == Some(Some(id)),
                    &theme,
                    cx,
                ))
            })
            .collect()
    }

    /// Die Greifzone am unteren Rand der Master Zeile, oben im Elternelement bei `bottom`.
    pub(super) fn master_grip(
        &self,
        selector: &str,
        bottom: f32,
        cx: &mut Context<Self>,
    ) -> Option<gpui::Stateful<gpui::Div>> {
        (!self.compact && !self.collapsed.is_slim() && self.master_shown()).then(|| {
            grip(
                selector.to_owned(),
                None,
                bottom - GRIP_H,
                self.dragged_row() == Some(None),
                &self.theme,
                cx,
            )
        })
    }
}
