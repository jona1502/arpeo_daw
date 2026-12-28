//! Die Rate, mit der "Ganzen Song messen" rechnet. Ein eigener Test Prozess: die Rate der Engine
//! gilt für das ganze Programm.
#![cfg(feature = "gui")]

use rustdaw_app::export::FileExporter;
use rustdaw_app::stretch_file::set_engine_rate;
use rustdaw_ui::song::export::Exporter;

#[test]
fn the_song_is_measured_at_the_rate_of_the_running_engine() {
    let exporter = FileExporter::new(None);
    assert_eq!(exporter.measure_rate(), 48_000, "noch keine Engine");
    for rate in [44_100, 88_200, 96_000, 176_400, 192_000] {
        set_engine_rate(rate);
        assert_eq!(exporter.measure_rate(), rate);
    }
}
