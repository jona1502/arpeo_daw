//! Die Anordnung der Audio Einstellungen als Inhalt des Einstellungsfensters.

use gpui::{TestAppContext, VisualTestContext, size};

use super::*;
use crate::layout_tests::{assert_apart, assert_inside, bounds};

const AUDIO_ROWS: [&str; 8] = [
    "audio-output",
    "audio-input",
    "audio-channels",
    "audio-rate",
    "audio-buffer",
    "audio-latency",
    "audio-measured",
    "audio-dropouts",
];

fn open(page: AudioPage, cx: &mut TestAppContext) -> &mut VisualTestContext {
    let (_, cx) = cx.add_window_view(|_, cx| {
        let mut view = AudioSettings::new(AudioSelection::default(), Some(3), Theme::dark(), cx);
        view.failed("Das Gerät antwortet nicht. ".repeat(12), cx);
        view.set_page(page, cx);
        view
    });
    // So breit wie der Inhalt des Einstellungsfensters.
    cx.simulate_resize(size(px(650.0), px(900.0)));
    cx.run_until_parked();
    cx
}

#[gpui::test]
fn no_rows_overlap_and_the_buttons_follow_them(cx: &mut TestAppContext) {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let cx = open(AudioPage::Audio, cx);
    let labels = AUDIO_ROWS.map(|row| format!("audio-label-{row}"));
    let fields = AUDIO_ROWS.map(|row| format!("audio-field-{row}"));
    assert_apart(cx, &[labels, fields].concat());
    for row in AUDIO_ROWS {
        let label = bounds(cx, &format!("audio-label-{row}"));
        let field = bounds(cx, &format!("audio-field-{row}"));
        assert!(
            field.left() - label.right() >= px(8.0),
            "{row}: kein Abstand"
        );
        let all = bounds(cx, "audio-settings");
        assert_inside(cx, &format!("audio-field-{row}"), all);
    }
    let buttons = ["audio-settings-refresh", "audio-settings-apply"];
    assert_apart(cx, &buttons.map(String::from));
    let last = bounds(cx, "audio-field-audio-dropouts");
    for button in buttons {
        assert!(bounds(cx, button).top() >= last.bottom(), "{button}");
        let all = bounds(cx, "audio-settings");
        assert_inside(cx, button, all);
    }
    assert!(cx.debug_bounds("audio-label-midi-input").is_none());
}

#[gpui::test]
fn the_midi_page_shows_only_the_midi_input_and_the_same_buttons(cx: &mut TestAppContext) {
    let _lang = crate::i18n::scoped(crate::i18n::Lang::De);
    let cx = open(AudioPage::Midi, cx);
    assert!(cx.debug_bounds("audio-label-midi-input").is_some());
    for row in AUDIO_ROWS {
        let id: &'static str = Box::leak(format!("audio-label-{row}").into_boxed_str());
        assert!(cx.debug_bounds(id).is_none(), "{row}");
    }
    assert!(cx.debug_bounds("audio-settings-apply").is_some());
}
