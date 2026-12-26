mod channel_rack;
mod devices;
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
mod workspace;
use routing::{RoutingEdit, group_batch, restore_sends};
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
    Mixer(usize, MixerStrip),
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
    BrowserPreview(Sample),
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
enum Retired {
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
#[derive(serde::Serialize, serde::Deserialize)]
struct ProjectPattern {
    steps: usize,
    triggers: Vec<Vec<bool>>,
    notes: Vec<Vec<PianoNote>>,
}
#[derive(serde::Serialize, serde::Deserialize)]
struct ProjectFile {
    #[serde(default)]
    audio: Vec<media::Region>,
    #[serde(default)]
    pre_masks: Vec<u32>,
    #[serde(default)]
    solo_safe: Vec<bool>,
    #[serde(default)]
    bus_groups: Vec<u8>,
    #[serde(default)]
    bus_names: Vec<String>,
    #[serde(default)]
    bus_colors: Vec<[u8; 3]>,
    #[serde(default)]
    sends: Vec<[f32; 32]>,
    #[serde(default)]
    direct: Vec<bool>,
    #[serde(default)]
    tempo_map: Vec<tempo_map::TempoPoint>,
    #[serde(default)]
    drums: Vec<Option<usize>>,
    #[serde(default)]
    pitch: Vec<f32>,
    #[serde(default)]
    muted: Vec<bool>,
    #[serde(default)]
    solo: Vec<bool>,
    format_version: u32,
    bpm: f64,
    patterns: Vec<ProjectPattern>,
    pattern_names: Vec<String>,
    clips: Vec<Clip>,
    names: Vec<String>,
    active: Vec<bool>,
    gain: Vec<f32>,
    pan: Vec<f32>,
    routing: Vec<usize>,
    mixer: Vec<MixerStrip>,
    effects: Vec<Vec<Fx>>,
    synths: Vec<Option<Synth>>,
    sampler: Vec<SamplerSettings>,
    sample_paths: Vec<Option<std::path::PathBuf>>,
}
struct Studio {
    media: media::Media,
    pre_masks: [u32; 32],
    solo_safe: [bool; 32],
    bus_groups: [u8; 32],
    routing_undo: Vec<RoutingEdit>,
    routing_redo: Vec<RoutingEdit>,
    bus_names: [String; 32],
    bus_colors: [[u8; 3]; 32],
    sends: [[f32; 32]; 32],
    direct: [bool; 32],
    shortcuts: [usize; 4],
    audio_preferences: AudioPreferences,
    language_chosen: bool,
    reduced_motion: bool,
    russian: bool,
    settings_open: bool,
    settings_tab: usize,
    mixer_selected: usize,
    theme: usize,
    tempo_map: Vec<tempo_map::TempoPoint>,
    ghost_notes: bool,
    scale_mode: usize,
    scale_root: usize,
    quant_grid: usize,
    midi_latency_ms: f32,
    midi_clock_follow: bool,
    midi_clock_last: Option<u64>,
    midi_clock_interval: f64,
    midi_clock_count: u32,
    midi_sustain: [bool; 16],
    midi_deferred: Vec<(u8, usize, u8)>,
    midi_route: [usize; 16],
    midi_fixed_route: bool,
    midi_connection: Option<midir::MidiInputConnection<()>>,
    midi_rx: Option<std::sync::mpsc::Receiver<(u64, [u8; 3])>>,
    midi_filter: usize,
    midi_record: bool,
    midi_held: std::collections::HashMap<(u8, u8), (usize, usize, f32, u64)>,
    resources: sysinfo::System,
    resource_at: std::time::Instant,
    cpu_percent: f32,
    ram_bytes: u64,
    browser_cache: BrowserCache,
    mixer_docked: bool,
    piano_docked: bool,
    workspace_tab: usize,
    rack_docked: bool,
    rack_compact: bool,
    piano_offset: usize,
    piano_max: bool,
    rack_pin: bool,
    mixer_pin: bool,
    saved_snapshot: Option<Vec<u8>>,
    last_backup: std::time::Instant,
    drums: [Option<usize>; 32],
    project_path: Option<std::path::PathBuf>,
    sample_paths: [Option<std::path::PathBuf>; 32],
    undo: Vec<(usize, usize, Vec<PianoNote>)>,
    redo: Vec<(usize, usize, Vec<PianoNote>)>,
    clipboard: Vec<PianoNote>,
    rack_open: bool,
    synth_open: bool,
    low_performance: bool,
    browser_tab: usize,
    piano_zoom: f32,
    piano_tool: usize,
    synths: [Option<Synth>; 32],
    effects: [[Fx; 10]; 33],
    fx_editor: Option<(usize, usize)>,
    mixer_open: bool,
    mixer: [MixerStrip; 33],
    routing: [usize; 32],
    playlist: bool,
    song: bool,
    bank: Vec<Pattern>,
    pattern_names: Vec<String>,
    pattern_id: usize,
    clips: Vec<Clip>,
    timeline_zoom: f32,
    playlist_snap: usize,
    clip_drag: Option<(usize, Clip)>,
    group_drag: Option<(usize, Vec<PianoNote>, Vec<usize>)>,
    multi: Vec<usize>,
    multi_channel: usize,
    selection_origin: Option<egui::Pos2>,
    note_selected: Option<(usize, usize)>,
    note_drag: Option<(usize, usize, PianoNote, bool)>,
    piano_open: bool,
    notes: [Vec<PianoNote>; 32],
    note_length: usize,
    note_velocity: f32,
    settings: [SamplerSettings; 32],
    waves: [Vec<f32>; 32],
    info: [(usize, u32); 32],
    pitch: [f32; 32],
    search: String,
    folder: Option<std::path::PathBuf>,
    files: Vec<std::path::PathBuf>,
    selected: usize,
    browser: bool,
    zoom: f32,
    meter: Arc<Meter>,
    tx: Producer<Command>,
    retired: Consumer<Retired>,
    _stream: Option<cpal::Stream>,
    pattern: [[bool; 64]; 32],
    active: [bool; 32],
    muted: [bool; 32],
    solo: [bool; 32],
    steps: usize,
    gain: [f32; 32],
    pan: [f32; 32],
    bpm: f64,
    looping: bool,
    names: [String; 32],
    status: String,
}
impl Studio {
    fn new(audio_preferences: AudioPreferences) -> Self {
        let meter = Arc::new(Meter::default());
        let (tx, retired, stream, status, audio_preferences) =
            match open_audio(&audio_preferences, meter.clone()) {
                Ok((tx, retired, stream)) => (
                    tx,
                    retired,
                    Some(stream),
                    "Audio ready".into(),
                    audio_preferences,
                ),
                Err(error) => {
                    let fallback = AudioPreferences::default();
                    match open_audio(&fallback, meter.clone()) {
                        Ok((tx, retired, stream)) => (
                            tx,
                            retired,
                            Some(stream),
                            format!("Audio fallback: {error}"),
                            fallback,
                        ),
                        Err(second) => {
                            let (tx, _) = RingBuffer::new(256);
                            let (_, retired) = RingBuffer::new(256);
                            (
                                tx,
                                retired,
                                None,
                                format!("Audio unavailable: {second}"),
                                fallback,
                            )
                        }
                    }
                }
            };
        let mut pattern = [[false; 64]; 32];
        for i in [0, 4, 8, 12] {
            pattern[0][i] = true;
        }
        Self {
            media: media::Media::default(),
            pre_masks: [0; 32],
            solo_safe: [false; 32],
            bus_groups: [0; 32],
            routing_undo: Vec::new(),
            routing_redo: Vec::new(),
            bus_names: std::array::from_fn(|i| format!("Insert {}", i + 1)),
            bus_colors: [[100, 145, 110]; 32],
            sends: [[0.0; 32]; 32],
            direct: [true; 32],
            shortcuts: default_shortcuts(),
            audio_preferences,
            language_chosen: false,
            reduced_motion: false,
            russian: false,
            settings_open: false,
            settings_tab: 2,
            mixer_selected: 32,
            theme: 0,
            tempo_map: Vec::new(),
            ghost_notes: false,
            scale_mode: 0,
            scale_root: 0,
            quant_grid: 4,
            midi_latency_ms: 0.0,
            midi_clock_follow: false,
            midi_clock_last: None,
            midi_clock_interval: 0.0,
            midi_clock_count: 0,
            midi_sustain: [false; 16],
            midi_deferred: Vec::new(),
            midi_route: std::array::from_fn(|i| i),
            midi_fixed_route: false,
            midi_connection: None,
            midi_rx: None,
            midi_filter: 0,
            midi_record: false,
            midi_held: std::collections::HashMap::new(),
            resources: sysinfo::System::new(),
            resource_at: std::time::Instant::now(),
            cpu_percent: 0.0,
            ram_bytes: 0,
            browser_cache: BrowserCache::new(),
            mixer_docked: false,
            piano_docked: false,
            workspace_tab: 0,
            rack_docked: false,
            rack_compact: false,
            piano_offset: 0,
            piano_max: false,
            rack_pin: false,
            mixer_pin: false,
            saved_snapshot: None,
            last_backup: std::time::Instant::now(),
            drums: [None; 32],
            project_path: None,
            sample_paths: std::array::from_fn(|_| None),
            undo: Vec::new(),
            redo: Vec::new(),
            clipboard: Vec::new(),
            rack_open: false,
            synth_open: false,
            low_performance: false,
            browser_tab: 0,
            piano_zoom: 1.0,
            piano_tool: 0,
            synths: [None; 32],
            effects: [[Fx::default(); 10]; 33],
            fx_editor: None,
            mixer_open: false,
            mixer: [MixerStrip::default(); 33],
            routing: std::array::from_fn(|i| i),
            playlist: true,
            song: false,
            bank: vec![Pattern::default()],
            pattern_names: vec!["Pattern 01".into()],
            pattern_id: 0,
            clips: Vec::new(),
            timeline_zoom: 12.0,
            playlist_snap: 4,
            clip_drag: None,
            group_drag: None,
            multi: Vec::new(),
            multi_channel: 0,
            selection_origin: None,
            note_selected: None,
            note_drag: None,
            piano_open: false,
            notes: std::array::from_fn(|_| Vec::new()),
            note_length: 1,
            note_velocity: 0.8,
            settings: [SamplerSettings::default(); 32],
            info: [(0, 0); 32],
            pitch: [0.0; 32],
            search: String::new(),
            waves: std::array::from_fn(|_| Vec::new()),
            folder: None,
            files: Vec::new(),
            selected: 0,
            browser: true,
            zoom: 1.0,
            meter,
            tx,
            retired,
            _stream: stream,
            pattern,
            active: std::array::from_fn(|i| i < 4),
            muted: [false; 32],
            solo: [false; 32],
            steps: 16,
            gain: [0.15; 32],
            pan: [0.0; 32],
            bpm: 120.0,
            looping: true,
            names: std::array::from_fn(|i| format!("Channel {}", i + 1)),
            status,
        }
    }
    fn send(&mut self, cmd: Command) -> bool {
        if self._stream.is_none() {
            return false;
        }
        if self.tx.push(cmd).is_err() {
            self.status = "Audio command queue full; retry".into();
            false
        } else {
            true
        }
    }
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
        egui::Stroke::new(2.0, egui::Color32::from_rgb(90, 190, 160)),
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
        egui::Stroke::new(2.0, c),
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
