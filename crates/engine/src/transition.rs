//! Ueberblendungen der Wiedergabe: der Strom, der einblendet, und die, die auslaufen.
//!
//! Jeder Strom hat seinen eigenen Verlauf. Kommt waehrend einer Ueberblendung das naechste
//! Ereignis, laeuft der bisherige Strom von seinem Pegel aus, die aelteren laufen ungestoert zu
//! Ende und der neue beginnt bei 0. So aendert sich kein Pegel sprunghaft. Alles hat eine feste
//! Groesse, [`TAILS`] begrenzt auch den Aufwand je Stueck.

use crate::engine::PLAN_FADE_FRAMES;

/// So viele Stroeme koennen gleichzeitig auslaufen. Ein neuer Plan bringt hoechstens einen je
/// Ueberblendung (die Wiedergabe wartet mit dem naechsten, bis der alte ausgelaufen ist), der
/// Rest ist fuer Seek, Stop und die Naehte kurzer Schleifen. Sind alle belegt, bricht der
/// leiseste ab.
pub(crate) const TAILS: usize = 4;

const FADE: f32 = PLAN_FADE_FRAMES as f32;

/// Ein auslaufender Strom.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Tail {
    /// Er spielt den Plan vor dem Wechsel, sonst den aktuellen (Seek, Schleife, Stop).
    pub(crate) old: bool,
    /// Position des Schweifs, laeuft mit.
    pub(crate) pos: u64,
    /// Pegel zu Beginn der Ausblendung, faellt linear auf 0.
    gain: f32,
    /// Frames, die er noch klingt.
    left: u32,
}

impl Tail {
    /// Pegel im ersten Frame des naechsten Stuecks und seine Aenderung je Frame.
    pub(crate) fn ramp(&self) -> (f32, f32) {
        let g0 = self.gain * self.left.saturating_sub(1) as f32 / FADE;
        (g0, -self.gain / FADE)
    }

    /// Pegel des zuletzt gespielten Frames.
    fn level(&self) -> f32 {
        self.gain * self.left as f32 / FADE
    }
}

#[derive(Default)]
pub(crate) struct Transition {
    /// Frames, die die Einblendung des aktuellen Stroms noch dauert, 0 ohne Einblendung.
    fade_left: u32,
    /// Vom aktuellen Strom war schon ein Frame zu hoeren.
    heard: bool,
    tails: [Option<Tail>; TAILS],
}

impl Transition {
    /// Ob nichts ueberblendet: der aktuelle Strom klingt allein und voll.
    pub(crate) fn quiet(&self) -> bool {
        self.fade_left == 0 && self.tails.iter().all(Option::is_none)
    }

    /// Ob noch ein Strom ausklingt.
    pub(crate) fn fading_out(&self) -> bool {
        self.tails.iter().any(Option::is_some)
    }

    /// Ob noch ein Strom den Plan vor dem Wechsel spielt.
    pub(crate) fn plays_old_plan(&self) -> bool {
        self.tails.iter().flatten().any(|t| t.old)
    }

    /// Ob vom aktuellen Strom schon etwas zu hoeren war.
    pub(crate) fn heard(&self) -> bool {
        self.heard
    }

    /// Pegel des aktuellen Stroms im zuletzt gespielten Frame.
    fn level(&self) -> f32 {
        if !self.heard {
            0.0
        } else {
            (PLAN_FADE_FRAMES - self.fade_left) as f32 / FADE
        }
    }

    /// Der aktuelle Strom an `pos` laeuft aus, der naechste blendet ein.
    pub(crate) fn begin(&mut self, pos: u64) {
        self.release(false, pos);
        self.fade_left = PLAN_FADE_FRAMES;
        self.heard = false;
    }

    /// Der aktuelle Strom beginnt ohne Einblendung: vom Songanfang klingt der erste Ton wie
    /// aufgenommen, so wie im Export.
    pub(crate) fn start_unfaded(&mut self) {
        self.fade_left = 0;
        self.heard = false;
    }

    /// Der Plan wechselt: alle klingenden Stroeme spielen ab jetzt den alten, auch der
    /// aktuelle an `pos`. War von ihm noch nichts zu hoeren, bleibt sein Verlauf fuer den neuen
    /// Plan. Nur aufrufen, solange kein Strom einen noch aelteren Plan spielt.
    pub(crate) fn swap(&mut self, pos: u64) {
        for tail in self.tails.iter_mut().flatten() {
            tail.old = true;
        }
        if self.heard {
            self.release(true, pos);
            self.fade_left = PLAN_FADE_FRAMES;
            self.heard = false;
        }
    }

    /// Macht aus dem aktuellen Strom einen Schweif.
    fn release(&mut self, old: bool, pos: u64) {
        let gain = self.level();
        if gain <= 0.0 {
            return;
        }
        let tail = Tail {
            old,
            pos,
            gain,
            left: PLAN_FADE_FRAMES,
        };
        // Ein freier Platz, sonst der leiseste, wenn er leiser ist als der neue.
        let level = |slot: &Option<Tail>| slot.map_or(0.0, |t| t.level());
        if let Some(slot) = self
            .tails
            .iter_mut()
            .min_by(|a, b| level(a).total_cmp(&level(b)))
            && level(slot) < gain
        {
            *slot = Some(tail);
        }
    }

    /// Hoechstens so viele Frames kann das naechste Stueck haben, damit kein Verlauf mittendrin
    /// endet.
    pub(crate) fn piece(&self, len: usize) -> usize {
        self.tails
            .iter()
            .flatten()
            .map(|t| t.left)
            .chain((self.fade_left > 0).then_some(self.fade_left))
            .fold(len, |len, left| len.min(left as usize))
    }

    /// Pegel des aktuellen Stroms im ersten Frame des naechsten Stuecks und seine Aenderung je
    /// Frame, ohne Einblendung genau 1.
    pub(crate) fn fade_in(&self) -> (f32, f32) {
        if self.fade_left > 0 {
            let g0 = (PLAN_FADE_FRAMES - self.fade_left + 1) as f32 / FADE;
            (g0, 1.0 / FADE)
        } else {
            (1.0, 0.0)
        }
    }

    /// Die Plaetze der Schweife, als Kopie.
    pub(crate) fn tails(&self) -> [Option<Tail>; TAILS] {
        self.tails
    }

    /// Nach einem Stueck von `len` Frames: die Einblendung ist so weit, `sounded` heisst, der
    /// aktuelle Strom hat darin gespielt.
    pub(crate) fn advance_in(&mut self, len: usize, sounded: bool) {
        self.fade_left = self.fade_left.saturating_sub(len as u32);
        self.heard |= sounded && len > 0;
    }

    /// Nach einem Stueck von `len` Frames: die Schweife sind so weit.
    pub(crate) fn advance_out(&mut self, len: usize) {
        for slot in &mut self.tails {
            if let Some(tail) = slot {
                tail.pos = tail.pos.saturating_add(len as u64);
                tail.left = tail.left.saturating_sub(len as u32);
                if tail.left == 0 {
                    *slot = None;
                }
            }
        }
    }
}
