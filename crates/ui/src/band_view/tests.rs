use super::*;
use crate::fx_params::{Control, FxKind, FxParam};
use crate::widgets::knob::{KnobSpec, Mapping, Unit};

const W: f32 = 880.0;
const H: f32 = 220.0;

fn kind() -> FxKind {
    FxKind::from_name("Multi 4").expect("Multi 4")
}

fn params() -> Vec<FxParam> {
    let kind = kind();
    (0..kind.param_count())
        .filter_map(|i| kind.param(i))
        .collect()
}

fn defaults(params: &[FxParam]) -> Vec<f32> {
    params.iter().map(FxParam::default_value).collect()
}

fn layout() -> BandLayout {
    BandLayout::of(kind()).expect("Beschreibung")
}

/// Die Regler von Multi 6 nach dem Plan: Multi 4, dann die freien Bänder 5 und 6 und je Band ein
/// Schalter "Extern".
pub(crate) fn six_band_params() -> Vec<FxParam> {
    let knob = |name, min, max, default, mapping, unit| FxParam {
        name,
        control: Control::Knob(KnobSpec::new(min, max, default, mapping, unit)),
    };
    let toggle = |name| FxParam {
        name,
        control: Control::Toggle { default: false },
    };
    let mut all = params();
    for (names, freq, q) in [
        (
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
        ),
        (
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
            4000.0,
            1.4,
        ),
    ] {
        use Mapping::{Linear, Log};
        all.extend([
            knob(names[0], 20.0, 20_000.0, freq, Log, Unit::Hz),
            knob(names[1], 0.3, 10.0, q, Log, Unit::None),
            knob(names[2], -60.0, 0.0, -24.0, Linear, Unit::Db),
            knob(names[3], -60.0, 24.0, 0.0, Linear, Unit::Db),
            knob(names[4], -12.0, 12.0, 0.0, Linear, Unit::Db),
            knob(names[5], 0.5, 500.0, 8.0, Log, Unit::Ms),
            knob(names[6], 5.0, 5000.0, 120.0, Log, Unit::Ms),
            knob(names[7], 1.0, 20.0, 2.0, Log, Unit::None),
            knob(names[8], 0.0, 24.0, 6.0, Linear, Unit::Db),
            toggle(names[9]),
            toggle(names[10]),
        ]);
    }
    all.extend(
        [
            "1 Extern", "2 Extern", "3 Extern", "4 Extern", "5 Extern", "6 Extern",
        ]
        .map(toggle),
    );
    all
}

pub(crate) fn six_band_layout() -> BandLayout {
    let params = six_band_params();
    let names: Vec<&str> = params.iter().map(|p| p.name).collect();
    BandLayout::new(BandSpec { split: 4, free: 2 }, &names).expect("sechs Bänder")
}

fn near(a: f32, b: f32, tol: f32) -> bool {
    (a - b).abs() <= tol
}

#[test]
fn multi_4_is_described_as_four_split_bands() {
    let l = layout();
    assert_eq!(l.splits, [0, 1, 2]);
    assert_eq!(l.bands.len(), 4);
    assert!(l.bands.iter().all(|b| b.free.is_none()));
    let b = &l.bands[2];
    assert_eq!(b.name, "3");
    assert_eq!((b.threshold, b.gain), (5, 9));
    assert_eq!(
        (b.range, b.attack, b.release, b.ratio, b.knee),
        (28, 29, 30, 31, 32)
    );
    assert_eq!((b.solo, b.bypass, b.external), (33, 34, None));
    assert_eq!((l.ratio, l.tempo), (Some(11), Some(12)));
    assert_eq!(l.common, [11, 12, 13, 42]);
}

#[test]
fn a_description_for_six_bands_adds_two_free_ones() {
    let l = six_band_layout();
    assert_eq!(l.splits, [0, 1, 2]);
    assert_eq!(l.bands.len(), 6);
    assert_eq!(l.bands[3].free, None);
    let f = &l.bands[4];
    assert_eq!((f.name.as_str(), f.free), ("F1", Some((43, 44))));
    assert_eq!((f.threshold, f.range, f.gain), (45, 46, 47));
    assert_eq!((f.solo, f.bypass, f.external), (52, 53, Some(69)));
    let f = &l.bands[5];
    assert_eq!((f.name.as_str(), f.free), ("F2", Some((54, 55))));
    assert_eq!(f.external, Some(70));
    assert_eq!(l.bands[0].external, Some(65));
}

#[test]
fn only_described_effects_get_the_window_and_missing_knobs_give_none() {
    assert_eq!(BandLayout::of(FxKind::Eq), None);
    assert_eq!(BandLayout::of(FxKind::Compressor), None);
    let names = ["Trenn 1", "1 Schwelle"];
    assert_eq!(
        BandLayout::new(BandSpec { split: 2, free: 0 }, &names),
        None
    );
}

#[test]
fn split_frequencies_keep_their_order_and_their_range() {
    let p = params();
    let l = layout();
    let mut v = defaults(&p);
    let drag = |i: usize, hz: f32, v: &[f32]| Scene::new(&l, v).clamp_split(i, hz, &p);
    assert_eq!(drag(0, 200.0, &v), 200.0);
    // Nach oben begrenzt der eigene Bereich, nach unten ebenso.
    assert_eq!(drag(0, 900.0, &v), 500.0);
    assert_eq!(drag(0, 1.0, &v), 40.0);
    // Der Nachbar hält Abstand, wie in der Engine um den Faktor 1,5.
    v[0] = 400.0;
    assert!(near(drag(1, 100.0, &v), 600.0, 0.1));
    assert!(near(drag(1, 9000.0, &v), 5000.0 / MIN_SPACING, 0.1));
    v[1] = 2000.0;
    assert!(near(drag(2, 100.0, &v), 3000.0, 0.1));
    // Ohne Platz bleibt der Wert stehen.
    v[1] = 4000.0;
    v[2] = 600.0;
    v[0] = 500.0;
    assert_eq!(drag(1, 1000.0, &v), 4000.0);
}

#[test]
fn the_level_axis_holds_the_threshold() {
    assert_eq!(y_of_level(0.0, H), 0.0);
    assert_eq!(y_of_level(-60.0, H), H);
    assert!(near(level_of_y(y_of_level(-20.0, H), H), -20.0, 1e-3));
    assert_eq!(level_of_y(-50.0, H), 0.0);
    assert_eq!(level_of_y(H * 3.0, H), -60.0);
}

#[test]
fn every_band_spans_from_split_to_split() {
    let p = params();
    let v = defaults(&p);
    let l = layout();
    let s = Scene::new(&l, &v);
    let x = |hz| crate::eq_view::x_of_freq(hz, W);
    assert_eq!(s.span_x(0, W), (0.0, x(120.0)));
    assert_eq!(s.span_x(1, W), (x(120.0), x(1000.0)));
    assert_eq!(s.span_x(3, W), (x(5000.0), W));
}

#[test]
fn handles_are_found_where_they_are_drawn() {
    let p = params();
    let v = defaults(&p);
    let l = layout();
    let s = Scene::new(&l, &v);
    for handle in [
        Handle::Split(0),
        Handle::Split(2),
        Handle::Threshold(1),
        Handle::Range(1),
        Handle::Threshold(3),
        Handle::Range(0),
    ] {
        let at = s.handle_pos(handle, W, H).expect("Griff");
        assert_eq!(s.hit(at, W, H), Some(handle), "{handle:?}");
    }
    // Die Fläche dazwischen gehört dem Band.
    let (lo, hi) = s.span_x(2, W);
    assert_eq!(
        s.hit(((lo + hi) / 2.0 + 30.0, H * 0.7), W, H),
        Some(Handle::Band(2))
    );
    assert_eq!(s.handle_pos(Handle::Node(0), W, H), None);
}

#[test]
fn free_bands_have_a_node_at_frequency_and_gain() {
    let p = six_band_params();
    let v = defaults(&p);
    let l = six_band_layout();
    let s = Scene::new(&l, &v);
    let at = s.handle_pos(Handle::Node(4), W, H).expect("Knoten");
    assert!(near(at.0, crate::eq_view::x_of_freq(250.0, W), 1e-3));
    assert!(near(at.1, H / 2.0, 1e-3));
    assert_eq!(s.hit(at, W, H), Some(Handle::Node(4)));
    let range = s.handle_pos(Handle::Range(4), W, H).expect("Bereich");
    assert_eq!(s.hit(range, W, H), Some(Handle::Range(4)));
}

#[test]
fn dragging_a_handle_gives_the_values_of_its_knobs() {
    let p = params();
    let v = defaults(&p);
    let l = layout();
    let s = Scene::new(&l, &v);
    let start = s.handle_pos(Handle::Split(1), W, H).unwrap();
    let to = (crate::eq_view::x_of_freq(2000.0, W), start.1 + 40.0);
    let got = s.drag(Handle::Split(1), start, to, (W, H), &p);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].0, 1);
    assert!(near(got[0].1, 2000.0, 1.0));

    let start = s.handle_pos(Handle::Threshold(2), W, H).unwrap();
    let to = (start.0 + 50.0, y_of_level(-40.0, H));
    let got = s.drag(Handle::Threshold(2), start, to, (W, H), &p);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].0, 5);
    assert!(near(got[0].1, -40.0, 1e-2));

    // Bereich: Abstand zum Gain, ganz unten ist er offen.
    let start = s.handle_pos(Handle::Range(0), W, H).unwrap();
    let to = (start.0, crate::eq_view::y_of_gain(-10.0, H));
    let got = s.drag(Handle::Range(0), start, to, (W, H), &p);
    assert_eq!(got[0].0, 14);
    assert!(near(got[0].1, -12.0, 0.1), "{got:?}");
    let mut limited = v.clone();
    limited[14] = -8.0;
    let held = Scene::new(&l, &limited);
    let from = held.handle_pos(Handle::Range(0), W, H).unwrap();
    let got = held.drag(Handle::Range(0), from, (from.0, H + 30.0), (W, H), &p);
    assert_eq!(got, [(14, -60.0)]);

    // Ohne Bewegung in der passenden Richtung ändert sich nichts.
    let start = s.handle_pos(Handle::Threshold(2), W, H).unwrap();
    let got = s.drag(
        Handle::Threshold(2),
        start,
        (start.0 + 50.0, start.1),
        (W, H),
        &p,
    );
    assert!(got.is_empty(), "{got:?}");
}

#[test]
fn a_free_node_moves_frequency_and_gain() {
    let p = six_band_params();
    let v = defaults(&p);
    let l = six_band_layout();
    let s = Scene::new(&l, &v);
    let start = s.handle_pos(Handle::Node(4), W, H).unwrap();
    let to = (
        crate::eq_view::x_of_freq(500.0, W),
        crate::eq_view::y_of_gain(6.0, H),
    );
    let got = s.drag(Handle::Node(4), start, to, (W, H), &p);
    assert_eq!(got.len(), 2);
    assert_eq!((got[0].0, got[1].0), (43, 47));
    assert!(near(got[0].1, 500.0, 0.5) && near(got[1].1, 6.0, 1e-2));
}

#[test]
fn a_grab_follows_the_mouse_and_shift_is_fine_without_a_jump() {
    let mut g = Grab::new(Handle::Split(0), (100.0, 100.0), (103.0, 102.0));
    assert_eq!(g.to((103.0, 52.0), false), (100.0, 50.0));
    // Umschalt mitten im Zug: an derselben Stelle ändert sich nichts.
    assert_eq!(g.to((103.0, 52.0), true), (100.0, 50.0));
    let (x, y) = g.to((203.0, 52.0), true);
    assert!(near(x, 110.0, 1e-3) && near(y, 50.0, 1e-3), "{x} {y}");
}

#[test]
fn the_curve_follows_ratio_knee_and_range() {
    let change = |level, ratio, range| transfer_db(level, -20.0, ratio, 0.0, range);
    assert_eq!(change(-30.0, 2.0, -60.0), 0.0);
    assert!(near(change(-10.0, 2.0, -60.0), -5.0, 1e-4));
    assert!(near(change(-10.0, 2.0, -3.0), -3.0, 1e-4));
    assert!(near(change(-10.0, 2.0, 12.0), 5.0, 1e-4));
    assert!(near(change(-10.0, 2.0, 3.0), 3.0, 1e-4));
    // Die Ratio des Bandes gilt mal der gemeinsamen durch 2, begrenzt auf 1 bis 20.
    assert_eq!(effective_ratio(2.0, 2.0), 2.0);
    assert_eq!(effective_ratio(4.0, 10.0), 20.0);
    assert_eq!(effective_ratio(1.0, 1.0), 1.0);
}

#[test]
fn the_total_curve_shows_the_band_gain_and_adds_up_to_flat() {
    let p = params();
    let v = defaults(&p);
    let l = layout();
    let s = Scene::new(&l, &v);
    for hz in [25.0, 120.0, 700.0, 5000.0, 18_000.0] {
        assert!(near(s.response_db(&[3.0; 4], hz, 48_000.0), 3.0, 0.05));
    }
    let gains = [12.0, 0.0, 0.0, 0.0];
    assert!(near(s.response_db(&gains, 25.0, 48_000.0), 12.0, 0.2));
    assert!(s.response_db(&gains, 4000.0, 48_000.0).abs() < 0.2);
    // Ein freies Band wirkt als Glocke an seiner Frequenz.
    let p = six_band_params();
    let v = defaults(&p);
    let l = six_band_layout();
    let s = Scene::new(&l, &v);
    let gains = [0.0, 0.0, 0.0, 0.0, -6.0, 0.0];
    assert!(near(s.response_db(&gains, 250.0, 48_000.0), -6.0, 0.1));
    assert!(s.response_db(&gains, 8000.0, 48_000.0).abs() < 0.1);
}

#[test]
fn bypass_takes_a_band_out_and_solo_dims_the_others() {
    let p = params();
    let mut v = defaults(&p);
    let l = layout();
    assert_eq!(Scene::new(&l, &v).gains(Curve::Set), [2.0; 4]);
    v[14 + 7 + 6] = 1.0;
    assert_eq!(Scene::new(&l, &v).gains(Curve::Set), [2.0, 0.0, 2.0, 2.0]);
    assert!([0, 1, 2, 3].iter().all(|&b| Scene::new(&l, &v).heard(b)));
    v[14 + 14 + 5] = 1.0;
    let s = Scene::new(&l, &v);
    assert_eq!(
        [0, 1, 2, 3].map(|b| s.heard(b)),
        [false, false, true, false]
    );
}

#[test]
fn the_live_and_range_curves_use_the_readings() {
    let p = params();
    let mut v = defaults(&p);
    let l = layout();
    v[14] = -8.0;
    let s = Scene::new(&l, &v);
    assert_eq!(s.gains(Curve::Range), [-6.0, 2.0, 2.0, 2.0]);
    assert_eq!(
        s.gains(Curve::Live(&[-3.0, 0.0, 1.0, 0.0])),
        [-1.0, 2.0, 3.0, 2.0]
    );
    // Ohne Werte für ein Band zählt es als ruhig.
    assert_eq!(s.gains(Curve::Live(&[-3.0])), [-1.0, 2.0, 2.0, 2.0]);
}
