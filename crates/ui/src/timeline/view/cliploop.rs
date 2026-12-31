//! Schleifengriff, Stumm und "Schleife aufheben" in der Ansicht (ADR 0087). Die Regeln selbst
//! stehen ohne gpui in [`crate::timeline::cliploop`].

use super::*;
use crate::timeline::cliploop::{all_muted, any_looped, mute_edit, unloop_edit};

impl TimelineView {
    /// Merkt, ob der Zeiger auf einem Schleifengriff steht. `true`, wenn sich das geändert hat.
    pub(super) fn update_loop_hover(&mut self, x: f32, y: f32) -> bool {
        let on = self.tool == Tool::Select
            && clip_zone_in(
                &self.project,
                &self.viewport,
                self.header_h(),
                &*self.rows,
                self.scroll_y,
                x,
                y,
            )
            .is_some_and(|(_, _, zone)| zone == GrabZone::LoopEdge);
        std::mem::replace(&mut self.hover_loop, on) != on
    }

    /// Ob der Mauszeiger der Schleife gilt: am Griff oder während seines Zugs. Der Blendengriff
    /// in der Ecke geht vor.
    pub(super) fn loop_cursor(&self) -> bool {
        match self.drag.zone() {
            Some(zone) => zone == GrabZone::LoopEdge,
            None => self.hover_loop && !self.hover_fade && self.fade_drag.is_none(),
        }
    }

    /// Setzt "Stumm" (oder "Stumm aufheben") und bei einer Schleife "Schleife aufheben" hinter
    /// "Duplizieren" ins Menü von `clip`. Beide gelten der Auswahl.
    pub(super) fn add_loop_items(&self, clip: ClipId, items: &mut Vec<ClipMenuItem>) {
        let targets = self.targets_of(clip);
        let mut extra = vec![if all_muted(&self.project, &targets) {
            ClipMenuItem::Unmute
        } else {
            ClipMenuItem::Mute
        }];
        if any_looped(&self.project, &targets) {
            extra.push(ClipMenuItem::Unloop);
        }
        let at = items
            .iter()
            .position(|i| *i == ClipMenuItem::Duplicate)
            .map_or(items.len(), |i| i + 1);
        items.splice(at..at, extra);
    }

    /// Schaltet `ids` stumm oder wieder laut, als ein Schritt.
    pub(super) fn set_muted(&mut self, ids: &[ClipId], muted: bool, cx: &mut Context<Self>) {
        if let Some(edit) = mute_edit(&self.project, ids, muted) {
            self.emit_group_edit(edit, cx);
        }
        cx.notify();
    }

    /// Kürzel "0": schaltet die gewählten Clips stumm, sind schon alle stumm, wieder laut.
    pub(super) fn toggle_mute_selected(&mut self, cx: &mut Context<Self>) {
        let ids = self.selection.ids().to_vec();
        let muted = !all_muted(&self.project, &ids);
        self.set_muted(&ids, muted, cx);
    }

    /// Hebt die Schleife von `ids` auf, als ein Schritt.
    pub(super) fn unloop(&mut self, ids: &[ClipId], cx: &mut Context<Self>) {
        if let Some(edit) = unloop_edit(&self.project, ids) {
            self.emit_group_edit(edit, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui::test]
    fn the_menu_mutes_and_unloops_the_selection(cx: &mut gpui::TestAppContext) {
        let mut project = crate::song::demo::demo_project();
        let clip = &mut project.tracks[0].clips[0];
        clip.loop_len = Some(Tick(clip.length.0 / 2));
        let (track, clip) = (project.tracks[0].id, project.tracks[0].clips[0].id);
        let project = Arc::new(project);
        let (view, cx) = cx.add_window_view(|_, _| TimelineView::new(project, Theme::dark()));
        view.update(cx, |view, cx| {
            view.select_and_emit(track, clip, cx);
            let mut items = vec![ClipMenuItem::Duplicate, ClipMenuItem::Delete];
            view.add_loop_items(clip, &mut items);
            assert_eq!(
                items,
                [
                    ClipMenuItem::Duplicate,
                    ClipMenuItem::Mute,
                    ClipMenuItem::Unloop,
                    ClipMenuItem::Delete
                ]
            );
            view.toggle_mute_selected(cx);
            view.unloop(&[clip], cx);
            let found = placement_of(&view.project, clip).expect("Clip").clip;
            assert!(found.muted && found.loop_len.is_none());
            let mut items = vec![ClipMenuItem::Duplicate];
            view.add_loop_items(clip, &mut items);
            assert_eq!(items, [ClipMenuItem::Duplicate, ClipMenuItem::Unmute]);
            view.toggle_mute_selected(cx);
            assert!(!placement_of(&view.project, clip).expect("Clip").clip.muted);
        });
    }
}
