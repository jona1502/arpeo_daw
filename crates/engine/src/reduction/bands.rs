//! Pegel und Änderung je Band in derselben Bank wie die Absenkung (ADR 0067).
//!
//! Je Platz [`MAX_BANDS`] `AtomicU64`: oben die Nummer des `render`, darunter Änderung und Pegel
//! als `i16` in Schritten von 1/256 dB. Ein Band steht damit ganz in einem Wort, ein halber
//! Stand ist unmöglich. Ein Schreiber, der Audio Thread, keine Sperre, keine Allokation.
//!
//! Innerhalb eines `render` zählt je Band die weiteste Änderung und der höchste Pegel.

#[cfg(test)]
mod tests {
    use super::super::*;
    use crate::insert::{DryDelay, InsertChain, InsertFx, InsertKind};
    use rustdaw_dsp::effect::Effect;
    use rustdaw_dsp::rack::{BandReading, BandReadings, MAX_BANDS, Param, RackEffect, RackKind};

    /// Misst nichts, sondern meldet der Reihe nach, was der Test vorgibt, zuletzt immer wieder.
    struct Fixed(Vec<BandReadings>, std::cell::Cell<usize>);

    impl Effect for Fixed {
        fn process(&mut self, _: &mut [f32], _: &mut [f32]) {}
        fn reset(&mut self) {}
        fn set_sample_rate(&mut self, _: f32) {}
    }

    impl RackEffect for Fixed {
        fn params(&self) -> &'static [Param] {
            &[]
        }
        fn set_param(&mut self, _: usize, _: f32) {}
        fn band_readings(&self) -> Option<BandReadings> {
            let at = self.1.get();
            self.1.set(at + 1);
            self.0.get(at).or(self.0.last()).copied()
        }
    }

    const PLAN: InsertTarget = InsertTarget::Plan(3);

    fn readings(values: &[(f32, f32)]) -> BandReadings {
        let mut out = BandReadings {
            len: values.len() as u8,
            ..BandReadings::default()
        };
        for (band, &(change_db, level_db)) in out.bands.iter_mut().zip(values) {
            *band = BandReading {
                change_db,
                level_db,
            };
        }
        out
    }

    fn chain(bank: &ReductionReader, reports: Vec<BandReadings>) -> InsertChain {
        let mut chain = InsertChain::new(48_000.0);
        chain.report_reduction(bank.writer(PLAN));
        let fx = InsertFx::Rack(
            RackKind::DynamicEq,
            Box::new(Fixed(reports, 0.into())),
            DryDelay::new(0),
        );
        chain.install(2, Box::new(fx));
        chain
    }

    /// Ein `render` aus `frames` Frames bei laufender Wiedergabe.
    fn block(chain: &mut InsertChain, bank: &ReductionReader, frames: usize) {
        chain.process(&mut vec![0.1; frames], &mut vec![0.1; frames]);
        bank.finish_block(true);
    }

    #[test]
    fn every_band_arrives_in_its_place() {
        let bank = reduction_bank(2);
        let want = readings(&[
            (-1.5, -3.25),
            (2.0, -20.0),
            (-12.0, -40.5),
            (0.0, -120.0),
            (18.0, 6.0),
            (-60.0, 0.0),
        ]);
        let mut chain = chain(&bank, vec![want]);
        assert_eq!(bank.read_bands(PLAN, 2), None, "vor dem ersten Block");
        block(&mut chain, &bank, 64);
        assert_eq!(bank.read_bands(PLAN, 2), Some(want));
        for (target, slot) in [(PLAN, 1), (PLAN, INSERT_SLOTS), (InsertTarget::Master, 2)] {
            assert_eq!(bank.read_bands(target, slot), None, "{target:?} {slot}");
        }
        assert_eq!(bank.read(PLAN, 2), 0.0, "keine Absenkung");
        bank.finish_block(true);
        assert_eq!(bank.read_bands(PLAN, 2), None, "die Kette rechnet nicht");
    }

    #[test]
    fn one_render_keeps_the_widest_change_and_the_highest_level() {
        let bank = reduction_bank(0);
        let mut chain = chain(
            &bank,
            vec![
                readings(&[(-2.0, -30.0), (1.0, -10.0)]),
                readings(&[(-9.0, -40.0), (6.0, -50.0)]),
                readings(&[(3.0, -20.0), (-4.0, -60.0)]),
            ],
        );
        // Ein langes `render` aus drei Stücken.
        for _ in 0..3 {
            chain.process(&mut [0.1; 64], &mut [0.1; 64]);
        }
        bank.finish_block(true);
        assert_eq!(
            bank.read_bands(PLAN, 2),
            Some(readings(&[(-9.0, -20.0), (6.0, -10.0)]))
        );
        // Das nächste beginnt von vorn.
        block(&mut chain, &bank, 64);
        assert_eq!(
            bank.read_bands(PLAN, 2),
            Some(readings(&[(3.0, -20.0), (-4.0, -60.0)]))
        );
    }

    #[test]
    fn fewer_bands_leave_no_old_ones_behind() {
        let bank = reduction_bank(0);
        let writer = bank.writer(PLAN).unwrap();
        writer.report_bands(0, &readings(&[(-1.0, -1.0); MAX_BANDS]));
        bank.finish_block(true);
        writer.report_bands(0, &readings(&[(-2.0, -2.0); 4]));
        assert_eq!(bank.read_bands(PLAN, 0).unwrap().len, 4);
    }

    #[test]
    fn extreme_and_broken_values_stay_in_range() {
        let bank = reduction_bank(0);
        let writer = bank.writer(PLAN).unwrap();
        let wild = BandReadings {
            len: 200,
            ..readings(&[
                (f32::NAN, f32::NEG_INFINITY),
                (f32::INFINITY, 1.0e9),
                (-1.0e9, f32::NAN),
            ])
        };
        writer.report_bands(0, &wild);
        bank.finish_block(true);
        let got = bank.read_bands(PLAN, 0).unwrap();
        assert_eq!(usize::from(got.len), MAX_BANDS);
        for band in got.bands {
            for db in [band.change_db, band.level_db] {
                assert!((-128.0..128.0).contains(&db), "{got:?}");
            }
        }
        assert_eq!(got.bands[0].change_db, 0.0);
    }

    #[test]
    fn a_band_is_never_torn() {
        let bank = reduction_bank(0);
        let writer = bank.writer(PLAN).unwrap();
        // Änderung und Pegel tragen denselben Wert, gemischte Stände fallen damit auf.
        let report = |n: u16| {
            let db = f32::from(n % 100);
            readings(&[(db, db); MAX_BANDS])
        };
        writer.report_bands(0, &report(0));
        bank.finish_block(true);
        let reader = bank.clone();
        let reads = std::thread::spawn(move || {
            let mut seen = 0;
            for _ in 0..200_000 {
                if let Some(got) = reader.read_bands(PLAN, 0) {
                    for band in &got.bands[..usize::from(got.len)] {
                        assert_eq!(band.change_db, band.level_db);
                    }
                    seen += 1;
                }
            }
            seen
        });
        let mut n = 0u16;
        while !reads.is_finished() {
            n = n.wrapping_add(1);
            writer.report_bands(0, &report(n));
            bank.finish_block(true);
        }
        assert!(reads.join().unwrap() > 0);
    }

    #[test]
    fn an_effect_without_bands_costs_no_entry() {
        let bank = reduction_bank(0);
        let mut chain = InsertChain::new(48_000.0);
        chain.report_reduction(bank.writer(PLAN));
        chain.install(0, Box::new(InsertFx::new(InsertKind::Eq, 48_000.0)));
        block(&mut chain, &bank, 64);
        assert_eq!(bank.read_bands(PLAN, 0), None);
    }
}
