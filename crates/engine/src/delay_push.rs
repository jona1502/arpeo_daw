//! Der Ausgleich um mitgehoerte Spuren (ADR 0074).
//!
//! **Wer nicht wartet.** Die mitgehoerten Spuren und jeder Bus entlang ihres Ausgangs (Hauptspur,
//! Gruppe): ihr Ausgang und ihre Sends gehen ohne Ausgleich weiter.
//!
//! **Verschiebung.** Was so hinter einer Kette wegfaellt, muss das Uebrige vorher warten. Je
//! Spur sagt `shift`, um wie viele Frames der Ausgleich vor ihrer Kette liegt: ihr eigener
//! Inhalt wartet so viel laenger, und jeder Weg `q -> z` (Ausgang, Send, Schluessel, weiterer
//! Ausgang) um `shift(z) - shift(q)` laenger als ohne Mithoeren, nie unter 0. Bei Spuren, die
//! nicht warten, ist `shift` die Summe des Ausgleichs, der auf ihrem Weg zur Summe wegfaellt.
//! Andere Spuren bekommen nur eine, wenn ein Schluessel, Send oder weiterer Ausgang aus einer
//! verschobenen Spur sonst zu spaet ankaeme, hoechstens so viel, wie hinter ihrer Kette wartet.
//!
//! So bleiben die Clips der mitgehoerten Spur, ihrer Geschwister und aller Nachbarn auf dem
//! Frame. Ohne mitgehoerte Spur sind alle `shift` 0 und der Ausgleich rechnet wie ohne dieses
//! Modul. Alles ist beim Anlegen reserviert.

use crate::delay_comp::MAX_COMPENSATION_FRAMES;
use crate::plan::{MAX_SENDS, PLAN_MAX_CABLES, Plan};
use crate::plan_mix::PLAN_MIX_TRACKS;

/// Ein Schluessel oder weiterer Ausgang: Quelle, Ziel und seine Verzoegerung ohne Mithoeren.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Link {
    pub(crate) source: usize,
    pub(crate) target: usize,
    pub(crate) frames: usize,
}

/// Die Ziele ohne Mithoeren, je Spur im Plan (`send` mit `MAX_SENDS` je Spur).
#[derive(Clone, Copy)]
pub(crate) struct Goals<'a> {
    pub(crate) out: &'a [usize],
    pub(crate) send: &'a [usize],
}

pub(crate) struct Push {
    output: Box<[Option<usize>]>,
    sends: Box<[Option<usize>]>,
    order: Box<[usize]>,
    /// Spuren des Plans, die ueber Busse laufen.
    mixed: usize,
    keys: Box<[Link]>,
    key_len: usize,
    taps: Box<[Link]>,
    tap_len: usize,
    no_wait: Box<[bool]>,
    shift: Box<[usize]>,
    was: Box<[usize]>,
    /// Frames, bis eine Aenderung vor den Ketten hinter der Kette der Spur ankommt.
    lag: Box<[usize]>,
    raised: bool,
}

impl Push {
    pub(crate) fn new() -> Self {
        let frames = || vec![0; PLAN_MIX_TRACKS].into_boxed_slice();
        let links = || vec![Link::default(); PLAN_MAX_CABLES].into_boxed_slice();
        Self {
            output: vec![None; PLAN_MIX_TRACKS].into_boxed_slice(),
            sends: vec![None; PLAN_MIX_TRACKS * MAX_SENDS].into_boxed_slice(),
            order: (0..PLAN_MIX_TRACKS).collect(),
            mixed: 0,
            keys: links(),
            key_len: 0,
            taps: links(),
            tap_len: 0,
            no_wait: vec![false; PLAN_MIX_TRACKS].into_boxed_slice(),
            shift: frames(),
            was: frames(),
            lag: frames(),
            raised: false,
        }
    }

    /// Uebernimmt die Wege aus `plan`. `valid` wie in `Compensation::recompute`, die Wege der
    /// Schluessel und weiteren Ausgaenge kommen ueber [`Push::link_key`] und [`Push::link_tap`].
    pub(crate) fn route(&mut self, plan: &Plan, mixed: usize, valid: bool) {
        self.mixed = mixed;
        let target = |t: Option<usize>| t.filter(|&b| valid && b < mixed);
        for (i, output) in self.output.iter_mut().enumerate() {
            *output = target(plan.tracks.get(i).and_then(|t| t.output));
        }
        for (i, sends) in self.sends.chunks_mut(MAX_SENDS).enumerate() {
            for (k, send) in sends.iter_mut().enumerate() {
                let route = plan.tracks.get(i).and_then(|t| t.sends.get(k));
                *send = target(route.copied().flatten().map(|s| s.target));
            }
        }
        for (pos, slot) in self.order.iter_mut().enumerate().take(mixed) {
            *slot = if valid {
                plan.mix_order.get(pos).copied().unwrap_or(pos)
            } else {
                pos
            };
        }
        self.key_len = 0;
        self.tap_len = 0;
    }

    pub(crate) fn link_key(&mut self, link: Link) {
        if let Some(to) = self.keys.get_mut(self.key_len) {
            *to = link;
            self.key_len += 1;
        }
    }

    pub(crate) fn link_tap(&mut self, link: Link) {
        if let Some(to) = self.taps.get_mut(self.tap_len) {
            *to = link;
            self.tap_len += 1;
        }
    }

    pub(crate) fn keys(&self) -> usize {
        self.key_len
    }

    pub(crate) fn taps(&self) -> usize {
        self.tap_len
    }

    /// Schluessel `k`: Verzoegerung mit Mithoeren und Quelle.
    pub(crate) fn key(&self, k: usize) -> (usize, usize) {
        self.linked(self.keys.get(k))
    }

    /// Weiterer Ausgang `k`, wie [`Push::key`].
    pub(crate) fn tap(&self, k: usize) -> (usize, usize) {
        self.linked(self.taps.get(k))
    }

    fn linked(&self, link: Option<&Link>) -> (usize, usize) {
        link.map_or((0, 0), |l| {
            let frames = self.moved(l.frames, l.source, self.shift(l.target));
            (frames, l.source)
        })
    }

    /// Verzoegerung des Schluessels `k` ohne Mithoeren.
    pub(crate) fn key_base(&self, k: usize) -> usize {
        self.keys.get(k).map_or(0, |l| l.frames)
    }

    /// Wie [`Push::key_base`] fuer den weiteren Ausgang `k`.
    pub(crate) fn tap_base(&self, k: usize) -> usize {
        self.taps.get(k).map_or(0, |l| l.frames)
    }

    /// Vergisst alle Verschiebungen.
    pub(crate) fn clear(&mut self) {
        self.no_wait.fill(false);
        self.shift.fill(0);
    }

    /// Ein Weg von `source` zu einem Ziel mit der Verschiebung `to`.
    fn moved(&self, frames: usize, source: usize, to: usize) -> usize {
        (frames + to)
            .saturating_sub(self.shift(source))
            .min(MAX_COMPENSATION_FRAMES)
    }

    /// Um so viel liegt der Ausgleich der Spur `i` vor ihrer Kette.
    pub(crate) fn shift(&self, i: usize) -> usize {
        self.shift.get(i).copied().unwrap_or(0)
    }

    /// Ausgang der Spur `i`, `goal` ohne Mithoeren.
    pub(crate) fn out(&self, i: usize, goal: usize) -> usize {
        if self.no_wait.get(i).copied().unwrap_or(false) {
            return 0;
        }
        let to = self.output.get(i).copied().flatten();
        self.moved(goal, i, to.map_or(0, |b| self.shift(b)))
    }

    /// Send `k` der Spur `i`, `goal` ohne Mithoeren.
    pub(crate) fn send(&self, i: usize, k: usize, goal: usize) -> usize {
        if self.no_wait.get(i).copied().unwrap_or(false) {
            return 0;
        }
        let to = self.sends.get(i * MAX_SENDS + k).copied().flatten();
        to.map_or(goal, |b| self.moved(goal, i, self.shift(b)))
    }

    /// Ob seit dem letzten [`Push::compute`] eine Verschiebung gewachsen ist: dann schalten die
    /// wachsenden Abgriffe zuerst und die schrumpfenden, wenn das verschobene Signal durch die
    /// Ketten ist.
    pub(crate) fn raised(&self) -> bool {
        self.raised
    }

    /// Siehe `lag`.
    pub(crate) fn lag(&self, i: usize) -> usize {
        self.lag.get(i).copied().unwrap_or(0)
    }

    /// Rechnet die Verschiebungen fuer die Spuren in `held`. `chain` ist die Latenz der Kette
    /// je Spur, `fade` die Laenge einer Blende. Ohne Allokation.
    pub(crate) fn compute(
        &mut self,
        held: &[bool],
        goals: Goals<'_>,
        chain: impl Fn(usize) -> usize,
        fade: usize,
    ) {
        self.was.copy_from_slice(&self.shift);
        self.shift.fill(0);
        self.raised = false;
        for (no_wait, &held) in self.no_wait.iter_mut().zip(held) {
            *no_wait = held;
        }
        if !held.contains(&true) {
            return;
        }
        let mixed = self.mixed;
        // Entlang der Ausgaenge warten auch die Busse nicht.
        for pos in 0..mixed {
            let i = self.order.get(pos).copied().unwrap_or(pos);
            if self.no_wait.get(i) == Some(&true)
                && let Some(b) = self.output.get(i).copied().flatten()
                && let Some(bus) = self.no_wait.get_mut(b)
            {
                *bus = true;
            }
        }
        let out = |i: usize| goals.out.get(i).copied().unwrap_or(0);
        // Von der Summe her: was auf dem Weg dorthin wegfaellt.
        for pos in (0..mixed).rev() {
            let i = self.order.get(pos).copied().unwrap_or(pos);
            if self.no_wait.get(i) == Some(&true) {
                let to = self.output.get(i).copied().flatten();
                let shift = out(i) + to.map_or(0, |b| self.shift(b));
                if let Some(s) = self.shift.get_mut(i) {
                    *s = shift.min(MAX_COMPENSATION_FRAMES);
                }
            }
        }
        // Eine Spur, die der Plan nicht kennt, hat keine Wege.
        for i in mixed..PLAN_MIX_TRACKS {
            if self.no_wait.get(i) == Some(&true)
                && let Some(s) = self.shift.get_mut(i)
            {
                *s = out(i);
            }
        }
        // Von den Quellen her: Ziele, bei denen ein Weg sonst zu spaet ankaeme.
        for pos in 0..mixed {
            let i = self.order.get(pos).copied().unwrap_or(pos);
            let from = self.shift(i);
            if from == 0 {
                continue;
            }
            for k in 0..MAX_SENDS {
                if let Some(b) = self.sends.get(i * MAX_SENDS + k).copied().flatten() {
                    let goal = goals.send.get(i * MAX_SENDS + k).copied().unwrap_or(0);
                    self.raise(b, from.saturating_sub(goal), &goals);
                }
            }
            for k in 0..self.key_len + self.tap_len {
                let link = if k < self.key_len {
                    self.keys.get(k)
                } else {
                    self.taps.get(k - self.key_len)
                };
                if let Some(&l) = link
                    && l.source == i
                {
                    self.raise(l.target, from.saturating_sub(l.frames), &goals);
                }
            }
        }
        self.raised = self.shift.iter().zip(&self.was).any(|(now, was)| now > was);
        self.spread_lag(chain, fade);
    }

    /// Hebt die Verschiebung der Spur `i` auf `need`, hoechstens so weit, dass hinter ihrer
    /// Kette nichts negativ wartet.
    fn raise(&mut self, i: usize, need: usize, goals: &Goals<'_>) {
        let to = self.output.get(i).copied().flatten();
        let room = goals.out.get(i).copied().unwrap_or(0) + to.map_or(0, |b| self.shift(b));
        if let Some(s) = self.shift.get_mut(i) {
            *s = (*s).max(need.min(room).min(MAX_COMPENSATION_FRAMES));
        }
    }

    fn spread_lag(&mut self, chain: impl Fn(usize) -> usize, fade: usize) {
        for (i, lag) in self.lag.iter_mut().enumerate() {
            *lag = chain(i) + fade;
        }
        for pos in 0..self.mixed {
            let i = self.order.get(pos).copied().unwrap_or(pos);
            let (from, lag) = (self.shift(i), self.lag(i));
            if from == 0 {
                continue;
            }
            let to = self.output.get(i).copied().flatten();
            let sends = self.sends.get(i * MAX_SENDS..(i + 1) * MAX_SENDS);
            let targets = to
                .into_iter()
                .chain(sends.into_iter().flatten().copied().flatten());
            for b in targets {
                let behind = lag + chain(b) + fade;
                if let Some(l) = self.lag.get_mut(b) {
                    *l = (*l).max(behind);
                }
            }
        }
    }

    /// Legt die alten Werte nach einem Planwechsel zu ihren Spuren, `from` wie in
    /// `Compensation`.
    pub(crate) fn follow(&mut self, from: &[usize]) {
        self.was.copy_from_slice(&self.shift);
        for (now, &old) in self.shift.iter_mut().zip(from) {
            *now = self.was.get(old).copied().unwrap_or(0);
        }
    }

    /// Ob sich an den Wegen der Spur `i` etwas aendert, wenn keine Spur mehr mitgehoert wird.
    pub(crate) fn touches(&self, i: usize) -> bool {
        let moved = |i: usize| self.no_wait.get(i).copied().unwrap_or(false) || self.shift(i) > 0;
        let to = self.output.get(i).copied().flatten();
        let sends = self.sends.get(i * MAX_SENDS..(i + 1) * MAX_SENDS);
        moved(i)
            || to.is_some_and(moved)
            || sends.into_iter().flatten().any(|s| s.is_some_and(moved))
    }
}
