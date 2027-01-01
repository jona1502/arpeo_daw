//! Anwendungsschicht: verbindet Oberfläche, Protokoll und Engine.

pub mod audio_conf;
#[cfg(feature = "gui")]
pub mod audio_control;
#[cfg(feature = "gui")]
pub mod audio_probe;
#[cfg(all(test, feature = "gui"))]
mod autofade_render_tests;
pub mod backup;
pub mod bounce;
pub mod bridge;
#[cfg(feature = "gui")]
pub mod buffer_watch;
#[cfg(feature = "gui")]
pub mod cached_probe;
pub mod capture;
#[cfg(feature = "gui")]
pub mod chain_presets;
#[cfg(feature = "gui")]
pub mod chord_decode;
pub mod clip_lanes;
pub mod clip_loader;
#[cfg(test)]
mod clip_loop_render_tests;
#[cfg(all(test, feature = "gui"))]
mod clip_place_tests;
#[cfg(feature = "gui")]
pub mod clip_status;
pub mod clip_sync;
#[cfg(feature = "gui")]
pub mod clip_variant;
#[cfg(feature = "gui")]
pub mod controller_file;
#[cfg(feature = "gui")]
pub mod decode_probe;
#[cfg(feature = "gui")]
pub mod effect_presets;
pub mod error_text;
pub mod export;
#[cfg(feature = "gui")]
pub mod file_search;
pub mod freeze;
pub mod i18n;
pub mod input_buffer;
pub mod input_channels;
pub mod input_tap;
#[cfg(feature = "gui")]
pub mod insert_model;
pub mod insert_params;
pub mod insert_sync;
pub mod json;
pub mod latency;
pub mod launch;
pub mod live_peaks;
pub mod loudness;
#[cfg(feature = "gui")]
pub mod loudness_port;
pub mod loudness_trace;
#[cfg(feature = "gui")]
pub mod master_model;
pub mod master_sync;
#[cfg(test)]
mod melody_tests;
pub mod metronome;
#[cfg(feature = "gui")]
pub mod midi_files;
pub mod midi_input;
pub mod midi_surface;
pub mod migrate;
pub mod multi_take;
pub mod offline;
#[cfg(all(test, feature = "gui"))]
mod old_tune_tests;
pub mod pad_plan;
#[cfg(feature = "gui")]
pub mod peak_detail;
pub mod plan_build;
pub mod plan_lanes;
pub mod plan_link;
pub mod plan_live;
pub mod plan_loop;
pub mod play_heads;
pub mod plugin_catalog;
pub mod plugin_fx;
#[cfg(feature = "gui")]
pub mod plugin_port;
pub mod plugin_rack;
#[cfg(feature = "gui")]
mod preset_files;
pub mod proc_load;
pub mod project_dirs;
pub mod project_file;
pub mod project_move;
#[cfg(feature = "gui")]
pub mod project_store;
#[cfg(feature = "audio")]
pub mod reclaim;
pub mod record;
#[cfg(feature = "audio")]
pub mod record_port;
#[cfg(feature = "audio")]
pub mod rt_priority;
pub mod running;
pub mod sampler_source;
#[cfg(unix)]
pub mod single_instance;
#[cfg(feature = "gui")]
pub mod song_port;
pub mod spectrum_port;
#[cfg(feature = "audio")]
pub mod stream_host;
pub mod stream_source;
pub mod stretch_file;
mod stretch_refs;
pub mod system_audio;
/// Verteilt den Abgriff des Masters an die laufende Aufnahme (Resampling).
mod take_feed;
#[cfg(feature = "gui")]
pub mod tempo_decode;
pub mod tempo_ramp;
#[cfg(test)]
mod tune_forget_tests;
pub mod ui_conf;
#[cfg(target_os = "linux")]
pub mod update;
#[cfg(all(test, feature = "gui"))]
mod warp_render_tests;
