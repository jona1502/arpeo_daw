//! Unterspuren im Plan (`PlanTrack::layer`), eine Ebene: eine Unterspur hat eigenen Pegel, Pan,
//! Stumm, Solo und Eingang, klingt aber durch Inserts, Fader, Pan und Sends ihrer Hauptspur.
//!
//! **Weg.** `output` der Unterspur ist die Hauptspur, der gewoehnliche Ausgangsweg eines Busses
//! summiert sie also vor deren Inserts zum eigenen Inhalt der Hauptspur. Reihenfolge
//! (`Plan::mix_order`), Latenzausgleich, Sends und Sidechain brauchen deshalb nichts Eigenes.
//!
//! **Pegel.** Der Pan einer Unterspur ist eine Balance (Mitte laesst beide Seiten bitgleich),
//! sonst verloere sie in der Mitte zweimal 3 dB. Das gilt fuer Startwerte, Live Werte und Pan
//! Automation. Ein Clip auf einer Unterspur mit 0 dB und Mitte klingt so bitgleich wie auf der
//! Hauptspur.
//!
//! **Stumm und Solo.** Stumm und Solo der Hauptspur gelten fuer die Familie (ihr Fader liegt
//! hinter allen, ihr Solo macht wie bei einem Bus alle Eingaenge hoerbar). Solo auf einer
//! Unterspur macht die Hauptspur hoerbar, damit ihre Kette laeuft, ihr **eigener** Inhalt (Clips,
//! Mithoeren) schweigt aber: ein Tor vor der Summe, Rampe ueber `PARAM_RAMP_MS`, beim Anlegen
//! reserviert. Die Hauptspur klingt ganz, wenn sie selbst Solo hat oder in einen Solo Bus gibt.
//! Weil das Tor vor den Inserts sitzt, bekommt auch ein Sidechain, dessen Quelle die Hauptspur
//! ist, ihren eigenen Inhalt dann nicht. Faehrt die Hauptspur gerade aus (fremdes Solo, Stumm), bleibt das Tor, wo es
//! ist, sonst blitzte ihr Inhalt kurz auf. Ist sie still, springt es.
//!
//! **Mithoeren.** Der Eingang einer Unterspur laeuft durch die Kette der Hauptspur. Die gilt
//! deshalb auch als mitgehoert: ein Effekt im Live Modus wartet nicht auf andere Spuren, dann
//! warten auch die Unterspuren nicht, und die Melodie fuer Tune kommt um die Latenz spaeter,
//! solange in der Familie kein hoerbarer Clip klingt.
//!
//! **Planwechsel.** Mit Unterspuren folgen Fader, Tore und der ausblendende alte Plan auch ohne
//! Latenz der Spur und nicht dem Index, und eine geloeschte Unterspur spielt durch Kette und Fader
//! ihrer Hauptspur aus (`delay_comp`). Sonst blitzte beim Einfuegen einer Spur ein schweigender
//! Inhalt auf, oder der Rest der Unterspur ginge an der Hauptspur vorbei.
//!
//! **Ohne Unterspuren** rechnet hier nichts, die Mischung bleibt bitgleich.

use crate::monitor::{MonitorMask, mask_clear, mask_set, mask_tracks};
use crate::notes::NOTE_BLOCK;
use crate::plan::PlanTrack;
use crate::plan_mix::PLAN_MIX_TRACKS;
use rustdaw_dsp::smooth::Ramp;

/// Familien und Tore, gehoert dem Mixer (Audio Thread). Alles ist beim Anlegen reserviert.
pub(crate) struct Layers {
    /// Hauptspur je Unterspur (Index im Plan).
    parent: Box<[Option<usize>]>,
    /// Ob eine Unterspur der Spur Solo hat.
    solo_below: Box<[bool]>,
    /// Ob der eigene Inhalt der Spur wegen eines Solos darunter schweigt.
    shut: Box<[bool]>,
    /// Ob in der Familie der Spur ein hoerbarer Clip klingt, fuer [`Layers::hear`].
    clip: Box<[bool]>,
    /// Tor vor dem eigenen Inhalt je Spur, 1 offen.
    pub(crate) gates: Box<[Ramp]>,
    /// Zwischenspeicher zum Umlegen der Tore nach einem Planwechsel (`Compensation::follow`).
    pub(crate) gates_was: Box<[Ramp]>,
    /// Ob der Plan Unterspuren hat.
    any: bool,
    /// Ob ein Tor nicht offen ist, auch nachdem die letzte Unterspur weg ist.
    closing: bool,
}

impl Layers {
    /// `ramp` ist die Laenge der Rampen in Frames.
    pub(crate) fn new(ramp: u32) -> Self {
        let flags = || vec![false; PLAN_MIX_TRACKS].into_boxed_slice();
        let gates = || vec![Ramp::new(1.0, ramp); PLAN_MIX_TRACKS].into_boxed_slice();
        Self {
            parent: vec![None; PLAN_MIX_TRACKS].into_boxed_slice(),
            solo_below: flags(),
            shut: flags(),
            clip: flags(),
            gates: gates(),
            gates_was: gates(),
            any: false,
            closing: false,
        }
    }

    /// Beginnt ein Stueck: uebernimmt die Familien aus den Spuren des Plans, `output` sind die
    /// gueltigen Ausgaenge des Stuecks. Liefert, ob die Tore zu stellen sind.
    pub(crate) fn begin(&mut self, tracks: &[PlanTrack], output: &[Option<usize>]) -> bool {
        let any = tracks.iter().take(PLAN_MIX_TRACKS).any(|t| t.layer);
        // Auch das Stueck nach der letzten Unterspur raeumt noch auf.
        if any || self.any {
            for (i, parent) in self.parent.iter_mut().enumerate() {
                let layer = tracks.get(i).is_some_and(|t| t.layer);
                *parent = output.get(i).copied().flatten().filter(|_| layer);
            }
            self.solo_below.fill(false);
            for (track, parent) in tracks.iter().zip(self.parent.iter()) {
                if track.solo
                    && let Some(below) = parent.and_then(|p| self.solo_below.get_mut(p))
                {
                    *below = true;
                }
            }
            self.shut.fill(false);
        }
        self.any = any;
        any || self.closing
    }

    /// Stellt das Tor der Spur `i`. `audible` ist ihr Fader Ziel, `fed` ob sie selbst Solo hat
    /// oder in ein Solo gibt, `silent` ob sie gerade nicht zu hoeren ist, `had_content` ob sie im
    /// letzten Stueck Inhalt hatte.
    pub(crate) fn aim(
        &mut self,
        i: usize,
        audible: bool,
        fed: bool,
        silent: bool,
        had_content: bool,
    ) {
        let shut = !fed && self.solo_below.get(i).copied().unwrap_or(false);
        if let Some(s) = self.shut.get_mut(i) {
            *s = shut;
        }
        let Some(gate) = self.gates.get_mut(i) else {
            return;
        };
        let snap = silent || !had_content;
        if snap || audible {
            gate.set_target(if shut { 0.0 } else { 1.0 });
        }
        if snap {
            gate.snap();
        }
    }

    /// Nach den Toren der ersten `span` Spuren: oeffnet die dahinter und merkt, ob noch eines
    /// nicht offen ist.
    pub(crate) fn settle(&mut self, span: usize) {
        for gate in self.gates.iter_mut().skip(span) {
            gate.set_target(1.0);
            gate.snap();
        }
        self.closing = self.gates.iter().take(span).any(|g| !open(g));
    }

    /// Wendet die Tore auf den eigenen Inhalt der Busse an, bevor die Unterspuren hineinsummieren.
    pub(crate) fn apply(
        &mut self,
        bus_l: &mut [f32],
        bus_r: &mut [f32],
        used: &[bool],
        span: usize,
        n: usize,
    ) {
        if !self.any && !self.closing {
            return;
        }
        for (i, (gate, &used)) in self.gates.iter_mut().zip(used).enumerate().take(span) {
            if open(gate) {
                continue;
            }
            if !used {
                gate.snap();
                continue;
            }
            let at = i * NOTE_BLOCK;
            let (Some(l), Some(r)) = (bus_l.get_mut(at..at + n), bus_r.get_mut(at..at + n)) else {
                continue; // kann nicht vorkommen, die Busse fassen `NOTE_BLOCK` Frames
            };
            for (l, r) in l.iter_mut().zip(r.iter_mut()) {
                let g = gate.tick();
                *l *= g;
                *r *= g;
            }
        }
    }

    /// Die Hauptspur der Spur `i`, ohne Unterspur sie selbst.
    pub(crate) fn root(&self, i: usize) -> usize {
        self.parent.get(i).copied().flatten().unwrap_or(i)
    }

    /// Ob der Plan Unterspuren hat.
    pub(crate) fn any(&self) -> bool {
        self.any
    }

    /// Merkt, in welchen Familien ein hoerbarer Clip klingt. Vor dem Eingang aufrufen, `used`
    /// sind die Busse mit Signal.
    pub(crate) fn note_clips(&mut self, used: &[bool]) {
        self.clip.fill(false);
        for (i, &used) in used.iter().enumerate().take(PLAN_MIX_TRACKS) {
            let heard = used && !self.shut.get(i).copied().unwrap_or(false);
            let root = self.root(i);
            if heard && let Some(clip) = self.clip.get_mut(root) {
                *clip = true;
            }
        }
    }

    /// Traegt fuer jede mitgehoerte Spur ihre Hauptspur ein: `monitored` die Spuren mit Eingang,
    /// `sung` davon die, auf denen kein Clip klingt.
    pub(crate) fn hear(&self, monitored: &mut MonitorMask, sung: &mut MonitorMask) {
        for track in mask_tracks(*monitored) {
            let root = self.root(track);
            mask_set(monitored, root);
            if self.clip.get(root).copied().unwrap_or(false) {
                mask_clear(sung, root);
            } else {
                mask_set(sung, root);
            }
        }
    }
}

/// Ob das Tor ganz offen steht.
fn open(gate: &Ramp) -> bool {
    gate.is_settled() && gate.get() == 1.0
}
