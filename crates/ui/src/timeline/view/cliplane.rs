//! Automation im Clip in der Ansicht (ADR 0089): die Wahl des Ziels und wo die Kurve eines
//! Clips liegt. Gezogen, gelöscht und gebogen wird mit den Handgriffen der Spur Lanes (siehe
//! [`super::autolane`]), die Regeln stehen ohne gpui in [`crate::timeline::clip_lane`].

use super::autolane::LaneRow;
use super::*;
use crate::i18n::SongKey;
use crate::timeline::autolane as lane_logic;
use crate::timeline::clip_lane::{
    add_edit, choices, clip_of, commit, has, plot, remove_edit, view_of,
};
use crate::timeline::edit::grab_zone;
use crate::timeline::lane_target::{LaneOwner, MenuEntry};
use rustdaw_model::{AutoLane, AutoTarget};

/// Breite des Menüs der Ziele.
const AUTO_MENU_W: f32 = 196.0;
/// Größte Höhe des Menüs, lange Parameterlisten rollen.
const AUTO_MENU_H: f32 = 360.0;

impl TimelineView {
    /// Die offene Kurve des Clips bei `(x, y)` als Zeile wie die einer Spur Lane.
    pub(super) fn clip_lane_at(&self, x: f32, y: f32) -> Option<LaneRow> {
        let hit = hit_test_in(
            &self.project,
            &self.viewport,
            self.header_h(),
            &*self.rows,
            self.scroll_y,
            x,
            y,
        );
        let Hit::Clip { track, clip } = hit else {
            return None;
        };
        let target = *self.clip_lanes.get(&clip)?;
        let (top, h, rect) = self.clip_plot(clip)?;
        if y < top {
            return None;
        }
        let found = placement_of(&self.project, clip)?.clip;
        let lane = view_of(&found, track, target)?;
        // Neben Punkt und Kurve gehören die Ränder weiter dem Clip: Trimmen und Schleifengriff.
        let near_edge = grab_zone(rect, x) != GrabZone::Body;
        let on_curve =
            lane_logic::hit(&lane, &self.viewport, h, x, y - top) != lane_logic::Hit::None;
        (on_curve || !near_edge).then_some(LaneRow {
            top,
            h,
            lane: Some(lane),
            owner: Some(LaneOwner::Track(track)),
        })
    }

    /// Obere Kante, Höhe und Rechteck der Kurve des Clips.
    pub(super) fn clip_plot(&self, clip: ClipId) -> Option<(f32, f32, Rect)> {
        let index =
            (self.project.tracks.iter()).position(|t| t.clips.iter().any(|c| c.id == clip))?;
        let mut clips = self.project.tracks.get(index)?.clips.iter();
        let found = clips.find(|c| c.id == clip)?;
        let top = self.header_h() + row_top(index, &*self.rows, self.scroll_y);
        let area = plot(clip_rect(
            found,
            &self.viewport,
            top,
            (&*self.rows).height(index),
        ));
        Some((area.y, area.h, area))
    }

    /// Die Lane mit der Kennung `lane`: die einer Zeile oder die offene eines Clips.
    pub(super) fn lane_by_id(&self, lane: LaneId) -> Option<AutoLane> {
        if let Some(clip) = clip_of(lane) {
            let target = *self.clip_lanes.get(&clip)?;
            let place = placement_of(&self.project, clip)?;
            return view_of(&place.clip, place.track, target);
        }
        (self.project.tracks.iter())
            .filter(|t| self.is_lane_track(t.id))
            .flat_map(|t| &t.lanes)
            .find(|l| l.id == lane)
            .cloned()
    }

    /// Übernimmt eine bearbeitete Ansichts Lane, ein Schritt.
    pub(super) fn commit_clip_lane(&mut self, view: &AutoLane, cx: &mut Context<Self>) {
        if let Some(edit) = commit(&self.project, view) {
            self.emit_edit(edit, cx);
        }
    }

    /// "Lane entfernen" für die offene Kurve des Clips.
    pub(super) fn remove_clip_lane(&mut self, clip: ClipId, cx: &mut Context<Self>) {
        let Some(target) = self.clip_lanes.remove(&clip) else {
            return;
        };
        self.lane_sel = None;
        if let Some(edit) = remove_edit(&self.project, clip, target) {
            self.emit_edit(edit, cx);
        }
        cx.notify();
    }

    /// Die Zeile der offenen Kurve, wenn `(x, y)` auf ihrem Punkt oder ihrer Linie liegt: dort
    /// gehört der Rechtsklick ihr, daneben dem Clip.
    pub(super) fn clip_curve_at(&self, x: f32, y: f32) -> Option<LaneRow> {
        let row = self.clip_lane_at(x, y)?;
        let lane = row.lane.as_ref()?;
        let hit = lane_logic::hit(lane, &self.viewport, row.h, x, y - row.top);
        (hit != lane_logic::Hit::None).then_some(row)
    }

    /// Wählt ein Ziel: legt die Lane an, wenn der Clip sie noch nicht hat, und öffnet sie.
    fn show_clip_lane(&mut self, clip: ClipId, target: AutoTarget, cx: &mut Context<Self>) {
        self.menu = None;
        self.clip_lanes.insert(clip, target);
        self.lane_sel = None;
        if !has(&self.project, clip, target)
            && let Some(edit) = add_edit(&self.project, clip, target)
        {
            self.emit_edit(edit, cx);
        }
        cx.notify();
    }

    fn automation_row(
        &self,
        id: String,
        text: String,
        action: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let t = self.theme;
        let selector = id.clone();
        div()
            .id(gpui::SharedString::from(id))
            .debug_selector(move || selector.clone())
            .flex()
            .flex_none()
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
                    action(this, cx);
                    cx.notify();
                }),
            )
            .child(text)
            .into_any_element()
    }

    /// Das Menü "Automation im Clip": Lautstärke, Pan und die Inserts, `group` öffnet die
    /// Parameter eines Inserts.
    pub(super) fn render_automation_menu(
        &self,
        at: Point<Pixels>,
        clip: ClipId,
        group: Option<usize>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let t = self.theme;
        let entries = placement_of(&self.project, clip)
            .map(|p| choices(&self.project, &self.plugin_params, p.track))
            .unwrap_or_default();
        let entries = match group.and_then(|g| entries.get(g)) {
            Some(MenuEntry::Group { children, .. }) => children.clone(),
            _ => entries,
        };
        let shown = self.clip_lanes.get(&clip).copied();
        let mut list = div()
            .id("clip-auto-list")
            .flex()
            .flex_col()
            .w(px(AUTO_MENU_W))
            .max_h(px(AUTO_MENU_H))
            .overflow_y_scroll()
            .whitespace_nowrap();
        if group.is_some() {
            let back = move |this: &mut Self, _: &mut Context<Self>| {
                this.open_automation_menu(at, clip, None);
            };
            list = list.child(self.automation_row(
                "clip-auto-back".into(),
                SongKey::BackArrow.t().into(),
                back,
                cx,
            ));
        }
        for (ix, entry) in entries.into_iter().enumerate() {
            let id = format!("clip-auto-{ix}");
            list = list.child(match entry {
                MenuEntry::Target { label, target, .. } => {
                    let mark = if has(&self.project, clip, target) {
                        "\u{2713} "
                    } else {
                        "    "
                    };
                    let pick = move |this: &mut Self, cx: &mut Context<Self>| {
                        this.show_clip_lane(clip, target, cx);
                    };
                    self.automation_row(id, format!("{mark}{label}"), pick, cx)
                }
                MenuEntry::Group { label, .. } => {
                    let open = move |this: &mut Self, _: &mut Context<Self>| {
                        this.open_automation_menu(at, clip, Some(ix));
                    };
                    self.automation_row(id, format!("    {label} \u{203a}"), open, cx)
                }
            });
        }
        if group.is_none() && shown.is_some() {
            let hide = move |this: &mut Self, _: &mut Context<Self>| {
                this.menu = None;
                this.clip_lanes.remove(&clip);
                this.lane_sel = None;
            };
            let remove = move |this: &mut Self, cx: &mut Context<Self>| {
                this.menu = None;
                this.remove_clip_lane(clip, cx);
            };
            list = list
                .child(self.automation_row(
                    "clip-auto-hide".into(),
                    SongKey::Hide.t().into(),
                    hide,
                    cx,
                ))
                .child(self.automation_row(
                    "clip-auto-remove".into(),
                    SongKey::RemoveLane.t().into(),
                    remove,
                    cx,
                ));
        }
        let panel = div()
            .py(px(4.0))
            .bg(Hsla::from(t.panel))
            .border_1()
            .border_color(Hsla::from(t.border_strong))
            .rounded(px(6.0))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(list);
        menu_at(at, panel)
    }

    /// Öffnet die Wahl des Ziels bei `at`.
    pub(super) fn open_automation_menu(
        &mut self,
        at: Point<Pixels>,
        clip: ClipId,
        group: Option<usize>,
    ) {
        self.menu = Some(Menu {
            at,
            target: MenuTarget::ClipAutomation { clip, group },
        });
    }
}
