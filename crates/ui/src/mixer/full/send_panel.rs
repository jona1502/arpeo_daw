//! Das Send Fenster im Vollbild Mixer: dasselbe wie in der Spurliste ([`SendPopup`]) mit Ziel,
//! PRE/POST, Pegel, Pan und Mute. Jede Änderung geht als [`MixerEvent`] an die Shell.

use gpui::{
    Anchor, AnyElement, AppContext as _, Context, Entity, InteractiveElement, IntoElement,
    MouseButton, ParentElement, Pixels, Point, Styled, Subscription, Window, anchored, deferred,
    div, point, px,
};
use rustdaw_model::{Send, TrackId};

use super::view::FullMixerView;
use crate::design::{POPUP_H, POPUP_W};
use crate::layer;
use crate::mixer::view::MixerEvent;
use crate::popup::send::{SendPopup, SendPopupEvent, SendTarget};
use crate::song::sends::{Rect, popup_position, send_targets};

/// Das offene Send Fenster.
pub(super) struct SendPanel {
    track: TrackId,
    slot: usize,
    at: Point<Pixels>,
    view: Entity<SendPopup>,
    targets: Vec<SendTarget>,
    _subscription: Subscription,
}

impl FullMixerView {
    /// Die Ansicht des offenen Send Fensters.
    pub fn send_popup(&self) -> Option<Entity<SendPopup>> {
        self.send_panel.as_ref().map(|p| p.view.clone())
    }

    /// Öffnet das Send Fenster des Sends auf `slot` an der Stelle `at`.
    pub(super) fn open_send_panel(
        &mut self,
        track: TrackId,
        slot: usize,
        at: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let Some(t) = self.project().track(track) else {
            return;
        };
        let Some(send) = t.sends.get(slot).copied().filter(|s| s.target.is_some()) else {
            return;
        };
        let name = t.name.clone();
        let targets = send_targets(self.project());
        let theme = self.theme();
        let view = {
            let targets = targets.clone();
            cx.new(|cx| SendPopup::new(name, slot, send, targets, theme, cx))
        };
        let subscription =
            cx.subscribe(
                &view,
                move |this, _, event: &SendPopupEvent, cx| match *event {
                    SendPopupEvent::Changed(send) => this.send_changed(track, slot, send, cx),
                    SendPopupEvent::Close => {
                        this.close_menu(cx);
                    }
                },
            );
        self.close_menu(cx);
        self.send_panel = Some(SendPanel {
            track,
            slot,
            at,
            view,
            targets,
            _subscription: subscription,
        });
        cx.notify();
    }

    /// Meldet, was sich am Send geändert hat, je Feld ein Ereignis. Lokal gilt es sofort.
    fn send_changed(&mut self, track: TrackId, slot: usize, new: Send, cx: &mut Context<Self>) {
        let Some(old) = self
            .project()
            .track(track)
            .and_then(|t| t.sends.get(slot))
            .copied()
        else {
            return;
        };
        if let Some(send) = self.track_mut(track).and_then(|t| t.sends.get_mut(slot)) {
            *send = new;
        }
        if let Some(target) = new.target.filter(|_| new.target != old.target) {
            self.emit_mixer(
                MixerEvent::SendTarget {
                    track,
                    slot,
                    target,
                },
                cx,
            );
        }
        if new.level_db != old.level_db {
            let to = new.level_db;
            self.emit_mixer(MixerEvent::SendLevel { track, slot, to }, cx);
        }
        if new.pan != old.pan {
            let to = new.pan;
            self.emit_mixer(MixerEvent::SendPan { track, slot, to }, cx);
        }
        if new.pre_fader != old.pre_fader {
            let pre = new.pre_fader;
            self.emit_mixer(MixerEvent::SendPrePost { track, slot, pre }, cx);
        }
        if new.mute != old.mute {
            let mute = new.mute;
            self.emit_mixer(MixerEvent::SendMute { track, slot, mute }, cx);
        }
        cx.notify();
    }

    /// Gleicht das Fenster mit dem neuen Projekt ab (etwa nach Undo): ohne den Send oder mit
    /// anderen Zielen schließt es.
    pub(super) fn sync_send_panel(&mut self, cx: &mut Context<Self>) {
        let Some(panel) = &self.send_panel else {
            return;
        };
        let send = self
            .project()
            .track(panel.track)
            .and_then(|t| t.sends.get(panel.slot))
            .copied()
            .filter(|s| s.target.is_some());
        match send {
            Some(send) if send_targets(self.project()) == panel.targets => {
                let view = panel.view.clone();
                if view.read(cx).send() != send {
                    view.update(cx, |p, cx| p.set_send(send, cx));
                }
            }
            _ => self.send_panel = None,
        }
    }

    /// Das Fenster über allem, ein Klick daneben schließt es.
    pub(super) fn send_panel_element(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let panel = self.send_panel.as_ref()?;
        let view = window.viewport_size();
        let anchor = Rect {
            x: f32::from(panel.at.x),
            y: f32::from(panel.at.y),
            w: 0.0,
            h: 0.0,
        };
        let size = (f32::from(view.width), f32::from(view.height));
        let (x, y) = popup_position(anchor, (POPUP_W, POPUP_H), size);
        let backdrop = div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.close_menu(cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, _, cx| {
                    this.close_menu(cx);
                }),
            );
        let root = div()
            .relative()
            .w(view.width)
            .h(view.height)
            .child(backdrop)
            .child(
                div()
                    .debug_selector(|| "fm-send-panel".into())
                    .absolute()
                    .left(px(x))
                    .top(px(y))
                    .occlude()
                    .child(panel.view.clone()),
            );
        Some(
            deferred(
                anchored()
                    .position(point(px(0.0), px(0.0)))
                    .anchor(Anchor::TopLeft)
                    .child(root),
            )
            .with_priority(layer::POPUP)
            .into_any_element(),
        )
    }
}
