//! Eine zu tiefe Stimme durch Wiedergabe, Export und Einfrieren.

use std::path::Path;
use std::time::Instant;

use rustdaw_engine::{ClipAudio, Command, CommandSender, Engine, command_queue};
use rustdaw_io::{AudioBuffer, WavFormat, write_wav};
use rustdaw_model::{AutoLane, AutoPoint, LaneId, ParamId, PointCurve, Tick};

use super::*;
use crate::clip_loader::Source;
use crate::freeze::render_track;
use crate::insert_sync::TrackInserts;
use crate::offline::render_aligned;
use crate::plan_build::build_plan;
use crate::plan_build::tests::{add_clip, project};
use crate::plan_link::{PlanInbox, PlanOutbox, plan_channel};

const SR: u32 = 48_000;
const TUNE: InsertKind = InsertKind::Rack(RackKind::Tuner);
/// A Moll, je eine halbe Sekunde. Ohne Vorwissen landet die erste Note daneben.
const NOTES: [i32; 12] = [60, 57, 59, 60, 62, 64, 62, 60, 59, 57, 60, 57];
const HALF: usize = SR as usize / 2;
const TICKS: u64 = 960 * NOTES.len() as u64;

/// Singt [`NOTES`] um `off` Halbtoene daneben. Die ersten 10 ms sind still: `Play` blendet in der
/// Engine die ersten Frames ein, der Export nicht.
fn voice(off: f32) -> Vec<f32> {
    let mut phase = 0.0f32;
    (0..NOTES.len() * HALF)
        .map(|i| {
            let (note, at) = (NOTES[i / HALF], i % HALF);
            let hz = 440.0 * ((note as f32 + off - 69.0) / 12.0).exp2();
            phase = (phase + hz / SR as f32).fract();
            // Kurz Luft zwischen den Noten.
            let edge = at.min(HALF * 9 / 10 - at.min(HALF * 9 / 10));
            let part = |k: i32| (std::f32::consts::TAU * phase * k as f32).cos() * 0.1 / k as f32;
            let open = if i < 480 {
                0.0
            } else {
                (edge as f32 / 480.0).min(1.0)
            };
            (1..8).map(part).sum::<f32>() * open
        })
        .collect()
}

fn timing() -> Vec<AssetTiming> {
    vec![AssetTiming {
        id: AssetId(1),
        duration_seconds: NOTES.len() as f64 / 2.0,
        nominal_ticks: Tick(TICKS),
    }]
}

fn song() -> Project {
    let mut p = project(120.0);
    add_clip(&mut p, 0, 1, (0, TICKS, 0), 0.0);
    p
}

fn index(name: &str) -> usize {
    let params = RackKind::Tuner.params();
    params.iter().position(|p| p.name == name).expect(name)
}

/// Hart auf A Moll.
fn knobs() -> Vec<f32> {
    let mut values: Vec<f32> = (RackKind::Tuner.params().iter())
        .map(|p| p.default)
        .collect();
    values[index("Modus")] = 1.0;
    values[index("Grundton")] = 9.0;
    values[index("Tonleiter")] = 2.0;
    values
}

fn tune(slot: usize) -> InsertSetting {
    InsertSetting {
        slot,
        kind: TUNE,
        bypass: false,
        values: knobs(),
        plugin: None,
        miss: None,
    }
}

fn memory(x: Vec<f32>) -> impl Fn(AssetId) -> Option<Source> {
    let audio = Arc::new(ClipAudio::new(x.clone(), x));
    move |_| Some(Source::Memory(Arc::clone(&audio)))
}

fn learned(p: &Project, set: Vec<InsertSetting>, off: f32) -> Vec<Option<f32>> {
    let mut inserts = [(p.tracks[0].id, set)];
    let mut audio = memory(voice(off));
    learn_all(p, &timing(), SR, &mut inserts, &mut audio, &|| true);
    inserts[0].1.iter().map(|i| i.miss).collect()
}

fn export(p: &Project, off: f32) -> AudioBuffer {
    let mut inserts = [(p.tracks[0].id, vec![tune(0)])];
    let mut audio = memory(voice(off));
    learn_all(p, &timing(), SR, &mut inserts, &mut audio, &|| true);
    let job = ExportJob {
        project: p,
        assets: &timing(),
        sample_rate: SR,
        inserts: &inserts,
        master_inserts: &[],
        master_gain: 1.0,
        rack: None,
    };
    let range = span(&job, false).unwrap();
    let length = Length::Exact(range.1 as usize);
    render(&job, None, range, length, &mut audio, &|_| true).unwrap()
}

/// Bruecke und Engine wie in der app, die Stimme liegt als Datei vor.
struct Player {
    out: PlanOutbox,
    inbox: PlanInbox,
    tx: CommandSender,
    engine: Engine,
    path: PathBuf,
    track: TrackId,
    /// Nummer des Projektwechsels, die das Material trägt.
    epoch: u64,
}

impl Player {
    fn new(dir: &Path, off: f32) -> Self {
        let (out, inbox) = plan_channel();
        let (tx, rx) = command_queue(SR as f32);
        let engine = Engine::new(SR as f32, rx, Vec::new());
        let path = dir.join("stimme.wav");
        let mut player = Self {
            out,
            inbox,
            tx,
            engine,
            path,
            track: TrackId(0),
            epoch: 0,
        };
        player.sing(off);
        player
    }

    fn sing(&mut self, off: f32) {
        let x = voice(off);
        let buffer = AudioBuffer {
            sample_rate: SR,
            left: x.clone(),
            right: x,
        };
        write_wav(&self.path, &buffer, WavFormat::Float32).unwrap();
    }

    /// Ein neuer Stand des Songs, wie vom Thread des Songs.
    fn load(&mut self, p: &Project, off: f32) {
        let track = p.tracks[0].id;
        self.track = track;
        let mut slots = [None; rustdaw_engine::INSERT_SLOTS];
        slots[0] = Some((TUNE, false));
        self.out.send_inserts(vec![TrackInserts { track, slots }]);
        self.out.send_material(Material {
            epoch: self.epoch,
            project: Arc::new(p.clone()),
            assets: Arc::new(timing()),
            paths: Arc::new(HashMap::from([(AssetId(1), self.path.clone())])),
            sample_rate: SR,
        });
        let plan = build_plan(1, SR, p, &timing(), memory(voice(off)));
        self.out.send_plan(Box::new(plan), vec![track]);
        self.inbox.deliver(&mut self.tx);
        for (param, value) in knobs().into_iter().enumerate() {
            let param = u8::try_from(param).unwrap();
            self.inbox
                .set_insert_param(&mut self.tx, track, 0, TUNE, param, value);
        }
        // Wie die Bruecke mit dem naechsten Bild.
        self.inbox.deliver(&mut self.tx);
    }

    /// Wartet, bis Tune gelernt hat, und liefert den Wert.
    fn wait(&mut self) -> Option<f32> {
        let begin = Instant::now();
        while !self.inbox.has_learned() {
            assert!(begin.elapsed() < Duration::from_secs(60), "keine Antwort");
            std::thread::sleep(Duration::from_millis(10));
            self.inbox.deliver(&mut self.tx);
        }
        self.inbox.miss(self.track, 0)
    }

    /// Spielt ab Anfang und ruht danach eine Sekunde, lang genug, dass die Kette schlaeft.
    fn play(&mut self) -> AudioBuffer {
        self.play_and_rest(SR as usize)
    }

    fn play_and_rest(&mut self, rest: usize) -> AudioBuffer {
        self.tx.send(Command::Seek { tick: 0 }).unwrap();
        self.tx.send(Command::Play).unwrap();
        let out = render_aligned(&mut self.engine, SR, NOTES.len() * HALF);
        self.tx.send(Command::Stop).unwrap();
        self.engine.render(&mut vec![0.0; 2 * rest]);
        out
    }
}

/// Anteil des Unterschieds zwischen zwei Fassungen, je Note.
fn apart(a: &AudioBuffer, b: &AudioBuffer) -> Vec<f32> {
    (a.left.chunks(HALF).zip(b.left.chunks(HALF)))
        .map(|(a, b)| {
            let power = |x: &mut dyn Iterator<Item = f32>| x.map(|v| v * v).sum::<f32>();
            let diff = power(&mut a.iter().zip(b).map(|(a, b)| a - b));
            (diff / power(&mut a.iter().copied())).sqrt()
        })
        .collect()
}

/// Tonhoehe der Note `n` in Halbtoenen aus der Autokorrelation. Ein Ton wiederholt sich auch
/// nach zwei Perioden fast genau gleich, es zaehlt deshalb der kuerzeste Abstand, der so gut
/// passt wie der beste.
fn pitch(x: &AudioBuffer, n: usize) -> f32 {
    let from = n * HALF + HALF * 2 / 5;
    let at = |lag: usize| {
        let x = &x.left[from..from + HALF / 3 + 401];
        let dot = |a: usize, b: usize| (0..HALF / 3).map(|i| x[i + a] * x[i + b]).sum::<f32>();
        dot(0, lag) / (dot(0, 0) * dot(lag, lag)).sqrt()
    };
    let all: Vec<f32> = (0..=400)
        .map(|lag| if lag < 109 { 0.0 } else { at(lag) })
        .collect();
    let top = all.iter().copied().fold(0.0, f32::max);
    let best = (110..400)
        .find(|&l| all[l] > top - 0.01 && all[l] >= all[l - 1] && all[l] >= all[l + 1])
        .unwrap();
    let (a, b, c) = (all[best - 1], all[best], all[best + 1]);
    let lag = best as f32 + 0.5 * (a - c) / (a - 2.0 * b + c);
    69.0 + 12.0 * (SR as f32 / lag / 440.0).log2()
}

fn dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("arpeo-tune-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn export_and_every_playback_of_a_low_voice_are_the_same_from_the_first_note() {
    let dir = dir("gleich");
    let p = song();
    let file = export(&p, -0.8);
    for (n, want) in NOTES.iter().enumerate() {
        let got = pitch(&file, n);
        assert!((got - *want as f32).abs() < 0.2, "Note {n}: {got}");
    }
    let mut player = Player::new(&dir, -0.8);
    player.load(&p, -0.8);
    assert_eq!(player.wait(), Some(-0.8));
    for take in 0..2 {
        let apart = apart(&file, &player.play());
        println!("Wiedergabe {take}: {apart:?}");
        assert!(apart.iter().all(|d| *d < 1e-3), "{take}: {apart:?}");
    }
    // Sofort noch einmal, ehe die Kette schlaeft: Tune hoert dann weiter und setzt die
    // Stimmpulse anders, die Noten stimmen trotzdem vom ersten Ton an.
    player.play_and_rest(SR as usize / 10);
    let again = player.play();
    for (n, want) in NOTES.iter().enumerate() {
        let got = pitch(&again, n);
        assert!(
            (got - *want as f32).abs() < 0.2,
            "gleich noch einmal, Note {n}: {got}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_frozen_low_voice_is_right_from_the_first_note() {
    let p = song();
    let mut inserts = [(p.tracks[0].id, vec![tune(0)])];
    let mut audio = memory(voice(-0.8));
    learn_all(&p, &timing(), SR, &mut inserts, &mut audio, &|| true);
    let (track, set) = &inserts[0];
    let file = render_track(&p, *track, SR, &timing(), (set, None), audio, &|_| {}).unwrap();
    for (n, want) in NOTES.iter().enumerate() {
        let got = pitch(&file, n);
        assert!((got - *want as f32).abs() < 0.2, "Note {n}: {got}");
    }
    // Die Datei liegt vor Fader und Pan, sonst ist sie der Export.
    let mix = export(&p, -0.8);
    let gain = dot(&mix, &file) / dot(&file, &file);
    let scaled = AudioBuffer {
        sample_rate: SR,
        left: file.left.iter().map(|v| v * gain).collect(),
        right: file.right.iter().map(|v| v * gain).collect(),
    };
    let apart = apart(&mix, &scaled);
    assert!(apart.iter().all(|d| *d < 1e-3), "{gain}: {apart:?}");
}

fn dot(a: &AudioBuffer, b: &AudioBuffer) -> f32 {
    a.left.iter().zip(&b.left).map(|(a, b)| a * b).sum()
}

/// Play wartet nicht auf den Wert, und nach einer Aenderung kommt ein neuer.
#[test]
fn playback_starts_at_once_and_learns_again_after_an_edit() {
    let dir = dir("neu");
    let mut p = song();
    let mut player = Player::new(&dir, -0.8);
    player.load(&p, -0.8);
    assert!(!player.inbox.has_learned());
    let first = player.play();
    assert!(first.left.iter().any(|v| v.abs() > 0.05));
    assert_eq!(player.wait(), Some(-0.8));

    // Anderes Material kann eine andere Stimme sein, der alte Wert gilt sofort nicht mehr.
    player.sing(-0.65);
    p.tracks[0].clips[0].length = Tick(TICKS - 10);
    player.load(&p, -0.65);
    assert_eq!(player.inbox.miss(p.tracks[0].id, 0), None);
    assert_eq!(player.wait(), Some(-0.65));

    // Eine andere Tonart: der alte Wert gilt sofort nicht mehr. Bei "Auto" kommt keiner.
    let key = u8::try_from(index("Tonart")).unwrap();
    let track = p.tracks[0].id;
    player
        .inbox
        .set_insert_param(&mut player.tx, track, 0, TUNE, key, 0.0);
    player.inbox.deliver(&mut player.tx);
    assert_eq!(player.inbox.miss(track, 0), None);
    assert!(player.inbox.has_learned(), "nichts zu fragen");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Ein anderes Projekt kann dieselben Kennungen und Längen haben, nur die Datei ist eine andere.
#[test]
fn another_file_behind_the_same_numbers_is_learned_again() {
    let dir = dir("datei");
    let p = song();
    let mut player = Player::new(&dir, -0.8);
    player.load(&p, -0.8);
    assert_eq!(player.wait(), Some(-0.8));
    player.path = dir.join("andere.wav");
    player.sing(-0.65);
    player.load(&p, -0.65);
    assert!(!player.inbox.has_learned(), "neu zu fragen");
    assert_eq!(player.wait(), Some(-0.65));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Die Aufnahme ändert sich, während der Thread sie noch rechnet: nur der neue Stand zählt.
#[test]
fn an_edit_while_learning_only_yields_the_new_value() {
    let dir = dir("waehrend");
    let mut p = song();
    let mut player = Player::new(&dir, -0.8);
    player.load(&p, -0.8);
    let begin = Instant::now();
    while player.inbox.begun() == 0 {
        assert!(
            begin.elapsed() < Duration::from_secs(60),
            "Thread rechnet nicht"
        );
        std::thread::yield_now();
    }
    player.path = dir.join("neu.wav");
    player.sing(-0.65);
    p.tracks[0].clips[0].length = Tick(TICKS - 10);
    player.load(&p, -0.65);
    assert_eq!(player.wait(), Some(-0.65));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Öffnen, Neu und Demo: Die Kennungen von Spur und Platz kommen wieder vor, der Versatz der alten
/// Stimme darf dort keinen Augenblick gelten.
#[test]
fn another_project_starts_without_what_was_learned() {
    let dir = dir("projekt");
    let p = song();
    let mut player = Player::new(&dir, -0.8);
    player.load(&p, -0.8);
    assert_eq!(player.wait(), Some(-0.8));
    player.inbox.new_project(1);
    assert_eq!(player.inbox.miss(player.track, 0), None);
    // Ein Stand des alten Projekts, der noch unterwegs war, fragt nicht mehr.
    player.load(&p, -0.8);
    assert!(player.inbox.has_learned(), "altes Material");
    assert_eq!(player.inbox.miss(player.track, 0), None);
    // Das neue Projekt lernt wie jedes.
    player.epoch = 1;
    player.load(&p, -0.8);
    assert_eq!(player.wait(), Some(-0.8));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Wartet, bis der Thread `runs` Läufe beantwortet hat, ohne die Antworten abzuholen.
fn answered(player: &Player, runs: usize) {
    let begin = Instant::now();
    while player.inbox.finished() < runs {
        assert!(begin.elapsed() < Duration::from_secs(60), "keine Antwort");
        std::thread::yield_now();
    }
}

/// Die Antwort des alten Laufs liegt beim Wechsel schon bereit oder kommt erst danach.
#[test]
fn an_answer_for_the_old_project_never_arrives() {
    let dir = dir("antwort");
    let p = song();
    let mut player = Player::new(&dir, -0.8);
    player.load(&p, -0.8);
    answered(&player, 1);
    player.inbox.new_project(1);
    player.inbox.deliver(&mut player.tx);
    assert_eq!(player.inbox.miss(player.track, 0), None, "lag bereit");

    player.epoch = 1;
    player.load(&p, -0.8);
    let begin = Instant::now();
    while player.inbox.begun() < 2 {
        assert!(
            begin.elapsed() < Duration::from_secs(60),
            "Thread rechnet nicht"
        );
        std::thread::yield_now();
    }
    player.inbox.new_project(2);
    answered(&player, 2);
    player.inbox.deliver(&mut player.tx);
    assert_eq!(player.inbox.miss(player.track, 0), None, "kam danach");
    assert!(player.inbox.has_learned(), "nichts mehr offen");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Kommt der Wechsel erst mit dem Material an, etwa weil die Brücke noch nicht verbunden war,
/// verwirft er genauso.
#[test]
fn material_of_a_newer_project_alone_drops_the_old_value() {
    let dir = dir("neuer");
    let p = song();
    let mut player = Player::new(&dir, -0.8);
    player.load(&p, -0.8);
    assert_eq!(player.wait(), Some(-0.8));
    player.epoch = 1;
    player.load(&p, -0.8);
    assert_eq!(player.inbox.miss(player.track, 0), None);
    assert_eq!(player.wait(), Some(-0.8));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn what_cannot_be_known_stays_open() {
    let p = song();
    assert_eq!(learned(&p, vec![tune(0)], -0.8), [Some(-0.8)]);
    let mut auto = tune(0);
    auto.values[index("Tonart")] = 0.0;
    assert_eq!(learned(&p, vec![auto], -0.8), [None]);
    // Das zweite Tune hoert schon das Ergebnis des ersten.
    assert_eq!(
        learned(&p, vec![tune(0), tune(3)], -0.8),
        [Some(-0.8), None]
    );
    assert_eq!(learned(&project(120.0), vec![tune(0)], -0.8), [None]);

    let lane = |slot: u8, name: &str| {
        let mut p = song();
        let track = p.tracks[0].id;
        let param = ParamId(index(name) as u32);
        let target = AutoTarget::Insert { track, slot, param };
        let mut lane = AutoLane::new(LaneId(1), target);
        lane.insert_point(AutoPoint {
            tick: Tick::ZERO,
            value: 0.5,
            curve: PointCurve::Linear,
        });
        p.tracks[0].lanes.push(lane);
        learned(&p, vec![tune(0)], -0.8)
    };
    assert_eq!(lane(0, "Grundton"), [None]);
    assert_eq!(lane(0, "Mix"), [Some(-0.8)]);
}

/// Ein abgebrochener Export lernt nichts mehr.
#[test]
fn a_cancelled_pass_learns_nothing() {
    let p = song();
    let mut inserts = [(p.tracks[0].id, vec![tune(0)])];
    let mut audio = memory(voice(-0.8));
    learn_all(&p, &timing(), SR, &mut inserts, &mut audio, &|| false);
    assert_eq!(inserts[0].1[0].miss, None);
}

/// Was hinter Tune liegt und was man nicht hoert, loest kein neues Lernen aus.
#[test]
fn only_what_matters_asks_again() {
    let p = song();
    let track = p.tracks[0].id;
    let ask = |p: &Project, set: &[InsertSetting]| Question::new(p, track, SR, set, 1).unwrap();
    let plain = [tune(1)];
    let base = ask(&p, &plain);
    let mut quiet = p.clone();
    quiet.tracks[0].volume_db = -9.0;
    quiet.tracks[0].mute = true;
    quiet.tracks[0].name = "Anders".into();
    assert!(ask(&quiet, &plain) == base);
    let mut other = tune(1);
    other.values[index("Tempo")] = 80.0;
    other.miss = Some(0.3);
    assert!(ask(&p, &[other, tune(2)]) == base);
    let mut moved = p.clone();
    moved.tracks[0].clips[0].start = Tick(10);
    assert!(ask(&moved, &plain) != base);
    assert!(ask(&p, &[tune(0), tune(1)]) != base);
    let mut key = tune(1);
    key.values[index("Grundton")] = 2.0;
    assert!(ask(&p, &[key]) != base);
}

/// Zum Lernen liegen Dateien und gerechnete Spur ganz im Speicher, je Minute gut 45 MB. Sehr lange
/// Spuren bleiben deshalb beim Lernen beim Hören.
#[test]
fn a_very_long_take_is_left_to_the_ear() {
    let p = song();
    // Eine lange Datei, auch wenn nur ein Stück davon klingt.
    let mut long = timing();
    long[0].duration_seconds = 7.0 * 60.0;
    // Ein kurzer Clip, aber erst nach sieben Minuten: die Spur davor wäre Stille.
    let mut late = p.clone();
    late.tracks[0].clips[0].start = Tick(7 * 60 * 2 * 960);
    for (p, assets) in [(&p, long), (&late, timing())] {
        let mut inserts = [(p.tracks[0].id, vec![tune(0)])];
        let mut audio = memory(voice(-0.8));
        learn_all(p, &assets, SR, &mut inserts, &mut audio, &|| true);
        assert_eq!(inserts[0].1[0].miss, None);
    }
}

/// Auch während die Dateien noch laden, bricht ein veralteter Auftrag ab. Die Datei hier ist eine
/// Pipe ohne Schreiber, sie lädt nie fertig.
#[cfg(unix)]
#[test]
fn loading_can_be_cancelled() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    let dir = dir("pipe");
    let path = dir.join("pipe.wav");
    let made = std::process::Command::new("mkfifo").arg(&path).status();
    assert!(made.is_ok_and(|s| s.success()), "mkfifo");
    let p = song();
    let mut question = Question::new(&p, p.tracks[0].id, SR, &[tune(0)], 0).unwrap();
    question.files = vec![(AssetId(1), path.clone())];
    let job = Job {
        place: (p.tracks[0].id, 0),
        id: 1,
        question,
        material: Material {
            epoch: 0,
            project: Arc::new(p),
            assets: Arc::new(timing()),
            paths: Arc::new(HashMap::from([(AssetId(1), path)])),
            sample_rate: SR,
        },
    };
    let (done, finished) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let asked = AtomicUsize::new(0);
        let go_on = || asked.fetch_add(1, Ordering::SeqCst) < 3;
        let _ = done.send(work(&job, &go_on));
    });
    let got = finished.recv_timeout(Duration::from_secs(60));
    assert_eq!(got, Ok(None), "der Auftrag hängt am Laden");
    let _ = std::fs::remove_dir_all(&dir);
}
