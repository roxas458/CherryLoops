#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use eframe::egui;
use rusttone_audio::{Engine, sampler::Sample};
use std::sync::{Arc, atomic::{AtomicU32, Ordering}};
use rtrb::{RingBuffer, Producer, Consumer};

#[derive(Default)]
struct Meter { step: AtomicU32, left: AtomicU32, right: AtomicU32 }
enum Command {
    Active(usize,bool), Steps(usize), Mute(usize,bool), Solo(usize,bool), Play, Stop, Loop(bool), Bpm(f64), Step(usize, usize, bool),
    Gain(usize, f32), Pan(usize, f32), Load(usize, Sample),
}
fn main() -> eframe::Result {
    eframe::run_native("RustTone Studio 0.2.0", eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1280.0, 800.0]),
        ..Default::default()
    }, Box::new(|cc| {
        let mut style = (*cc.egui_ctx.style()).clone();
        style.visuals = egui::Visuals::dark();
        style.visuals.panel_fill = egui::Color32::from_rgb(25,29,36);
        style.visuals.selection.bg_fill = egui::Color32::from_rgb(54,125,108);
        style.spacing.item_spacing = egui::vec2(8.0,8.0);
        style.spacing.button_padding = egui::vec2(10.0,6.0);
        cc.egui_ctx.set_style(style);
        Ok(Box::new(Studio::new()))
    }))
}
struct Studio {
    folder: Option<std::path::PathBuf>,
    files: Vec<std::path::PathBuf>,
    selected: usize,
    browser: bool,
    zoom: f32,
    meter: Arc<Meter>,
    tx: Producer<Command>,
    retired: Consumer<Sample>,
    _stream: Option<cpal::Stream>,
    pattern: [[bool;64];32],
    active: [bool;32], muted: [bool;32], solo: [bool;32], steps: usize,
    gain: [f32;32], pan: [f32;32], bpm: f64, looping: bool,
    names: [String;32], status: String,
}
impl Studio {
    fn new() -> Self {
        let (tx, rx) = RingBuffer::new(256);
        let (retire, retired) = RingBuffer::new(256);
        let meter = Arc::new(Meter::default());
        let (stream, status) = match audio(rx, retire, meter.clone()) {
            Ok(s) => (Some(s), "Audio ready".into()),
            Err(e) => (None, e.to_string()),
        };
        let mut pattern = [[false;64];32];
        for i in [0,4,8,12] { pattern[0][i] = true; }
        Self { folder: None, files: Vec::new(), selected: 0, browser: true, zoom: 1.0, meter, tx, retired, _stream: stream, pattern, active: std::array::from_fn(|i| i<4), muted:[false;32], solo:[false;32], steps:16, gain: [0.15;32], pan: [0.0;32],
            bpm:120.0, looping:true, names: std::array::from_fn(|i| format!("Channel {}",i+1)), status }
    }
    fn pick_folder(&mut self) {
        if let Some(path)=rfd::FileDialog::new().pick_folder() {
            match std::fs::read_dir(&path) {
                Ok(entries) => {
                    self.files=entries.filter_map(Result::ok).map(|e|e.path()).filter(|p|p.is_file() && p.extension().is_some_and(|e|e.eq_ignore_ascii_case("wav"))).collect();
                    self.files.sort(); self.folder=Some(path);
                }
                Err(e)=>self.status=e.to_string(),
            }
        }
    }
    fn load_sample(&mut self,ch:usize,path:std::path::PathBuf) {
        match Sample::load(&path) {
            Ok(s)=>{ if self.send(Command::Load(ch,s)) { self.names[ch]=path.file_name().unwrap_or_default().to_string_lossy().into_owned(); } }
            Err(e)=>self.status=e.to_string(),
        }
    }
    fn send(&mut self, cmd: Command) -> bool {
        if self._stream.is_none() { return false; }
        if self.tx.push(cmd).is_err() { self.status = "Audio command queue full; retry".into(); false }
        else { true }
    }
}
impl eframe::App for Studio {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        while let Ok(sample) = self.retired.pop() { drop(sample); }
        egui::TopBottomPanel::top("menu").show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                ui.menu_button("File", |ui| {
                    if ui.button("Open sample folder").clicked() { self.pick_folder(); ui.close_menu(); }
                    if ui.button("Exit").clicked() { ctx.send_viewport_cmd(egui::ViewportCommand::Close); }
                });
                ui.menu_button("Edit", |ui| {
                    if ui.button("Clear selected pattern").clicked() {
                        for i in 0..self.steps { if self.send(Command::Step(self.selected,i,false)) { self.pattern[self.selected][i]=false; } }
                    }
                });
                ui.menu_button("View", |ui| { ui.checkbox(&mut self.browser,"Sample browser"); });
                ui.menu_button("Options", |ui| {
                    if ui.add(egui::Slider::new(&mut self.zoom,0.8..=1.6).text("UI scale")).changed() { ctx.set_zoom_factor(self.zoom); }
                });
                ui.menu_button("Help", |ui| { ui.label("RustTone Studio 0.2.0 development preview"); ui.label("Click a channel to load WAV; toggle steps and press Play."); });
            });
        });
        egui::TopBottomPanel::top("transport").show(ctx, |ui| {
            ui.heading("RUSTTONE / STUDIO");
            ui.horizontal(|ui| {
                if ui.button("Play").clicked() { self.send(Command::Play); }
                if ui.button("Stop").clicked() { self.send(Command::Stop); }
                let mut looping = self.looping;
                if ui.checkbox(&mut looping,"Loop").changed() && self.send(Command::Loop(looping)) { self.looping=looping; }
                let mut bpm = self.bpm;
                if ui.add(egui::DragValue::new(&mut bpm).range(20.0..=300.0).suffix(" BPM")).changed() && self.send(Command::Bpm(bpm)) { self.bpm=bpm; }
            });
        });
        if self.browser {
            egui::SidePanel::left("browser").default_width(240.0).resizable(true).show(ctx, |ui| {
                ui.heading("Sample Browser");
                if ui.button("Open folder").clicked() { self.pick_folder(); }
                if let Some(folder)=&self.folder { ui.label(folder.display().to_string()); }
                ui.label(format!("Load into channel {}",self.selected+1));
                let mut load = None;
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for path in &self.files {
                        if ui.button(path.file_name().unwrap_or_default().to_string_lossy()).clicked() { load=Some(path.clone()); }
                    }
                });
                if let Some(path)=load { self.load_sample(self.selected,path); }
            });
        }
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| { ui.label(&self.status); });
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("Channel Rack");
            ui.horizontal(|ui| {
                ui.label("PATTERN 01");
                for n in [16,32,64] {
                    if ui.selectable_label(self.steps==n,format!("{n} steps")).clicked() && self.send(Command::Steps(n)) { self.steps=n; }
                }
                if ui.button("+ Channel").clicked() {
                    if let Some(ch)=self.active.iter().position(|v| !v) {
                        if self.send(Command::Active(ch,true)) { self.active[ch]=true; self.selected=ch; self.pattern[ch]=[false;64]; self.gain[ch]=0.15; self.pan[ch]=0.0; self.muted[ch]=false; self.solo[ch]=false; self.names[ch]=format!("Channel {}",ch+1); }
                    }
                }
                if ui.button("Remove selected").clicked() && self.active.iter().filter(|v| **v).count()>1 {
                    let ch=self.selected;
                    if self.send(Command::Active(ch,false)) { self.active[ch]=false; self.selected=self.active.iter().position(|v| *v).unwrap_or(0); }
                }
            });
            ui.horizontal(|ui| { ui.label("Channel name"); ui.text_edit_singleline(&mut self.names[self.selected]); });
            egui::ScrollArea::horizontal().show(ui, |ui| {
            let current = self.meter.step.load(Ordering::Relaxed);
            ui.horizontal(|ui| {
                for (label, value) in [("L", &self.meter.left), ("R", &self.meter.right)] {
                    ui.label(label);
                    ui.add(egui::ProgressBar::new(f32::from_bits(value.load(Ordering::Relaxed))).desired_width(150.0));
                }
            });
            for ch in 0..32 {
                if !self.active[ch] { continue; }
                ui.horizontal(|ui| {
                    if ui.selectable_label(self.selected == ch, format!("{}",ch+1)).clicked() { self.selected=ch; }
                    if ui.button(&self.names[ch]).clicked() { self.selected=ch;
                        if let Some(path) = rfd::FileDialog::new().add_filter("WAV", &["wav"]).pick_file() {
                            match Sample::load(&path) {
                                Ok(s) => { if self.send(Command::Load(ch,s)) { self.names[ch]=path.file_name().unwrap_or_default().to_string_lossy().into_owned(); } }
                                Err(e) => self.status=e.to_string(),
                            }
                        }
                    }
                    let m=!self.muted[ch]; let solo=!self.solo[ch];
                    if ui.selectable_label(self.muted[ch],"M").clicked() && self.send(Command::Mute(ch,m)) { self.muted[ch]=m; }
                    if ui.selectable_label(self.solo[ch],"S").clicked() && self.send(Command::Solo(ch,solo)) { self.solo[ch]=solo; }
                    for step in 0..self.steps {
                        let active=self.pattern[ch][step];
                        let color=if current == step as u32 + 1 { egui::Color32::from_rgb(190,130,45) } else if active { egui::Color32::from_rgb(90,170,110) } else if step/4%2==0 { egui::Color32::DARK_GRAY } else { egui::Color32::from_gray(80) };
                        if ui.add(egui::Button::new(format!("{}",step+1)).fill(color).min_size(egui::vec2(24.0,26.0))).clicked() && self.send(Command::Step(ch,step,!active)) { self.pattern[ch][step]=!active; }
                    }
                    let mut gain=self.gain[ch];
                    if ui.add(egui::DragValue::new(&mut gain).range(0.0..=1.0).speed(0.01).prefix("Vol ")).changed() && self.send(Command::Gain(ch,gain)) { self.gain[ch]=gain; }
                    let mut pan=self.pan[ch];
                    if ui.add(egui::DragValue::new(&mut pan).range(-1.0..=1.0).speed(0.01).prefix("Pan ")).changed() && self.send(Command::Pan(ch,pan)) { self.pan[ch]=pan; }
                });
            }
            });
            ui.separator();
            ui.label("Click a channel name to load a WAV file.");
        });
        ctx.request_repaint_after(std::time::Duration::from_millis(33));
    }
}
fn audio(rx: Consumer<Command>, retired: Producer<Sample>, meter: Arc<Meter>) -> Result<cpal::Stream, Box<dyn std::error::Error>> {
    let device=cpal::default_host().default_output_device().ok_or("No audio output device")?;
    let supported=device.default_output_config()?;
    let config=supported.config();
    let stream=match supported.sample_format() {
        cpal::SampleFormat::F32=>output::<f32>(&device,&config,rx,retired,meter)?,
        cpal::SampleFormat::I16=>output::<i16>(&device,&config,rx,retired,meter)?,
        cpal::SampleFormat::U16=>output::<u16>(&device,&config,rx,retired,meter)?,
        f=>return Err(format!("Unsupported format {f:?}").into()),
    };
    stream.play()?; Ok(stream)
}
fn output<T: cpal::SizedSample + cpal::FromSample<f32>>(device:&cpal::Device,config:&cpal::StreamConfig,mut rx:Consumer<Command>,mut retired:Producer<Sample>,meter:Arc<Meter>)->Result<cpal::Stream,cpal::BuildStreamError>{
    let mut engine=Engine::new(config.sample_rate.0,120.0);
    engine.stop();
    let channels=config.channels as usize;
    device.build_output_stream(config,move |data:&mut [T],_|{
        for _ in 0..64 {
            if retired.is_full() { break; }
            let Ok(cmd)=rx.pop() else { break; };
            match cmd {
                Command::Active(c,v)=>{if let Some(old)=engine.set_channel_active(c,v){let _=retired.push(old);}},
                Command::Steps(n)=>{engine.set_steps(n);},
                Command::Mute(c,v)=>engine.set_mute(c,v), Command::Solo(c,v)=>engine.set_solo(c,v),
                Command::Play=>engine.play(), Command::Stop=>engine.stop(), Command::Loop(v)=>engine.set_loop(v),
                Command::Bpm(v)=>{engine.set_bpm(v);}, Command::Step(c,s,v)=>{engine.set_step(c,s,v);},
                Command::Gain(c,v)=>{engine.set_gain(c,v);}, Command::Pan(c,v)=>{engine.set_pan(c,v);},
                Command::Load(c,s)=>{if let Some(old)=engine.set_sample(c,s){let _=retired.push(old);}}
            }
        }
        let mut peak = [0.0_f32; 2];
        for frame in data.chunks_mut(channels) {
            let [l,r]=engine.next_frame();
            peak[0]=peak[0].max(l.abs()); peak[1]=peak[1].max(r.abs());
            for (i,x) in frame.iter_mut().enumerate() { *x=T::from_sample(if channels==1 {(l+r)*0.5} else if i==0 {l} else if i==1 {r} else {0.0}); }
        }
        meter.left.store(peak[0].to_bits(), Ordering::Relaxed);
        meter.right.store(peak[1].to_bits(), Ordering::Relaxed);
        meter.step.store(engine.current_step().map_or(0, |s| s as u32 + 1), Ordering::Relaxed);
    },|err|eprintln!("Audio error: {err}"),None)
}
