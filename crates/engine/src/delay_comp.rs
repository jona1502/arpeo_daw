//! Latenzausgleich der Plan Spuren (ADR 0055).
//!
//! **Rechnung.** `A(i)` ist die Ankunft an Spur `i`: die groesste Latenz aller Wege, die in ihren
//! Bus fuehren (Ausgaenge und Sends), 0 ohne Eingang. Hinter ihrer Insert Kette ist das Signal
//! `O(i) = A(i) + Kette(i)` alt. Der eigene Inhalt eines Busses wird vor der Summe um `A(i)`
//! verzoegert, jede Kante nach `b` um `A(b) - O(i)`, jede Kante in die Summe um `M - O(i)`, mit
//! `M` als laengstem Weg. So treffen an jeder Summe alle Signale gleich alt ein.
//!
//! **Leitungen.** Je Spur gibt es eine Leitung fuer den eigenen Inhalt, eine hinter dem Fader
//! (Ausgang und Post Sends) und eine davor (Pre Sends). Sie gehoeren zur Nummer der Insert Kette
//! und nicht zum Index im Plan: ein neuer Plan mit anderer Reihenfolge behaelt so die Signale.
//! Alles wird beim Anlegen reserviert.
//!
//! **Uebergaenge.** Aendert sich die Latenz einer Kette, schalten die Abgriffe erst um, wenn die
//! Aenderung an ihrer Stelle ankommt: nach der Latenz des neuen Effekts, hinter einem Weg, der
//! schon verzoegert, dazu dessen Verzoegerung. Eine neue Spur und ein neuer Send beginnen gleich
//! an ihrem Ziel. Weitere Ausgaenge von Plugins haben eigene Leitungen (`delay_taps`), sie zaehlen
//! mit der Latenz der Kette bis zu ihrem Platz. Ein Schluessel trifft vor seinem Platz auf dieselbe
//! Stelle des Songs: kommt die Quelle spaeter, wartet die Spur, sonst der Schluessel. Eine geloeschte Spur spielt aus, was in ihren Leitungen steckt (`delay_removed`).
//!
//! **Mithoeren (ADR 0074).** Die mitgehoerte Spur und die Busse entlang ihres Ausgangs warten
//! hinter ihrer Kette auf niemanden, was dort wegfaellt, warten die anderen Wege hinein, siehe
//! `delay_push`.
//!
//! **Ohne latente Effekte** sind alle Verzoegerungen 0, [`Compensation::begin`] liefert `false`
//! und die Mischung geht den Weg ohne Leitungen: bitgleich und ohne messbare Kosten. Nur solange
//! eine geloeschte Spur ausspielt, laeuft der Weg mit Leitungen der Laenge 0.
//!
//! **Planwechsel.** Die Plaetze gehoeren der Spur (ueber die Nummer ihrer Kette), auch ohne
//! Latenz: Werte je Index ([`Compensation::follow`]), Instrumente ([`Compensation::take_moves`])
//! und der ausblendende alte Plan ([`Compensation::moved_to`]) folgen ihr. Bleibt die Reihenfolge,
//! wird nichts umgelegt.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use crate::delay_line::{Line, Tap};
use crate::delay_push::{Goals, Link, Push};
use crate::delay_removed::{Exit, Removed};
use crate::delay_taps::TapDelays;
use crate::engine::PLAN_FADE_FRAMES;
use crate::handover::Blend;
use crate::notes::NOTE_BLOCK;
use crate::plan::{MAX_SENDS, Plan, PlanKey};
use crate::plan_mix::PLAN_MIX_TRACKS;

/// Groesste Verzoegerung je Leitung in Frames (rund 170 ms bei 48 kHz, acht
/// Rauschunterdrueckungen in Reihe). Ein groesserer Unterschied wird nur bis hierhin
/// ausgeglichen und gemeldet ([`LatencyReader::saturated`]).
pub const MAX_COMPENSATION_FRAMES: usize = 8192;

#[derive(Debug, Default)]
struct Cell {
    frames: AtomicU32,
    saturated: AtomicBool,
}

/// Lesezugriff auf die Latenz der Engine, fuer jeden Thread. Klonen kopiert nur den `Arc`.
#[derive(Debug, Clone, Default)]
pub struct LatencyReader {
    cell: Arc<Cell>,
}

impl LatencyReader {
    /// Latenz des Ausgangs in Frames, wie `Engine::latency_samples` nach dem letzten Block.
    pub fn frames(&self) -> u32 {
        self.cell.frames.load(Ordering::Relaxed)
    }

    /// Ob ein Weg mehr als [`MAX_COMPENSATION_FRAMES`] braeuchte und deshalb nicht ganz
    /// ausgeglichen ist.
    pub fn saturated(&self) -> bool {
        self.cell.saturated.load(Ordering::Relaxed)
    }

    pub(crate) fn publish(&self, frames: usize, saturated: bool) {
        let frames = u32::try_from(frames).unwrap_or(u32::MAX);
        self.cell.frames.store(frames, Ordering::Relaxed);
        self.cell.saturated.store(saturated, Ordering::Relaxed);
    }
}

/// Die Leitungen einer Stelle im Signalweg, eine je Platz (`PLAN_MIX_TRACKS`).
fn bank() -> Box<[Line]> {
    (0..PLAN_MIX_TRACKS)
        .map(|_| Line::new(MAX_COMPENSATION_FRAMES, NOTE_BLOCK))
        .collect()
}

/// Verzoegerungen, Leitungen und Abgriffe, gehoert dem Mixer (Audio Thread).
pub(crate) struct Compensation {
    content: Box<[Line]>,
    post: Box<[Line]>,
    pre: Box<[Line]>,
    /// Fuer das, was ohne Bus direkt in die Summe geht (Spuren ab `PLAN_MIX_TRACKS`).
    direct: Line,
    content_taps: Box<[Tap]>,
    out_taps: Box<[Tap]>,
    /// `MAX_SENDS` je Platz hintereinander.
    send_taps: Box<[Tap]>,
    direct_tap: Tap,
    /// Platz der Leitungen je Spur (Index im Plan), eine Anordnung aller Plaetze.
    slot: Box<[usize]>,
    /// Plaetze vor dem letzten Planwechsel.
    slot_was: Box<[usize]>,
    /// Je Spur der Index, den ihre Leitungen vor dem letzten [`Compensation::recompute`] hatten.
    from: Box<[usize]>,
    /// Umkehrung: je Index von davor der Index danach.
    to: Box<[usize]>,
    /// Je Index des ausblendenden alten Plans der Index im aktuellen.
    tail: Box<[usize]>,
    /// Ob der ausblendende Plan der direkt vor dem naechsten [`Compensation::recompute`] ist.
    fresh_tail: bool,
    /// Ob beim letzten [`Compensation::recompute`] ein Index gewechselt hat.
    moved: bool,
    /// Ob [`Compensation::take_moves`] das noch nicht gemeldet hat.
    report: bool,
    /// Plaetze, die eine Spur des Plans belegt, jetzt und vor dem letzten Planwechsel.
    used: Box<[bool]>,
    used_was: Box<[bool]>,
    /// Latenz der Kette je Platz beim letzten [`Compensation::recompute`].
    chain: Box<[usize]>,
    /// Weitere Ausgaenge von Plugins.
    cables: TapDelays,
    /// Schluessel, eine Leitung je Kabel.
    keys: TapDelays,
    /// Wege und Fahnen geloeschter Spuren.
    removed: Removed,
    /// Spuren des Plans, so weit sie ueber Busse laufen. Die geloeschten liegen dahinter.
    mixed: usize,
    /// Frames, bis die Abgriffe nach der letzten Aenderung einer Kette umschalten.
    wait: usize,
    arrival: Box<[usize]>,
    /// Was mitgehoerte Spuren verschieben.
    push: Push,
    /// Ausgang und Sends mit dieser Verschiebung, Stand des letzten [`Compensation::begin`].
    out_now: Box<[usize]>,
    send_now: Box<[usize]>,
    goal_content: Box<[usize]>,
    goal_out: Box<[usize]>,
    goal_send: Box<[usize]>,
    goal_direct: usize,
    /// Laengster Weg in die Summe in Frames.
    longest: usize,
    saturated: bool,
    /// Ob irgendein Ziel groesser als 0 ist.
    wanted: bool,
    /// Ob noch Abgriffe verzoegern.
    active: bool,
    /// Ob schon ein Stueck lief. Davor springen die Abgriffe auf ihr Ziel.
    started: bool,
    fade_len: u32,
}

impl Compensation {
    pub(crate) fn new(fade_len: u32) -> Self {
        let zero = || vec![0; PLAN_MIX_TRACKS].into_boxed_slice();
        let taps = |n: usize| vec![Tap::default(); n].into_boxed_slice();
        Self {
            content: bank(),
            post: bank(),
            pre: bank(),
            direct: Line::new(MAX_COMPENSATION_FRAMES, NOTE_BLOCK),
            content_taps: taps(PLAN_MIX_TRACKS),
            out_taps: taps(PLAN_MIX_TRACKS),
            send_taps: taps(PLAN_MIX_TRACKS * MAX_SENDS),
            direct_tap: Tap::default(),
            slot: (0..PLAN_MIX_TRACKS).collect(),
            slot_was: (0..PLAN_MIX_TRACKS).collect(),
            from: (0..PLAN_MIX_TRACKS).collect(),
            to: (0..PLAN_MIX_TRACKS).collect(),
            tail: (0..PLAN_MIX_TRACKS).collect(),
            fresh_tail: false,
            moved: false,
            report: false,
            used: vec![false; PLAN_MIX_TRACKS].into_boxed_slice(),
            used_was: vec![false; PLAN_MIX_TRACKS].into_boxed_slice(),
            chain: zero(),
            cables: TapDelays::new(),
            keys: TapDelays::new(),
            removed: Removed::new(),
            mixed: 0,
            wait: 0,
            arrival: zero(),
            push: Push::new(),
            out_now: zero(),
            send_now: vec![0; PLAN_MIX_TRACKS * MAX_SENDS].into_boxed_slice(),
            goal_content: zero(),
            goal_out: zero(),
            goal_send: vec![0; PLAN_MIX_TRACKS * MAX_SENDS].into_boxed_slice(),
            goal_direct: 0,
            longest: 0,
            saturated: false,
            wanted: false,
            active: false,
            started: false,
            fade_len,
        }
    }

    /// So lange wartet der eigene Inhalt der Spur `i` vor ihrer Kette: bis die Wege in ihren Bus
    /// da sind, um mitgehoerte Spuren auch, was sonst hinter der Kette liegt.
    pub(crate) fn content_delay(&self, i: usize) -> usize {
        let goal = self.goal_content.get(i).copied().unwrap_or(0);
        (goal + self.push.shift(i)).min(MAX_COMPENSATION_FRAMES)
    }

    /// Ob vor der Kette der Spur `i` nichts mehr unterwegs ist.
    pub(crate) fn content_is_empty(&self, i: usize) -> bool {
        let line = self.content.get(self.slot_of(i));
        line.is_none_or(|l| l.filled() == 0)
    }

    /// Laengster Weg durch die Plan Spuren in Frames.
    pub(crate) fn longest(&self) -> usize {
        self.longest
    }

    pub(crate) fn saturated(&self) -> bool {
        self.saturated
    }

    /// Rechnet alle Verzoegerungen aus `plan` neu. `latency(i)` ist die Latenz der Insert Kette
    /// der Spur `i`, `through(i, s)` nur die bis einschliesslich Platz `s`. Ohne Allokation.
    pub(crate) fn recompute(
        &mut self,
        plan: &Plan,
        latency: impl Fn(usize) -> usize,
        through: impl Fn(usize, usize) -> usize,
    ) {
        let mixed = plan.tracks.len().min(PLAN_MIX_TRACKS);
        let valid = plan.mix_order.len() == mixed;
        self.slot_was.copy_from_slice(&self.slot);
        self.used_was.copy_from_slice(&self.used);
        self.mixed = mixed;
        self.assign_slots(plan, mixed);
        for (from, slot) in self.from.iter_mut().zip(self.slot.iter()) {
            *from = self.slot_was.iter().position(|s| s == slot).unwrap_or(0);
        }
        self.push.follow(&self.from);
        self.push.route(plan, mixed, valid);
        for (now, &from) in self.from.iter().enumerate() {
            if let Some(to) = self.to.get_mut(from) {
                *to = now;
            }
        }
        self.moved = self.from.iter().enumerate().any(|(i, &from)| i != from);
        self.report = self.moved;
        // Ein aelterer Schweif zaehlt noch wie sein Plan, sonst gilt der Weg von eben.
        if std::mem::take(&mut self.fresh_tail) {
            self.tail.copy_from_slice(&self.to);
        } else {
            for index in &mut self.tail {
                *index = self.to.get(*index).copied().unwrap_or(*index);
            }
        }
        self.arrival.fill(0);
        // Latenz der Plaetze vor dem des Schluessels.
        let before = |k: &PlanKey| k.slot.checked_sub(1).map_or(0, |s| through(k.track, s));
        self.longest = 0;
        for pos in 0..mixed {
            let i = if valid {
                plan.mix_order.get(pos).copied().unwrap_or(pos)
            } else {
                pos
            };
            let Some(track) = plan.tracks.get(i) else {
                continue;
            };
            let start = self.arrival.get(i).copied().unwrap_or(0);
            let out = start + latency(i);
            let raise = |all: &mut [usize], to: usize, at: usize| {
                if let Some(a) = all.get_mut(to) {
                    *a = (*a).max(at);
                }
            };
            match track.output.filter(|&b| valid && b < mixed) {
                Some(b) => raise(&mut self.arrival, b, out),
                None => self.longest = self.longest.max(out),
            }
            for s in track.sends.iter().flatten() {
                if valid && s.target < mixed {
                    raise(&mut self.arrival, s.target, out);
                }
            }
            // Ein weiterer Ausgang verlaesst die Kette hinter seinem Platz.
            for tap in plan.taps.iter().filter(|t| valid && t.track == i) {
                raise(&mut self.arrival, tap.target, start + through(i, tap.slot));
            }
            for key in plan.keys.iter().filter(|k| valid && k.source == i) {
                raise(
                    &mut self.arrival,
                    key.track,
                    out.saturating_sub(before(key)),
                );
            }
        }
        let mut saturated = false;
        let mut wanted = false;
        let mut clamp = |frames: usize| {
            saturated |= frames > MAX_COMPENSATION_FRAMES;
            wanted |= frames > 0;
            frames.min(MAX_COMPENSATION_FRAMES)
        };
        let longest = self.longest;
        let arrival = &self.arrival;
        let (slot, removed) = (&self.slot, &self.removed);
        let (out_taps, send_taps) = (&self.out_taps, &self.send_taps);
        let at = |i: usize| arrival.get(i).copied().unwrap_or(0);
        for (i, ((content, out), sends)) in self
            .goal_content
            .iter_mut()
            .zip(self.goal_out.iter_mut())
            .zip(self.goal_send.chunks_mut(MAX_SENDS))
            .enumerate()
        {
            let track = plan.tracks.get(i).filter(|_| i < mixed);
            // Eine Spur, die der Plan nicht kennt (Monitoring), geht ohne Kette in die Summe.
            let Some(track) = track else {
                *content = 0;
                // Eine geloeschte Spur spielt mit ihren Verzoegerungen aus.
                let s = slot.get(i).copied().unwrap_or(0);
                if i >= mixed && removed.draining(s) {
                    *out = out_taps.get(s).map_or(0, Tap::target);
                    for (k, goal) in sends.iter_mut().enumerate() {
                        *goal = send_taps.get(s * MAX_SENDS + k).map_or(0, Tap::target);
                    }
                    continue;
                }
                *out = clamp(longest);
                sends.fill(0);
                continue;
            };
            let own = at(i) + latency(i);
            *content = clamp(at(i));
            *out = clamp(match track.output.filter(|&b| valid && b < mixed) {
                Some(b) => at(b).saturating_sub(own),
                None => longest.saturating_sub(own),
            });
            for (goal, send) in sends.iter_mut().zip(track.sends.iter()) {
                *goal = match send {
                    Some(s) if valid && s.target < mixed => clamp(at(s.target).saturating_sub(own)),
                    _ => 0,
                };
            }
        }
        for tap in plan.taps.iter().filter(|_| valid) {
            clamp(at(tap.target).saturating_sub(at(tap.track) + through(tap.track, tap.slot)));
        }
        let key_delay = |k: &PlanKey| {
            (at(k.track) + before(k)).saturating_sub(at(k.source) + latency(k.source))
        };
        for key in plan.keys.iter().filter(|_| valid) {
            clamp(key_delay(key));
            self.push.link_key(Link {
                source: key.source,
                target: key.track,
                frames: key_delay(key),
            });
        }
        for tap in plan.taps.iter().filter(|_| valid) {
            let own = at(tap.track) + through(tap.track, tap.slot);
            self.push.link_tap(Link {
                source: tap.track,
                target: tap.target,
                frames: at(tap.target).saturating_sub(own),
            });
        }
        let place = |i: usize| slot.get(i).copied().unwrap_or(0);
        self.keys
            .assign(if valid { plan.keys.len() } else { 0 }, |k| {
                let key = plan.keys.get(k)?;
                let id = (place(key.source), key.slot, 0, place(key.track));
                Some((id, key_delay(key).min(MAX_COMPENSATION_FRAMES)))
            });
        self.cables
            .assign(if valid { plan.taps.len() } else { 0 }, |k| {
                let t = plan.taps.get(k)?;
                let own = at(t.track) + through(t.track, t.slot);
                let goal = at(t.target).saturating_sub(own);
                let id = (place(t.track), t.slot, t.output, place(t.target));
                Some((id, goal.min(MAX_COMPENSATION_FRAMES)))
            });
        self.goal_direct = clamp(longest);
        self.saturated = saturated;
        // Geloeschte Spuren spielen nur ueber den Weg mit Leitungen aus, auch ohne Latenz.
        let draining = (mixed..PLAN_MIX_TRACKS).any(|i| self.is_removed(i));
        self.wanted = wanted || draining;
        self.follow_chains(mixed, &latency);
        self.start_new(plan, mixed);
    }

    /// Merkt, wie lange die Abgriffe nach einer geaenderten Kette warten: bis ein neuer Effekt
    /// Signal liefert, und hinter einem schon verzoegerten Weg, bis die Aenderung dort ankommt.
    fn follow_chains(&mut self, mixed: usize, latency: &impl Fn(usize) -> usize) {
        for i in 0..mixed {
            let s = self.slot_of(i);
            let known = self.used_was.get(s).copied().unwrap_or(false);
            let Some(kept) = self.chain.get_mut(s) else {
                continue;
            };
            let now = latency(i);
            let old = if known { *kept } else { 0 };
            *kept = now;
            if now == old {
                continue;
            }
            let path = if known {
                self.out_taps.get(s).map_or(0, Tap::current)
            } else {
                0
            };
            let wait = match now.checked_sub(old) {
                // Die Ueberblendung der Kette liegt ganz vor der des Abgriffs.
                Some(added) => added.max(path + added.min(self.fade_len as usize)),
                None => path,
            };
            self.wait = self.wait.max(wait);
        }
    }

    /// Eine neue Spur und ein neuer Send haben nichts Gehoertes: ihre Abgriffe beginnen am Ziel.
    fn start_new(&mut self, plan: &Plan, mixed: usize) {
        for (i, track) in plan.tracks.iter().enumerate().take(mixed) {
            let s = self.slot_of(i);
            let new_track = !self.used_was.get(s).copied().unwrap_or(false);
            if self.started {
                if new_track {
                    if let (Some(tap), Some(&goal)) =
                        (self.content_taps.get_mut(s), self.goal_content.get(i))
                    {
                        tap.snap(goal);
                    }
                    if let (Some(tap), Some(&goal)) =
                        (self.out_taps.get_mut(s), self.goal_out.get(i))
                    {
                        tap.snap(goal);
                    }
                }
                for (k, send) in track.sends.iter().enumerate() {
                    if send.is_some()
                        && (new_track || !self.removed.had_send(s, k))
                        && let (Some(tap), Some(&goal)) = (
                            self.send_taps.get_mut(s * MAX_SENDS + k),
                            self.goal_send.get(i * MAX_SENDS + k),
                        )
                    {
                        tap.snap(goal);
                    }
                }
            }
            let slot = &self.slot;
            let new_track = !self.used_was.get(s).copied().unwrap_or(false);
            self.removed.remember(s, track, new_track, |t| {
                (t < mixed).then(|| slot.get(t).copied()).flatten()
            });
        }
    }

    /// Index der Spur des Plans auf Platz `s`.
    fn index_of(&self, s: usize) -> Option<usize> {
        self.slot.iter().take(self.mixed).position(|&x| x == s)
    }

    /// Die Indizes hinter dem Plan, auf denen geloeschte Spuren ausspielen koennen.
    pub(crate) fn removed_range(&self) -> std::ops::Range<usize> {
        self.mixed..PLAN_MIX_TRACKS
    }

    /// Ob auf Index `i` eine geloeschte Spur ausspielt.
    pub(crate) fn is_removed(&self, i: usize) -> bool {
        i >= self.mixed && self.removed.draining(self.slot_of(i))
    }

    /// Ausgang der geloeschten Spur auf Index `i`.
    pub(crate) fn removed_output(&self, i: usize) -> Exit {
        self.removed.output(
            self.slot_of(i),
            |s| self.index_of(s),
            |s| self.draining_index(s),
        )
    }

    /// Verbleibende Frames der Ausblendung auf Index `i`, danach um `n` weniger.
    pub(crate) fn take_fade(&mut self, i: usize, n: usize) -> u32 {
        self.removed.take_fade(self.slot_of(i), n)
    }

    /// Sends der geloeschten Spur auf Index `i`: Ziel und Abgriff vor dem Fader.
    pub(crate) fn removed_sends(&self, i: usize) -> [Option<(usize, bool)>; MAX_SENDS] {
        self.removed.sends(self.slot_of(i), |s| self.index_of(s))
    }

    /// Ob gerade eine Quelle in ein geloeschtes Ziel ueberblendet (`handover`).
    pub(crate) fn handing_over(&self) -> bool {
        self.removed.handover.open()
    }

    /// Index, auf dem der geloeschte Platz `s` ausspielt.
    fn draining_index(&self, s: usize) -> Option<usize> {
        self.removed_range()
            .find(|&g| self.slot_of(g) == s && self.removed.draining(s))
    }

    /// Das geloeschte Ziel, in das der Ausgang der Spur auf Index `i` noch ausblendet.
    pub(crate) fn handover_output(&self, i: usize) -> Option<usize> {
        let target = self.removed.handover.output(self.slot_of(i))?;
        self.draining_index(target)
    }

    /// So lange wartet der Ausgang der geloeschten Spur auf Index `i` noch hinter ihrem Fader.
    pub(crate) fn removed_out_delay(&self, i: usize) -> usize {
        self.out_taps.get(self.slot_of(i)).map_or(0, Tap::current)
    }

    /// Die Blende dieses Ausgangs fuer `n` Frames, `late` gilt beim ersten Mal.
    pub(crate) fn handover_blend(&mut self, i: usize, n: usize, late: usize) -> Blend {
        let slot = self.slot_of(i);
        self.removed.handover.advance(slot, n, late)
    }

    /// Das geloeschte Ziel, in das der Send `k` noch ausblendet, und ob er vor dem Fader abgreift.
    pub(crate) fn handover_send(&self, i: usize, k: usize) -> Option<(usize, bool)> {
        let (target, pre) = self.removed.handover.send(self.slot_of(i), k)?;
        Some((self.draining_index(target)?, pre))
    }

    /// Ob die Rampe dieses Sends noch auf 0 zu stellen ist, liefert das nur einmal.
    pub(crate) fn take_fresh_send(&mut self, i: usize, k: usize) -> bool {
        let slot = self.slot_of(i);
        self.removed.handover.take_fresh(slot, k)
    }

    /// Die Insert Kette, die die geloeschte Spur auf Index `i` hatte.
    pub(crate) fn removed_chain(&self, i: usize) -> Option<usize> {
        let s = self.slot_of(i);
        self.removed.had_chain(s).then_some(s)
    }

    /// Frames, die diese Kette noch rechnet, danach um `n` weniger. Beim ersten Mal so viele, wie
    /// vor ihr und in ihr (`latency`) stecken, dazu die Ausblendung des alten Plans und die ihres
    /// eigenen Ausgangs. Leert die app sie schon (`leaving`), blendet ihr Ausgang sofort mit dem
    /// alten Plan aus, sonst hoebe der Wechsel zum Trockensignal den Pegel an.
    pub(crate) fn take_ring(&mut self, i: usize, n: usize, latency: usize, leaving: bool) -> u32 {
        let s = self.slot_of(i);
        let content = self.content_taps.get(s).map_or(0, Tap::current);
        let first = if leaving {
            PLAN_FADE_FRAMES
        } else {
            let held = u32::try_from(content + latency).unwrap_or(u32::MAX);
            held.saturating_add(2 * PLAN_FADE_FRAMES)
        };
        self.removed.take_ring(s, n, first)
    }

    /// Die geloeschte Spur auf Index `i` ist ausgespielt.
    pub(crate) fn finish_removed(&mut self, i: usize) {
        let s = self.slot_of(i);
        self.removed.set_draining(s, false);
        self.removed.lose_target(s);
        self.reset_slot(s);
    }

    /// Legt Werte je Spur (`stride` je Spur hintereinander) nach einem Planwechsel so um, dass
    /// sie ihrer Spur folgen, `was` ist gleich gross. Sonst wirkte die Rampe, das Tor oder der
    /// Merker einer anderen Spur auf das Signal. Ohne gewechselten Index geschieht nichts.
    pub(crate) fn follow<T: Copy>(&self, values: &mut [T], was: &mut [T], stride: usize) {
        if !self.moved || values.len() != was.len() || stride == 0 {
            return;
        }
        was.copy_from_slice(values);
        for (now, &from) in values.chunks_mut(stride).zip(self.from.iter()) {
            if let Some(old) = was.get(from * stride..from * stride + now.len()) {
                now.copy_from_slice(old);
            }
        }
    }

    /// Ob die Spur des Plans auf Index `i` beim letzten [`Compensation::recompute`] neu kam.
    pub(crate) fn is_new(&self, i: usize) -> bool {
        i < self.mixed && !self.used_was.get(self.slot_of(i)).copied().unwrap_or(false)
    }

    /// Je Index der bisherige, einmal nach jedem [`Compensation::recompute`], das Indizes
    /// gewechselt hat. Fuer Merker ausserhalb des Mixers, die sich nicht kopieren lassen.
    pub(crate) fn take_moves(&mut self) -> Option<&[usize]> {
        std::mem::take(&mut self.report).then_some(&self.from)
    }

    /// Der naechste [`Compensation::recompute`] gehoert zu einem Planwechsel, dessen alter Plan
    /// jetzt ausblendet.
    pub(crate) fn expect_tail(&mut self) {
        self.fresh_tail = true;
    }

    /// Wohin der Inhalt gehoert, den der ausblendende alte Plan fuer seinen Index `old` liefert:
    /// zur selben Spur im neuen Plan, bei einer geloeschten dorthin, wo sie ausspielt. So geht
    /// die Ausblendung durch ihre Kette, ihren Fader und ihre Leitungen.
    pub(crate) fn moved_to(&self, old: usize) -> usize {
        self.tail.get(old).copied().unwrap_or(old)
    }

    /// Verteilt die Plaetze der Leitungen: eine Spur mit Insert Kette nimmt deren Nummer, die
    /// anderen die uebrigen. Ein Platz, den eine Spur neu belegt, beginnt leer. Die Plaetze
    /// geloeschter Spuren mit Signal in den Leitungen kommen direkt hinter den Plan.
    fn assign_slots(&mut self, plan: &Plan, mixed: usize) {
        let mut taken = [false; PLAN_MIX_TRACKS];
        let mut placed = [false; PLAN_MIX_TRACKS];
        for (i, t) in plan.tracks.iter().enumerate().take(mixed) {
            if let Some(c) = t.inserts
                && taken.get(c) == Some(&false)
                && let (Some(slot), Some(done), Some(used)) =
                    (self.slot.get_mut(i), placed.get_mut(i), taken.get_mut(c))
            {
                *slot = c;
                *done = true;
                *used = true;
            }
        }
        let mut free = 0;
        // Der eigene Index, wenn er frei ist, sonst der naechste freie Platz.
        let mut pick = |i: usize, taken: &mut [bool; PLAN_MIX_TRACKS]| {
            let at = if taken.get(i) == Some(&false) {
                i
            } else {
                while taken.get(free) == Some(&true) {
                    free += 1;
                }
                free
            };
            if let Some(used) = taken.get_mut(at) {
                *used = true;
            }
            at
        };
        for (i, (slot, &done)) in self
            .slot
            .iter_mut()
            .zip(placed.iter())
            .enumerate()
            .take(mixed)
        {
            if !done {
                *slot = pick(i, &mut taken);
            }
        }
        for (used, &now) in self.used.iter_mut().zip(taken.iter()) {
            *used = now;
        }
        // Uebernimmt eine Spur des Plans den Platz einer ausspielenden, ist diese als Ziel weg.
        for (s, &planned) in taken.iter().enumerate() {
            if planned && self.removed.draining(s) {
                self.removed.lose_target(s);
            }
        }
        let vanished = |s: usize| {
            !taken.get(s).copied().unwrap_or(true)
                && (self.used_was.get(s).copied().unwrap_or(false) || self.removed.draining(s))
        };
        let mut gone: [bool; PLAN_MIX_TRACKS] = std::array::from_fn(vanished);
        let depth = self.removed.keep_targets(&mut gone, vanished);
        for (s, &gone) in gone.iter().enumerate() {
            self.removed.set_draining(s, gone);
        }
        // Quellen vor ihren Zielen: so liegt ihr Signal im Bus, bevor das Ziel ihn ausspielt.
        let mut next = mixed;
        let deepest = depth.iter().copied().max().unwrap_or(0);
        for level in (0..=deepest).rev() {
            for (s, (&gone, &at)) in gone.iter().zip(depth.iter()).enumerate() {
                if !gone || at != level {
                    continue;
                }
                if let (Some(slot), Some(used)) = (self.slot.get_mut(next), taken.get_mut(s)) {
                    *slot = s;
                    *used = true;
                    next += 1;
                } else {
                    // Kein Index mehr frei, der Rest verfaellt.
                    self.removed.set_draining(s, false);
                }
            }
        }
        for (i, slot) in self.slot.iter_mut().enumerate().skip(next) {
            *slot = pick(i, &mut taken);
        }
        for s in 0..PLAN_MIX_TRACKS {
            let now = self.used.get(s).copied().unwrap_or(false);
            let new = now && !self.used_was.get(s).copied().unwrap_or(false);
            if new || (!now && !self.removed.draining(s)) {
                self.reset_slot(s);
            }
        }
    }

    /// Leert die Leitungen eines Platzes und stellt seine Abgriffe auf 0.
    fn reset_slot(&mut self, slot: usize) {
        for bank in [&mut self.content, &mut self.post, &mut self.pre] {
            if let Some(line) = bank.get_mut(slot) {
                line.clear();
            }
        }
        for tap in [self.content_taps.get_mut(slot), self.out_taps.get_mut(slot)]
            .into_iter()
            .flatten()
        {
            tap.snap(0);
        }
        if let Some(sends) = self
            .send_taps
            .get_mut(slot * MAX_SENDS..(slot + 1) * MAX_SENDS)
        {
            sends.iter_mut().for_each(|tap| tap.snap(0));
        }
    }

    /// Stellt die Abgriffe der ersten `span` Spuren auf ihre Ziele ein, `pre(i, k)` sagt, ob der
    /// Send vor dem Fader abgreift (`None` fuer einen freien Platz). `held` sind die Spuren, die
    /// wegen des Mithoerens nicht warten (`delay_push`). `false`, wenn nichts zu verzoegern ist:
    /// dann gehen alle Wege ohne Leitungen.
    pub(crate) fn begin(
        &mut self,
        span: usize,
        frames: usize,
        pre: impl Fn(usize, usize) -> Option<bool>,
        held: &[bool],
    ) -> bool {
        let started = std::mem::replace(&mut self.started, true);
        // `wait` ist eine Frist: sie gilt auch fuer Ziele, die ein Abgriff erst spaeter bekommt
        // (nach seiner Ueberblendung, durch einen weiteren Planwechsel).
        let wait = self.wait;
        self.wait = wait.saturating_sub(frames);
        if !self.wanted && !self.active {
            return false;
        }
        let span = span.min(PLAN_MIX_TRACKS);
        let goals = Goals {
            out: &self.goal_out,
            send: &self.goal_send,
        };
        let (slot, chain) = (&self.slot, &self.chain);
        let latency = |i: usize| {
            let slot = slot.get(i).copied().unwrap_or(0);
            chain.get(slot).copied().unwrap_or(0)
        };
        self.push
            .compute(held, goals, latency, self.fade_len as usize);
        // Verschiebt sich Ausgleich vor die Ketten, schalten erst die wachsenden Abgriffe,
        // sobald ihre Leitungen reichen.
        let raised = self.push.raised();
        let mut early = wait;
        for i in 0..span {
            if self.is_removed(i) {
                continue;
            }
            let slot = self.slot_of(i);
            let content = self.content_delay(i);
            let out = self.push.out(i, self.goal_out.get(i).copied().unwrap_or(0));
            if let Some(kept) = self.out_now.get_mut(i) {
                *kept = out;
            }
            let grows = |tap: Option<&Tap>, line: Option<&Line>, goal: usize| match (tap, line) {
                (Some(tap), Some(line)) if raised && goal > tap.target() => {
                    goal.saturating_sub(line.filled())
                }
                _ => 0,
            };
            early = early
                .max(grows(
                    self.content_taps.get(slot),
                    self.content.get(slot),
                    content,
                ))
                .max(grows(self.out_taps.get(slot), self.post.get(slot), out));
            for k in 0..MAX_SENDS {
                let goal = self.goal_send.get(i * MAX_SENDS + k).copied().unwrap_or(0);
                let goal = self.push.send(i, k, goal);
                if let Some(kept) = self.send_now.get_mut(i * MAX_SENDS + k) {
                    *kept = goal;
                }
                if let Some(is_pre) = pre(i, k) {
                    let line = if is_pre { &self.pre } else { &self.post };
                    let tap = self.send_taps.get(slot * MAX_SENDS + k);
                    early = early.max(grows(tap, line.get(slot), goal));
                }
            }
        }
        for k in 0..self.push.keys() {
            let need = self.keys.aim(k, self.push.key(k).0);
            early = early.max(if raised { need } else { 0 });
        }
        for k in 0..self.push.taps() {
            let need = self.cables.aim(k, self.push.tap(k).0);
            early = early.max(if raised { need } else { 0 });
        }

        let set = |tap: &mut Tap, goal: usize, filled: usize, wait: usize| {
            if started {
                tap.retarget(goal, filled, wait);
            } else {
                tap.snap(goal);
            }
        };
        // Schrumpft ein Abgriff dabei, wartet er, bis das Verschobene durch die Ketten ist.
        let after = |push: &Push, source: usize, tap: &Tap, goal: usize| {
            if raised && goal < tap.target() {
                early + push.lag(source)
            } else {
                early
            }
        };
        let mut busy = false;
        set(
            &mut self.direct_tap,
            self.goal_direct,
            self.direct.filled(),
            wait,
        );
        busy |= self.direct_tap.busy();
        busy |= self.removed_range().any(|i| self.is_removed(i));
        for i in 0..span {
            // Geloeschte Spuren behalten ihre Verzoegerungen.
            if self.is_removed(i) {
                continue;
            }
            let slot = self.slot_of(i);
            let content = self.content_delay(i);
            if let (Some(tap), Some(line)) =
                (self.content_taps.get_mut(slot), self.content.get(slot))
            {
                set(tap, content, line.filled(), early);
                busy |= tap.busy();
            }
            if let (Some(tap), Some(&goal), Some(line)) = (
                self.out_taps.get_mut(slot),
                self.out_now.get(i),
                self.post.get(slot),
            ) {
                let wait = after(&self.push, i, tap, goal);
                set(tap, goal, line.filled(), wait);
                busy |= tap.busy();
            }
            for k in 0..MAX_SENDS {
                let Some(tap) = self.send_taps.get_mut(slot * MAX_SENDS + k) else {
                    continue;
                };
                let Some(is_pre) = pre(i, k) else {
                    tap.snap(0);
                    continue;
                };
                let line = if is_pre { &self.pre } else { &self.post };
                if let (Some(&goal), Some(line)) =
                    (self.send_now.get(i * MAX_SENDS + k), line.get(slot))
                {
                    let wait = after(&self.push, i, tap, goal);
                    set(tap, goal, line.filled(), wait);
                    busy |= tap.busy();
                }
            }
        }
        let push = &self.push;
        busy |= self.cables.begin(|k, tap, goal, filled| {
            let wait = after(push, push.tap(k).1, tap, goal);
            set(tap, goal, filled, wait);
        });
        busy |= self.keys.begin(|k, tap, goal, filled| {
            let wait = after(push, push.key(k).1, tap, goal);
            set(tap, goal, filled, wait);
        });
        // Zurueck auf 0 und verklungen: die Leitungen vergessen ihren Inhalt.
        if self.active && !busy {
            self.direct.clear();
            for bank in [&mut self.content, &mut self.post, &mut self.pre] {
                bank.iter_mut().for_each(Line::clear);
            }
            self.cables.clear();
            self.keys.clear();
        }
        self.active = busy;
        busy
    }

    /// Gibt die Spuren in `held` frei, die nicht mehr mitgehoert werden, sobald alles still ist,
    /// dessen Wege sich dabei aendern. Waehrend eines Tons ginge das nur mit einem doppelten oder
    /// fehlenden Stueck. `busy` sagt, ob eine Spur im Stueck klang oder ihre Kette noch ausklingt.
    pub(crate) fn release(
        &mut self,
        held: &mut [bool],
        monitored: impl Fn(usize) -> bool,
        busy: impl Fn(usize) -> bool,
    ) {
        let idle = |i: usize| !held.get(i).copied().unwrap_or(false) || monitored(i);
        if (0..held.len()).all(idle) {
            return;
        }
        let sounding = |i: usize| self.push.touches(i) && (busy(i) || !self.content_is_empty(i));
        if (self.wanted || self.active) && (0..PLAN_MIX_TRACKS).any(sounding) {
            return;
        }
        for (i, held) in held.iter_mut().enumerate() {
            *held &= monitored(i);
        }
        // Alles ist still: die Abgriffe springen zurueck. Blendeten sie erst im naechsten Stueck,
        // kaeme ein Clip, der dort einsetzt, noch um die Verschiebung versetzt.
        self.snap_back();
    }

    /// Stellt alle Abgriffe, die eine Verschiebung betraf, sofort auf ihr Ziel ohne sie.
    fn snap_back(&mut self) {
        for i in 0..self.mixed {
            if !self.push.touches(i) {
                continue;
            }
            let s = self.slot_of(i);
            if let (Some(tap), Some(&goal)) =
                (self.content_taps.get_mut(s), self.goal_content.get(i))
            {
                tap.snap(goal);
            }
            if let (Some(tap), Some(&goal)) = (self.out_taps.get_mut(s), self.goal_out.get(i)) {
                tap.snap(goal);
            }
            for k in 0..MAX_SENDS {
                if let (Some(tap), Some(&goal)) = (
                    self.send_taps.get_mut(s * MAX_SENDS + k),
                    self.goal_send.get(i * MAX_SENDS + k),
                ) {
                    tap.snap(goal);
                }
            }
        }
        for k in 0..self.push.keys() {
            self.keys.snap(k, self.push.key_base(k));
        }
        for k in 0..self.push.taps() {
            self.cables.snap(k, self.push.tap_base(k));
        }
        self.push.clear();
    }

    /// Ob in der Leitung des Abgriffs `k` im Plan noch etwas steckt, siehe [`TapDelays::holds`].
    pub(crate) fn cable_holds(&mut self, k: usize) -> bool {
        self.cables.holds(k)
    }

    /// Schickt ein Stueck des Abgriffs `k` im Plan durch seine Leitung, siehe [`TapDelays::run`].
    pub(crate) fn run_cable(
        &mut self,
        k: usize,
        signal: Option<(&[f32], &[f32])>,
        n: usize,
        sink: impl FnMut(usize, f32, f32),
    ) -> bool {
        self.cables.run(k, signal, n, self.fade_len, sink)
    }

    /// Schickt ein Stueck des Schluessels `k` im Plan durch seine Leitung nach `sink`, ohne
    /// `signal` Stille. `false`, wenn nichts mehr kommt.
    pub(crate) fn run_key(
        &mut self,
        k: usize,
        signal: Option<(&[f32], &[f32])>,
        n: usize,
        sink: impl FnMut(usize, f32, f32),
    ) -> bool {
        if signal.is_none() && !self.keys.holds(k) {
            return false;
        }
        self.keys.run(k, signal, n, self.fade_len, sink)
    }

    fn slot_of(&self, track: usize) -> usize {
        self.slot.get(track).copied().unwrap_or(0)
    }

    /// Verzoegert, was schon direkt in der Summe liegt, an Ort und Stelle.
    pub(crate) fn delay_direct(&mut self, left: &mut [f32], right: &mut [f32]) {
        if !self.direct_tap.busy() {
            self.direct.clear();
            return;
        }
        let n = left.len().min(right.len());
        self.direct.write(left, right);
        self.direct_tap
            .read(&self.direct, n, self.fade_len, |k, l, r| {
                if let (Some(dl), Some(dr)) = (left.get_mut(k), right.get_mut(k)) {
                    *dl = l;
                    *dr = r;
                }
            });
    }

    /// Verzoegert den eigenen Inhalt der Spur an Ort und Stelle. `used` sagt, ob der Bus Signal
    /// hat, sonst gilt sein Inhalt als Stille. Liefert `true`, wenn der Bus jetzt das
    /// verzoegerte Signal traegt.
    pub(crate) fn delay_content(
        &mut self,
        track: usize,
        left: &mut [f32],
        right: &mut [f32],
        used: bool,
    ) -> bool {
        let slot = self.slot_of(track);
        let (Some(line), Some(tap)) = (self.content.get_mut(slot), self.content_taps.get_mut(slot))
        else {
            return false;
        };
        if !tap.busy() {
            line.clear();
            return false;
        }
        let n = left.len().min(right.len());
        if used {
            line.write(left, right);
        } else if !line.drain(n, tap.reach()) {
            tap.snap(tap.target());
            return false;
        }
        tap.read(line, n, self.fade_len, |k, l, r| {
            if let (Some(dl), Some(dr)) = (left.get_mut(k), right.get_mut(k)) {
                *dl = l;
                *dr = r;
            }
        });
        true
    }

    /// Schreibt das Signal vor (`pre`) oder hinter dem Fader in seine Leitung, `None` ist Stille
    /// von `n` Frames. Liefert, wie die Abgriffe dahinter zu bedienen sind.
    pub(crate) fn feed(
        &mut self,
        track: usize,
        pre: bool,
        sends: impl Fn(usize) -> Option<bool>,
        signal: Option<(&[f32], &[f32])>,
        n: usize,
    ) -> Feed {
        let slot = self.slot_of(track);
        let mut reach = 0;
        if !pre && let Some(tap) = self.out_taps.get(slot) {
            reach = tap.reach();
        }
        for k in 0..MAX_SENDS {
            // Beide Leitungen halten die Vorgeschichte fuer alle Sends: wechselt einer den
            // Abgriff, hat er sie sofort.
            if sends(k).is_some()
                && let Some(tap) = self.send_taps.get(slot * MAX_SENDS + k)
            {
                reach = reach.max(tap.reach());
            }
        }
        let direct = if signal.is_some() {
            Feed::Direct
        } else {
            Feed::Nothing
        };
        let bank = if pre { &mut self.pre } else { &mut self.post };
        let Some(line) = bank.get_mut(slot) else {
            return direct;
        };
        if reach == 0 {
            line.clear();
            return direct;
        }
        match signal {
            Some((l, r)) => {
                line.write(l, r);
                Feed::Delayed
            }
            None if line.drain(n, reach) => Feed::Delayed,
            None => Feed::Nothing,
        }
    }

    /// Liest den Ausgang der Spur aus der Leitung hinter dem Fader, nach [`Feed::Delayed`].
    pub(crate) fn read_out(&mut self, track: usize, n: usize, sink: impl FnMut(usize, f32, f32)) {
        let slot = self.slot_of(track);
        if let (Some(tap), Some(line)) = (self.out_taps.get_mut(slot), self.post.get(slot)) {
            tap.read(line, n, self.fade_len, sink);
        }
    }

    /// Liest den Send `k` der Spur aus der Leitung seines Abgriffs, nach [`Feed::Delayed`].
    /// Frames vor dem Anfang der Leitung bleiben weg: die Rampe des Pegels wartet auf das Signal.
    pub(crate) fn read_send(
        &mut self,
        track: usize,
        k: usize,
        pre: bool,
        n: usize,
        mut sink: impl FnMut(usize, f32, f32),
    ) {
        let slot = self.slot_of(track);
        let bank = if pre { &self.pre } else { &self.post };
        if let (Some(tap), Some(line)) =
            (self.send_taps.get_mut(slot * MAX_SENDS + k), bank.get(slot))
        {
            let heard = line.filled().saturating_sub(tap.current());
            let silent = n.saturating_sub(heard);
            tap.read(line, n, self.fade_len, |f, l, r| {
                if f >= silent {
                    sink(f, l, r);
                }
            });
        }
    }

    /// Ein Send, der still ist, springt auf sein Ziel: es gibt nichts zu ueberblenden.
    pub(crate) fn snap_send(&mut self, track: usize, k: usize) {
        let slot = self.slot_of(track);
        let goal = self.send_now.get(track * MAX_SENDS + k).copied();
        if let (Some(tap), Some(goal)) = (self.send_taps.get_mut(slot * MAX_SENDS + k), goal) {
            tap.snap(goal);
        }
    }

    /// Die Spur ist still und ihre Leitungen sind leer: die Abgriffe springen auf ihr Ziel.
    pub(crate) fn snap_track(&mut self, track: usize) {
        let slot = self.slot_of(track);
        let goal = self.out_now.get(track).copied().unwrap_or(0);
        if self.post.get(slot).is_some_and(|l| l.filled() == 0)
            && let Some(tap) = self.out_taps.get_mut(slot)
        {
            tap.snap(goal);
        }
    }
}

/// Wie die Abgriffe einer Leitung zu bedienen sind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Feed {
    /// Nichts verzoegert: die Wege nehmen das Signal selbst.
    Direct,
    /// Die Wege lesen aus der Leitung.
    Delayed,
    /// Kein Signal und nichts mehr in der Leitung.
    Nothing,
}
