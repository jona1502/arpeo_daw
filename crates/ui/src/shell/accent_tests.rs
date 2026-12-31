//! Der gewählte Akzent in der ganzen Shell samt offenem Effektfenster.

use gpui::{TestAppContext, px, size};

use super::*;
use crate::link::RecordingLink;
use crate::mock::demo_rows;
use crate::settings::Change;
use crate::theme::{Accent, Theme, ThemeMode};

const KEY: Key = (InsertOwner::Track(TrackId(0)), 0);

#[gpui::test]
fn the_accent_reaches_the_main_window_and_an_open_effect_window(cx: &mut TestAppContext) {
    let link = Box::new(RecordingLink::new());
    let (shell, cx) = cx.add_window_view(|_, cx| Shell::new(link, demo_rows(), cx));
    cx.simulate_resize(size(px(1280.0), px(800.0)));
    shell.update(cx, |shell, cx| {
        shell.song_page.update(cx, |page, cx| {
            page.edit_project(cx, |project| {
                *project = crate::song::demo::demo_project();
                project.tracks[0].id = TrackId(0);
                project.tracks[0].inserts[0] = Slot::built_in("Pitch");
            });
        });
        shell.effects.request(KEY);
        cx.notify();
    });
    cx.run_until_parked();
    let both = |cx: &mut gpui::VisualTestContext| {
        shell.read_with(cx, |s, _| {
            (s.theme, s.effects.knob_theme(KEY).expect("Fenster"))
        })
    };

    shell.update(cx, |shell, cx| {
        shell.on_setting_changed(&Change::Accent(Accent::Green), cx);
    });
    cx.run_until_parked();
    let green = Theme::new(ThemeMode::Dark, Accent::Green);
    assert_eq!(both(cx), (green, green));

    // Der Moduswechsel behält den Akzent.
    shell.update(cx, |shell, cx| shell.toggle_theme(cx));
    cx.run_until_parked();
    let light = Theme::new(ThemeMode::Light, Accent::Green);
    assert_eq!(both(cx), (light, light));
}
