//! Fenster und Dialoge der Shell in beiden Sprachen (ADR 0102).

use gpui::{SharedString, TestAppContext, TextRun, VisualTestContext, font, px};

use crate::assets::FONT_FAMILY;
use crate::bottom_panel::BottomTab;
use crate::bpm_ask::question_text;
use crate::design::{FONT_CHIP, FONT_LABEL};
use crate::i18n::{self, CommonKey, Lang, WindowsKey as K};
use crate::missing_files::Note;
use crate::popup::track_settings_logic::title;
use crate::relink::{Mismatch, Usage};
use crate::{bpm_dialog, export_dialog, popup, stretch_dialog, transpose_dialog};

/// Breite von `text` in der Schrift der Oberfläche.
fn width(cx: &mut VisualTestContext, text: &'static str, size: f32) -> f32 {
    cx.update(|window, _| {
        let run = TextRun {
            len: text.len(),
            font: font(FONT_FAMILY),
            color: gpui::black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let text = SharedString::new_static(text);
        let line = window
            .text_system()
            .shape_line(text, px(size), &[run], None);
        f32::from(line.width)
    })
}

#[gpui::test]
fn dialog_buttons_and_labels_fit_in_both_languages(cx: &mut TestAppContext) {
    let cx = cx.add_empty_window();
    for lang in Lang::ALL {
        let _lang = i18n::scoped(lang);
        let cancel = CommonKey::Cancel.t();
        let buttons = [
            (
                export_dialog::BUTTON_W,
                vec![K::Choose.t(), K::Export.t(), cancel],
            ),
            (
                bpm_dialog::BUTTON_W,
                vec![K::Detect.t(), K::DoNotDetect.t()],
            ),
            (stretch_dialog::BUTTON_W, vec![cancel]),
            (transpose_dialog::BUTTON_W, vec![K::Reset.t(), cancel]),
        ];
        for (room, labels) in buttons {
            for label in labels {
                let wide = width(cx, label, FONT_LABEL);
                assert!(wide <= room, "{lang:?} {label}: {wide} in {room}");
            }
        }
        let export = [
            K::What,
            K::Range,
            K::SampleRate,
            K::Format,
            K::Depth,
            K::Bitrate,
            K::Folder,
            K::Name,
            K::Tracks,
            K::Sound,
        ];
        for label in export.map(K::t) {
            let wide = width(cx, label, FONT_LABEL);
            assert!(wide <= export_dialog::LABEL_W, "{lang:?} {label}: {wide}");
        }
        let settings = [
            K::Name,
            K::Color,
            K::Volume,
            K::Pan,
            K::Switches,
            K::Input,
            K::Output,
            K::Instrument,
        ];
        for label in settings.map(K::t) {
            let wide = width(cx, label, FONT_CHIP);
            let room = popup::track_settings::LABEL_W;
            assert!(wide <= room, "{lang:?} {label}: {wide}");
        }
    }
}

#[test]
fn window_texts_are_english_by_default() {
    let _lang = i18n::scoped(Lang::En);
    assert_eq!(K::MissingFilesTitle.t(), "Missing files");
    assert_eq!(K::Export.t(), "Export");
    assert_eq!(BottomTab::History.title(), "History");
    assert_eq!(
        question_text(&["a.wav".to_owned()]),
        "Detect the tempo for “a.wav” and adjust the song to it?"
    );
    assert_eq!(title("Bass"), "Bass \u{b7} Track settings");
    let usage = Usage {
        clips: 2,
        takes: 1,
        samplers: 0,
    };
    assert_eq!(usage.label(), "2 clips, 1 take");
}

/// Was im Zustand eines offenen Fensters steht, folgt dem Wechsel der Sprache.
#[test]
fn stored_notes_of_open_windows_follow_the_language() {
    let _lang = i18n::scoped(Lang::En);
    let note = Note::Found {
        count: 2,
        truncated: false,
    };
    let reason = Mismatch::Differs {
        seconds: 1.5,
        known: 2.0,
    };
    assert_eq!(note.text(), "2 found");
    assert_eq!(reason.text(), "1.50 s long instead of 2.00 s");
    i18n::set(Lang::De);
    assert_eq!(note.text(), "2 gefunden");
    assert_eq!(reason.text(), "1,50 s lang statt 2,00 s");
}
