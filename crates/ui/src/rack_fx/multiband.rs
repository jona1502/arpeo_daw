//! Die Tabellen von Multi 4 und Multi 6. Multi 6 beginnt mit denen von Multi 4.

use crate::fx_params::{FxParam, knob, toggle};
use crate::widgets::knob::{KnobSpec, Mapping, Unit};

pub(super) const MULTI4: [FxParam; 43] = [
    knob(
        "Trenn 1",
        KnobSpec::new(40.0, 500.0, 120.0, Mapping::Log, Unit::Hz),
    ),
    knob(
        "Trenn 2",
        KnobSpec::new(300.0, 4000.0, 1000.0, Mapping::Log, Unit::Hz),
    ),
    knob(
        "Trenn 3",
        KnobSpec::new(2000.0, 16000.0, 5000.0, Mapping::Log, Unit::Hz),
    ),
    knob(
        "1 Schwelle",
        KnobSpec::new(-60.0, 0.0, -20.0, Mapping::Linear, Unit::Db),
    ),
    knob(
        "2 Schwelle",
        KnobSpec::new(-60.0, 0.0, -20.0, Mapping::Linear, Unit::Db),
    ),
    knob(
        "3 Schwelle",
        KnobSpec::new(-60.0, 0.0, -22.0, Mapping::Linear, Unit::Db),
    ),
    knob(
        "4 Schwelle",
        KnobSpec::new(-60.0, 0.0, -26.0, Mapping::Linear, Unit::Db),
    ),
    knob(
        "1 Gain",
        KnobSpec::new(-12.0, 12.0, 2.0, Mapping::Linear, Unit::Db),
    ),
    knob(
        "2 Gain",
        KnobSpec::new(-12.0, 12.0, 2.0, Mapping::Linear, Unit::Db),
    ),
    knob(
        "3 Gain",
        KnobSpec::new(-12.0, 12.0, 2.0, Mapping::Linear, Unit::Db),
    ),
    knob(
        "4 Gain",
        KnobSpec::new(-12.0, 12.0, 2.0, Mapping::Linear, Unit::Db),
    ),
    knob(
        "Ratio",
        KnobSpec::new(1.0, 20.0, 2.0, Mapping::Log, Unit::None),
    ),
    knob(
        "Tempo",
        KnobSpec::new(0.25, 4.0, 1.0, Mapping::Log, Unit::None),
    ),
    knob(
        "Mix",
        KnobSpec::new(0.0, 1.0, 1.0, Mapping::Linear, Unit::Percent),
    ),
    knob(
        "1 Bereich",
        KnobSpec::new(-60.0, 24.0, -60.0, Mapping::Linear, Unit::Db),
    ),
    knob(
        "1 Attack",
        KnobSpec::new(0.5, 500.0, 30.0, Mapping::Log, Unit::Ms),
    ),
    knob(
        "1 Release",
        KnobSpec::new(5.0, 5000.0, 250.0, Mapping::Log, Unit::Ms),
    ),
    knob(
        "1 Ratio",
        KnobSpec::new(1.0, 20.0, 2.0, Mapping::Log, Unit::None),
    ),
    knob(
        "1 Knie",
        KnobSpec::new(0.0, 24.0, 6.0, Mapping::Linear, Unit::Db),
    ),
    toggle("1 Solo", false),
    toggle("1 Bypass", false),
    knob(
        "2 Bereich",
        KnobSpec::new(-60.0, 24.0, -60.0, Mapping::Linear, Unit::Db),
    ),
    knob(
        "2 Attack",
        KnobSpec::new(0.5, 500.0, 15.0, Mapping::Log, Unit::Ms),
    ),
    knob(
        "2 Release",
        KnobSpec::new(5.0, 5000.0, 180.0, Mapping::Log, Unit::Ms),
    ),
    knob(
        "2 Ratio",
        KnobSpec::new(1.0, 20.0, 2.0, Mapping::Log, Unit::None),
    ),
    knob(
        "2 Knie",
        KnobSpec::new(0.0, 24.0, 6.0, Mapping::Linear, Unit::Db),
    ),
    toggle("2 Solo", false),
    toggle("2 Bypass", false),
    knob(
        "3 Bereich",
        KnobSpec::new(-60.0, 24.0, -60.0, Mapping::Linear, Unit::Db),
    ),
    knob(
        "3 Attack",
        KnobSpec::new(0.5, 500.0, 8.0, Mapping::Log, Unit::Ms),
    ),
    knob(
        "3 Release",
        KnobSpec::new(5.0, 5000.0, 120.0, Mapping::Log, Unit::Ms),
    ),
    knob(
        "3 Ratio",
        KnobSpec::new(1.0, 20.0, 2.0, Mapping::Log, Unit::None),
    ),
    knob(
        "3 Knie",
        KnobSpec::new(0.0, 24.0, 6.0, Mapping::Linear, Unit::Db),
    ),
    toggle("3 Solo", false),
    toggle("3 Bypass", false),
    knob(
        "4 Bereich",
        KnobSpec::new(-60.0, 24.0, -60.0, Mapping::Linear, Unit::Db),
    ),
    knob(
        "4 Attack",
        KnobSpec::new(0.5, 500.0, 4.0, Mapping::Log, Unit::Ms),
    ),
    knob(
        "4 Release",
        KnobSpec::new(5.0, 5000.0, 80.0, Mapping::Log, Unit::Ms),
    ),
    knob(
        "4 Ratio",
        KnobSpec::new(1.0, 20.0, 2.0, Mapping::Log, Unit::None),
    ),
    knob(
        "4 Knie",
        KnobSpec::new(0.0, 24.0, 6.0, Mapping::Linear, Unit::Db),
    ),
    toggle("4 Solo", false),
    toggle("4 Bypass", false),
    knob(
        "Output",
        KnobSpec::new(-12.0, 12.0, 0.0, Mapping::Linear, Unit::Db),
    ),
];

const fn db(name: &'static str, min: f32, max: f32, default: f32) -> FxParam {
    knob(
        name,
        KnobSpec::new(min, max, default, Mapping::Linear, Unit::Db),
    )
}

const fn log(name: &'static str, range: (f32, f32), default: f32, unit: Unit) -> FxParam {
    let (min, max) = range;
    knob(name, KnobSpec::new(min, max, default, Mapping::Log, unit))
}

/// Die elf Regler eines freien Bandes.
const fn free_band(names: [&'static str; 11], hz: f32, q: f32) -> [FxParam; 11] {
    let [freq_name, q_name, threshold, range, gain, rest @ ..] = names;
    let [attack, release, ratio, knee, solo, bypass] = rest;
    [
        log(freq_name, (20.0, 20_000.0), hz, Unit::Hz),
        log(q_name, (0.3, 10.0), q, Unit::None),
        db(threshold, -60.0, 0.0, -24.0),
        db(range, -60.0, 24.0, 0.0),
        db(gain, -12.0, 12.0, 0.0),
        log(attack, (0.5, 500.0), 8.0, Unit::Ms),
        log(release, (5.0, 5_000.0), 120.0, Unit::Ms),
        log(ratio, (1.0, 20.0), 2.0, Unit::None),
        db(knee, 0.0, 24.0, 6.0),
        toggle(solo, false),
        toggle(bypass, false),
    ]
}

const fn multi6() -> [FxParam; 71] {
    let five = free_band(
        [
            "5 Freq",
            "5 Q",
            "5 Schwelle",
            "5 Bereich",
            "5 Gain",
            "5 Attack",
            "5 Release",
            "5 Ratio",
            "5 Knie",
            "5 Solo",
            "5 Bypass",
        ],
        250.0,
        1.0,
    );
    let six = free_band(
        [
            "6 Freq",
            "6 Q",
            "6 Schwelle",
            "6 Bereich",
            "6 Gain",
            "6 Attack",
            "6 Release",
            "6 Ratio",
            "6 Knie",
            "6 Solo",
            "6 Bypass",
        ],
        4_000.0,
        1.4,
    );
    let external = [
        toggle("1 Extern", false),
        toggle("2 Extern", false),
        toggle("3 Extern", false),
        toggle("4 Extern", false),
        toggle("5 Extern", false),
        toggle("6 Extern", false),
    ];
    let parts: [&[FxParam]; 4] = [&MULTI4, &five, &six, &external];
    let mut out = [toggle("", false); 71];
    let (mut at, mut part) = (0, 0);
    while part < parts.len() {
        let mut i = 0;
        while i < parts[part].len() {
            out[at] = parts[part][i];
            (at, i) = (at + 1, i + 1);
        }
        part += 1;
    }
    out
}

pub(super) const MULTI6: [FxParam; 71] = multi6();
