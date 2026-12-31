//! Wie spaet man sich beim Mithoeren hoert (ADR 0027 und 0074): ein Impuls am Eingang des
//! Monitorings bis zum Ausgang der Engine, mit getrennten Bloecken fuer Ein und Ausgang.
//!
//! Gezaehlt sind Frames von der Erfassung bis zum gerechneten Ausgang: der Block des Eingangs,
//! der Vorrat im Ring, die Kette, der Master und der Begrenzer. Nicht gezaehlt sind die Wandler
//! und der Puffer des Ausgabestreams, die haengen am Geraet.
//!
//! `cargo test -p rustdaw-engine --test monitor_latency -- --nocapture` druckt die Tabelle.

mod switched;

use std::sync::Arc;

use rustdaw_dsp::rack::RackKind;
use rustdaw_engine::{
    AudioRegion, ClipAudio, Command, CommandSender, Engine, InsertFx, InsertKind, InsertTarget,
    MonitorControl, MonitorInput, MonitorStats, Plan, PlanTrack, TempoTable, demo_engine,
};

const SR: u32 = 48_000;
/// Block des Ausgabestreams.
const OUT: usize = 64;
/// Latenz des langsamen Effekts, mehr als die ganze Gesangskette.
const SLOW: usize = 2048;
/// Einschwingen: so lange findet der Ring seine Laenge.
const WARMUP: usize = 3 * SR as usize;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Slow {
    Nowhere,
    OtherTrack,
    Master,
}

#[derive(Clone, Copy, Debug)]
struct Setup {
    live: bool,
    /// Mit Delay und Plate am Ende der Kette.
    echo: bool,
    slow: Slow,
    playing: bool,
}

/// Die Gesangskette aus der Meldung, die mit `echo` mit Delay und Plate endet.
fn vocal_chain(echo: bool) -> Vec<InsertFx> {
    let rack = |k: RackKind| InsertFx::rack(k, k.build(SR as f32));
    let builtin = |k: InsertKind| InsertFx::new(k, SR as f32);
    let mut chain = vec![
        rack(RackKind::Tuner),
        builtin(InsertKind::Denoise),
        builtin(InsertKind::Eq),
        rack(RackKind::Preamp73),
        builtin(InsertKind::Compressor),
        rack(RackKind::LevelLift),
        rack(RackKind::VocalComp),
        rack(RackKind::Refresher),
    ];
    if echo {
        chain.push(builtin(InsertKind::Delay));
        chain.push(rack(RackKind::Plate));
    }
    chain
}

fn set(tx: &mut CommandSender, target: InsertTarget, slot: usize, param: u8, value: f32) {
    tx.send(Command::SetInsertParam {
        target,
        slot,
        param,
        value,
    })
    .unwrap();
}

fn param(kind: RackKind, name: &str) -> u8 {
    let at = kind.params().iter().position(|p| p.name == name).unwrap();
    u8::try_from(at).unwrap()
}

/// Latenz der Kette ohne Mithoeren, aus den Effekten selbst.
fn chain_latency(s: Setup) -> usize {
    let mut chain = rustdaw_engine::InsertChain::new(SR as f32);
    for (slot, fx) in vocal_chain(s.echo).into_iter().enumerate() {
        chain.install(slot, Box::new(fx));
    }
    if s.live {
        chain.set_param(0, param(RackKind::Tuner, "Live"), 1.0);
    }
    chain.latency()
}

struct Rig {
    engine: Engine,
    /// Haelt den Sender am Leben.
    _tx: CommandSender,
    input: MonitorInput,
    control: MonitorControl,
}

/// Spur 0 singt (Kette 0), Spur 1 spielt nichts. Master: Soft Clip.
fn rig(s: Setup) -> Rig {
    rig_routed(s, |_| ())
}

/// Wie [`rig`], `route` aendert die Spuren des Plans: Spur 0 singt, Spur 1 ist die andere.
fn rig_routed(s: Setup, route: impl Fn(&mut Vec<PlanTrack>)) -> Rig {
    let (mut engine, mut tx) = demo_engine(SR as f32);
    let (input, control) = engine.take_monitor().unwrap();
    tx.send(Command::SetMaster(1.0)).unwrap();
    for (slot, fx) in vocal_chain(s.echo).into_iter().enumerate() {
        tx.install(InsertTarget::Plan(0), slot, fx).unwrap();
    }
    if s.live {
        let live = param(RackKind::Tuner, "Live");
        set(&mut tx, InsertTarget::Plan(0), 0, live, 1.0);
    }
    let clip = InsertFx::rack(RackKind::SoftClip, RackKind::SoftClip.build(SR as f32));
    tx.install(InsertTarget::Master, 0, clip).unwrap();
    match s.slow {
        Slow::Nowhere => {}
        Slow::OtherTrack => tx
            .install(InsertTarget::Plan(1), 0, switched::delay(SLOW))
            .unwrap(),
        Slow::Master => tx
            .install(InsertTarget::Master, 1, switched::delay(SLOW))
            .unwrap(),
    }
    let mut plan = Plan::new(1, SR);
    plan.tempo = TempoTable::constant(1.0);
    plan.tracks = (0..2)
        .map(|c| PlanTrack {
            inserts: Some(c),
            ..PlanTrack::default()
        })
        .collect();
    route(&mut plan.tracks);
    plan.regions = vec![silence()];
    tx.set_plan(Box::new(plan)).unwrap();
    if s.playing {
        tx.send(Command::Play).unwrap();
    }
    engine.prepare();
    control.set_track(0, true);
    Rig {
        engine,
        _tx: tx,
        input,
        control,
    }
}

/// Die beiden Streams auf einer gemeinsamen Uhr in Frames.
struct Streams {
    /// Block des Eingabestreams.
    block: usize,
    /// Ankunft eines Blocks nach seinem letzten Sample.
    phase: usize,
    /// Zusaetzliche, wechselnde Verspaetung der Ankunft, hoechstens so viele Frames.
    jitter: usize,
    /// Naechstes noch nicht geliefertes Sample des Eingangs.
    sent: usize,
    /// Stand der Uhr des Ausgangs.
    now: usize,
    rng: u64,
    late: usize,
}

impl Streams {
    fn new(block: usize, jitter: usize) -> Self {
        Self {
            block,
            phase: 17,
            jitter,
            sent: 0,
            now: 0,
            rng: 0x2545_f491_4f6c_dd1d,
            late: 0,
        }
    }

    /// Rechnet `frames` Frames des Ausgangs, `signal(i)` ist Sample `i` des Eingangs. Liefert
    /// die linke Seite.
    fn run(&mut self, r: &mut Rig, frames: usize, signal: impl Fn(usize) -> f32) -> Vec<f32> {
        let mut left = Vec::with_capacity(frames);
        let end = self.now + frames;
        while self.now < end {
            while self.sent + self.block + self.phase + self.late <= self.now {
                let data: Vec<f32> = (self.sent..self.sent + self.block)
                    .flat_map(|i| [signal(i); 2])
                    .collect();
                r.input.push(&data, 2);
                self.sent += self.block;
                self.rng ^= self.rng << 13;
                self.rng ^= self.rng >> 7;
                self.rng ^= self.rng << 17;
                self.late = (self.rng % (self.jitter as u64 + 1)) as usize;
            }
            let mut out = [0.0f32; 2 * OUT];
            r.engine.render(&mut out);
            left.extend(out.as_chunks::<2>().0.iter().map(|f| f[0]));
            self.now += OUT;
        }
        left
    }
}

fn peak(out: &[f32]) -> (usize, f32) {
    out.iter()
        .enumerate()
        .map(|(i, s)| (i, s.abs()))
        .fold((0, 0.0), |a, b| if b.1 > a.1 { b } else { a })
}

/// Verzoegerung eines Impulses in Frames, nach dem Einschwingen.
fn delay_of(r: &mut Rig, s: &mut Streams) -> usize {
    s.run(r, WARMUP, |_| 0.0);
    let at = s.sent + 3 * s.block + 5;
    let start = s.now;
    let out = s.run(r, SR as usize / 4, |i| if i == at { 0.8 } else { 0.0 });
    let (i, level) = peak(&out);
    assert!(level > 0.01, "Impuls nicht angekommen: {level}");
    start + i - at
}

#[test]
fn what_you_hear_of_yourself_does_not_depend_on_other_tracks() {
    let base = demo_engine(SR as f32).0.latency_samples();
    println!("Grundlast des Begrenzers {base}, Ausgang {OUT}, Werte in Frames bei {SR} Hz");
    println!("Live Delay+Plate langsam   | laeuft 64 256 1024 | steht 64 256 1024 | Kette");
    let mut wrong = Vec::new();
    for live in [false, true] {
        for echo in [true, false] {
            let mut none = Vec::new();
            for slow in [Slow::Nowhere, Slow::OtherTrack, Slow::Master] {
                let mut row = Vec::new();
                for playing in [true, false] {
                    for block in [64, 256, 1024] {
                        let setup = Setup {
                            live,
                            echo,
                            slow,
                            playing,
                        };
                        let mut r = rig(setup);
                        row.push(delay_of(&mut r, &mut Streams::new(block, 0)));
                    }
                }
                let chain = chain_latency(Setup {
                    live,
                    echo,
                    slow,
                    playing: true,
                });
                println!("{live:5} {echo:5} {slow:10?} | {row:?} | {chain}");
                if slow == Slow::Nowhere {
                    none = row;
                    continue;
                }
                // Ein langsamer Effekt auf dem Master wirkt, einer auf einer anderen Spur nicht.
                let extra = if slow == Slow::Master { SLOW } else { 0 };
                let want: Vec<usize> = none.iter().map(|d| d + extra).collect();
                if row != want {
                    wrong.push(format!(
                        "Live {live}, Echo {echo}, {slow:?}: {row:?} {want:?}"
                    ));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn delay_and_plate_add_nothing_to_the_dry_voice() {
    for live in [false, true] {
        let of = |echo| {
            let setup = Setup {
                live,
                echo,
                slow: Slow::Nowhere,
                playing: false,
            };
            delay_of(&mut rig(setup), &mut Streams::new(64, 0))
        };
        assert_eq!(of(true), of(false), "Live {live}");
    }
}

/// Ein stiller Bereich weit hinten: ohne Inhalt im Plan spielte das Testmuster.
fn silence() -> AudioRegion {
    AudioRegion {
        stream_slot: None,
        fade: Default::default(),
        start_sample: 100 * u64::from(SR),
        len_samples: 1,
        source_offset_samples: 0,
        gain: 1.0,
        track: 0,
        audio: Arc::new(ClipAudio::mono(vec![0.0])),
    }
}

/// Nur ein Effekt auf der Spur, sonst wie [`rig`].
fn single(fx: Option<InsertFx>, playing: bool, regions: Vec<AudioRegion>) -> Rig {
    let (mut engine, mut tx) = demo_engine(SR as f32);
    let (input, control) = engine.take_monitor().unwrap();
    tx.send(Command::SetMaster(1.0)).unwrap();
    if let Some(fx) = fx {
        tx.install(InsertTarget::Plan(0), 0, fx).unwrap();
    }
    let mut plan = Plan::new(1, SR);
    plan.tempo = TempoTable::constant(1.0);
    plan.tracks = vec![PlanTrack {
        inserts: Some(0),
        ..PlanTrack::default()
    }];
    plan.regions = regions;
    plan.regions.push(silence());
    tx.set_plan(Box::new(plan)).unwrap();
    if playing {
        tx.send(Command::Play).unwrap();
    }
    engine.prepare();
    Rig {
        engine,
        _tx: tx,
        input,
        control,
    }
}

/// Ein kurzer Ton mit weichen Raendern.
fn burst(i: usize) -> f32 {
    const LEN: usize = 2_400;
    if i >= LEN {
        return 0.0;
    }
    let window = (std::f32::consts::PI * i as f32 / LEN as f32).sin();
    0.3 * window * (std::f32::consts::TAU * 330.0 * i as f32 / SR as f32).sin()
}

/// Ein Effekt mit Fahne unter seinem Namen.
type Build = (&'static str, fn() -> InsertFx);

/// Gleiche Regler, gleicher Klang: die Effekte mit Fahne tun beim Mithoeren nichts anderes als
/// bei der Wiedergabe.
#[test]
fn echo_and_reverb_sound_the_same_live_and_from_a_clip() {
    const START: usize = 24_000;
    const LEN: usize = 48_000;
    let effects: [Build; 5] = [
        ("Delay", || InsertFx::new(InsertKind::Delay, SR as f32)),
        ("Reverb", || InsertFx::new(InsertKind::Reverb, SR as f32)),
        ("Plate", || {
            InsertFx::rack(RackKind::Plate, RackKind::Plate.build(SR as f32))
        }),
        ("Raum", || {
            InsertFx::rack(RackKind::Room, RackKind::Room.build(SR as f32))
        }),
        ("Bandecho", || {
            InsertFx::rack(RackKind::TapeEcho, RackKind::TapeEcho.build(SR as f32))
        }),
    ];
    for (name, fx) in effects {
        // Wo landet Sample 0 des Eingangs? Gemessen an einem Impuls ohne Effekt, zur selben
        // Zeit wie nachher der Ton.
        let mut probe = single(None, true, Vec::new());
        probe.control.set_track(0, true);
        let at = START - 2_000;
        let out = Streams::new(OUT, 0).run(&mut probe, START, |i| if i == at { 0.8 } else { 0.0 });
        let ring = peak(&out).0 - at - probe.engine.latency_samples();

        let mut live = single(Some(fx()), true, Vec::new());
        live.control.set_track(0, true);
        let mut s = Streams::new(OUT, 0);
        let from = START - ring;
        let heard = s.run(&mut live, LEN, |i| i.checked_sub(from).map_or(0.0, burst));

        let audio: Vec<f32> = (0..2_400).map(burst).collect();
        let region = AudioRegion {
            stream_slot: None,
            fade: Default::default(),
            start_sample: START as u64,
            len_samples: audio.len() as u64,
            source_offset_samples: 0,
            gain: 1.0,
            track: 0,
            audio: Arc::new(ClipAudio::mono(audio)),
        };
        let mut clip = single(Some(fx()), true, vec![region]);
        let played = Streams::new(OUT, 0).run(&mut clip, LEN, |_| 0.0);

        assert!(peak(&played).1 > 0.05, "{name}: nichts gespielt");
        let worst = heard
            .iter()
            .zip(&played)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max);
        assert!(worst < 1e-4, "{name}: Abweichung {worst}");
    }
}

fn since(now: MonitorStats, before: MonitorStats) -> (u64, u64) {
    (now.underrun - before.underrun, now.dropped - before.dropped)
}

fn dry() -> Setup {
    Setup {
        live: true,
        echo: false,
        slow: Slow::Nowhere,
        playing: false,
    }
}

/// Frames vom Eingang bis zum Ausgang, die nicht aus Kette, Master und Begrenzer kommen: der
/// Block des Eingangs und der Vorrat im Ring. Die Spur ist die langsamste, `latency_samples`
/// ist also genau dieser Rest.
fn waiting(r: &mut Rig, s: &mut Streams) -> usize {
    delay_of(r, s) - r.engine.latency_samples()
}

#[test]
fn the_ring_stays_as_short_as_the_blocks_allow() {
    for block in [64, 128, 256, 1024] {
        for jitter in [0, 48, 240] {
            let mut r = rig(dry());
            let mut s = Streams::new(block, jitter);
            let wait = waiting(&mut r, &mut s);
            let before = r.control.stats();
            s.run(&mut r, 5 * SR as usize, |_| 0.1);
            let (underrun, dropped) = since(r.control.stats(), before);
            println!("Block {block}, Jitter {jitter}: {wait} Frames, {underrun} {dropped}");
            assert_eq!(
                (underrun, dropped),
                (0, 0),
                "Block {block}, Jitter {jitter}"
            );
            // Ein Block Eingang, hoechstens zwei Bloecke und das Ungleichmass an Vorrat.
            let most = block + 2 * block.min(128) + jitter + OUT;
            assert!(
                wait <= most,
                "Block {block}, Jitter {jitter}: {wait} > {most}"
            );
        }
    }
}

/// Steht der Ausgang kurz (Aussetzer, Laden), bleibt das Gestaute nicht als Verzoegerung liegen.
#[test]
fn a_backlog_after_a_stalled_output_is_worked_off() {
    for block in [64, 1024] {
        let mut r = rig(dry());
        let mut s = Streams::new(block, 0);
        let fresh = waiting(&mut r, &mut s);
        // 30 ms lang rechnet niemand, der Eingang laeuft weiter.
        for _ in 0..(1_440 / block).max(1) {
            r.input.push(&vec![0.0; 2 * block], 2);
            s.sent += block;
            s.now += block;
        }
        let after = waiting(&mut r, &mut s);
        assert!(
            after <= fresh + 2 * OUT,
            "Block {block}: {fresh} -> {after}"
        );
    }
}

/// Der Send der mitgehoerten Spur wartet nicht auf die anderen Quellen seines Busses.
#[test]
fn a_send_of_the_monitored_track_does_not_wait_either() {
    let through_the_bus = |other: bool, pre_fader: bool| {
        let (mut engine, mut tx) = demo_engine(SR as f32);
        let (input, control) = engine.take_monitor().unwrap();
        tx.send(Command::SetMaster(1.0)).unwrap();
        if other {
            tx.install(InsertTarget::Plan(1), 0, switched::delay(SLOW))
                .unwrap();
        }
        let send = Some(rustdaw_engine::PlanSend {
            target: 2,
            level: 1.0,
            pre_fader,
            pan: 0.0,
        });
        let mut plan = Plan::new(1, SR);
        plan.tempo = TempoTable::constant(1.0);
        plan.tracks = (0..3)
            .map(|c| PlanTrack {
                inserts: Some(c),
                ..PlanTrack::default()
            })
            .collect();
        // Die Stimme ist nur ueber den Bus zu hoeren, direkt liegt ihr Fader unten.
        plan.tracks[0].gain = if pre_fader { 0.0 } else { 1.0 };
        plan.tracks[0].sends[0] = send;
        plan.tracks[1].sends[0] = send;
        plan.regions = vec![silence()];
        tx.set_plan(Box::new(plan)).unwrap();
        engine.prepare();
        control.set_track(0, true);
        let mut r = Rig {
            engine,
            _tx: tx,
            input,
            control,
        };
        delay_of(&mut r, &mut Streams::new(64, 0))
    };
    for pre_fader in [true, false] {
        let alone = through_the_bus(false, pre_fader);
        assert_eq!(through_the_bus(true, pre_fader), alone, "{pre_fader}");
    }
}

/// Die Aufnahme legt ihre Clips um `latency_samples` und die Wege des Geraets frueher (ADR 0027).
/// Dafuer muss der Song genau so spaet klingen, ob jemand mithoert oder nicht.
#[test]
fn the_song_stays_latency_samples_behind_while_monitoring() {
    const AT: u64 = 24_000;
    let click = |track| AudioRegion {
        start_sample: AT,
        track,
        audio: Arc::new(ClipAudio::mono(vec![0.8])),
        ..silence()
    };
    for monitored in [false, true] {
        for on in [0, 1] {
            let mut r = single(None, true, vec![click(on)]);
            r.control.set_track(0, monitored);
            r._tx
                .install(InsertTarget::Plan(1), 0, switched::delay(SLOW))
                .unwrap();
            let mut plan = Plan::new(2, SR);
            plan.tempo = TempoTable::constant(1.0);
            plan.tracks = (0..2)
                .map(|c| PlanTrack {
                    inserts: Some(c),
                    ..PlanTrack::default()
                })
                .collect();
            plan.regions = vec![click(on), silence()];
            r._tx.set_plan(Box::new(plan)).unwrap();
            r.engine.prepare();
            let out = Streams::new(OUT, 0).run(&mut r, SR as usize, |_| 0.0);
            let latency = r.engine.latency_samples();
            assert_eq!(
                peak(&out).0,
                AT as usize + latency,
                "mitgehoert {monitored}, Spur {on}"
            );
        }
    }
}

/// Haengt Busse an: Spur 2 ist die Gruppe oder Hauptspur, Spur 3 eine Gruppe darueber.
fn bus(tracks: &mut Vec<PlanTrack>, output: Option<usize>) {
    tracks.push(PlanTrack {
        inserts: Some(tracks.len()),
        output,
        ..PlanTrack::default()
    });
}

/// Die Stimme durch Gruppen und Hauptspuren, mit der langsamen Spur daneben oder darin.
#[test]
fn what_you_hear_of_yourself_does_not_depend_on_the_busses() {
    type Route = (&'static str, fn(&mut Vec<PlanTrack>));
    let routes: [Route; 6] = [
        ("direkt", |_| ()),
        ("Gruppe", |t| {
            bus(t, None);
            t[0].output = Some(2);
        }),
        ("Gruppe mit ihr darin", |t| {
            bus(t, None);
            t[0].output = Some(2);
            t[1].output = Some(2);
        }),
        ("Unterspur", |t| {
            bus(t, None);
            (t[0].output, t[0].layer) = (Some(2), true);
        }),
        ("Unterspur neben ihr", |t| {
            bus(t, None);
            for i in [0, 1] {
                (t[i].output, t[i].layer) = (Some(2), true);
            }
        }),
        ("Unterspur, Gruppe darueber", |t| {
            bus(t, Some(3));
            bus(t, None);
            (t[0].output, t[0].layer) = (Some(2), true);
        }),
    ];
    println!("Weg (langsame Spur laeuft mit) | Live aus 64 128 256 1024 | Live an 64 128 256 1024");
    let mut flat = Vec::new();
    let mut wrong = Vec::new();
    for (name, route) in routes {
        let mut row = Vec::new();
        for live in [false, true] {
            for block in [64, 128, 256, 1024] {
                let setup = Setup {
                    live,
                    echo: true,
                    slow: Slow::OtherTrack,
                    playing: true,
                };
                let mut r = rig_routed(setup, route);
                row.push(delay_of(&mut r, &mut Streams::new(block, 0)));
            }
        }
        println!("{name:26} | {:?} | {:?}", &row[..4], &row[4..]);
        if flat.is_empty() {
            flat = row;
        } else if row != flat {
            wrong.push(format!("{name}: {row:?} statt {flat:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
