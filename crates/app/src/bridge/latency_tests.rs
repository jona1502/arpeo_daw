//! Latenz je Platz und fürs Projekt in Millisekunden (ADR 0086), mit der Rate der Engine.

use super::*;
use rustdaw_model::TrackId;

fn with_denoise(rate: f32) -> (BridgeCore, Engine, crate::plan_link::PlanOutbox) {
    // Die neue Engine mit anderer Rate, wie nach einem Wechsel in den Audio Einstellungen.
    let (mut core, _) = BridgeCore::demo(48_000.0);
    let (mut engine, handle) = new_engine(rate);
    core.adopt(handle);
    let (out, inbox) = crate::plan_link::plan_channel();
    core.connect_plans(inbox);
    let mut slots = [None; rustdaw_engine::INSERT_SLOTS];
    slots[2] = Some((InsertKind::Denoise, false));
    out.send_inserts(vec![crate::insert_sync::TrackInserts {
        track: TrackId(4),
        slots,
    }]);
    out.send_plan(
        Box::new(rustdaw_engine::Plan::new(1, rate as u32)),
        vec![TrackId(4)],
    );
    run(&mut core, &mut engine);
    (core, engine, out)
}

fn run(core: &mut BridgeCore, engine: &mut Engine) {
    core.poll_at(std::time::Instant::now(), &mut |_| {});
    engine.render(&mut [0.0; 1024]);
}

#[test]
fn the_latency_of_a_slot_follows_the_rate_of_the_engine() {
    for rate in [48_000.0, 96_000.0] {
        let (core, engine, _out) = with_denoise(rate);
        let frames = engine
            .reductions()
            .read_latency(core.insert_target(Some(TrackId(4))).expect("Kette"), 2);
        assert!(frames > 0, "{rate}");
        let ms = core.insert_latency_ms(Some(TrackId(4)), 2);
        assert_eq!(ms, frames as f32 * 1000.0 / rate, "{rate}");
        assert_eq!(core.insert_latency_ms(Some(TrackId(4)), 0), 0.0);
        assert_eq!(core.insert_latency_ms(Some(TrackId(99)), 2), 0.0);
        let all = core.project_latency_ms().expect("Engine läuft");
        assert_eq!(
            all,
            engine.latency_samples() as f32 * 1000.0 / rate,
            "{rate}"
        );
    }
}
