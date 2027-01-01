//! Warp Marker in der Ansicht (ADR 0090): Griffe im oberen Streifen des Clips, Ziehen mit
//! Vorschau, Kontextmenüs. Die Regeln stehen ohne gpui in [`crate::timeline::warpmarkers`].

use crate::i18n::SongKey;
use std::collections::HashMap;

use rustdaw_model::{ClipContent, WarpMarker};

use super::*;
use crate::song::warp_curve::{markers_of, source_at_tick, tick_at_source};
use crate::timeline::edit::DRAG_THRESHOLD_PX;
use crate::timeline::warpmarkers::{GRAB_PX, STRIP, WarpRequest, handle_x, handles, move_bounds};

/// Breite der Untermenüs.
const WARP_MENU_W: f32 = 230.0;

/// Ein laufender Zug an einem Marker.
pub(super) struct WarpDrag {
    clip: ClipId,
    index: usize,
    /// Tick der Zeitleiste minus Inhaltszeit im gegriffenen Durchlauf.
    shift: i64,
    /// Zeiger minus Marker beim Anfassen, in Ticks.
    grab: f64,
    down_x: f32,
    active: bool,
    markers: Vec<WarpMarker>,
}

/// Ein Eintrag der Warp Menüs.
#[derive(Clone, Copy)]
enum WarpItem {
    Hide,
    Quantize,
    Delete(usize),
    Clear,
}

impl TimelineView {
    /// Zeigt die Warp Marker von `clip` oder blendet sie aus.
    pub(super) fn show_warp(&mut self, clip: ClipId, on: bool, cx: &mut Context<Self>) {
        let changed = if on {
            self.warp_shown.insert(clip)
        } else {
            self.warp_shown.remove(&clip)
        };
        if changed {
            cx.emit(TimelineEvent::WarpShown(!self.warp_shown.is_empty()));
            cx.notify();
        }
    }

    /// Clip und Rechteck eines Clips, dessen Marker gezeigt werden.
    fn warp_clip(&self, clip: ClipId) -> Option<(Clip, Rect)> {
        if !self.warp_shown.contains(&clip) {
            return None;
        }
        let index =
            (self.project.tracks.iter()).position(|t| t.clips.iter().any(|c| c.id == clip))?;
        let found = placement_of(&self.project, clip)?.clip;
        let top = self.header_h() + row_top(index, &*self.rows, self.scroll_y);
        let rect = clip_rect(&found, &self.viewport, top, (&*self.rows).height(index));
        Some((found, rect))
    }

    /// Der Griff unter `(x, y)`: Index des Markers und sein Tick auf der Zeitleiste.
    pub(super) fn warp_handle_at(&self, clip: ClipId, x: f32, y: f32) -> Option<(usize, Tick)> {
        let (found, rect) = self.warp_clip(clip)?;
        if y < rect.y || y >= rect.y + STRIP {
            return None;
        }
        handles(&found)
            .into_iter()
            .map(|(i, tick)| {
                let at = handle_x(rect, self.viewport.tick_to_x(tick) as f32);
                ((at - x).abs(), i, tick)
            })
            .filter(|(d, ..)| *d <= GRAB_PX)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, i, tick)| (i, tick))
    }

    /// Linksklick auf einen Clip mit gezeigten Markern. `true`, wenn er ihnen gehört: ein Griff
    /// beginnt den Zug, ein Doppelklick in den oberen Streifen setzt einen Marker.
    pub(super) fn warp_down(
        &mut self,
        track: TrackId,
        clip: ClipId,
        x: f32,
        y: f32,
        clicks: usize,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some((found, rect)) = self.warp_clip(clip) else {
            return false;
        };
        if y < rect.y || y >= rect.y + STRIP {
            return false;
        }
        if let Some((index, tick)) = self.warp_handle_at(clip, x, y) {
            let Some(markers) = markers_of(&found) else {
                return false;
            };
            let content = markers.get(index).map_or(0, |m| m.tick.0);
            self.warp_drag = Some(WarpDrag {
                clip,
                index,
                shift: tick.0 as i64 - content as i64,
                grab: self.viewport.x_to_tick_f64(f64::from(x)) - tick.0 as f64,
                down_x: x,
                active: false,
                markers: markers.to_vec(),
            });
            self.click_on_up = None;
            self.select_down(clip, false, cx);
            self.click_on_up = None;
            return true;
        }
        // Blendengriffe in den Ecken gehen vor.
        if clicks < 2 || self.fade_hit(clip, x, y).is_some() {
            return false;
        }
        self.select_and_emit(track, clip, cx);
        let raw = self.viewport.x_to_tick(f64::from(x));
        let radius = magnet_radius(self.viewport.px_per_tick());
        let near = (self.transient_map.clip(clip).iter())
            .copied()
            .min_by_key(|t| t.0.abs_diff(raw.0))
            .filter(|t| t.0.abs_diff(raw.0) <= radius);
        let at = near.unwrap_or(raw);
        if at < found.start || at > found.end() {
            return true;
        }
        let tick = found.content_position(at.saturating_sub(found.start));
        self.drag.cancel();
        cx.emit(TimelineEvent::Warp(WarpRequest::Add {
            clip,
            tick,
            source: None,
        }));
        true
    }

    pub(super) fn warp_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        if event.pressed_button != Some(MouseButton::Left) {
            self.warp_drag = None;
            cx.notify();
            return;
        }
        let (x, _) = self.local(event.position);
        let pointer = self.viewport.x_to_tick_f64(f64::from(x));
        let snap = self.edit_mode.clip_snap(self.snap, event.modifiers.alt);
        let Some(drag) = self.warp_drag.as_mut() else {
            return;
        };
        if !drag.active && (x - drag.down_x).abs() < DRAG_THRESHOLD_PX {
            return;
        }
        drag.active = true;
        let Some(found) = placement_of(&self.project, drag.clip).map(|p| p.clip) else {
            return;
        };
        let Some((lo, hi)) =
            move_bounds(&found, &drag.markers, drag.index, &self.project.tempo_map)
        else {
            return;
        };
        // `as` sättigt.
        let wanted = Tick((pointer - drag.grab).round().max(0.0) as u64);
        let snapped = snap_at(&self.project, snap, wanted);
        let content = (snapped.0 as i64).saturating_sub(drag.shift).max(0) as u64;
        if let Some(marker) = drag.markers.get_mut(drag.index) {
            marker.tick = Tick(content.clamp(lo.0, hi.0));
        }
        cx.notify();
    }

    /// Meldet die gezogenen Marker, gerechnet wird erst jetzt.
    pub(super) fn finish_warp_drag(&mut self, cx: &mut Context<Self>) {
        if let Some(drag) = self.warp_drag.take()
            && drag.active
        {
            cx.emit(TimelineEvent::Warp(WarpRequest::Move {
                clip: drag.clip,
                markers: drag.markers,
            }));
        }
        cx.notify();
    }

    /// Merkt, ob der Zeiger auf einem Griff steht. `true`, wenn sich das geändert hat.
    pub(super) fn update_warp_hover(&mut self, x: f32, y: f32) -> bool {
        let on = self.tool == Tool::Select
            && match hit_test_in(
                &self.project,
                &self.viewport,
                self.header_h(),
                &*self.rows,
                self.scroll_y,
                x,
                y,
            ) {
                Hit::Clip { clip, .. } => self.warp_handle_at(clip, x, y).is_some(),
                _ => false,
            };
        std::mem::replace(&mut self.hover_warp, on) != on
    }

    /// Ob der Mauszeiger einem Marker gilt.
    pub(super) fn warp_cursor(&self) -> bool {
        self.hover_warp || self.warp_drag.is_some()
    }

    /// Rechtsklick auf einen Griff öffnet dessen Menü. `true`, wenn er ihn getroffen hat.
    pub(super) fn warp_right(&mut self, x: f32, y: f32, at: Point<Pixels>) -> bool {
        let Hit::Clip { clip, .. } = hit_test_in(
            &self.project,
            &self.viewport,
            self.header_h(),
            &*self.rows,
            self.scroll_y,
            x,
            y,
        ) else {
            return false;
        };
        let Some((index, _)) = self.warp_handle_at(clip, x, y) else {
            return false;
        };
        self.menu = Some(Menu {
            at,
            target: MenuTarget::WarpMarker { clip, index },
        });
        true
    }

    /// "Warp Marker…" im Clip Menü: zeigt die Marker und öffnet das Untermenü.
    pub(super) fn open_warp_menu(
        &mut self,
        at: Point<Pixels>,
        clip: ClipId,
        cx: &mut Context<Self>,
    ) {
        self.show_warp(clip, true, cx);
        self.menu = Some(Menu {
            at,
            target: MenuTarget::Warp { clip },
        });
        cx.notify();
    }

    /// Das Projekt, wie es während eines Zugs an Markern oder am Inhalt aussieht: Wellenform
    /// und Griffe folgen schon.
    pub(super) fn warp_preview_project(&self) -> Arc<Project> {
        let dragged = self.warp_drag.as_ref().filter(|d| d.active);
        let slipped = self.content_slip.as_ref().and_then(ContentSlip::warped);
        if dragged.is_none() && slipped.is_none() {
            return self.project.clone();
        }
        let mut project = Project::clone(&self.project);
        for clip in project.tracks.iter_mut().flat_map(|t| &mut t.clips) {
            if let Some(slipped) = slipped.as_ref().filter(|s| s.id == clip.id) {
                clip.clone_from(slipped);
            } else if let Some(drag) = dragged.filter(|d| d.clip == clip.id)
                && let ClipContent::Audio { markers, .. } = &mut clip.content
            {
                markers.clone_from(&drag.markers);
            }
        }
        Arc::new(project)
    }

    /// Die Einsätze dazu: sie folgen den Markern mit dem Material.
    pub(super) fn warp_preview_transients(&self, preview: &Project) -> Arc<TransientMap> {
        if Arc::as_ptr(&self.project) == std::ptr::from_ref(preview) {
            return self.transient_map.clone();
        }
        let mut moved: HashMap<ClipId, Vec<Tick>> = HashMap::new();
        for clip in preview.tracks.iter().flat_map(|t| &t.clips) {
            let Some(before) = placement_of(&self.project, clip.id).map(|p| p.clip) else {
                continue;
            };
            let (Some(old), Some(new)) = (markers_of(&before), markers_of(clip)) else {
                continue;
            };
            if old == new {
                continue;
            }
            let ticks = (self.transient_map.clip(clip.id).iter())
                .filter_map(|&t| {
                    let content = before.content_position(t.saturating_sub(before.start)).0 as f64;
                    let source = source_at_tick(old, content)?;
                    let to = tick_at_source(new, source)? - content;
                    let at = Tick((t.0 as f64 + to).round().max(0.0) as u64);
                    (at >= clip.start && at < clip.end()).then_some(at)
                })
                .collect();
            moved.insert(clip.id, ticks);
        }
        Arc::new(self.transient_map.replaced(moved))
    }

    /// Das Untermenü "Warp Marker" (`index` `None`) oder das eines Markers.
    pub(super) fn render_warp_menu(
        &self,
        at: Point<Pixels>,
        clip: ClipId,
        index: Option<usize>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let t = self.theme;
        let has = placement_of(&self.project, clip).is_some_and(|p| markers_of(&p.clip).is_some());
        let mut rows: Vec<(&'static str, WarpItem)> = Vec::new();
        match index {
            Some(index) => rows.push((SongKey::DeleteWarpMarker.t(), WarpItem::Delete(index))),
            None => {
                rows.push((SongKey::MoveTransientsToGrid.t(), WarpItem::Quantize));
                rows.push((SongKey::HideMarkers.t(), WarpItem::Hide));
            }
        }
        if has {
            rows.push((SongKey::ClearWarpMarkers.t(), WarpItem::Clear));
        }
        let mut panel = div()
            .debug_selector(|| "warp-menu".into())
            .min_w(px(WARP_MENU_W))
            .whitespace_nowrap()
            .py(px(4.0))
            .bg(Hsla::from(t.panel))
            .border_1()
            .border_color(Hsla::from(t.border_strong))
            .rounded(px(6.0))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        for (ix, (label, item)) in rows.into_iter().enumerate() {
            panel = panel.child(
                div()
                    .id(("warp-menu", ix))
                    .debug_selector(move || format!("warp-menu-{ix}"))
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
                            this.on_warp_menu(clip, item, cx);
                        }),
                    )
                    .child(label),
            );
        }
        if index.is_none() {
            panel = panel.child(
                div()
                    .px(px(10.0))
                    .py(px(2.0))
                    .text_size(px(FONT_SMALL))
                    .text_color(Hsla::from(t.text_muted))
                    .child(SongKey::DoubleClickSetsMarker.t()),
            );
        }
        menu_at(at, panel)
    }

    fn on_warp_menu(&mut self, clip: ClipId, item: WarpItem, cx: &mut Context<Self>) {
        self.menu = None;
        let request = match item {
            WarpItem::Hide => {
                self.show_warp(clip, false, cx);
                return;
            }
            WarpItem::Quantize => WarpRequest::Quantize {
                clip,
                snap: self.snap,
            },
            WarpItem::Delete(index) => WarpRequest::Delete { clip, index },
            WarpItem::Clear => WarpRequest::Clear { clip },
        };
        cx.emit(TimelineEvent::Warp(request));
        cx.notify();
    }
}
