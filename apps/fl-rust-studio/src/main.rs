mod automation_editor;
mod session_view;
mod recording;
mod audio_editor;
mod browser_panel;
mod effect_editor;
mod menu_bar;
mod preview;
mod shortcuts;
mod studio;
mod synth_editor;
mod transport;
use studio::Studio;
mod project_format;
use project_format::{ProjectFile, ProjectPattern};
mod channel_rack;
mod devices;
mod history;
mod midi_session;
mod mixer;
mod note_history;
mod patterns;
mod piano_roll;
mod playlist;
mod project;
mod routing;
mod samples;
mod settings;
mod storage;
mod workspace;
use history::Edit;
use routing::{group_batch, restore_sends};
mod clip_editor;
mod media;
mod mixer_widgets;
use mixer_widgets::{mixer_fader, step_pad};
mod piano_tools;
use piano_tools::{in_scale, quantize_step};
mod browser;
use browser::browser_tree;
mod piano_editing;
use piano_editing::move_group;
mod audio_runtime;
mod sample_tools;
use audio_runtime::audio;
use sample_tools::{drum, waveform};
mod localization;
mod ui;
use localization::{status_text, tr};
use ui::toolbar_icon;
mod midi;
mod tempo_map;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use eframe::egui;
use fl_rust_audio::effects::{Fx, Kind, Processor};
use fl_rust_audio::synth::{Filter, Synth, Wave};
use fl_rust_audio::{
    Clip, Engine, MixerStrip, Pattern, PianoNote, SamplerSettings, sampler::Sample,
};
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering},
};

struct Meter {
    session: [AtomicU32;8],
    beat: AtomicU32,
    deadline_overruns: AtomicU32,
    driver_errors: AtomicU32,
    peak_load: AtomicU32,
    callback_frames: AtomicU32,
    dsp_load: AtomicU32,
    rate: AtomicU32,
    step: AtomicU32,
    left: AtomicU32,
    right: AtomicU32,
    buses: [[AtomicU32; 2]; 33],
}
impl Default for Meter {
    fn default() -> Self {
        Self {
            session:std::array::from_fn(|_|AtomicU32::new(0)),
            beat: AtomicU32::new(0),
            deadline_overruns: AtomicU32::new(0),
            driver_errors: AtomicU32::new(0),
            peak_load: AtomicU32::new(0),
            callback_frames: AtomicU32::new(0),
            dsp_load: AtomicU32::new(0),
            rate: AtomicU32::new(48000),
            step: AtomicU32::new(0),
            left: AtomicU32::new(0),
            right: AtomicU32::new(0),
            buses: std::array::from_fn(|_| std::array::from_fn(|_| AtomicU32::new(0))),
        }
    }
}
enum Command {
    SessionMode(bool),
    SessionLaunch([Option<fl_rust_audio::session::Launch>;8],f64),
    Automation(Vec<fl_rust_audio::automation::Lane>),
    Monitor(Consumer<[f32;2]>,usize),
    Streams(Vec<fl_rust_audio::streaming::StreamClip>),
    LiveOn(usize, u8, f32),
    LiveOff(usize, u8),
    Restore(Box<Engine>),
    Synth(usize, Option<Synth>),
    Effect(usize, usize, Fx, Option<Processor>),
    SendPre(usize, usize, bool),
    SoloSafe(usize, bool),
    Send(usize, usize, f32),
    Direct(usize, bool),
    Route(usize, usize),
    MixerBatch([Option<MixerStrip>; 33]),

    Store(usize, Box<Pattern>),
    SelectPattern(usize),
    Arrangement([Option<Clip>; 128]),
    Song(bool),
    Active(usize, bool),
    Steps(usize),
    Mute(usize, bool),
    Solo(usize, bool),
    Play,
    Stop,
    Loop(bool),
    Bpm(f64),
    Step(usize, usize, bool),
    Notes(usize, [Option<PianoNote>; 128]),
    Audition(usize, u8, f32),
    Sampler(usize, SamplerSettings),
    Preview(usize),
    BrowserPreview(preview::Frames),
    StopBrowserPreview,
    Pitch(usize, f32),
    Gain(usize, f32),
    Pan(usize, f32),
    Load(usize, Sample),
}
fn main() -> eframe::Result {
    std::panic::set_hook(Box::new(|info| {
        let message = format!("{info}\n{}", std::backtrace::Backtrace::force_capture());
        eprintln!("{message}");
        let _ = std::fs::write(std::env::temp_dir().join("FLRust-crash.log"), message);
    }));
    let result = eframe::run_native(
        concat!("FL Rust Studio ", env!("CARGO_PKG_VERSION")),
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default().with_inner_size([1280.0, 800.0]),
            ..Default::default()
        },
        Box::new(|cc| {
            ui::apply_theme(&cc.egui_ctx);
            let preferences = cc
                .storage
                .and_then(|storage| eframe::get_value::<Workspace>(storage, "workspace_v1"))
                .map(|p| p.audio_preferences)
                .unwrap_or_default();
            let mut studio = Studio::new(preferences);
            if let Some(storage) = cc.storage {
                if let Some(p) = eframe::get_value::<Workspace>(storage, "workspace_v1") {
                    studio.shortcuts = p.shortcuts.map(|v| v.min(11));
                    studio.language_chosen = p.language_chosen;
                    studio.reduced_motion = p.reduced_motion;
                    studio.russian = p.russian;
                    studio.theme = p.theme.min(2);
                    apply_workspace_theme(&cc.egui_ctx, studio.theme);
                    studio.midi_filter = p.midi_filter.min(16);
                    studio.midi_fixed_route = p.midi_fixed_route;
                    studio.midi_route = p.midi_route.map(|i| i.min(31));
                    studio.mixer_docked = p.mixer_docked;
                    studio.piano_docked = p.piano_docked;
                    studio.workspace_tab = p.workspace_tab.min(2);
                    studio.rack_docked = p.rack_docked;
                    studio.rack_compact = p.rack_compact;
                    studio.piano_max = p.piano_max;
                    studio.rack_pin = p.rack_pin;
                    studio.mixer_pin = p.mixer_pin;
                    studio.folder = p.folder.filter(|p| p.is_dir());
                    studio.zoom = p.zoom.clamp(0.8, 1.6);
                    studio.low_performance = p.low;
                    studio.browser = p.browser;
                    studio.rack_open = p.rack;
                    studio.piano_open = p.piano;
                    studio.mixer_open = p.mixer;
                    studio.synth_open = p.synth;
                    cc.egui_ctx.set_zoom_factor(studio.zoom);
                }
            }
            studio.saved_snapshot = serde_json::to_vec(&studio.project_data()).ok();
            let recovery = recovery_path();
            if recovery.is_file()
                && rfd::MessageDialog::new()
                    .set_title("Project recovery")
                    .set_description("Open the last untitled recovery snapshot?")
                    .set_buttons(rfd::MessageButtons::YesNo)
                    .show()
                    == rfd::MessageDialogResult::Yes
            {
                studio.recover(&recovery);
            }
            Ok(Box::new(studio))
        }),
    );
    if let Err(ref error) = result {
        eprintln!("{error}");
        let _ = std::fs::write(
            std::env::temp_dir().join("FLRust-crash.log"),
            error.to_string(),
        );
    }
    result
}
// Ownership is moved here solely to defer destruction to the UI thread.
#[allow(dead_code)]
enum Retired {
    Automation(Vec<fl_rust_audio::automation::Lane>),
    Monitor(Consumer<[f32;2]>),
    Preview(preview::Frames),
    Streams(Vec<fl_rust_audio::streaming::StreamClip>),
    Pattern(Box<Pattern>),
    Engine(Box<Engine>),
    Sample(Sample),
    Effect(Processor),
}
#[derive(serde::Serialize, serde::Deserialize)]
struct Workspace {
    #[serde(default = "default_shortcuts")]
    shortcuts: [usize; 4],
    #[serde(default)]
    audio_preferences: AudioPreferences,
    #[serde(default)]
    language_chosen: bool,
    #[serde(default)]
    reduced_motion: bool,
    #[serde(default)]
    russian: bool,
    #[serde(default)]
    theme: usize,
    #[serde(default)]
    midi_filter: usize,
    #[serde(default)]
    midi_fixed_route: bool,
    #[serde(default = "default_midi_route")]
    midi_route: [usize; 16],
    #[serde(default)]
    mixer_docked: bool,
    #[serde(default)]
    piano_docked: bool,
    #[serde(default)]
    workspace_tab: usize,
    #[serde(default)]
    rack_docked: bool,
    #[serde(default)]
    rack_compact: bool,
    #[serde(default)]
    piano_max: bool,
    #[serde(default)]
    rack_pin: bool,
    #[serde(default)]
    mixer_pin: bool,
    folder: Option<std::path::PathBuf>,
    zoom: f32,
    low: bool,
    browser: bool,
    rack: bool,
    piano: bool,
    mixer: bool,
    synth: bool,
}
fn knob(ui: &mut egui::Ui, value: &mut f32, min: f32, max: f32, label: &str) -> bool {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(48.0, 52.0), egui::Sense::drag());
    let old = *value;
    if response.dragged() {
        *value = (*value - ui.input(|i| i.pointer.delta().y) * (max - min) / 150.0).clamp(min, max);
    }
    let center = rect.center_top() + egui::vec2(0.0, 17.0);
    let angle = std::f32::consts::PI * (0.75 + 1.5 * (*value - min) / (max - min));
    let painter = ui.painter();
    painter.circle_filled(center, 14.0, egui::Color32::from_gray(65));
    painter.line_segment(
        [center, center + egui::vec2(angle.cos(), angle.sin()) * 11.0],
        egui::Stroke::new(2.0_f32, egui::Color32::from_rgb(90, 190, 160)),
    );
    painter.text(
        rect.center_bottom(),
        egui::Align2::CENTER_BOTTOM,
        format!("{label} {:.2}", *value),
        egui::FontId::proportional(10.0),
        egui::Color32::LIGHT_GRAY,
    );
    *value != old
}

type BrowserCache = std::collections::HashMap<
    std::path::PathBuf,
    std::sync::Arc<Vec<(std::path::PathBuf, String, String, bool)>>,
>;
fn recovery_path() -> std::path::PathBuf {
    std::env::temp_dir().join("FLRust-untitled-recovery.flrust")
}

fn callback_load(seconds: f64, frames: usize, rate: f64) -> f32 {
    if frames == 0 || rate <= 0.0 {
        return 0.0;
    }
    (seconds * rate / frames as f64 * 100.0) as f32
}
#[cfg(test)]
mod resource_tests {
    use super::callback_load;
    #[test]
    fn callback_budget() {
        assert!((callback_load(0.005, 480, 48000.0) - 50.0).abs() < 0.001);
        assert_eq!(callback_load(0.0, 0, 48000.0), 0.0);
        assert!(callback_load(0.02, 480, 48000.0) > 100.0);
    }
}

fn default_midi_route() -> [usize; 16] {
    std::array::from_fn(|i| i)
}

fn midi_record_grid(
    start: usize,
    duration_us: u64,
    bpm: f64,
    offset_ms: f32,
    steps: usize,
) -> (usize, usize) {
    let step_us = 15_000_000.0 / bpm.clamp(20.0, 300.0);
    let shift = (offset_ms as f64 * 1000.0 / step_us).round() as usize;
    let start = start.saturating_sub(shift).min(steps.saturating_sub(1));
    let length = ((duration_us as f64 / step_us).round() as usize)
        .max(1)
        .min(steps.saturating_sub(start));
    (start, length)
}
#[cfg(test)]
mod midi_timing_tests {
    use super::midi_record_grid;
    #[test]
    fn duration_and_offset() {
        assert_eq!(midi_record_grid(4, 250000, 120.0, 125.0, 16), (3, 2));
        assert_eq!(midi_record_grid(15, 1000000, 120.0, 0.0, 16), (15, 1));
    }
}

fn apply_workspace_theme(ctx: &egui::Context, theme: usize) {
    ui::apply_theme(ctx);
    if theme == 0 {
        return;
    }
    let mut style = (*ctx.style()).clone();
    let (panel, window, accent) = if theme == 1 {
        ([20, 24, 34], [29, 35, 49], [89, 125, 190])
    } else {
        ([39, 43, 48], [51, 57, 63], [100, 150, 130])
    };
    let color = |c: [u8; 3]| egui::Color32::from_rgb(c[0], c[1], c[2]);
    style.visuals.panel_fill = color(panel);
    style.visuals.window_fill = color(window);
    style.visuals.selection.bg_fill = color(accent);
    style.visuals.widgets.active.bg_fill = color(accent);
    ctx.set_style(style);
}

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
struct AudioPreferences {
    #[serde(default)]
    workers: usize,
    device: String,
    rate: u32,
    buffer: u32,
}

fn open_audio(
    p: &AudioPreferences,
    meter: Arc<Meter>,
) -> Result<(Producer<Command>, Consumer<Retired>, cpal::Stream), Box<dyn std::error::Error>> {
    let (tx, rx) = RingBuffer::new(256);
    let (retire, retired) = RingBuffer::new(256);
    let stream = audio(rx, retire, meter, p)?;
    Ok((tx, retired, stream))
}
fn routing_cable(ui: &mut egui::Ui) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(34.0, 20.0), egui::Sense::hover());
    let p = ui.painter();
    let c = egui::Color32::from_rgb(143, 190, 75);
    let y = r.center().y;
    p.line_segment(
        [egui::pos2(r.left(), y), egui::pos2(r.right() - 5.0, y)],
        egui::Stroke::new(2.0_f32, c),
    );
    p.add(egui::Shape::convex_polygon(
        vec![
            egui::pos2(r.right(), y),
            egui::pos2(r.right() - 7.0, y - 4.0),
            egui::pos2(r.right() - 7.0, y + 4.0),
        ],
        c,
        egui::Stroke::NONE,
    ));
}

fn default_shortcuts() -> [usize; 4] {
    [4, 5, 6, 8]
}
fn shortcut_key(i: usize) -> egui::Key {
    [
        egui::Key::F1,
        egui::Key::F2,
        egui::Key::F3,
        egui::Key::F4,
        egui::Key::F5,
        egui::Key::F6,
        egui::Key::F7,
        egui::Key::F8,
        egui::Key::F9,
        egui::Key::F10,
        egui::Key::F11,
        egui::Key::F12,
    ][i.min(11)]
}
