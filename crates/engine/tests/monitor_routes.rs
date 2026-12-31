//! Mithoeren durch Gruppen, Hauptspuren, Sends, Sidechain und weitere Ausgaenge (ADR 0074): die
//! eigene Stimme wartet auf nichts, alles andere bleibt auf dem Frame.
//!
//! Der Massstab fuer "bleibt auf dem Frame" ist derselbe Song, gerechnet ohne Mithoeren.

mod switched;

use std::sync::Arc;

use rustdaw_engine::{
    AudioRegion, ClipAudio, Command, CommandSender, Engine, ExternalFx, ExternalNote,
    ExternalTransport, InsertKind, InsertTarget, MonitorControl, MonitorInput, Plan, PlanKey,
    PlanSend, PlanTap, PlanTrack, TempoTable, demo_engine,
};

const SR: u32 = 48_000;
const TOL: f32 = 2e-4;
const BLOCK: usize = 64;
/// Latenz der langsamen Fremdspur.
const SLOW: usize = 2048;
/// Kette der Fremdspur, sie steht in jedem Plan hinten.
const FAR: usize = 9;

/// Ein Effekt auf der Kette `.0`, Platz `.1`.
type Fx = (usize, usize, fn() -> rustdaw_engine::InsertFx);

fn slow() -> rustdaw_engine::InsertFx {
    switched::delay(SLOW)
}

fn late_500() -> rustdaw_engine::InsertFx {
    switched::delay(500)
}

fn compressor() -> rustdaw_engine::InsertFx {
    rustdaw_engine::InsertFx::new(InsertKind::Compressor, SR as f32)
}

/// Weitere Ausgaenge geben den Eingang halb so laut wieder, der Hauptweg bleibt.
struct Tapped(Vec<f32>);

impl ExternalFx for Tapped {
    fn token(&self) -> u64 {
        1
    }
    fn latency_samples(&self) -> usize {
        0
    }
    fn takes_notes(&self) -> bool {
        false
    }
    fn process(&mut self, left: &mut [f32], _: &mut [f32]) {
        self.0.clear();
        self.0.extend_from_slice(left);
    }
    fn tap(&mut self, _: usize, left: &mut [f32], right: &mut [f32]) {
        for ((l, r), x) in left.iter_mut().zip(right.iter_mut()).zip(&self.0) {
            (*l, *r) = (x * 0.5, x * 0.5);
        }
    }
    fn note(&mut self, _: ExternalNote) {}
    fn all_notes_off(&mut self) {}
    fn set_param(&mut self, _: u32, _: f32) -> bool {
        true
    }
    fn set_transport(&mut self, _: ExternalTransport) {}
}

fn tapped() -> rustdaw_engine::InsertFx {
    rustdaw_engine::InsertFx::external(Box::new(Tapped(Vec::with_capacity(4_096))))
}

fn region(track: usize, samples: Vec<f32>) -> AudioRegion {
    AudioRegion {
        stream_slot: None,
        fade: Default::default(),
        start_sample: 0,
        len_samples: samples.len() as u64,
        source_offset_samples: 0,
        gain: 1.0,
        track,
        audio: Arc::new(ClipAudio::mono(samples)),
    }
}

const LONG: usize = 400_000;

fn tone(track: usize, level: f32, hz: f32) -> AudioRegion {
    let at = |i: usize| level * (std::f32::consts::TAU * hz * i as f32 / SR as f32).sin();
    region(track, (0..LONG).map(at).collect())
}

/// Laute Stoesse alle 4800 Frames, fuer Sidechains.
fn bursts(track: usize) -> AudioRegion {
    let at = |i: usize| {
        let on = i % 4_800 < 960;
        if on {
            0.9 * (std::f32::consts::TAU * 1_000.0 * i as f32 / SR as f32).sin()
        } else {
            0.0
        }
    };
    region(track, (0..LONG).map(at).collect())
}

fn to(output: Option<usize>, chain: usize) -> PlanTrack {
    PlanTrack {
        output,
        inserts: Some(chain),
        ..PlanTrack::default()
    }
}

fn layer(parent: usize, chain: usize) -> PlanTrack {
    PlanTrack {
        layer: true,
        ..to(Some(parent), chain)
    }
}

fn sending(target: usize, mut t: PlanTrack) -> PlanTrack {
    t.sends[0] = Some(PlanSend {
        target,
        level: 0.5,
        pre_fader: false,
        pan: 0.0,
    });
    t
}

/// Ein Song ohne die Fremdspur, die [`Song::build`] anhaengt.
#[derive(Clone, Default)]
struct Song {
    tracks: Vec<PlanTrack>,
    regions: Vec<(usize, Clip)>,
    keys: Vec<PlanKey>,
    taps: Vec<PlanTap>,
    fx: Vec<Fx>,
    /// Ob die Fremdspur langsam ist.
    far: bool,
}

#[derive(Clone, Copy)]
enum Clip {
    Tone(f32, f32),
    Bursts,
}

impl Song {
    fn plan(&self, id: u32) -> Box<Plan> {
        let mut p = Plan::new(id, SR);
        p.tempo = TempoTable::constant(1.0);
        p.tracks = self.tracks.clone();
        p.tracks.push(to(None, FAR));
        p.regions = self
            .regions
            .iter()
            .map(|&(track, clip)| match clip {
                Clip::Tone(level, hz) => tone(track, level, hz),
                Clip::Bursts => bursts(track),
            })
            .collect();
        // Die Fremdspur traegt Stille: ohne Inhalt im Plan spielte das Testmuster.
        p.regions.push(region(self.tracks.len(), vec![0.0; 8]));
        p.keys = self.keys.clone();
        p.taps = self.taps.clone();
        Box::new(p)
    }

    fn start(&self, play: bool) -> Rig {
        let (mut engine, mut tx) = demo_engine(SR as f32);
        let (input, control) = engine.take_monitor().unwrap();
        tx.send(Command::SetMaster(1.0)).unwrap();
        for &(chain, slot, fx) in &self.fx {
            tx.install(InsertTarget::Plan(chain), slot, fx()).unwrap();
        }
        if self.far {
            tx.install(InsertTarget::Plan(FAR), 0, slow()).unwrap();
        }
        tx.set_plan(self.plan(1)).unwrap();
        if play {
            tx.send(Command::Play).unwrap();
        }
        engine.prepare();
        Rig {
            engine,
            tx,
            input,
            control,
        }
    }
}

struct Rig {
    engine: Engine,
    tx: CommandSender,
    input: MonitorInput,
    control: MonitorControl,
}

impl Rig {
    /// `blocks` Bloecke mit stillem Eingang.
    fn run(&mut self, blocks: usize, out: &mut Vec<[f32; 2]>) {
        for _ in 0..blocks {
            self.input.push(&[0.0; 2 * BLOCK], 2);
            let mut data = [0.0f32; 2 * BLOCK];
            self.engine.render(&mut data);
            out.extend_from_slice(data.as_chunks::<2>().0);
        }
    }

    /// Frames vom Eingang bis zum Ausgang links.
    fn delay(&mut self) -> usize {
        let mut out = Vec::new();
        self.run(900, &mut out);
        out.clear();
        let mut data = [0.0; 2 * BLOCK];
        data[..2].fill(0.8);
        for _ in 0..200 {
            self.input.push(&data, 2);
            data.fill(0.0);
            let mut block = [0.0f32; 2 * BLOCK];
            self.engine.render(&mut block);
            out.extend_from_slice(block.as_chunks::<2>().0);
        }
        let loudest = out
            .iter()
            .enumerate()
            .max_by(|a, b| a.1[0].abs().total_cmp(&b.1[0].abs()));
        let (at, frame) = loudest.unwrap();
        assert!(frame[0].abs() > 0.05, "Impuls nicht angekommen: {frame:?}");
        at
    }
}

/// Wie spaet sich `voice` hoert.
fn delay_of(song: &Song, voice: usize) -> usize {
    let mut rig = song.start(false);
    rig.control.set_track(voice, true);
    rig.delay()
}

/// Die Stimme auf Spur 0 unter verschiedenen Bussen. Name, Song.
fn routes(far: bool) -> Vec<(&'static str, Song)> {
    let song = |tracks: Vec<PlanTrack>| Song {
        tracks,
        far,
        ..Song::default()
    };
    let mut slow_mate = song(vec![to(Some(2), 0), to(Some(2), 1), to(None, 2)]);
    slow_mate.fx.push((1, 0, slow));
    let mut slow_sibling = song(vec![layer(2, 0), layer(2, 1), to(None, 2)]);
    slow_sibling.fx.push((1, 0, slow));
    vec![
        ("Spur", song(vec![to(None, 0)])),
        ("Gruppe", song(vec![to(Some(1), 0), to(None, 1)])),
        (
            "Gruppe in Gruppe",
            song(vec![to(Some(1), 0), to(Some(2), 1), to(None, 2)]),
        ),
        ("Unterspur", song(vec![layer(1, 0), to(None, 1)])),
        (
            "Unterspur, Hauptspur in Gruppe",
            song(vec![layer(1, 0), to(Some(2), 1), to(None, 2)]),
        ),
        ("Gruppe mit langsamer Nachbarin", slow_mate),
        ("Unterspur mit langsamer Schwester", slow_sibling),
    ]
}

#[test]
fn the_voice_never_waits_on_its_way_through_the_busses() {
    let mut table = Vec::new();
    let flat = delay_of(&routes(false)[0].1, 0);
    for far in [false, true] {
        for (name, song) in routes(far) {
            table.push((name, far, delay_of(&song, 0)));
        }
    }
    println!("Weg, Fremdspur langsam, Frames: {table:#?}");
    assert!(table.iter().all(|&(.., d)| d == flat), "{flat}: {table:#?}");
}

#[test]
fn effects_on_the_bus_of_the_voice_still_count() {
    for far in [false, true] {
        let mut song = Song {
            tracks: vec![to(Some(1), 0), to(None, 1)],
            far,
            ..Song::default()
        };
        let dry = delay_of(&song, 0);
        song.fx.push((1, 0, late_500));
        assert_eq!(delay_of(&song, 0), dry + 500, "Fremdspur {far}");
    }
}

/// Spielt `song` und schaltet das Mithoeren der Spur `voice` an, aus und an. Danach ist jeder
/// Frame wie ohne Mithoeren, `after` laesst die Umschaltungen selbst aus.
fn stays_put(name: &str, song: &Song, voice: usize, after: usize) {
    const PART: usize = 750;
    let mut plain = song.start(true);
    let mut reference = Vec::new();
    plain.run(4 * PART, &mut reference);
    let mut rig = song.start(true);
    let mut out = Vec::new();
    rig.run(PART, &mut out);
    for on in [true, false, true] {
        rig.control.set_track(voice, on);
        rig.run(PART, &mut out);
    }
    assert!(reference.iter().any(|f| f[0].abs() > 0.01), "{name}: still");
    for part in 0..4 {
        let from = part * PART * BLOCK + if part == 0 { 0 } else { after };
        let to = (part + 1) * PART * BLOCK;
        let worst = (from..to)
            .map(|i| {
                let side = |s: usize| (out[i][s] - reference[i][s]).abs();
                (side(0).max(side(1)), i)
            })
            .fold((0.0, 0), |a, b| if b.0 > a.0 { b } else { a });
        assert!(worst.0 <= TOL, "{name}, Teil {part}: {worst:?}");
    }
}

fn with_clips(tracks: Vec<PlanTrack>, clips: &[usize]) -> Song {
    let regions = clips
        .iter()
        .map(|&t| (t, Clip::Tone(0.15, 110.0 * (t + 2) as f32)))
        .collect();
    Song {
        tracks,
        regions,
        far: true,
        ..Song::default()
    }
}

#[test]
fn clips_of_the_voice_and_its_siblings_stay_on_their_frame() {
    let group = with_clips(vec![to(Some(2), 0), to(Some(2), 1), to(None, 2)], &[0, 1]);
    stays_put("Gruppe", &group, 0, 0);
    let layers = with_clips(vec![layer(2, 0), layer(2, 1), to(None, 2)], &[0, 1, 2]);
    stays_put("Unterspuren", &layers, 0, 0);
    let deep = with_clips(
        vec![
            layer(2, 0),
            layer(2, 1),
            to(Some(3), 2),
            to(None, 3),
            to(Some(3), 4),
        ],
        &[0, 1, 2, 4],
    );
    stays_put("Gruppe ueber der Hauptspur", &deep, 0, 0);
    stays_put("Hauptspur selbst", &deep, 2, 0);
}

#[test]
fn sends_of_the_voice_and_its_siblings_stay_on_their_frame() {
    // Spur 3 ist der Hall Bus, die Gruppe und eine Spur daneben senden auch hinein.
    let song = with_clips(
        vec![
            sending(3, to(Some(2), 0)),
            sending(3, to(Some(2), 1)),
            sending(3, to(None, 2)),
            to(None, 3),
            sending(3, to(None, 4)),
        ],
        &[0, 1, 4],
    );
    stays_put("Sends", &song, 0, 0);
}

/// Der Kompressor auf Kette `chain` hoert auf die Spur `source`.
fn keyed(mut song: Song, chain: usize, track: usize, source: usize) -> Song {
    song.fx.push((chain, 0, compressor));
    song.keys.push(PlanKey {
        track,
        slot: 0,
        source,
    });
    song
}

#[test]
fn a_sidechain_to_and_from_the_voice_stays_on_its_frame() {
    // Eine halbe Sekunde nach dem Umschalten hat der Kompressor die Blende vergessen.
    const SETTLED: usize = 24_000;
    let song = |source: usize, other: usize| {
        let mut s = with_clips(vec![to(None, 0), to(None, 1)], &[]);
        s.regions = vec![(source, Clip::Bursts), (other, Clip::Tone(0.5, 220.0))];
        s
    };
    stays_put(
        "Sidechain zur Stimme",
        &keyed(song(1, 0), 0, 0, 1),
        0,
        SETTLED,
    );
    stays_put(
        "Sidechain von der Stimme",
        &keyed(song(0, 1), 1, 1, 0),
        0,
        SETTLED,
    );
    // In einer Gruppe: die Nachbarin duckt sich unter der Stimme.
    let mut group = with_clips(vec![to(Some(2), 0), to(Some(2), 1), to(None, 2)], &[]);
    group.regions = vec![(0, Clip::Bursts), (1, Clip::Tone(0.5, 220.0))];
    stays_put(
        "Sidechain in der Gruppe",
        &keyed(group, 1, 1, 0),
        0,
        SETTLED,
    );
}

#[test]
fn a_further_output_of_the_voice_stays_on_its_frame() {
    let mut song = with_clips(vec![to(None, 0), to(None, 1)], &[0]);
    song.fx.push((0, 0, tapped));
    song.taps.push(PlanTap {
        track: 0,
        slot: 0,
        output: 0,
        target: 1,
    });
    stays_put("Zusatzausgang", &song, 0, 0);
}

/// Nach dem Abschalten bleibt die Spur eine Weile so. Ein Planwechsel, der sie verschiebt, nimmt
/// das mit.
#[test]
fn a_new_order_keeps_the_clips_of_a_former_voice() {
    let before = with_clips(vec![to(None, 0), to(None, 1)], &[0, 1]);
    // Eine neue Spur vorn: die beiden ruecken eins weiter, ihre Ketten bleiben.
    let mut after = with_clips(vec![to(None, 2), to(None, 0), to(None, 1)], &[]);
    after.regions = vec![(1, Clip::Tone(0.15, 220.0)), (2, Clip::Tone(0.15, 330.0))];
    let run = |voice: bool| {
        let mut rig = before.start(true);
        let mut out = Vec::new();
        rig.run(300, &mut out);
        rig.control.set_track(1, voice);
        rig.run(300, &mut out);
        rig.control.set_track(1, false);
        rig.run(10, &mut out);
        rig.tx.set_plan(after.plan(2)).unwrap();
        rig.run(600, &mut out);
        out
    };
    let (out, reference) = (run(true), run(false));
    let worst = out
        .iter()
        .zip(&reference)
        .map(|(a, b)| (a[0] - b[0]).abs().max((a[1] - b[1]).abs()))
        .fold(0.0, f32::max);
    assert!(worst <= TOL, "{worst}");
}

/// Ist alles still, rechnet der Song wieder Bit fuer Bit wie ohne Mithoeren.
#[test]
fn after_monitoring_the_song_is_bit_identical_again() {
    let song = keyed(
        with_clips(
            vec![
                layer(2, 0),
                layer(2, 1),
                sending(4, to(Some(3), 2)),
                to(None, 3),
                to(None, 4),
            ],
            &[0, 1, 2],
        ),
        1,
        1,
        0,
    );
    let run = |voice: bool| {
        let mut rig = song.start(true);
        let mut out = Vec::new();
        rig.run(300, &mut out);
        rig.control.set_track(0, voice);
        rig.run(300, &mut out);
        rig.tx.send(Command::Stop).unwrap();
        rig.run(1_500, &mut out);
        rig.control.set_track(0, false);
        rig.run(1_500, &mut out);
        rig.tx.send(Command::Seek { tick: 0 }).unwrap();
        rig.tx.send(Command::Play).unwrap();
        out.clear();
        rig.run(600, &mut out);
        out
    };
    // Der Kompressor erinnert sich an frueher, deshalb zaehlt erst die zweite Haelfte.
    let (out, reference) = (run(true), run(false));
    let half = out.len() / 2;
    let worst = out[half..]
        .iter()
        .zip(&reference[half..])
        .map(|(a, b)| (a[0] - b[0]).abs().max((a[1] - b[1]).abs()))
        .fold(0.0, f32::max);
    assert!(worst <= 1e-6, "{worst}");
}

/// Frei wird die Spur in einer Pause. Setzt gleich danach der naechste Clip ein, sitzt auch er.
#[test]
fn a_clip_right_after_the_release_is_on_its_frame() {
    const FIRST: usize = 9_600;
    let mut wrong = Vec::new();
    for gap in (0..=6_400).step_by(BLOCK) {
        let song = Song {
            tracks: vec![to(None, 0)],
            far: true,
            ..Song::default()
        };
        let run = |voice: bool| {
            let mut plan = song.plan(2);
            let mut next = tone(0, 0.15, 220.0);
            next.start_sample = (FIRST + gap) as u64;
            next.len_samples = 9_600;
            let mut first = tone(0, 0.15, 220.0);
            first.len_samples = FIRST as u64;
            plan.regions = vec![first, next, region(1, vec![0.0; 8])];
            let mut rig = song.start(false);
            rig.tx.set_plan(plan).unwrap();
            rig.tx.send(Command::Play).unwrap();
            let mut out = Vec::new();
            rig.control.set_track(0, voice);
            rig.run(60, &mut out);
            rig.control.set_track(0, false);
            rig.run(400, &mut out);
            out
        };
        let (out, reference) = (run(true), run(false));
        let from = FIRST + gap;
        let worst = out[from..]
            .iter()
            .zip(&reference[from..])
            .map(|(a, b)| (a[0] - b[0]).abs())
            .fold(0.0, f32::max);
        if worst > TOL {
            wrong.push((gap, worst));
        }
    }
    assert!(wrong.is_empty(), "Pause, Abweichung: {wrong:?}");
}
