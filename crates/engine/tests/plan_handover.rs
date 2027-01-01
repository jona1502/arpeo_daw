//! Planwechsel bei laufender Wiedergabe, die das Ziel eines Sends oder einen Gruppenbus
//! loeschen: der Send endet nicht hart, und die Mitglieder springen nicht auf ihren neuen Weg,
//! sondern blenden ueber wie bei anderen Planwechseln.
//!
//! Alle Spuren spielen Gleichspannung, so ist jeder Sprung und jede Pegelspitze direkt ablesbar.

mod switched;

use std::sync::Arc;

use rustdaw_engine::{
    AudioRegion, ClipAudio, Command, CommandSender, Engine, InsertTarget, PLAN_FADE_FRAMES, Plan,
    PlanSend, PlanTrack, demo_engine,
};

const SR: u32 = 48_000;
const LONG: usize = 100_000;
const BLOCKS: [usize; 4] = [1, 37, 256, 1000];
const MEMBER: usize = 1;
const BUS: usize = 2;
const OTHER: usize = 3;

/// Eine Spur, `id` ist ihre Kettennummer und bleibt ueber Planwechsel, wie von der app.
#[derive(Clone, Copy)]
struct Spec {
    id: usize,
    gain: f32,
    /// Gleichspannung der Spur, 0 ohne eigenen Inhalt.
    level: f32,
    output: Option<usize>,
    /// Ziel, Pegel, vor dem Fader.
    send: Option<(usize, f32, bool)>,
}

fn spec(id: usize, level: f32) -> Spec {
    Spec {
        id,
        gain: 1.0,
        level,
        output: None,
        send: None,
    }
}

fn plan(id: u32, specs: &[Spec]) -> Box<Plan> {
    let index = |id: usize| specs.iter().position(|s| s.id == id);
    let mut p = Plan::new(id, SR);
    p.samples = vec![None; specs.len()];
    for (i, s) in specs.iter().enumerate() {
        let mut sends = [None; rustdaw_engine::MAX_SENDS];
        sends[0] = s.send.and_then(|(to, level, pre_fader)| {
            Some(PlanSend {
                target: index(to)?,
                level,
                pre_fader,
                pan: 0.0,
            })
        });
        p.tracks.push(PlanTrack {
            gain: s.gain,
            inserts: Some(s.id),
            output: s.output.and_then(index),
            sends,
            ..PlanTrack::default()
        });
        // Auch Spuren ohne Pegel haben eine Region, ohne Inhalt spielte das Testmuster.
        p.regions.push(AudioRegion {
            stream_slot: None,
            fade: Default::default(),
            start_sample: 0,
            len_samples: LONG as u64,
            source_offset_samples: 0,
            gain: 1.0,
            track: i,
            audio: Arc::new(ClipAudio::mono(vec![s.level; LONG])),
        });
    }
    Box::new(p)
}

/// Wie der Bus seinen Pegel bearbeitet.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Chain {
    None,
    /// Halbiert, ohne Latenz.
    Halving,
    /// Halbiert, 960 Frames spaet.
    Late,
}

fn install(tx: &mut CommandSender, chain: Chain) {
    if chain == Chain::None {
        return;
    }
    let target = InsertTarget::Plan(BUS);
    tx.install(target, 0, switched::switched()).unwrap();
    let live = chain == Chain::Halving;
    for (param, value) in [
        (switched::LIVE, f32::from(u8::from(live))),
        (switched::LEVEL, if live { 2.0 } else { 0.5 }),
    ] {
        tx.send(Command::SetInsertParam {
            target,
            slot: 0,
            param,
            value,
        })
        .unwrap();
    }
}

fn render(e: &mut Engine, frames: usize, block: usize) -> Vec<[f32; 2]> {
    let mut out = vec![0.0f32; 2 * frames];
    for b in out.chunks_mut(2 * block) {
        e.render(b);
    }
    out.as_chunks::<2>().0.to_vec()
}

/// Eine Verzoegerung auf der Spur `OTHER`, die laenger ist als die des Busses: dann wartet auch
/// der Bus hinter seiner Kette auf sie.
fn install_lag(tx: &mut CommandSender, lag: usize) {
    if lag > 0 {
        tx.install(InsertTarget::Plan(OTHER), 0, switched::delay(lag))
            .unwrap();
    }
}

/// Spielt `before`, wechselt zu `after` und prueft den Uebergang: kein Sprung, nie ueber oder
/// unter beiden Endpegeln, am Ende wie ein Lauf, der `after` von Anfang an spielt.
fn check(
    before: &[Spec],
    after: &[Spec],
    (chain, cleared, lag): (Chain, bool, usize),
    block: usize,
    what: &str,
) {
    let (mut e, mut tx) = demo_engine(SR as f32);
    tx.send(Command::SetMaster(1.0)).unwrap();
    install(&mut tx, chain);
    install_lag(&mut tx, lag);
    tx.set_plan(plan(1, before)).unwrap();
    tx.send(Command::Play).unwrap();
    e.prepare();
    let from = *render(&mut e, 8_192, 256).last().unwrap();

    let want = {
        let (mut e, mut tx) = demo_engine(SR as f32);
        tx.send(Command::SetMaster(1.0)).unwrap();
        install_lag(&mut tx, lag);
        tx.set_plan(plan(1, after)).unwrap();
        tx.send(Command::Play).unwrap();
        e.prepare();
        *render(&mut e, 8_192, 256).last().unwrap()
    };

    tx.set_plan(plan(2, after)).unwrap();
    if cleared {
        tx.send(Command::SetInsertKind {
            target: InsertTarget::Plan(BUS),
            slot: 0,
            kind: None,
        })
        .unwrap();
    }
    let out = render(&mut e, 8_192, block);
    // Doppelt so viel wie die gerade Rampe, der Ausklang einer geleerten Kette laeuft mit.
    let step = 2.0 * (want[0] - from[0]).abs() / PLAN_FADE_FRAMES as f32 + 1e-5;
    let (low, high) = (want[0].min(from[0]) - 1e-4, want[0].max(from[0]) + 1e-4);
    let mut last = from[0];
    for (i, f) in out.iter().enumerate() {
        assert!(
            (f[0] - last).abs() <= step,
            "{what}, Frame {i}: Sprung von {last} auf {} (hoechstens {step})",
            f[0]
        );
        assert!(
            f[0] >= low && f[0] <= high,
            "{what}, Frame {i}: {} ausserhalb {low}..{high}",
            f[0]
        );
        last = f[0];
    }
    assert!(
        (last - want[0]).abs() <= 1e-4,
        "{what}: {last} statt {want:?}"
    );
}

fn cases() -> impl Iterator<Item = (Chain, bool, usize)> {
    [
        (Chain::None, false),
        (Chain::Halving, false),
        (Chain::Halving, true),
        (Chain::Late, false),
    ]
    .into_iter()
    .flat_map(|(chain, cleared)| BLOCKS.map(|block| (chain, cleared, block)))
}

#[test]
fn members_of_a_deleted_group_fade_over_to_the_master() {
    let member = Spec {
        output: Some(BUS),
        ..spec(MEMBER, 0.4)
    };
    for gain in [1.0, 0.25] {
        let bus = Spec {
            gain,
            ..spec(BUS, 0.0)
        };
        let free = spec(MEMBER, 0.4);
        for (chain, cleared, block) in cases() {
            for order in [[member, bus], [bus, member]] {
                let what = format!("Bus {gain}, {chain:?}, geleert {cleared}, Block {block}");
                check(&order, &[free], (chain, cleared, 0), block, &what);
            }
        }
    }
}

#[test]
fn members_of_a_deleted_subgroup_fade_over_to_the_parent_group() {
    let member = Spec {
        output: Some(BUS),
        ..spec(MEMBER, 0.4)
    };
    let bus = Spec {
        output: Some(OTHER),
        gain: 0.5,
        ..spec(BUS, 0.0)
    };
    let parent = spec(OTHER, 0.0);
    let moved = Spec {
        output: Some(OTHER),
        ..member
    };
    // Das Ziel steht auch einmal vor der Quelle.
    for before in [[member, bus, parent], [parent, bus, member]] {
        for (chain, cleared, block) in cases() {
            let what = format!("{chain:?}, geleert {cleared}, Block {block}");
            check(&before, &[parent, moved], (chain, cleared, 0), block, &what);
        }
    }
}

#[test]
fn a_send_into_a_deleted_bus_fades_out() {
    for pre in [false, true] {
        let member = Spec {
            send: Some((BUS, 0.5, pre)),
            ..spec(MEMBER, 0.4)
        };
        let bus = spec(BUS, 0.0);
        let dry = spec(MEMBER, 0.4);
        for (chain, cleared, block) in cases() {
            for order in [[member, bus], [bus, member]] {
                let what = format!("vor {pre}, {chain:?}, geleert {cleared}, Block {block}");
                check(&order, &[dry], (chain, cleared, 0), block, &what);
            }
        }
    }
}

/// Eine andere Spur hat mehr Latenz als der Bus: der Bus wartet hinter seiner Kette auf sie, das
/// Mitglied darf erst danach auf seinem neuen Weg kommen.
#[test]
fn a_slower_track_elsewhere_does_not_double_the_members() {
    let member = Spec {
        output: Some(BUS),
        ..spec(MEMBER, 0.4)
    };
    let sender = Spec {
        send: Some((BUS, 0.5, false)),
        ..spec(MEMBER, 0.4)
    };
    let bus = spec(BUS, 0.0);
    let slow = spec(OTHER, 0.0);
    let free = spec(MEMBER, 0.4);
    for lag in [300, 2_048, 4_000] {
        for (chain, cleared, block) in cases() {
            for (source, name) in [(member, "Gruppe"), (sender, "Send")] {
                let what = format!("{name}, {lag}, {chain:?}, geleert {cleared}, Block {block}");
                let with = (chain, cleared, lag);
                check(&[source, bus, slow], &[free, slow], with, block, &what);
            }
        }
    }
}
