//! Uebergabe, wenn das Ziel eines Ausgangs oder eines Sends geloescht wird.
//!
//! Der Planwechsel haengt die Quelle sofort um, auch die Ausblendung des alten Plans laeuft schon
//! auf dem neuen Weg. Ohne Uebergabe endete der Send hart, und die Mitglieder einer Gruppe
//! spraengen auf den Master. Deshalb geht das Signal noch `PLAN_FADE_FRAMES` lang auch in den
//! ausspielenden Bus (`delay_removed`), dort aus, auf dem neuen Weg ein. Kommt der alte Bus erst
//! spaet heraus (Latenz seiner Kette, Warten hinter seinem Fader auf langsamere Spuren), beginnt
//! der neue Weg erst, wenn die Blende dort durch ist, sonst klaenge beides zugleich. Ein Send
//! faehrt dafuer nur seine Rampe auf 0, sein Weg bleibt so lange.
//!
//! Waehrend einer Uebergabe rechnet der ausspielende Bus hinter seinen Quellen und vor seinen
//! Zielen, siehe [`reorder`]. Alles steht je Platz und ist beim Anlegen reserviert.

use crate::engine::PLAN_FADE_FRAMES;
use crate::plan::MAX_SENDS;
use crate::plan_mix::PLAN_MIX_TRACKS;

/// Offene Uebergaben je Platz der Quelle.
pub(crate) struct Handover {
    /// Platz des geloeschten Ausgangsziels.
    out: Box<[Option<usize>]>,
    /// Frames seit dem Loeschen des Ausgangsziels.
    elapsed: Box<[u32]>,
    /// Frames, um die der neue Weg spaeter beginnt.
    late: Box<[u32]>,
    /// `MAX_SENDS` je Platz: Platz des geloeschten Ziels und ob der Send vor dem Fader abgreift.
    sends: Box<[Option<(usize, bool)>]>,
    /// Sends, deren Rampe auf 0 noch nicht gestellt ist.
    fresh: Box<[bool]>,
    /// Ob je eine Uebergabe offen war, die noch nicht abgelaufen ist.
    open: bool,
}

impl Handover {
    pub(crate) fn new() -> Self {
        let zero = || vec![0; PLAN_MIX_TRACKS].into_boxed_slice();
        Self {
            out: vec![None; PLAN_MIX_TRACKS].into_boxed_slice(),
            elapsed: zero(),
            late: zero(),
            sends: vec![None; PLAN_MIX_TRACKS * MAX_SENDS].into_boxed_slice(),
            fresh: vec![false; PLAN_MIX_TRACKS * MAX_SENDS].into_boxed_slice(),
            open: false,
        }
    }

    /// Der Ausgang der Spur auf `slot` ging bisher in den geloeschten Platz `target`.
    pub(crate) fn start_output(&mut self, slot: usize, target: usize) {
        if let (Some(out), Some(elapsed), Some(late)) = (
            self.out.get_mut(slot),
            self.elapsed.get_mut(slot),
            self.late.get_mut(slot),
        ) {
            *out = Some(target);
            *elapsed = 0;
            *late = 0;
            self.open = true;
        }
    }

    /// Der Send `k` der Spur auf `slot` ging bisher in einen geloeschten Bus.
    pub(crate) fn start_send(&mut self, slot: usize, k: usize, route: (usize, bool)) {
        let at = slot * MAX_SENDS + k;
        if let (Some(send), Some(fresh)) = (self.sends.get_mut(at), self.fresh.get_mut(at)) {
            *send = Some(route);
            *fresh = true;
            self.open = true;
        }
    }

    /// Der Platz `k` hat wieder einen eigenen Send.
    pub(crate) fn end_send(&mut self, slot: usize, k: usize) {
        if let Some(send) = self.sends.get_mut(slot * MAX_SENDS + k) {
            *send = None;
        }
    }

    /// Auf `slot` beginnt eine neue Spur.
    pub(crate) fn clear(&mut self, slot: usize) {
        if let Some(out) = self.out.get_mut(slot) {
            *out = None;
        }
        for k in 0..MAX_SENDS {
            self.end_send(slot, k);
        }
    }

    /// Der Platz `target` spielt nicht mehr aus.
    pub(crate) fn lose_target(&mut self, target: usize) {
        if !self.open {
            return;
        }
        for out in self.out.iter_mut().filter(|o| **o == Some(target)) {
            *out = None;
        }
        for send in &mut self.sends {
            if send.is_some_and(|(t, _)| t == target) {
                *send = None;
            }
        }
        self.open = self.out.iter().any(Option::is_some) || self.sends.iter().any(Option::is_some);
    }

    /// Ob irgendeine Uebergabe offen ist.
    pub(crate) fn open(&self) -> bool {
        self.open
    }

    /// Altes Ausgangsziel der Spur auf `slot`.
    pub(crate) fn output(&self, slot: usize) -> Option<usize> {
        self.out.get(slot).copied().flatten()
    }

    /// Alter Weg des Sends `k` der Spur auf `slot`.
    pub(crate) fn send(&self, slot: usize, k: usize) -> Option<(usize, bool)> {
        self.sends.get(slot * MAX_SENDS + k).copied().flatten()
    }

    /// Ob die Rampe des Sends noch auf 0 zu stellen ist, liefert das nur einmal.
    pub(crate) fn take_fresh(&mut self, slot: usize, k: usize) -> bool {
        self.fresh
            .get_mut(slot * MAX_SENDS + k)
            .is_some_and(std::mem::take)
    }

    /// Blende des Ausgangs fuer ein Stueck von `n` Frames. `late` zaehlt nur beim ersten.
    pub(crate) fn advance(&mut self, slot: usize, n: usize, late: usize) -> Blend {
        let mut blend = Blend {
            elapsed: PLAN_FADE_FRAMES,
            late: 0,
        };
        let (Some(out), Some(elapsed), Some(kept)) = (
            self.out.get_mut(slot),
            self.elapsed.get_mut(slot),
            self.late.get_mut(slot),
        ) else {
            return blend;
        };
        if *elapsed == 0 {
            *kept = u32::try_from(late).unwrap_or(u32::MAX);
        }
        blend = Blend {
            elapsed: *elapsed,
            late: *kept,
        };
        *elapsed = elapsed.saturating_add(n as u32);
        if *elapsed >= kept.saturating_add(PLAN_FADE_FRAMES) {
            *out = None;
        }
        blend
    }
}

/// Lineare Blende eines Ausgangs in einem Stueck.
#[derive(Clone, Copy)]
pub(crate) struct Blend {
    elapsed: u32,
    late: u32,
}

impl Blend {
    /// Faktor des alten Wegs im Frame `k`.
    pub(crate) fn old(self, k: usize) -> f32 {
        1.0 - ratio(self.elapsed.saturating_add(k as u32))
    }

    /// Faktor des neuen Wegs im Frame `k`.
    pub(crate) fn new_way(self, k: usize) -> f32 {
        ratio(
            self.elapsed
                .saturating_add(k as u32)
                .saturating_sub(self.late),
        )
    }
}

fn ratio(frames: u32) -> f32 {
    frames.min(PLAN_FADE_FRAMES) as f32 / PLAN_FADE_FRAMES as f32
}

/// Ordnet `order` so um, dass jede Spur vor ihren Nachfolgern steht, sonst bleibt die Reihenfolge.
/// Bei einem Kreis bleibt der Rest, wie er ist. `successors` ruft je Nachfolger einmal.
pub(crate) fn reorder(order: &mut [usize], successors: impl Fn(usize, &mut dyn FnMut(usize))) {
    let mut waits = [0u16; PLAN_MIX_TRACKS];
    for &i in order.iter() {
        successors(i, &mut |b| {
            if let Some(w) = waits.get_mut(b) {
                *w = w.saturating_add(1);
            }
        });
    }
    for pos in 0..order.len() {
        let Some(rest) = order.get_mut(pos..) else {
            break;
        };
        let Some(k) = rest.iter().position(|&i| waits.get(i) == Some(&0)) else {
            break;
        };
        if let Some(head) = rest.get_mut(..=k) {
            head.rotate_right(1);
        }
        if let Some(&i) = rest.first() {
            successors(i, &mut |b| {
                if let Some(w) = waits.get_mut(b) {
                    *w = w.saturating_sub(1);
                }
            });
        }
    }
}
