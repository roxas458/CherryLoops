mod ui;
mod localization;
use localization::{tr, status_text};
use ui::toolbar_icon;
mod tempo_map;
mod midi;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use eframe::egui;
use fl_rust_audio::synth::{Synth,Wave,Filter};
use fl_rust_audio::effects::{Fx,Kind,Processor};
use fl_rust_audio::{Engine, MixerStrip, Pattern, Clip, PianoNote, SamplerSettings, sampler::Sample};
use std::sync::{Arc, atomic::{AtomicU32, Ordering}};
use rtrb::{RingBuffer, Producer, Consumer};

struct Meter { deadline_overruns:AtomicU32,driver_errors:AtomicU32,peak_load:AtomicU32,callback_frames:AtomicU32, dsp_load:AtomicU32, rate:AtomicU32, step: AtomicU32, left: AtomicU32, right: AtomicU32, buses:[[AtomicU32;2];33] }
impl Default for Meter {fn default()->Self{Self{deadline_overruns:AtomicU32::new(0),driver_errors:AtomicU32::new(0),peak_load:AtomicU32::new(0),callback_frames:AtomicU32::new(0),dsp_load:AtomicU32::new(0),rate:AtomicU32::new(48000),step:AtomicU32::new(0),left:AtomicU32::new(0),right:AtomicU32::new(0),buses:std::array::from_fn(|_|std::array::from_fn(|_|AtomicU32::new(0)))}}}
enum Command {
    LiveOn(usize,u8,f32), LiveOff(usize,u8),
    Restore(Box<Engine>),
    Synth(usize,Option<Synth>),
    Effect(usize,usize,Fx,Option<Processor>),
    SendPre(usize,usize,bool), SoloSafe(usize,bool), Send(usize,usize,f32), Direct(usize,bool), Route(usize,usize), MixerBatch([Option<MixerStrip>;33]), Mixer(usize,MixerStrip),
    Store(usize,Box<Pattern>), SelectPattern(usize), Arrangement([Option<Clip>;128]), Song(bool),
    Active(usize,bool), Steps(usize), Mute(usize,bool), Solo(usize,bool), Play, Stop, Loop(bool), Bpm(f64), Step(usize, usize, bool),
    Notes(usize,[Option<PianoNote>;128]), Audition(usize,u8,f32), Sampler(usize,SamplerSettings), Preview(usize), BrowserPreview(Sample), StopBrowserPreview, Pitch(usize,f32), Gain(usize, f32), Pan(usize, f32), Load(usize, Sample),
}
fn main() -> eframe::Result {
    std::panic::set_hook(Box::new(|info| {let message=format!("{info}\n{}",std::backtrace::Backtrace::force_capture());eprintln!("{message}");let _=std::fs::write(std::env::temp_dir().join("FLRust-crash.log"),message);}));
    let result=eframe::run_native("FL Rust Studio 0.5.0", eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1280.0, 800.0]),
        ..Default::default()
    }, Box::new(|cc| {
        ui::apply_theme(&cc.egui_ctx);
        let preferences=cc.storage.and_then(|storage|eframe::get_value::<Workspace>(storage,"workspace_v1")).map(|p|p.audio_preferences).unwrap_or_default();
        let mut studio=Studio::new(preferences);
        if let Some(storage)=cc.storage {if let Some(p)=eframe::get_value::<Workspace>(storage,"workspace_v1"){studio.shortcuts=p.shortcuts.map(|v|v.min(11));studio.language_chosen=p.language_chosen;studio.reduced_motion=p.reduced_motion;studio.russian=p.russian;studio.theme=p.theme.min(2);apply_workspace_theme(&cc.egui_ctx,studio.theme);studio.midi_filter=p.midi_filter.min(16);studio.midi_fixed_route=p.midi_fixed_route;studio.midi_route=p.midi_route.map(|i|i.min(31));studio.mixer_docked=p.mixer_docked;studio.piano_docked=p.piano_docked;studio.workspace_tab=p.workspace_tab.min(2);studio.rack_docked=p.rack_docked;studio.rack_compact=p.rack_compact;studio.piano_max=p.piano_max;studio.rack_pin=p.rack_pin;studio.mixer_pin=p.mixer_pin;studio.folder=p.folder.filter(|p|p.is_dir());studio.zoom=p.zoom.clamp(0.8,1.6);studio.low_performance=p.low;studio.browser=p.browser;studio.rack_open=p.rack;studio.piano_open=p.piano;studio.mixer_open=p.mixer;studio.synth_open=p.synth;cc.egui_ctx.set_zoom_factor(studio.zoom);}}
        studio.saved_snapshot=serde_json::to_vec(&studio.project_data()).ok();
        let recovery=recovery_path();if recovery.is_file()&&rfd::MessageDialog::new().set_title("Project recovery").set_description("Open the last untitled recovery snapshot?").set_buttons(rfd::MessageButtons::YesNo).show()==rfd::MessageDialogResult::Yes{studio.recover(&recovery);}
        Ok(Box::new(studio))
    }));
    if let Err(ref error)=result{eprintln!("{error}");let _=std::fs::write(std::env::temp_dir().join("FLRust-crash.log"),error.to_string());}
    result
}
enum Retired { Engine(Box<Engine>), Sample(Sample), Effect(Processor) }
#[derive(serde::Serialize,serde::Deserialize)]
struct Workspace {#[serde(default="default_shortcuts")] shortcuts:[usize;4],#[serde(default)] audio_preferences:AudioPreferences,#[serde(default)] language_chosen:bool,#[serde(default)] reduced_motion:bool,#[serde(default)] russian:bool,#[serde(default)] theme:usize,#[serde(default)] midi_filter:usize,#[serde(default)] midi_fixed_route:bool,#[serde(default="default_midi_route")] midi_route:[usize;16],#[serde(default)] mixer_docked:bool,#[serde(default)] piano_docked:bool,#[serde(default)] workspace_tab:usize,#[serde(default)] rack_docked:bool,#[serde(default)] rack_compact:bool,#[serde(default)] piano_max:bool,#[serde(default)] rack_pin:bool,#[serde(default)] mixer_pin:bool,folder:Option<std::path::PathBuf>,zoom:f32,low:bool,browser:bool,rack:bool,piano:bool,mixer:bool,synth:bool}
#[derive(serde::Serialize,serde::Deserialize)]
struct ProjectPattern {steps:usize,triggers:Vec<Vec<bool>>,notes:Vec<Vec<PianoNote>>}
#[derive(serde::Serialize,serde::Deserialize)]
struct ProjectFile {#[serde(default)] pre_masks:Vec<u32>,#[serde(default)] solo_safe:Vec<bool>,#[serde(default)] bus_groups:Vec<u8>,#[serde(default)] bus_names:Vec<String>,#[serde(default)] bus_colors:Vec<[u8;3]>,#[serde(default)] sends:Vec<[f32;32]>,#[serde(default)] direct:Vec<bool>,#[serde(default)] tempo_map:Vec<tempo_map::TempoPoint>,#[serde(default)] drums:Vec<Option<usize>>,#[serde(default)] pitch:Vec<f32>,#[serde(default)] muted:Vec<bool>,#[serde(default)] solo:Vec<bool>,format_version:u32,bpm:f64,patterns:Vec<ProjectPattern>,pattern_names:Vec<String>,clips:Vec<Clip>,names:Vec<String>,active:Vec<bool>,gain:Vec<f32>,pan:Vec<f32>,routing:Vec<usize>,mixer:Vec<MixerStrip>,effects:Vec<Vec<Fx>>,synths:Vec<Option<Synth>>,sampler:Vec<SamplerSettings>,sample_paths:Vec<Option<std::path::PathBuf>>}
struct Studio {pre_masks:[u32;32],solo_safe:[bool;32],bus_groups:[u8;32],routing_undo:Vec<RoutingEdit>,routing_redo:Vec<RoutingEdit>,bus_names:[String;32],bus_colors:[[u8;3];32],sends:[[f32;32];32],direct:[bool;32],shortcuts:[usize;4],audio_preferences:AudioPreferences,language_chosen:bool,reduced_motion:bool,russian:bool,settings_open:bool,settings_tab:usize,mixer_selected:usize,
    theme:usize,
    tempo_map:Vec<tempo_map::TempoPoint>,
    ghost_notes:bool,scale_mode:usize,scale_root:usize,quant_grid:usize,
    midi_latency_ms:f32,midi_clock_follow:bool,midi_clock_last:Option<u64>,midi_clock_interval:f64,midi_clock_count:u32,
    midi_sustain:[bool;16],midi_deferred:Vec<(u8,usize,u8)>,midi_route:[usize;16],midi_fixed_route:bool,
    midi_connection:Option<midir::MidiInputConnection<()>>, midi_rx:Option<std::sync::mpsc::Receiver<(u64,[u8;3])>>, midi_filter:usize,midi_record:bool,midi_held:std::collections::HashMap<(u8,u8),(usize,usize,f32,u64)>,
    resources:sysinfo::System,resource_at:std::time::Instant,cpu_percent:f32,ram_bytes:u64,
    browser_cache:BrowserCache,
    mixer_docked:bool,piano_docked:bool,workspace_tab:usize,
    rack_docked:bool,rack_compact:bool,
    piano_offset:usize,
    piano_max:bool,rack_pin:bool,mixer_pin:bool,
    saved_snapshot:Option<Vec<u8>>,last_backup:std::time::Instant,drums:[Option<usize>;32],project_path:Option<std::path::PathBuf>,sample_paths:[Option<std::path::PathBuf>;32],
    undo:Vec<(usize,usize,Vec<PianoNote>)>,redo:Vec<(usize,usize,Vec<PianoNote>)>,clipboard:Vec<PianoNote>,
    rack_open:bool,synth_open:bool,low_performance:bool,browser_tab:usize,piano_zoom:f32,piano_tool:usize,
    synths:[Option<Synth>;32],
    effects:[[Fx;10];33],fx_editor:Option<(usize,usize)>,
    mixer_open:bool, mixer:[MixerStrip;33], routing:[usize;32],
    playlist:bool, song:bool, bank:Vec<Pattern>, pattern_names:Vec<String>, pattern_id:usize, clips:Vec<Clip>, timeline_zoom:f32, playlist_snap:usize, clip_drag:Option<(usize,Clip)>,
    group_drag:Option<(usize,Vec<PianoNote>,Vec<usize>)>,multi:Vec<usize>,multi_channel:usize,selection_origin:Option<egui::Pos2>,note_selected:Option<(usize,usize)>, note_drag:Option<(usize,usize,PianoNote,bool)>, piano_open:bool, notes:[Vec<PianoNote>;32], note_length:usize, note_velocity:f32,
    settings: [SamplerSettings;32],
    waves: [Vec<f32>;32],
    info: [(usize,u32);32], pitch: [f32;32], search: String,
    folder: Option<std::path::PathBuf>,
    files: Vec<std::path::PathBuf>,
    selected: usize,
    browser: bool,
    zoom: f32,
    meter: Arc<Meter>,
    tx: Producer<Command>,
    retired: Consumer<Retired>,
    _stream: Option<cpal::Stream>,
    pattern: [[bool;64];32],
    active: [bool;32], muted: [bool;32], solo: [bool;32], steps: usize,
    gain: [f32;32], pan: [f32;32], bpm: f64, looping: bool,
    names: [String;32], status: String,
}
impl Studio {
    fn new(audio_preferences:AudioPreferences) -> Self {
        let meter = Arc::new(Meter::default());
        let (tx,retired,stream,status,audio_preferences)=match open_audio(&audio_preferences,meter.clone()){
            Ok((tx,retired,stream))=>(tx,retired,Some(stream),"Audio ready".into(),audio_preferences),
            Err(error)=>{let fallback=AudioPreferences::default();match open_audio(&fallback,meter.clone()){
                Ok((tx,retired,stream))=>(tx,retired,Some(stream),format!("Audio fallback: {error}"),fallback),
                Err(second)=>{let (tx,_)=RingBuffer::new(256);let (_,retired)=RingBuffer::new(256);(tx,retired,None,format!("Audio unavailable: {second}"),fallback)}
            }}
        };
        let mut pattern = [[false;64];32];
        for i in [0,4,8,12] { pattern[0][i] = true; }
        Self { pre_masks:[0;32],solo_safe:[false;32],bus_groups:[0;32],routing_undo:Vec::new(),routing_redo:Vec::new(),bus_names:std::array::from_fn(|i|format!("Insert {}",i+1)),bus_colors:[[100,145,110];32],sends:[[0.0;32];32],direct:[true;32],shortcuts:default_shortcuts(),audio_preferences,language_chosen:false,reduced_motion:false,russian:false,settings_open:false,settings_tab:2,mixer_selected:32,theme:0,tempo_map:Vec::new(),ghost_notes:false,scale_mode:0,scale_root:0,quant_grid:4,midi_latency_ms:0.0,midi_clock_follow:false,midi_clock_last:None,midi_clock_interval:0.0,midi_clock_count:0,midi_sustain:[false;16],midi_deferred:Vec::new(),midi_route:std::array::from_fn(|i|i),midi_fixed_route:false,midi_connection:None,midi_rx:None,midi_filter:0,midi_record:false,midi_held:std::collections::HashMap::new(),resources:sysinfo::System::new(),resource_at:std::time::Instant::now(),cpu_percent:0.0,ram_bytes:0,browser_cache:BrowserCache::new(),mixer_docked:false,piano_docked:false,workspace_tab:0,rack_docked:false,rack_compact:false,piano_offset:0,piano_max:false,rack_pin:false,mixer_pin:false,saved_snapshot:None,last_backup:std::time::Instant::now(),drums:[None;32],project_path:None,sample_paths:std::array::from_fn(|_|None),undo:Vec::new(),redo:Vec::new(),clipboard:Vec::new(),rack_open:false,synth_open:false,low_performance:false,browser_tab:0,piano_zoom:1.0,piano_tool:0,synths:[None;32],effects:[[Fx::default();10];33],fx_editor:None,mixer_open:false,mixer:[MixerStrip::default();33],routing:std::array::from_fn(|i|i),playlist:true,song:false,bank:vec![Pattern::default()],pattern_names:vec!["Pattern 01".into()],pattern_id:0,clips:Vec::new(),timeline_zoom:12.0,playlist_snap:4,clip_drag:None,group_drag:None,multi:Vec::new(),multi_channel:0,selection_origin:None,note_selected:None,note_drag:None,piano_open:false, notes:std::array::from_fn(|_|Vec::new()), note_length:1, note_velocity:0.8, settings:[SamplerSettings::default();32], info:[(0,0);32], pitch:[0.0;32], search:String::new(), waves: std::array::from_fn(|_| Vec::new()), folder: None, files: Vec::new(), selected: 0, browser: true, zoom: 1.0, meter, tx, retired, _stream: stream, pattern, active: std::array::from_fn(|i| i<4), muted:[false;32], solo:[false;32], steps:16, gain: [0.15;32], pan: [0.0;32],
            bpm:120.0, looping:true, names: std::array::from_fn(|i| format!("Channel {}",i+1)), status }
    }
    fn pick_folder(&mut self) {
        if let Some(path)=rfd::FileDialog::new().pick_folder() {
            match std::fs::read_dir(&path) {
                Ok(entries) => {
                    self.files=entries.filter_map(Result::ok).map(|e|e.path()).filter(|p|p.is_file() && p.extension().is_some_and(|e|["wav","mp3","flac","ogg","aac","m4a","mp4"].iter().any(|ext|e.eq_ignore_ascii_case(ext)))).collect();
                    self.files.sort(); self.folder=Some(path);
                }
                Err(e)=>self.status=e.to_string(),
            }
        }
    }
    fn load_sample(&mut self,ch:usize,path:std::path::PathBuf) {
        match Sample::load(&path) {
            Ok(s)=>{ let wave=waveform(&s); let info=(s.frames.len(),s.rate); if self.send(Command::Load(ch,s)) { self.info[ch]=info; self.waves[ch]=wave; self.drums[ch]=None;self.sample_paths[ch]=Some(path.clone()); self.names[ch]=path.file_name().unwrap_or_default().to_string_lossy().into_owned(); } }
            Err(e)=>self.status=e.to_string(),
        }
    }
    fn project_data(&self)->ProjectFile{
        let patterns=self.bank.iter().enumerate().map(|(i,p)|{let p=if i==self.pattern_id{self.snapshot()}else{*p};ProjectPattern{steps:p.steps,triggers:p.triggers.iter().map(|r|r.to_vec()).collect(),notes:p.notes.iter().map(|r|r.iter().flatten().copied().collect()).collect()}}).collect();
        ProjectFile{pre_masks:self.pre_masks.to_vec(),solo_safe:self.solo_safe.to_vec(),bus_groups:self.bus_groups.to_vec(),bus_names:self.bus_names.to_vec(),bus_colors:self.bus_colors.to_vec(),sends:self.sends.to_vec(),direct:self.direct.to_vec(),tempo_map:self.tempo_map.clone(),drums:self.drums.to_vec(),pitch:self.pitch.to_vec(),muted:self.muted.to_vec(),solo:self.solo.to_vec(),format_version:1,bpm:self.bpm,patterns,pattern_names:self.pattern_names.clone(),clips:self.clips.clone(),names:self.names.to_vec(),active:self.active.to_vec(),gain:self.gain.to_vec(),pan:self.pan.to_vec(),routing:self.routing.to_vec(),mixer:self.mixer.to_vec(),effects:self.effects.iter().map(|r|r.to_vec()).collect(),synths:self.synths.to_vec(),sampler:self.settings.to_vec(),sample_paths:self.sample_paths.to_vec()}
    }
    fn save_project(&mut self,as_new:bool){
        let path=if as_new||self.project_path.is_none(){rfd::FileDialog::new().add_filter("FL Rust project",&["flrust"]).set_file_name("Untitled.flrust").save_file()}else{self.project_path.clone()};
        let Some(mut path)=path else{return;};if path.extension().is_none(){path.set_extension("flrust");}
        let result=(||->Result<(),Box<dyn std::error::Error>>{let bytes=serde_json::to_vec_pretty(&self.project_data())?;let temp=path.with_extension("flrust.tmp");std::fs::write(&temp,bytes)?;if path.exists(){std::fs::copy(&path,path.with_extension("flrust.bak"))?;}std::fs::rename(&temp,&path)?;Ok(())})();
        match result{Ok(())=>{self.status=format!("Saved {}",path.display());self.project_path=Some(path);self.saved_snapshot=serde_json::to_vec(&self.project_data()).ok();},Err(e)=>self.status=format!("Save failed: {e}")}
    }
    fn recover(&mut self,path:&std::path::Path){let result=(||->Result<ProjectFile,Box<dyn std::error::Error>>{if std::fs::metadata(path)?.len()>32*1024*1024{return Err("Recovery file too large".into());}Ok(serde_json::from_slice(&std::fs::read(path)?)?)})();match result{Ok(p)=>match self.restore_project(p,path){Ok(())=>{self.project_path=None;self.saved_snapshot=None;self.status="Recovered project; use Save As".into();},Err(e)=>self.status=e},Err(e)=>self.status=e.to_string()}}
    fn dirty(&self)->bool{serde_json::to_vec(&self.project_data()).ok()!=self.saved_snapshot}
    fn confirm_replace(&self)->bool{!self.dirty()||rfd::MessageDialog::new().set_title("Unsaved project").set_description("Discard unsaved changes? Save your project first if needed.").set_buttons(rfd::MessageButtons::YesNo).show()==rfd::MessageDialogResult::Yes}
    fn new_project(&mut self){
        if !self.confirm_replace(){return;}
        let p=ProjectFile{pre_masks:Vec::new(),solo_safe:Vec::new(),bus_groups:Vec::new(),bus_names:Vec::new(),bus_colors:Vec::new(),sends:Vec::new(),direct:Vec::new(),tempo_map:Vec::new(),format_version:1,drums:vec![None;32],pitch:vec![0.0;32],muted:vec![false;32],solo:vec![false;32],bpm:120.0,patterns:vec![ProjectPattern{steps:16,triggers:vec![vec![false;64];32],notes:vec![Vec::new();32]}],pattern_names:vec!["Pattern 01".into()],clips:Vec::new(),names:(1..=32).map(|i|format!("Channel {i}")).collect(),active:(0..32).map(|i|i<4).collect(),gain:vec![0.15;32],pan:vec![0.0;32],routing:(0..32).collect(),mixer:vec![MixerStrip::default();33],effects:vec![vec![Fx::default();10];33],synths:vec![None;32],sampler:vec![SamplerSettings::default();32],sample_paths:vec![None;32]};
        match self.restore_project(p,std::path::Path::new("Untitled.flrust")){Ok(())=>{self.project_path=None;self.saved_snapshot=serde_json::to_vec(&self.project_data()).ok();self.status="New project".into();},Err(e)=>self.status=e}
    }
    fn open_project(&mut self){
        if !self.confirm_replace(){return;}
        let Some(path)=rfd::FileDialog::new().add_filter("FL Rust project",&["flrust"]).pick_file() else{return;};
        let result=(||->Result<ProjectFile,Box<dyn std::error::Error>>{if std::fs::metadata(&path)?.len()>32*1024*1024{return Err("Project too large".into());}Ok(serde_json::from_slice(&std::fs::read(&path)?)?)})();
        match result{Ok(p)=>match self.restore_project(p,&path){Ok(())=>{self.project_path=Some(path);self.saved_snapshot=serde_json::to_vec(&self.project_data()).ok();},Err(e)=>self.status=format!("Open failed: {e}")},Err(e)=>self.status=format!("Open failed: {e}")}
    }
    fn restore_project(&mut self,mut p:ProjectFile,path:&std::path::Path)->Result<(),String>{
        if [p.drums.len(),p.pitch.len(),p.muted.len(),p.solo.len()].iter().any(|&n|n!=0&&n!=32)||p.drums.iter().flatten().any(|&d|d>=4)||p.pitch.iter().any(|v|!(-24.0..=24.0).contains(v)){return Err("Invalid channel metadata".into());}
        if p.format_version!=1 || !(20.0..=300.0).contains(&p.bpm) || p.patterns.is_empty() || p.patterns.len()>64 || p.pattern_names.len()!=p.patterns.len() || p.clips.len()>128 || [p.names.len(),p.active.len(),p.gain.len(),p.pan.len(),p.routing.len(),p.synths.len(),p.sampler.len(),p.sample_paths.len()].iter().any(|&n|n!=32) || p.mixer.len()!=33 || p.effects.len()!=33 || p.effects.iter().any(|r|r.len()!=8&&r.len()!=10){return Err("Invalid project dimensions or version".into());}
        let mut bank=Vec::new();
        for src in &p.patterns{
            if ![16,32,64].contains(&src.steps)||src.triggers.len()!=32||src.notes.len()!=32||src.triggers.iter().any(|r|r.len()!=64)||src.notes.iter().any(|r|r.len()>128||r.iter().any(|n|n.key>127||n.step>=src.steps||n.length==0||n.length>src.steps||!(0.0..=1.0).contains(&n.velocity))){return Err("Invalid pattern".into());}
            let mut pat=Pattern::default();pat.steps=src.steps;for ch in 0..32{pat.triggers[ch].copy_from_slice(&src.triggers[ch]);for (i,n) in src.notes[ch].iter().enumerate(){pat.notes[ch][i]=Some(*n);}}bank.push(pat);
        }
        if p.clips.iter().any(|c|c.pattern>=bank.len()||c.track>=128||c.start>=4096){return Err("Invalid playlist clip".into());}
        let mut engine=Box::new(Engine::new(self.meter.rate.load(Ordering::Relaxed),p.bpm));
        engine.enable_parameter_smoothing(true);
        if !engine.set_tempo_map(p.tempo_map.iter().map(|t|(t.step,t.bpm)).collect()){return Err("Invalid tempo map".into());}
        let mut waves=std::array::from_fn(|_|Vec::new());let mut info=[(0,0);32];let mut missing=0;
        restore_sends(&mut engine,&p)?;
        for ch in 0..32{engine.set_channel_active(ch,p.active[ch]);if !engine.route(ch,p.routing[ch]){return Err("Invalid routing".into());}if p.active[ch]{if !engine.set_gain(ch,p.gain[ch])||!engine.set_pan(ch,p.pan[ch])||!engine.set_sampler(ch,p.sampler[ch])||!engine.set_synth(ch,p.synths[ch]){return Err("Invalid channel parameters".into());}engine.set_pitch(ch,p.pitch.get(ch).copied().unwrap_or(0.0));engine.set_mute(ch,p.muted.get(ch).copied().unwrap_or(false));engine.set_solo(ch,p.solo.get(ch).copied().unwrap_or(false));if let Some(kind)=p.drums.get(ch).copied().flatten(){let s=drum(kind);waves[ch]=waveform(&s);info[ch]=(s.frames.len(),s.rate);engine.set_sample(ch,s);}else if let Some(file)=&p.sample_paths[ch]{let resolved=if file.is_absolute(){file.clone()}else{path.parent().unwrap_or(std::path::Path::new(".")).join(file)};match Sample::load(&resolved){Ok(s)=>{waves[ch]=waveform(&s);info[ch]=(s.frames.len(),s.rate);engine.set_sample(ch,s);},Err(_)=>missing+=1}}}}
        for row in &mut p.effects{row.resize(10,Fx::default());}
        for bus in 0..33{if !engine.set_mixer(bus,p.mixer[bus]){return Err("Invalid mixer".into());}for slot in 0..10{if !engine.set_fx(bus,slot,p.effects[bus][slot]){return Err("Invalid effect".into());}}}
        for (i,pat) in bank.iter().enumerate(){if !engine.store_pattern(i,*pat){return Err("Invalid pattern bank".into());}}
        let mut clips=[None;128];for (i,c) in p.clips.iter().enumerate(){clips[i]=Some(*c);}if !engine.set_arrangement(clips)||!engine.select_pattern(0){return Err("Invalid arrangement".into());}
        self.disconnect_midi();if !self.send(Command::Restore(engine)){return Err("Audio command queue unavailable".into());}
        self.tempo_map=p.tempo_map;self.bpm=p.bpm;self.bank=bank;self.pattern_names=p.pattern_names;self.pattern_id=0;self.steps=self.bank[0].steps;self.pattern=self.bank[0].triggers;self.notes=std::array::from_fn(|ch|self.bank[0].notes[ch].iter().flatten().copied().collect());self.clips=p.clips;
        self.names=p.names.try_into().unwrap();self.active.copy_from_slice(&p.active);self.gain.copy_from_slice(&p.gain);self.pan.copy_from_slice(&p.pan);self.pre_masks=std::array::from_fn(|i|p.pre_masks.get(i).copied().unwrap_or(0)&!(1u32<<i));self.solo_safe=std::array::from_fn(|i|p.solo_safe.get(i).copied().unwrap_or(false));self.routing_undo.clear();self.routing_redo.clear();self.bus_groups=std::array::from_fn(|i|p.bus_groups.get(i).copied().unwrap_or(0).min(8));self.bus_names=std::array::from_fn(|i|p.bus_names.get(i).cloned().unwrap_or_else(||format!("Insert {}",i+1)));self.bus_colors=std::array::from_fn(|i|p.bus_colors.get(i).copied().unwrap_or([100,145,110]));self.routing.copy_from_slice(&p.routing);self.sends=std::array::from_fn(|i|p.sends.get(i).copied().unwrap_or([0.0;32]));self.direct=std::array::from_fn(|i|p.direct.get(i).copied().unwrap_or(true));self.mixer.copy_from_slice(&p.mixer);for bus in 0..33{self.effects[bus].copy_from_slice(&p.effects[bus]);}self.synths.copy_from_slice(&p.synths);self.settings.copy_from_slice(&p.sampler);self.sample_paths=p.sample_paths.try_into().unwrap();self.waves=waves;self.info=info;self.drums=std::array::from_fn(|i|p.drums.get(i).copied().flatten());self.pitch=std::array::from_fn(|i|p.pitch.get(i).copied().unwrap_or(0.0));self.muted=std::array::from_fn(|i|p.muted.get(i).copied().unwrap_or(false));self.solo=std::array::from_fn(|i|p.solo.get(i).copied().unwrap_or(false));self.song=false;self.looping=true;self.selected=self.active.iter().position(|v|*v).unwrap_or(0);self.undo.clear();self.redo.clear();self.multi.clear();self.note_selected=None;self.note_drag=None;self.clip_drag=None;self.status=format!("Project loaded; missing samples: {missing}");Ok(())
    }
    fn snapshot(&self)->Pattern{
        let mut p=Pattern::default();p.steps=self.steps;p.triggers=self.pattern;
        for ch in 0..32 {for (i,n) in self.notes[ch].iter().take(128).enumerate(){p.notes[ch][i]=Some(*n);}}
        p
    }
    fn save_pattern(&mut self)->bool{
        let p=self.snapshot();
        if self.send(Command::Store(self.pattern_id,Box::new(p))){self.bank[self.pattern_id]=p;true}else{false}
    }
    fn choose_pattern(&mut self,id:usize){
        if id==self.pattern_id || !self.save_pattern(){return;}
        let p=self.bank[id];
        if self.send(Command::SelectPattern(id)){
            self.pattern_id=id;self.steps=p.steps;self.pattern=p.triggers;
            self.notes=std::array::from_fn(|ch|p.notes[ch].iter().flatten().copied().collect());
            self.note_selected=None;self.note_drag=None;
        }
    }
    fn commit_clips(&mut self,clips:Vec<Clip>){
        if clips.len()>128 || clips.iter().any(|c|c.pattern>=self.bank.len()||c.track>=128||c.start>=4096){self.status="Invalid playlist clip".into();return;}
        let mut packed=[None;128];for (i,c) in clips.iter().take(128).enumerate(){packed[i]=Some(*c);}
        if self.send(Command::Arrangement(packed)){self.clips=clips;}
    }
    fn disconnect_midi(&mut self){self.midi_connection=None;self.midi_rx=None;self.midi_clock_last=None;self.midi_clock_count=0;self.midi_clock_interval=0.0;self.midi_sustain=[false;16];for (_,ch,key) in std::mem::take(&mut self.midi_deferred){self.send(Command::LiveOff(ch,key));}let held=std::mem::take(&mut self.midi_held);for ((_,key),(ch,_,_,_)) in held{self.send(Command::LiveOff(ch,key));}}
    fn connect_midi(&mut self,index:usize){
        self.disconnect_midi();
        let result=(||->Result<_,String>{let mut input=midir::MidiInput::new("FL Rust Studio").map_err(|e|e.to_string())?;input.ignore(midir::Ignore::None);let ports=input.ports();let port=ports.get(index).ok_or("MIDI port unavailable")?;let (tx,rx)=std::sync::mpsc::sync_channel(1024);let connection=input.connect(port,"FL Rust Input",move |stamp,msg,_|{if msg.len()==3{let _=tx.try_send((stamp,[msg[0],msg[1],msg[2]]));}else if msg.len()==1{let _=tx.try_send((stamp,[msg[0],0,0]));}},()).map_err(|e|e.to_string())?;Ok((connection,rx))})();
        match result{Ok((connection,rx))=>{self.midi_connection=Some(connection);self.midi_rx=Some(rx);self.status="MIDI connected".into();},Err(e)=>self.status=e}
    }
    fn poll_midi(&mut self){
        for _ in 0..128{let Some((stamp,[status,key,vel]))=self.midi_rx.as_ref().and_then(|r|r.try_recv().ok())else{break;};if status>=248{if self.midi_clock_follow{match status{248=>{if let Some(last)=self.midi_clock_last{let dt=stamp.saturating_sub(last) as f64;if (8000.0..=125000.0).contains(&dt){self.midi_clock_interval=if self.midi_clock_interval==0.0{dt}else{self.midi_clock_interval*0.9+dt*0.1};self.midi_clock_count+=1;if self.midi_clock_count%24==0{let bpm=(60_000_000.0/(24.0*self.midi_clock_interval)).clamp(20.0,300.0);if self.send(Command::Bpm(bpm)){self.bpm=bpm;}}}}self.midi_clock_last=Some(stamp);},250=>{self.send(Command::Stop);if self.save_pattern(){self.send(Command::Play);}},251=>{if self.save_pattern(){self.send(Command::Play);}},252=>{self.send(Command::Stop);},_=>{}}}continue;}let channel=status&15;let kind=status&240;if key>127||vel>127{continue;}
        if kind==176&&key==64{self.midi_sustain[channel as usize]=vel>=64;if vel<64{let pending=std::mem::take(&mut self.midi_deferred);for (source,ch,k) in pending{if source==channel{self.send(Command::LiveOff(ch,k));}else{self.midi_deferred.push((source,ch,k));}}}continue;}
        if kind==144&&vel>0{if self.midi_filter!=0&&self.midi_filter!=channel as usize+1{continue;}let ch=if self.midi_fixed_route{self.midi_route[channel as usize]}else{self.selected};if !self.active[ch]{continue;}if let Some((old,_,_,_))=self.midi_held.remove(&(channel,key)){self.send(Command::LiveOff(old,key));}self.midi_deferred.retain(|&(source,target,k)|!(source==channel&&target==ch&&k==key));let step=(self.meter.step.load(Ordering::Relaxed).saturating_sub(1) as usize)%self.steps;let velocity=vel as f32/127.0;if self.send(Command::LiveOn(ch,key,velocity)){self.midi_held.insert((channel,key),(ch,step,velocity,stamp));}}
        else if kind==128||kind==144{if let Some((ch,start,velocity,started))=self.midi_held.remove(&(channel,key)){if self.midi_sustain[channel as usize]{if !self.midi_deferred.contains(&(channel,ch,key)){self.midi_deferred.push((channel,ch,key));}}else{self.send(Command::LiveOff(ch,key));}if self.midi_record&&self.active[ch]&&(21..=108).contains(&key)&&self.notes[ch].len()<128{let (start,length)=midi_record_grid(start,stamp.saturating_sub(started),self.bpm,self.midi_latency_ms,self.steps);let mut notes=self.notes[ch].clone();notes.push(PianoNote{key,step:start,length,velocity});self.commit_notes(ch,notes);}}}
        }
    }
    fn import_composition(&mut self){
        let Some(path)=rfd::FileDialog::new().add_filter("MIDI",&["mid","midi"]).pick_file()else{return;};
        let result=(||->Result<(),String>{
            if std::fs::metadata(&path).map_err(|e|e.to_string())?.len()>8*1024*1024{return Err("MIDI file too large".into());}
            let bytes=std::fs::read(&path).map_err(|e|e.to_string())?;
            let (names,bank)=midi::split_composition(&bytes)?;
            let tempo=tempo_map::from_midi(&bytes)?;
            if !self.confirm_replace(){return Ok(());}
            let mut p=self.project_data();
            p.tempo_map=tempo;p.bpm=tempo_map::bpm_at(&p.tempo_map,0,120.0);
            p.patterns=bank.iter().map(|pat|ProjectPattern{steps:pat.steps,triggers:pat.triggers.iter().map(|r|r.to_vec()).collect(),notes:pat.notes.iter().map(|r|r.iter().flatten().copied().collect()).collect()}).collect();
            p.pattern_names=(0..bank.len()).map(|i|format!("MIDI {:02}",i+1)).collect();
            p.clips=(0..bank.len()).map(|i|Clip{pattern:i,start:i*64,track:0}).collect();
            p.names=(0..32).map(|i|names.get(i).cloned().unwrap_or_else(||format!("Channel {}",i+1))).collect();
            p.active=(0..32).map(|i|i<names.len()).collect();p.drums=vec![None;32];p.sample_paths=vec![None;32];p.synths=vec![None;32];p.pitch=vec![0.0;32];p.muted=vec![false;32];p.solo=vec![false;32];p.gain=vec![0.15;32];p.pan=vec![0.0;32];p.sampler=vec![SamplerSettings::default();32];
            self.restore_project(p,&path)?;self.project_path=None;self.saved_snapshot=None;self.status="MIDI composition imported; save as a new project".into();Ok(())
        })();if let Err(e)=result{self.status=e;}
    }
    fn import_midi_tracks(&mut self){
        let Some(path)=rfd::FileDialog::new().add_filter("MIDI",&["mid","midi"]).pick_file()else{return;};
        let result=(||->Result<_,String>{if std::fs::metadata(&path).map_err(|e|e.to_string())?.len()>8*1024*1024{return Err("MIDI file too large".into());}midi::import_tracks(&std::fs::read(path).map_err(|e|e.to_string())?,self.steps)})();
        let tracks=match result{Ok(t)=>t,Err(e)=>{self.status=e;return;}};
        let slots:Vec<_>=(0..32).filter(|&ch|!self.active[ch]).collect();
        if tracks.len()>slots.len(){self.status="Not enough free Channel Rack slots".into();return;}
        let total=tracks.len();let mut imported=0;
        for ((name,notes),ch) in tracks.into_iter().zip(slots){
            if !self.send(Command::Active(ch,true)){break;}
            self.active[ch]=true;self.names[ch]=name;self.pattern[ch]=[false;64];self.notes[ch].clear();self.sample_paths[ch]=None;self.drums[ch]=None;self.synths[ch]=None;self.waves[ch].clear();self.info[ch]=(0,0);
            self.commit_notes(ch,notes.clone());if self.notes[ch]!=notes{break;}imported+=1;self.selected=ch;
        }
        self.rack_open=true;self.piano_open=true;self.status=format!("Imported {imported}/{total} MIDI groups");
    }
    fn import_midi(&mut self){
        if let Some(path)=rfd::FileDialog::new().add_filter("MIDI",&["mid","midi"]).pick_file(){
            let result=(||->Result<Vec<PianoNote>,String>{if std::fs::metadata(&path).map_err(|e|e.to_string())?.len()>8*1024*1024{return Err("MIDI file too large".into());}midi::import(&std::fs::read(&path).map_err(|e|e.to_string())?,self.steps)})();
            match result{Ok(notes)=>{let ch=self.selected;if !self.notes[ch].is_empty()&&rfd::MessageDialog::new().set_title("Import MIDI").set_description("Replace notes in selected channel?").set_buttons(rfd::MessageButtons::YesNo).show()!=rfd::MessageDialogResult::Yes{return;}let count=notes.len();self.commit_notes(ch,notes.clone());if self.notes[ch]==notes{self.multi.clear();self.note_selected=None;self.piano_open=true;self.status=format!("Imported {count} MIDI notes");}},Err(e)=>self.status=e}
        }
    }
    fn export_midi(&mut self){if let Some(path)=rfd::FileDialog::new().add_filter("MIDI",&["mid"]).set_file_name("pattern.mid").save_file(){match midi::export(&self.notes[self.selected],self.bpm).and_then(|bytes|std::fs::write(path,bytes).map_err(|e|e.to_string())){Ok(())=>self.status="MIDI exported".into(),Err(e)=>self.status=e}}}
    fn commit_notes(&mut self,ch:usize,notes:Vec<PianoNote>){
        let mut packed=[None;128];
        for (i,n) in notes.iter().take(128).enumerate(){packed[i]=Some(*n);}
        if notes!=self.notes[ch] && self.send(Command::Notes(ch,packed)){let old=std::mem::replace(&mut self.notes[ch],notes);if self.group_drag.as_ref().is_none_or(|(_,original,_)|*original==old){self.record_routing(RoutingEdit::Notes(self.pattern_id,ch,old,self.notes[ch].clone()));}self.routing_redo.clear();}
    }
    fn history(&mut self,redo:bool){self.routing_history(redo);}
    fn apply_audio_preferences(&mut self)->Result<(),String>{
        let mut p=self.project_data();
        let path=self.project_path.clone().unwrap_or_else(||std::path::PathBuf::from("Untitled.flrust"));
        let meter=Arc::new(Meter::default());
        let (mut tx,retired,stream)=open_audio(&self.audio_preferences,meter.clone()).map_err(|e|e.to_string())?;
        let mut engine=Box::new(Engine::new(meter.rate.load(Ordering::Relaxed),p.bpm));
        engine.enable_parameter_smoothing(true);
        if !engine.set_tempo_map(p.tempo_map.iter().map(|t|(t.step,t.bpm)).collect()){return Err("Invalid tempo map".into());}
        
        restore_sends(&mut engine,&p)?;
        for ch in 0..32{engine.set_channel_active(ch,p.active[ch]);if !engine.route(ch,p.routing[ch]){return Err("Invalid routing".into());}if p.active[ch]{if !engine.set_gain(ch,p.gain[ch])||!engine.set_pan(ch,p.pan[ch])||!engine.set_sampler(ch,p.sampler[ch])||!engine.set_synth(ch,p.synths[ch]){return Err("Invalid channel parameters".into());}engine.set_pitch(ch,p.pitch.get(ch).copied().unwrap_or(0.0));engine.set_mute(ch,p.muted.get(ch).copied().unwrap_or(false));engine.set_solo(ch,p.solo.get(ch).copied().unwrap_or(false));if let Some(kind)=p.drums.get(ch).copied().flatten(){let s=drum(kind);engine.set_sample(ch,s);}else if let Some(file)=&p.sample_paths[ch]{let resolved=if file.is_absolute(){file.clone()}else{path.parent().unwrap_or(std::path::Path::new(".")).join(file)};match Sample::load(&resolved){Ok(s)=>{engine.set_sample(ch,s);},Err(e)=>return Err(format!("Sample reload failed: {e}"))}}}}
        for row in &mut p.effects{row.resize(10,Fx::default());}
        for bus in 0..33{if !engine.set_mixer(bus,p.mixer[bus]){return Err("Invalid mixer".into());}for slot in 0..10{if !engine.set_fx(bus,slot,p.effects[bus][slot]){return Err("Invalid effect".into());}}}
        for (i,pat) in self.bank.iter().enumerate(){if !engine.store_pattern(i,if i==self.pattern_id{self.snapshot()}else{*pat}){return Err("Invalid pattern bank".into());}}
        let mut clips=[None;128];for (i,c) in p.clips.iter().enumerate(){clips[i]=Some(*c);}if !engine.set_arrangement(clips)||!engine.select_pattern(self.pattern_id){return Err("Invalid arrangement".into());}

        engine.set_song(self.song);engine.set_loop(self.looping);engine.stop();
        tx.push(Command::Restore(engine)).map_err(|_|"Audio command queue unavailable".to_owned())?;
        let old=self._stream.take();drop(old);
        self.tx=tx;self.retired=retired;self.meter=meter;self._stream=Some(stream);
        self.midi_held.clear();self.midi_deferred.clear();
        Ok(())
    }
    fn settings_window(&mut self,ctx:&egui::Context){
        let mut open=self.settings_open;if !open{return;}let ru=self.russian;
        egui::Window::new(tr(ru,"Settings","Настройки")).id(egui::Id::new("studio_settings")).open(&mut open).default_size([580.0,520.0]).show(ctx,|ui|{
            ui.horizontal_wrapped(|ui|{for (i,(en,rs)) in [("MIDI","MIDI"),("Audio","Аудио"),("General","Общие"),("File","Файлы"),("Theme","Тема"),("Shortcuts","Горячие клавиши"),("About","О программе")].into_iter().enumerate(){ui.selectable_value(&mut self.settings_tab,i,tr(ru,en,rs));}});ui.separator();
            egui::ScrollArea::vertical().show(ui,|ui|{match self.settings_tab{
            0=>{ui.menu_button(tr(self.russian,"MIDI input","Вход MIDI"),|ui|{if let Ok(input)=midir::MidiInput::new("FL Rust Ports"){for (i,port) in input.ports().iter().enumerate(){if ui.button(input.port_name(port).unwrap_or_else(|_|format!("MIDI {}",i+1))).clicked(){self.connect_midi(i);}}}if ui.button(tr(self.russian,"Disconnect","Отключить")).clicked(){self.disconnect_midi();}ui.add(egui::Slider::new(&mut self.midi_filter,0..=16).text(tr(self.russian,"Channel (0 = all)","Канал (0 = все)")));ui.checkbox(&mut self.midi_record,tr(self.russian,"Record notes","Запись нот"));ui.checkbox(&mut self.midi_clock_follow,tr(self.russian,"Follow external MIDI clock","Внешняя синхронизация MIDI"));ui.add(egui::Slider::new(&mut self.midi_latency_ms,0.0..=200.0).text(tr(self.russian,"Recording offset (ms)","Смещение записи (мс)")));ui.checkbox(&mut self.midi_fixed_route,tr(self.russian,"Route MIDI channels independently","Раздельная маршрутизация MIDI"));if self.midi_fixed_route{for i in 0..16{ui.add(egui::Slider::new(&mut self.midi_route[i],0..=31).text(format!("MIDI {} → Rack (zero-based)",i+1)));}}if ui.button(tr(self.russian,"Panic / disconnect","Сброс MIDI")).clicked(){self.disconnect_midi();}});
},
            1=>{ui.label(tr(ru,"Audio configuration","Настройки аудио"));egui::ComboBox::from_id_salt("audio_device").selected_text(if self.audio_preferences.device.is_empty(){tr(ru,"System default","Системное устройство")}else{&self.audio_preferences.device}).show_ui(ui,|ui|{ui.selectable_value(&mut self.audio_preferences.device,String::new(),tr(ru,"System default","Системное устройство"));if let Ok(devices)=cpal::default_host().output_devices(){for device in devices{if let Ok(name)=device.name(){ui.selectable_value(&mut self.audio_preferences.device,name.clone(),name);}}}});egui::ComboBox::from_id_salt("audio_rate").selected_text(format!("{} Hz",self.audio_preferences.rate)).show_ui(ui,|ui|{for rate in [0,44100,48000,88200,96000,192000]{ui.selectable_value(&mut self.audio_preferences.rate,rate,if rate==0{tr(ru,"Default","По умолчанию").to_owned()}else{format!("{rate} Hz")});}});egui::ComboBox::from_id_salt("audio_buffer").selected_text(format!("{}",self.audio_preferences.buffer)).show_ui(ui,|ui|{for frames in [0,64,128,256,512,1024,2048]{ui.selectable_value(&mut self.audio_preferences.buffer,frames,if frames==0{tr(ru,"Default","По умолчанию").to_owned()}else{format!("{frames}")});}});if ui.button(tr(ru,"Reset audio preferences","Сбросить аудионастройки")).clicked(){self.audio_preferences=AudioPreferences::default();}if ui.button(tr(ru,"Apply audio settings","Применить аудионастройки")).clicked(){self.status=match self.apply_audio_preferences(){Ok(())=>"Audio ready".into(),Err(e)=>format!("Audio switch failed: {e}")};}ui.label(format!("{}: {} Hz",tr(ru,"Active sample rate","Текущая частота"),self.meter.rate.load(Ordering::Relaxed)));ui.label(format!("{}: {:.1}%",tr(ru,"Peak DSP load","Пиковая нагрузка DSP"),f32::from_bits(self.meter.peak_load.load(Ordering::Relaxed))));ui.label(format!("{}: {}",tr(ru,"Callback deadline overruns","Превышения срока обработки"),self.meter.deadline_overruns.load(Ordering::Relaxed)));ui.label(format!("{}: {}",tr(ru,"Driver errors","Ошибки драйвера"),self.meter.driver_errors.load(Ordering::Relaxed)));if ui.button(tr(ru,"Reset diagnostics","Сбросить диагностику")).clicked(){self.meter.peak_load.store(0,Ordering::Relaxed);self.meter.deadline_overruns.store(0,Ordering::Relaxed);self.meter.driver_errors.store(0,Ordering::Relaxed);}let frames=self.meter.callback_frames.load(Ordering::Relaxed);let rate=self.meter.rate.load(Ordering::Relaxed).max(1);ui.label(format!("{}: {} / {:.2} ms",tr(ru,"Callback frames / duration","Кадры / длительность блока"),frames,1000.0*frames as f64/rate as f64));if let Some(device)=cpal::default_host().default_output_device(){ui.label(device.name().unwrap_or_default());if let Ok(cfg)=device.default_output_config(){ui.label(format!("{}: {}",tr(ru,"Channels","Каналы"),cfg.channels()));ui.label(format!("{}: {:?}",tr(ru,"Supported buffer","Поддерживаемый буфер"),cfg.buffer_size()));}}},
            2=>{ui.heading(tr(ru,"Display","Экран"));if ui.add(egui::Slider::new(&mut self.zoom,0.8..=1.6).text(tr(ru,"UI scale","Масштаб интерфейса"))).changed(){ctx.set_zoom_factor(self.zoom);}ui.checkbox(&mut self.low_performance,tr(ru,"Low performance mode","Режим слабого ПК"));ui.checkbox(&mut self.reduced_motion,tr(ru,"Reduced animation refresh","Сниженная частота анимаций"));ui.separator();ui.heading(tr(ru,"Language","Язык"));ui.radio_value(&mut self.russian,false,"English");ui.radio_value(&mut self.russian,true,"Русский");},
            3=>{if ui.button(tr(ru,"Choose sample folder","Выбрать папку сэмплов")).clicked(){self.pick_folder();self.browser_cache.clear();}},
            4=>{let old=self.theme;for (i,name) in ["Graphite","Midnight","Slate"].iter().enumerate(){ui.radio_value(&mut self.theme,i,*name);}if old!=self.theme{apply_workspace_theme(ctx,self.theme);}},
            5=>{for (i,(en,rs)) in [("Playlist","Плейлист"),("Channel Rack","Стойка каналов"),("Piano Roll","Редактор нот"),("Mixer","Микшер")].into_iter().enumerate(){ui.horizontal(|ui|{ui.label(tr(ru,en,rs));let mut key=self.shortcuts[i];egui::ComboBox::from_id_salt(("shortcut",i)).selected_text(format!("F{}",key+1)).show_ui(ui,|ui|{for k in 0..12{ui.selectable_value(&mut key,k,format!("F{}",k+1));}});if key!=self.shortcuts[i]{if let Some(other)=self.shortcuts.iter().position(|&k|k==key){self.shortcuts.swap(i,other);}else{self.shortcuts[i]=key;}}});}if ui.button(tr(ru,"Reset shortcuts","Сбросить клавиши")).clicked(){self.shortcuts=default_shortcuts();}},
            _=>{ui.heading("FL Rust Studio 0.5.0");ui.label(tr(ru,"Development preview","Версия в разработке"));}
            }});
        });self.settings_open=open;
    }
    fn mixer_ui(&mut self,ui:&mut egui::Ui){
        self.send_controls(ui);
        let ru=self.russian;
        ui.horizontal(|ui|{ui.label(tr(ru,"Mixer","Микшер"));ui.checkbox(&mut self.mixer_docked,tr(ru,"Dock","Закрепить"));ui.checkbox(&mut self.mixer_pin,tr(ru,"Lock","Фиксация"));});
        ui.separator();
        ui.horizontal(|ui|{ui.label(&self.names[self.selected]);routing_cable(ui);let mut bus=self.routing[self.selected];egui::ComboBox::from_id_salt("routing_destination").selected_text(format!("{} {}",tr(ru,"Insert","Канал"),bus+1)).show_ui(ui,|ui|{for i in 0..32{ui.selectable_value(&mut bus,i,format!("{} {}",tr(ru,"Insert","Канал"),i+1));}});if bus!=self.routing[self.selected]&&self.send(Command::Route(self.selected,bus)){self.routing[self.selected]=bus;}routing_cable(ui);ui.label(egui::RichText::new(tr(ru,"Master","Мастер")).color(egui::Color32::LIGHT_GREEN));});
        let height=ui.available_height().max(260.0);
        ui.horizontal_top(|ui|{
            let width=(ui.available_width()-190.0).max(100.0);
            ui.allocate_ui_with_layout(egui::vec2(width,height),egui::Layout::left_to_right(egui::Align::Min),|ui|{
                self.mixer_strip_ui(ui,32,height);
                egui::ScrollArea::horizontal().id_salt("mixer_inserts").max_width((width-60.0).max(40.0)).show(ui,|ui|{ui.horizontal_top(|ui|{for bus in 0..32{self.mixer_strip_ui(ui,bus,height);}});});
            });
            ui.separator();
            let bus=self.mixer_selected.min(32);let mut strip=self.mixer[bus];let mut changed=false;
            ui.vertical(|ui|{ui.set_width(170.0);ui.heading(if bus==32{tr(ru,"Master","Мастер").to_owned()}else{format!("{} {}",tr(ru,"Insert","Канал"),bus+1)});
            ui.separator();ui.label(egui::RichText::new("EFFECT CHAIN").strong());ui.small(tr(self.russian,"Equalizer","Эквалайзер"));
                                changed|=ui.checkbox(&mut strip.eq_enabled,tr(self.russian,"Enabled","Включено")).changed();
                                for (i,name) in ["Low","Mid","High"].into_iter().enumerate(){changed|=ui.add(egui::DragValue::new(&mut strip.eq[i]).range(-12.0..=12.0).prefix(name).suffix(" dB").speed(0.1)).changed();}
                                for slot in 0..10 {
                                    if ui.add(egui::Button::new(format!("{:02}  {:?}{}",slot+1,self.effects[bus][slot].kind,if self.effects[bus][slot].enabled{" •"}else{""})).fill(if self.effects[bus][slot].kind!=Kind::Empty && self.effects[bus][slot].enabled{egui::Color32::from_rgb(55,90,75)}else{egui::Color32::from_gray(40)})).clicked(){self.fx_editor=Some((bus,slot));}
                                }
            });
            if changed{let old=self.mixer[bus].gain;let mut batch=[None;33];batch[bus]=Some(strip);if bus<32&&self.bus_groups[bus]!=0&&old!=strip.gain{let group=self.bus_groups[bus];for i in 0..32{if i!=bus&&self.bus_groups[i]==group{let mut other=self.mixer[i];other.gain=if old>0.0001{(other.gain*strip.gain/old).clamp(0.0,2.0)}else{strip.gain};batch[i]=Some(other);}}}if self.send(Command::MixerBatch(batch)){for (i,v) in batch.into_iter().enumerate(){if let Some(v)=v{self.mixer[i]=v;}}}}
        });
    }
    fn mixer_strip_ui(&mut self,ui:&mut egui::Ui,bus:usize,height:f32){
        let mut strip=self.mixer[bus];let mut changed=false;let mut merge=false;let ru=self.russian;
        ui.push_id(bus,|ui|{ui.vertical(|ui|{
            ui.set_width(46.0);
            let name=if bus==32{tr(ru,"Master","Мастер").to_owned()}else{self.bus_names[bus].clone()};let color=if bus==32{ui.visuals().text_color()}else{let [r,g,b]=self.bus_colors[bus];egui::Color32::from_rgb(r,g,b)};if ui.selectable_label(self.mixer_selected==bus,egui::RichText::new(if bus==32{"M".to_owned()}else{format!("{}",bus+1)}).color(color)).on_hover_text(&name).clicked(){self.mixer_selected=bus;}ui.label(egui::RichText::new(name.chars().take(7).collect::<String>()).size(10.0).color(color));
            ui.horizontal(|ui|{for k in 0..2{let peak=f32::from_bits(self.meter.buses[bus][k].load(Ordering::Relaxed));let (r,_)=ui.allocate_exact_size(egui::vec2(12.0,(height*0.34).clamp(70.0,300.0)),egui::Sense::hover());let p=ui.painter();p.rect_filled(r,2.0,egui::Color32::from_gray(20));let h=((20.0*peak.max(0.001).log10()+60.0)/60.0).clamp(0.0,1.0)*r.height();p.rect_filled(egui::Rect::from_min_max(egui::pos2(r.left(),r.bottom()-h),r.right_bottom()),1.0,if peak>=1.0{egui::Color32::RED}else{egui::Color32::from_rgb(125,190,65)});}});
            if ui.selectable_label(!strip.mute,"●").on_hover_text(tr(ru,"Mute","Отключить звук")).clicked(){strip.mute=!strip.mute;changed=true;}
            changed|=knob(ui,&mut strip.pan,-1.0,1.0,tr(ru,"Pan","Пан"));
            let mut db=20.0*strip.gain.max(0.001).log10();let (fader_changed,continuing)=mixer_fader(ui,&mut db,(height*0.40).clamp(90.0,340.0));merge=continuing;if fader_changed{strip.gain=if db<=-60.0{0.0}else{10.0_f32.powf(db/20.0)};changed=true;}
            if bus!=32{changed|=ui.checkbox(&mut strip.solo,"S").changed();if ui.button("↗").on_hover_text(tr(ru,"Route selected instrument here","Направить выбранный инструмент сюда")).clicked()&&self.send(Command::Route(self.selected,bus)){self.routing[self.selected]=bus;}}
        });});
        if changed{let batch=group_batch(&self.mixer,&self.bus_groups,bus,strip);let before=std::array::from_fn(|i|batch[i].map(|_|self.mixer[i]));if self.send(Command::MixerBatch(batch)){for (i,v) in batch.into_iter().enumerate(){if let Some(v)=v{self.mixer[i]=v;}}if merge{if let Some(RoutingEdit::Batch(b,_,after))=self.routing_undo.last_mut(){if *b==bus{*after=batch;self.routing_redo.clear();return;}}}self.record_routing(RoutingEdit::Batch(bus,before,batch));}}
    }
    
    fn piano_ui(&mut self,ui:&mut egui::Ui){

                ui.horizontal(|ui|{ui.checkbox(&mut self.piano_docked,tr(self.russian,"Dock","Закрепить"));if ui.button(if self.piano_max{"Restore window"}else{"Maximize"}).clicked(){self.piano_max=!self.piano_max;}if ui.button(tr(self.russian,"Reset zoom","Сбросить масштаб")).clicked(){self.piano_zoom=1.0;}});
                let ch=self.selected;
                if self.multi_channel!=ch{self.multi.clear();self.multi_channel=ch;}
                self.multi.retain(|&i|i<self.notes[ch].len());
                ui.horizontal(|ui|{if ui.button(tr(self.russian,"Select all","Выделить всё")).clicked(){self.multi=(0..self.notes[ch].len()).collect();}if ui.button(tr(self.russian,"Delete selected","Удалить выделенное")).clicked(){let notes=self.notes[ch].iter().enumerate().filter(|(i,_)|!self.multi.contains(i)).map(|(_,n)|*n).collect();self.commit_notes(ch,notes);self.multi.clear();}for (label,delta) in [("Transpose +1",1),("Transpose -1",-1)]{if ui.button(label).clicked(){let mut notes=self.notes[ch].clone();for &i in &self.multi{notes[i].key=(notes[i].key as i32+delta).clamp(21,108) as u8;}self.commit_notes(ch,notes);}}if ui.button("Quantize 1/4").clicked(){let mut notes=self.notes[ch].clone();for &i in &self.multi{let n=&mut notes[i];n.step=((n.step+2)/4*4).min(self.steps.saturating_sub(n.length));}self.commit_notes(ch,notes);}});
                ui.horizontal_wrapped(|ui|{
                    ui.checkbox(&mut self.ghost_notes,tr(self.russian,"Ghost notes","Призрачные ноты"));
                    egui::ComboBox::from_id_salt("scale_mode").selected_text(["Chromatic","Major","Minor"][self.scale_mode]).show_ui(ui,|ui|{for (i,name) in ["Chromatic","Major","Minor"].iter().enumerate(){ui.selectable_value(&mut self.scale_mode,i,*name);}});
                    ui.add(egui::Slider::new(&mut self.scale_root,0..=11).text("Root"));
                    ui.add(egui::Slider::new(&mut self.quant_grid,1..=16).text("Quantize steps"));
                    if ui.button("Quantize").clicked(){let mut notes=self.notes[ch].clone();for &i in &self.multi{let n=&mut notes[i];n.step=quantize_step(n.step,n.length,self.steps,self.quant_grid);}self.commit_notes(ch,notes);}
                    for (label,intervals) in [("Major chord",&[4u8,7][..]),("Minor chord",&[3u8,7][..]),("Major 7",&[4u8,7,11][..]),("Minor 7",&[3u8,7,10][..]),("Dominant 7",&[4u8,7,10][..]),("Sus4",&[5u8,7][..])]{if ui.button(label).clicked(){let mut notes=self.notes[ch].clone();for &i in &self.multi{let n=self.notes[ch][i];for &interval in intervals{if n.key+interval<=108&&notes.len()<128{let mut added=n;added.key+=interval;if !notes.iter().any(|x|x.key==added.key&&x.step==added.step){notes.push(added);}}}}self.commit_notes(ch,notes);}}
                    if ui.button("Arpeggiate").clicked(){let mut notes=self.notes[ch].clone();let mut indices=self.multi.clone();indices.sort_by_key(|&i|(notes[i].step,notes[i].key));let mut previous=None;let mut rank=0;for i in indices{let n=&mut notes[i];if previous!=Some(n.step){previous=Some(n.step);rank=0;}n.step=(n.step+rank).min(self.steps-1);n.length=1;rank+=1;}self.commit_notes(ch,notes);}
                    if ui.button("Humanize timing").clicked(){let mut notes=self.notes[ch].clone();for &i in &self.multi{let n=&mut notes[i];let delta=((i.wrapping_mul(37)+n.key as usize)%3) as isize-1;n.step=n.step.saturating_add_signed(delta).min(self.steps.saturating_sub(n.length));}self.commit_notes(ch,notes);}
                    if ui.button("Humanize velocity").clicked(){let mut notes=self.notes[ch].clone();for &i in &self.multi{let n=&mut notes[i];let delta=((i.wrapping_mul(37).wrapping_add(n.step*17+n.key as usize)%21) as f32-10.0)/100.0;n.velocity=(n.velocity+delta).clamp(0.01,1.0);}self.commit_notes(ch,notes);}
                });
                ui.horizontal(|ui|{ui.label(egui::RichText::new(format!("Piano roll — {}",self.names[ch])).strong().color(egui::Color32::LIGHT_GREEN));ui.label(format!("{} notes · {} selected",self.notes[ch].len(),self.multi.len()));});
                if let Some((c,i))=self.note_selected {
                    if c==ch && i<self.notes[ch].len(){
                        let mut notes=self.notes[ch].clone();
                        if ui.add(egui::Slider::new(&mut notes[i].velocity,0.0..=1.0).text("Selected velocity")).changed(){self.commit_notes(ch,notes);}
                    }
                }
                ui.horizontal(|ui|{for (i,name) in ["Draw","Paint","Select","Delete"].into_iter().enumerate(){ui.selectable_value(&mut self.piano_tool,i,name);}ui.add(egui::Slider::new(&mut self.piano_zoom,0.5..=2.0).text("Zoom"));});
                ui.horizontal(|ui|{
                    ui.add(egui::Slider::new(&mut self.note_length,1..=16).text("Length (steps)"));
                    ui.add(egui::Slider::new(&mut self.note_velocity,0.0..=1.0).text("Velocity"));
                });
                let cell=egui::vec2(24.0*self.piano_zoom,20.0);
                let visible_steps=((ui.available_width()-64.0)/cell.x).floor().max(1.0) as usize;
                let max_offset=self.steps.saturating_sub(visible_steps);
                self.piano_offset=self.piano_offset.min(max_offset);
                ui.add(egui::Slider::new(&mut self.piano_offset,0..=max_offset).text("Horizontal scroll"));
                let offset=self.piano_offset as f32*cell.x;
                let grid_height=(ui.available_height()-132.0).max(100.0);
                egui::ScrollArea::vertical().id_salt("piano_vertical").max_height(grid_height).show(ui,|ui|{
                    let (r,response)=ui.allocate_exact_size(egui::vec2(ui.available_width().max(65.0),88.0*cell.y),egui::Sense::click_and_drag());
                    let grid_clip=egui::Rect::from_min_max(egui::pos2(r.left()+64.0,r.top()),r.max).intersect(ui.clip_rect());
                    let grid_p=ui.painter().with_clip_rect(grid_clip);
                    let p=ui.painter();
                    let first=((ui.clip_rect().top()-r.top())/cell.y).floor().clamp(0.0,87.0) as usize;let last=((ui.clip_rect().bottom()-r.top())/cell.y).ceil().clamp(0.0,87.0) as usize;
                    for row in first..=last {
                        let key=108-row as u8;
                        let y=r.top()+row as f32*cell.y;
                        if y+cell.y<ui.clip_rect().top()||y>ui.clip_rect().bottom(){continue;}
                        let black=[1,3,6,8,10].contains(&(key%12));
                        let color=if black {egui::Color32::from_gray(45)} else {egui::Color32::from_gray(205)};
                        p.rect_filled(egui::Rect::from_min_size(egui::pos2(r.left(),y),egui::vec2(if black{44.0}else{62.0},cell.y-1.0)),1.0,color);
                        p.text(egui::pos2(r.left()+4.0,y+10.0),egui::Align2::LEFT_CENTER,format!("{}{}",["C","C#","D","D#","E","F","F#","G","G#","A","A#","B"][(key%12) as usize],key/12-1),egui::FontId::proportional(11.0),if black{egui::Color32::WHITE}else{egui::Color32::BLACK});
                        for step in self.piano_offset..self.steps.min(self.piano_offset+visible_steps+2) {
                            let x=r.left()+64.0-offset+step as f32*cell.x;
                            if x+cell.x<ui.clip_rect().left()||x>ui.clip_rect().right(){continue;}
                            grid_p.rect_filled(egui::Rect::from_min_size(egui::pos2(x,y),cell-egui::vec2(1.0,1.0)),0.0,egui::Color32::from_gray(if !in_scale(key,self.scale_root,self.scale_mode){35}else if step/4%2==0 {49} else {57}));
                        }
                    }
                    if self.ghost_notes{for other in 0..32{if other==ch||!self.active[other]{continue;}for n in &self.notes[other]{if !(21..=108).contains(&n.key)||n.step>=self.steps{continue;}let pos=egui::pos2(r.left()+64.0-offset+n.step as f32*cell.x,r.top()+(108-n.key) as f32*cell.y);grid_p.rect_filled(egui::Rect::from_min_size(pos,egui::vec2(n.length.min(self.steps-n.step) as f32*cell.x-1.0,cell.y-2.0)),2.0,egui::Color32::from_gray(85));}}}
                    for (index,n) in self.notes[ch].iter().enumerate() {
                        if !(21..=108).contains(&n.key) || n.step>=self.steps {continue;}
                        let pos=egui::pos2(r.left()+64.0-offset+n.step as f32*cell.x,r.top()+(108-n.key) as f32*cell.y);
                        grid_p.rect_filled(egui::Rect::from_min_size(pos,egui::vec2(n.length.min(self.steps-n.step) as f32*cell.x-1.0,cell.y-2.0)),2.0,if self.multi.contains(&index){egui::Color32::GOLD}else{egui::Color32::from_rgb(50,(90.0+130.0*n.velocity) as u8,130)});
                    }
                    let current=self.meter.step.load(Ordering::Relaxed);
                    if current>0 && current as usize<=self.steps {
                        let x=r.left()+64.0-offset+(current-1) as f32*cell.x;
                        grid_p.line_segment([egui::pos2(x,r.top()),egui::pos2(x,r.bottom())],egui::Stroke::new(1.5,egui::Color32::GOLD));
                    }
                    if let Some(pos)=response.interact_pointer_pos() {
                        if pos.x<r.left()+64.0 && r.contains(pos) && response.clicked(){
                            let key=108-((pos.y-r.top())/cell.y).floor().clamp(0.0,87.0) as u8;
                            self.send(Command::Audition(ch,key,self.note_velocity));
                        }
                        if pos.x>=r.left()+64.0 && r.contains(pos) {
                            let step=((pos.x-r.left()-64.0+offset)/cell.x) as usize;
                            let key=108-((pos.y-r.top())/cell.y).floor().clamp(0.0,87.0) as u8;
                            let hit=self.notes[ch].iter().rposition(|n|n.key==key && step>=n.step && step<n.step+n.length);
                            if response.secondary_clicked() || (self.piano_tool==3 && (response.clicked()||response.dragged())) {
                                let mut notes=self.notes[ch].clone(); if let Some(i)=hit{notes.remove(i);self.commit_notes(ch,notes);} self.note_selected=None;
                            } else if (response.clicked() || (self.piano_tool==1 && response.dragged())) && step<self.steps {
                                if let Some(i)=hit{self.note_selected=Some((ch,i));if ui.input(|v|v.modifiers.shift){if self.multi.contains(&i){self.multi.retain(|&j|j!=i);}else{self.multi.push(i);}}else{self.multi=vec![i];}}
                                else if self.piano_tool<2 && self.notes[ch].len()<128 {
                                    let mut notes=self.notes[ch].clone();notes.push(PianoNote{key,step,length:self.note_length.min(self.steps-step),velocity:self.note_velocity});self.commit_notes(ch,notes);
                                }
                            }
                            if response.drag_started() && self.piano_tool==2{self.selection_origin=Some(pos-response.drag_delta());self.multi.clear();}
                            if self.piano_tool==2 && response.dragged(){if let Some(origin)=self.selection_origin{let area=egui::Rect::from_two_pos(origin,pos);p.rect_filled(area,0.0,egui::Color32::from_rgba_unmultiplied(220,180,60,45));self.multi=self.notes[ch].iter().enumerate().filter(|(_,n)|{let nr=egui::Rect::from_min_size(egui::pos2(r.left()+64.0-offset+n.step as f32*cell.x,r.top()+(108i32-n.key as i32) as f32*cell.y),egui::vec2(n.length as f32*cell.x,cell.y));area.intersects(nr)}).map(|(i,_)|i).collect();}}
                            if response.drag_started() && self.piano_tool==0{
                                let origin=pos-response.drag_delta();
                                let start_step=((origin.x-r.left()-64.0+offset)/cell.x).floor().max(0.0) as usize;
                                let start_key=108-((origin.y-r.top())/cell.y).floor().clamp(0.0,87.0) as u8;
                                if let Some(i)=self.notes[ch].iter().rposition(|n|n.key==start_key && start_step>=n.step && start_step<n.step+n.length){
                                    let n=self.notes[ch][i];let edge=r.left()+64.0-offset+(n.step+n.length) as f32*cell.x;
                                    if self.multi_channel==ch&&self.multi.len()>1&&self.multi.contains(&i){self.group_drag=Some((ch,self.notes[ch].clone(),self.multi.clone()));}else{self.note_drag=Some((ch,i,n,edge-origin.x<6.0));self.note_selected=Some((ch,i));}
                                }
                            }
                            if response.dragged(){
                                if let Some((c,original,indices))=self.group_drag.clone(){if c==ch{let dx=(response.drag_delta().x/cell.x).round() as i32;let dy=-(response.drag_delta().y/cell.y).round() as i32;let notes=move_group(&original,&indices,dx,dy,self.steps);self.commit_notes(ch,notes);}}
                                if let Some((c,i,n,resize))=self.note_drag{
                                    if c==ch && i<self.notes[ch].len(){
                                        let dx=(response.drag_delta().x/cell.x).round() as i32;
                                        let dy=(response.drag_delta().y/cell.y).round() as i32;
                                        let mut notes=self.notes[ch].clone();
                                        let mut next=n;
                                        if resize {next.length=(n.length as i32+dx).clamp(1,(self.steps-n.step).max(1) as i32) as usize;}
                                        else {next.step=(n.step as i32+dx).clamp(0,self.steps.saturating_sub(n.length) as i32) as usize;next.key=(n.key as i32-dy).clamp(21,108) as u8;}
                                        if next!=notes[i]{notes[i]=next;self.commit_notes(ch,notes);}
                                    }
                                }
                            }
                        }
                    }
                    if response.drag_stopped(){self.note_drag=None;self.group_drag=None;self.selection_origin=None;}
                });
                    ui.separator();
                    ui.horizontal(|ui|{ui.label(egui::RichText::new("VELOCITY").strong());if ui.button("Normalize selected").clicked(){let mut notes=self.notes[ch].clone();for &i in &self.multi{if let Some(n)=notes.get_mut(i){n.velocity=0.8;}}self.commit_notes(ch,notes);}});
                    let (vr,edit)=ui.allocate_exact_size(egui::vec2(ui.available_width().max(65.0),100.0),egui::Sense::click_and_drag());
                    ui.painter().rect_filled(vr,2.0,egui::Color32::from_gray(24));
                    for level in [0.25,0.5,0.75,1.0]{let y=vr.bottom()-level*vr.height();ui.painter().line_segment([egui::pos2(vr.left()+64.0,y),egui::pos2(vr.right(),y)],egui::Stroke::new(0.5,egui::Color32::DARK_GRAY));ui.painter().text(egui::pos2(vr.left()+4.0,y),egui::Align2::LEFT_TOP,format!("{:.0}%",level*100.0),egui::FontId::monospace(10.0),egui::Color32::GRAY);}for (index,n) in self.notes[ch].iter().enumerate(){let x=vr.left()+64.0-offset+n.step as f32*cell.x;let y=vr.bottom()-n.velocity*vr.height();if x<vr.left()+64.0||x>vr.right(){continue;}ui.painter().line_segment([egui::pos2(x,vr.bottom()),egui::pos2(x,y)],egui::Stroke::new(3.0,if self.multi.contains(&index){egui::Color32::GOLD}else{egui::Color32::LIGHT_GREEN}));}
                    if (edit.clicked()||edit.dragged()) && let Some(pos)=edit.interact_pointer_pos(){if pos.x>=vr.left()+64.0{let step=((pos.x-vr.left()-64.0+offset)/cell.x) as usize;let velocity=((vr.bottom()-pos.y)/vr.height()).clamp(0.0,1.0);let mut notes=self.notes[ch].clone();for n in &mut notes{if n.step==step{n.velocity=velocity;}}if notes!=self.notes[ch]{self.commit_notes(ch,notes);}}}

    }
    fn rack_ui(&mut self,ui:&mut egui::Ui){
            egui::ScrollArea::vertical().show(ui,|ui| {
            ui.horizontal(|ui|{ui.checkbox(&mut self.rack_docked,tr(self.russian,"Dock","Закрепить"));ui.checkbox(&mut self.rack_compact,tr(self.russian,"Compact","Компактный"));if !self.rack_docked{ui.checkbox(&mut self.rack_pin,tr(self.russian,"Lock position","Фиксация позиции"));}if ui.button("Piano Roll (F7)").clicked(){self.piano_open=true;}ui.label(format!("{} / 32 channels",self.active.iter().filter(|&&v|v).count()));});
            ui.horizontal_wrapped(|ui| {
                egui::ComboBox::from_id_salt("pattern_select").selected_text(&self.pattern_names[self.pattern_id]).show_ui(ui,|ui|{
                    egui::ScrollArea::vertical().show(ui,|ui|{for i in 0..self.bank.len(){let response=ui.selectable_label(i==self.pattern_id,format!("▸ {}",self.pattern_names[i]));if response.clicked(){self.choose_pattern(i);}response.context_menu(|ui|{if ui.button("Select pattern").clicked(){self.choose_pattern(i);ui.close_menu();}ui.label("Rename pattern");ui.text_edit_singleline(&mut self.pattern_names[i]);});}});
                });
                for copy in [false,true] {
                    if ui.add_enabled(self.bank.len()<64,egui::Button::new(if copy {"Duplicate"}else{"+ Pattern"})).clicked() && self.save_pattern(){
                        let id=self.bank.len();let p=if copy {self.snapshot()}else{Pattern::default()};
                        if self.send(Command::Store(id,Box::new(p))){self.bank.push(p);self.pattern_names.push(format!("Pattern {:02}",id+1));self.choose_pattern(id);}
                    }
                }
                ui.text_edit_singleline(&mut self.pattern_names[self.pattern_id]);
                if ui.button(tr(self.russian,"Load drum kit","Загрузить ударные")).clicked() {
                    for (ch,name) in ["Kick","Snare","Hi-Hat","Clap"].into_iter().enumerate() {
                        if !self.active[ch] {
                            if !self.send(Command::Active(ch,true)) { continue; }
                            self.active[ch]=true; self.pattern[ch]=[false;64]; self.muted[ch]=false; self.solo[ch]=false; self.gain[ch]=0.15; self.pan[ch]=0.0;
                        }
                        let sample=drum(ch); let wave=waveform(&sample); let info=(sample.frames.len(),sample.rate);
                        if self.send(Command::Load(ch,sample)) { self.drums[ch]=Some(ch);self.sample_paths[ch]=None; self.names[ch]=name.into(); self.waves[ch]=wave; self.info[ch]=info; }
                    }
                }
                for n in [16,32,64] {
                    if ui.selectable_label(self.steps==n,format!("{n} steps")).clicked() && self.send(Command::Steps(n)) { self.steps=n; }
                }
                if ui.button(tr(self.russian,"+ Channel","+ Канал")).clicked() {
                    if let Some(ch)=self.active.iter().position(|v| !v) {
                        if self.send(Command::Active(ch,true)) { self.active[ch]=true; self.selected=ch; self.pattern[ch]=[false;64]; self.gain[ch]=0.15; self.pan[ch]=0.0; self.muted[ch]=false; self.solo[ch]=false; self.drums[ch]=None;self.sample_paths[ch]=None; self.names[ch]=format!("Channel {}",ch+1); self.notes[ch].clear(); self.waves[ch].clear(); self.info[ch]=(0,0); self.pitch[ch]=0.0; self.settings[ch]=SamplerSettings::default(); self.synths[ch]=None; }
                    }
                }
                if ui.button(tr(self.russian,"Remove selected","Удалить выбранный")).clicked() && self.active.iter().filter(|v| **v).count()>1 {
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
                    let channel_color=if self.synths[ch].is_some(){egui::Color32::from_rgb(112,180,220)}else if self.drums[ch].is_some(){egui::Color32::from_rgb(224,156,95)}else if self.sample_paths[ch].is_some(){egui::Color32::from_rgb(125,194,150)}else{egui::Color32::GRAY};
                    let target=ui.selectable_label(self.selected == ch, egui::RichText::new(format!("{:02}",ch+1)).color(channel_color));
                    if target.clicked(){self.selected=ch;}target.context_menu(|ui|{if ui.button("Open Piano Roll").clicked(){self.selected=ch;self.piano_open=true;ui.close_menu();}if ui.button("Open Mixer").clicked(){self.selected=ch;self.mixer_open=true;ui.close_menu();}if ui.button("Preview channel").clicked(){self.send(Command::Preview(ch));ui.close_menu();}});
                    if let Some(path)=target.dnd_release_payload::<std::path::PathBuf>(){self.load_sample(ch,(*path).clone());}
                    if ui.add_sized([if self.rack_compact{84.0}else{120.0},22.0],egui::Button::new(&self.names[ch])).clicked() { self.selected=ch;
                        if let Some(path) = rfd::FileDialog::new().add_filter("Audio", &["wav","mp3","flac","ogg","aac","m4a","mp4"]).pick_file() {
                            self.load_sample(ch,path);
                        }
                    }
                    let m=!self.muted[ch]; let solo=!self.solo[ch];
                    if ui.selectable_label(self.muted[ch],"M").clicked() && self.send(Command::Mute(ch,m)) { self.muted[ch]=m; }
                    if ui.selectable_label(self.solo[ch],"S").clicked() && self.send(Command::Solo(ch,solo)) { self.solo[ch]=solo; }
                    for step in 0..self.steps {
                        let active=self.pattern[ch][step];
                        let color=if current == step as u32 + 1 { egui::Color32::from_rgb(190,130,45) } else if active { egui::Color32::from_rgb(205,121,77) } else if step/4%2==0 { egui::Color32::DARK_GRAY } else { egui::Color32::from_rgb(65,76,80) };
                        if step_pad(ui,active,current==step as u32+1,color,self.rack_compact).clicked() && self.send(Command::Step(ch,step,!active)) { self.pattern[ch][step]=!active; }
                    }
                    let mut gain=self.gain[ch];
                    if knob(ui,&mut gain,0.0,1.0,"Vol") && self.send(Command::Gain(ch,gain)) { self.gain[ch]=gain; }
                    let mut pan=self.pan[ch];
                    if knob(ui,&mut pan,-1.0,1.0,"Pan") && self.send(Command::Pan(ch,pan)) { self.pan[ch]=pan; }
                });
            }
            });
            if self.rack_compact{return;}
            ui.separator();
            ui.label(egui::RichText::new("CHANNEL SETTINGS").strong());ui.small("Click a channel name to load audio; drag samples from Browser.");
            ui.horizontal(|ui|{
                let ch=self.selected;let mut bus=self.routing[ch];
                egui::ComboBox::from_id_salt("mixer_route").selected_text(format!("Mixer {}",bus+1)).show_ui(ui,|ui|{for i in 0..32{ui.selectable_value(&mut bus,i,format!("Insert {}",i+1));}});
                if bus!=self.routing[ch] && self.send(Command::Route(ch,bus)){self.routing[ch]=bus;}
            });
            if ui.button("Open FL Rust Synth").clicked(){self.synth_open=true;}
            ui.separator();
            ui.heading("Sampler envelope");
            let ch=self.selected;
            let mut cfg=self.settings[ch];
            let mut changed=false;
            ui.horizontal(|ui| {
                changed |= ui.add(egui::Slider::new(&mut cfg.attack,0.0..=5.0).text("Attack s")).changed();
                changed |= ui.add(egui::Slider::new(&mut cfg.decay,0.0..=5.0).text("Decay s")).changed();
                changed |= ui.add(egui::Slider::new(&mut cfg.sustain,0.0..=1.0).text("Sustain")).changed();
                changed |= ui.add(egui::Slider::new(&mut cfg.release,0.0..=5.0).text("Release s")).changed();
            });
            let (r,_)=ui.allocate_exact_size(egui::vec2(ui.available_width(),90.0),egui::Sense::hover());
            let total=cfg.attack+cfg.decay+cfg.release+1.0;
            let x=|t:f32|r.left()+r.width()*t/total;
            let y=|v:f32|r.bottom()-v*r.height();
            let pts=vec![egui::pos2(x(0.0),y(0.0)),egui::pos2(x(cfg.attack),y(1.0)),egui::pos2(x(cfg.attack+cfg.decay),y(cfg.sustain)),egui::pos2(x(total-cfg.release),y(cfg.sustain)),egui::pos2(x(total),y(0.0))];
            ui.painter().rect_filled(r,4.0,egui::Color32::from_gray(25));
            ui.painter().add(egui::Shape::line(pts,egui::Stroke::new(2.0,egui::Color32::from_rgb(90,190,160))));
            ui.horizontal(|ui| {
                changed |= ui.add(egui::Slider::new(&mut cfg.start,0.0..=(cfg.end-0.001).max(0.0)).text("Start")).changed();
                changed |= ui.add(egui::Slider::new(&mut cfg.end,(cfg.start+0.001).min(1.0)..=1.0).text("End")).changed();
                changed |= ui.checkbox(&mut cfg.reverse,"Reverse").changed();
                changed |= ui.checkbox(&mut cfg.looping,"Loop sample").changed();
            });
            if cfg.looping {
                ui.horizontal(|ui| {
                    changed |= ui.add(egui::Slider::new(&mut cfg.loop_start,0.0..=(cfg.loop_end-0.001).max(0.0)).text("Loop start")).changed();
                    changed |= ui.add(egui::Slider::new(&mut cfg.loop_end,(cfg.loop_start+0.001).min(1.0)..=1.0).text("Loop end")).changed();
                });
            }
            if changed && cfg.valid() && self.send(Command::Sampler(ch,cfg)) { self.settings[ch]=cfg; }
            ui.heading("Sample waveform");
            let ch=self.selected;
            let (frames,rate)=self.info[ch];
            ui.horizontal(|ui| {
                if ui.add_enabled(rate>0,egui::Button::new("Preview")).clicked() { self.send(Command::Preview(ch)); }
                if rate>0 { ui.label(format!("{:.3} s | {} Hz",frames as f64/rate as f64,rate)); }
                let mut pitch=self.pitch[ch];
                if ui.add(egui::DragValue::new(&mut pitch).range(-24.0..=24.0).speed(0.1).suffix(" st").prefix("Pitch ")).changed() && self.send(Command::Pitch(ch,pitch)) { self.pitch[ch]=pitch; }
            });
            let (rect,_) = ui.allocate_exact_size(egui::vec2(ui.available_width(),100.0),egui::Sense::hover());
            let painter=ui.painter();
            painter.rect_filled(rect,4.0,egui::Color32::from_rgb(18,22,28));
            let wave=&self.waves[self.selected];
            for (i,v) in wave.iter().enumerate() {
                let x=rect.left()+rect.width()*(i as f32+0.5)/wave.len() as f32;
                let h=v*rect.height()*0.45;
                painter.line_segment([egui::pos2(x,rect.center().y-h),egui::pos2(x,rect.center().y+h)],egui::Stroke::new(1.5,egui::Color32::from_rgb(90,190,160)));
            }
        });
    }
    fn send(&mut self, cmd: Command) -> bool {
        if self._stream.is_none() { return false; }
        if self.tx.push(cmd).is_err() { self.status = "Audio command queue full; retry".into(); false }
        else { true }
    }
}
impl eframe::App for Studio {
    fn save(&mut self,storage:&mut dyn eframe::Storage){eframe::set_value(storage,"workspace_v1",&Workspace{shortcuts:self.shortcuts,audio_preferences:self.audio_preferences.clone(),language_chosen:self.language_chosen,reduced_motion:self.reduced_motion,russian:self.russian,theme:self.theme,midi_filter:self.midi_filter,midi_fixed_route:self.midi_fixed_route,midi_route:self.midi_route,mixer_docked:self.mixer_docked,piano_docked:self.piano_docked,workspace_tab:self.workspace_tab,rack_docked:self.rack_docked,rack_compact:self.rack_compact,piano_max:self.piano_max,rack_pin:self.rack_pin,mixer_pin:self.mixer_pin,folder:self.folder.clone(),zoom:self.zoom,low:self.low_performance,browser:self.browser,rack:self.rack_open,piano:self.piano_open,mixer:self.mixer_open,synth:self.synth_open});}
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.poll_midi();if self.midi_connection.is_some(){ctx.request_repaint_after(std::time::Duration::from_millis(8));}
        while let Ok(sample) = self.retired.pop() { drop(sample); }
        if self.last_backup.elapsed().as_secs()>=120{self.last_backup=std::time::Instant::now();if self.dirty(){let path=self.project_path.as_ref().map(|p|p.with_extension("autosave.flrust")).unwrap_or_else(recovery_path);if let Ok(bytes)=serde_json::to_vec(&self.project_data()){let tmp=path.with_extension("tmp");if let Err(e)=std::fs::write(&tmp,bytes).and_then(|_|std::fs::rename(&tmp,&path)){self.status=format!("Autosave failed: {e}");}}}}
        if self.resource_at.elapsed().as_secs()>=1{self.resource_at=std::time::Instant::now();if let Ok(pid)=sysinfo::get_current_pid(){self.resources.refresh_processes(sysinfo::ProcessesToUpdate::Some(&[pid]),true);if let Some(p)=self.resources.process(pid){self.cpu_percent=p.cpu_usage();self.ram_bytes=p.memory();}}}
        ctx.request_repaint_after(std::time::Duration::from_secs(1));
        if !ctx.wants_keyboard_input(){
            if ctx.input(|i|i.modifiers.command&&i.key_pressed(egui::Key::N)){self.new_project();}
            if ctx.input(|i|i.modifiers.command&&i.key_pressed(egui::Key::O)){self.open_project();}
            if ctx.input(|i|i.modifiers.command&&i.key_pressed(egui::Key::S)){self.save_project(ctx.input(|i|i.modifiers.shift));}
            if ctx.input(|i|i.modifiers.command&&i.key_pressed(egui::Key::Z)){self.history(ctx.input(|i|i.modifiers.shift));}
            if ctx.input(|i|i.modifiers.command&&i.key_pressed(egui::Key::Y)){self.history(true);}
            if self.piano_open && ctx.input(|i|i.modifiers.command&&i.key_pressed(egui::Key::C)){self.clipboard=if self.multi_channel==self.selected&&!self.multi.is_empty(){self.multi.iter().filter_map(|&i|self.notes[self.selected].get(i).copied()).collect()}else{self.note_selected.and_then(|(c,i)|self.notes[c].get(i).copied()).into_iter().collect()};}
            if self.piano_open && ctx.input(|i|i.modifiers.command&&i.key_pressed(egui::Key::V)){let ch=self.selected;let mut notes=self.notes[ch].clone();for n in &self.clipboard{if notes.len()<128&&n.step+n.length<=self.steps{notes.push(*n);}}self.commit_notes(ch,notes);}

            if ctx.input(|i|i.key_pressed(shortcut_key(self.shortcuts[0]))){self.playlist=true;}
            if ctx.input(|i|i.key_pressed(shortcut_key(self.shortcuts[1]))){self.rack_open=!self.rack_open;}
            if ctx.input(|i|i.key_pressed(shortcut_key(self.shortcuts[2]))){self.piano_open=!self.piano_open;}
            if ctx.input(|i|i.key_pressed(shortcut_key(self.shortcuts[3]))){self.mixer_open=!self.mixer_open;}
            if ctx.input(|i|i.key_pressed(egui::Key::Escape)){self.send(Command::Stop);}
        }
        egui::TopBottomPanel::top("menu").show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                ui.menu_button(tr(self.russian,"File","Файл"), |ui| {
                    if ui.button(tr(self.russian,"Recover Project...","Восстановить проект...")).clicked(){if self.confirm_replace(){if let Some(path)=rfd::FileDialog::new().add_filter("FL Rust recovery",&["flrust","bak"]).pick_file(){self.recover(&path);}}ui.close_menu();}
                    if ui.button(tr(self.russian,"New Project","Новый проект")).clicked(){self.new_project();ui.close_menu();}
                    if ui.button(tr(self.russian,"Open Project...","Открыть проект...")).clicked(){self.open_project();ui.close_menu();}
                    if ui.button(tr(self.russian,"Save Project","Сохранить проект")).clicked(){self.save_project(false);ui.close_menu();}
                    if ui.button(tr(self.russian,"Save Project As...","Сохранить как...")).clicked(){self.save_project(true);ui.close_menu();}
                    if ui.button(tr(self.russian,"Import MIDI composition...","Импорт MIDI-композиции...")).clicked(){self.import_composition();ui.close_menu();}
                    if ui.button(tr(self.russian,"Import MIDI tracks...","Импорт MIDI-дорожек...")).clicked(){self.import_midi_tracks();ui.close_menu();}
                    if ui.button(tr(self.russian,"Import MIDI into channel...","Импорт MIDI в канал...")).clicked(){self.import_midi();ui.close_menu();}
                    if ui.button(tr(self.russian,"Export channel MIDI...","Экспорт MIDI канала...")).clicked(){self.export_midi();ui.close_menu();}
                    if ui.button(tr(self.russian,"Open sample folder","Открыть папку сэмплов")).clicked() { self.pick_folder(); ui.close_menu(); }
                    if ui.button(tr(self.russian,"Exit","Выход")).clicked() { ctx.send_viewport_cmd(egui::ViewportCommand::Close); }
                });
                ui.menu_button(tr(self.russian,"Edit","Правка"), |ui| {
                    if ui.button(tr(self.russian,"Undo (Ctrl+Z)","Отменить (Ctrl+Z)")).clicked(){self.history(false);}
                    if ui.button(tr(self.russian,"Redo (Ctrl+Y)","Повторить (Ctrl+Y)")).clicked(){self.history(true);}
                    if ui.button(tr(self.russian,"Clear selected pattern","Очистить паттерн")).clicked() {
                        for i in 0..self.steps { if self.send(Command::Step(self.selected,i,false)) { self.pattern[self.selected][i]=false; } }
                    }
                });
                ui.menu_button(tr(self.russian,"View","Вид"), |ui| { ui.checkbox(&mut self.browser,tr(self.russian,"Sample browser","Браузер сэмплов"));ui.checkbox(&mut self.rack_open,tr(self.russian,"Channel Rack","Стойка каналов"));ui.checkbox(&mut self.piano_open,tr(self.russian,"Piano Roll","Редактор нот"));ui.checkbox(&mut self.mixer_open,tr(self.russian,"Mixer","Микшер"));if ui.button(tr(self.russian,"Dock all","Закрепить все")).clicked(){self.rack_docked=true;self.piano_docked=true;self.mixer_docked=true;self.rack_open=true;self.piano_open=true;self.mixer_open=true;}if ui.button(tr(self.russian,"Float all","Открепить все")).clicked(){self.rack_docked=false;self.piano_docked=false;self.mixer_docked=false;} });
                ui.menu_button(tr(self.russian,"Options","Настройки"),|ui|{if ui.button(tr(self.russian,"Settings","Параметры")).clicked(){self.settings_open=true;ui.close_menu();}});
                ui.menu_button(tr(self.russian,"Help","Справка"), |ui| { ui.label("FL Rust Studio 0.5.0 development preview"); ui.label("Click a channel to load audio; toggle steps and press Play."); });
            });
        });
        egui::TopBottomPanel::top("transport").show(ctx, |ui| {

            ui.horizontal(|ui| {
                
                for song in [false,true] {
                    if ui.selectable_label(self.song==song,if song {"SONG"}else{"PAT"}).clicked() && self.save_pattern() && self.send(Command::Song(song)){self.song=song;}
                }
                if toolbar_icon(ui,0,false,"Play").clicked() && self.save_pattern(){self.send(Command::Play);}
                if toolbar_icon(ui,1,false,"Stop").clicked(){self.send(Command::Stop);}
                if ui.selectable_label(self.midi_record,"REC").on_hover_text("Record MIDI notes").clicked(){self.midi_record=!self.midi_record;}
                ui.separator();
                let mut looping = self.looping;
                if ui.checkbox(&mut looping,"Loop").changed() && self.send(Command::Loop(looping)) { self.looping=looping; }
                let step=self.meter.step.load(Ordering::Relaxed).saturating_sub(1);
                let secs=step as f64*15.0/self.bpm;
                ui.label(egui::RichText::new(format!("{:02}:{:02}.{:03}",secs as u64/60,secs as u64%60,(secs.fract()*1000.0) as u64)).monospace().size(24.0));
                let mut bpm=self.bpm;
                if ui.add(egui::DragValue::new(&mut bpm).range(20.0..=300.0).suffix(" BPM")).changed() && self.send(Command::Bpm(bpm)){self.bpm=bpm;}
            });
            ui.separator();
            ui.horizontal(|ui| {
                if toolbar_icon(ui,2,self.playlist,"Playlist (F5)").clicked(){self.playlist=true;} if toolbar_icon(ui,3,self.rack_open,"Channel Rack (F6)").clicked(){self.rack_open=!self.rack_open;} if toolbar_icon(ui,4,self.piano_open,"Piano Roll (F7)").clicked(){self.piano_open=!self.piano_open;} if toolbar_icon(ui,5,self.mixer_open,"Mixer (F9)").clicked(){self.mixer_open=!self.mixer_open;} if toolbar_icon(ui,6,self.synth_open,"FL Rust Synth").clicked(){self.synth_open=!self.synth_open;}
                ui.separator();
                let mut selected=self.pattern_id;
                egui::ComboBox::from_id_salt("transport_pattern").selected_text(&self.pattern_names[self.pattern_id]).show_ui(ui,|ui|{for (i,name) in self.pattern_names.iter().enumerate(){ui.selectable_value(&mut selected,i,name);}});
                if selected!=self.pattern_id{self.choose_pattern(selected);}
                ui.label(format!("{} Hz",self.meter.rate.load(Ordering::Relaxed)));
            });
        });
        if self.browser {
            egui::SidePanel::left("browser").default_width(280.0).resizable(true).show(ctx, |ui| {
                ui.label(egui::RichText::new("Browser").strong());
                ui.horizontal_wrapped(|ui|{for (i,name) in ["ALL","PROJECT","PLUGINS","SOUNDS"].into_iter().enumerate(){ui.selectable_value(&mut self.browser_tab,i,name);}});
                if self.browser_tab==0||self.browser_tab==1{
                ui.collapsing("Current project",|ui|{ui.label(format!("{} patterns",self.bank.len()));ui.label(format!("{} channels",self.active.iter().filter(|v|**v).count()));});
                }
                if self.browser_tab==0||self.browser_tab==2{ui.collapsing("Instruments",|ui|{if ui.button("FL Rust Synth").clicked(){self.synth_open=true;}});}
                if self.browser_tab==0||self.browser_tab==3{
                ui.separator();
                ui.horizontal(|ui|{if ui.button(tr(self.russian,"Open folder","Открыть папку")).clicked(){self.pick_folder();self.browser_cache.clear();}if ui.button(tr(self.russian,"Refresh","Обновить")).clicked(){self.browser_cache.clear();}if ui.button(tr(self.russian,"Clear search","Очистить поиск")).clicked(){self.search.clear();}});
                if let Some(folder)=&self.folder { ui.label(folder.display().to_string()); }
                ui.label(format!("Load into channel {}",self.selected+1));
                ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Search audio files"));
                let mut load = None;
                let mut preview = None;
                if ui.button(tr(self.russian,"Stop preview","Остановить предпрослушивание")).clicked(){self.send(Command::StopBrowserPreview);}
                egui::ScrollArea::vertical().show(ui, |ui| {
                    if let Some(root)=&self.folder {
                        browser_tree(ui,root,&self.search.to_lowercase(),0,&mut load,&mut preview,&mut self.browser_cache);
                    }
                });
                if let Some(path)=preview {match Sample::load(&path){Ok(sample)=>{self.send(Command::BrowserPreview(sample));},Err(e)=>self.status=e.to_string()}}
                if let Some(path)=load { self.load_sample(self.selected,path); }}
            });
        }
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {ui.horizontal_wrapped(|ui|{ui.label(status_text(self.russian,&self.status));ui.separator();ui.label(format!("CPU {:.1}% (one core = 100%)",self.cpu_percent));ui.label(format!("RAM {:.1} MiB",self.ram_bytes as f64/1048576.0));let load=f32::from_bits(self.meter.dsp_load.load(Ordering::Relaxed));ui.label(format!("DSP {:.1}%",load));let overruns=self.meter.deadline_overruns.load(Ordering::Relaxed);let errors=self.meter.driver_errors.load(Ordering::Relaxed);if load>=100.0||errors>0{ui.colored_label(egui::Color32::LIGHT_RED,tr(self.russian,"Audio overload / error","Перегрузка / ошибка аудио"));}ui.label(format!("{}: {}",tr(self.russian,"Overruns","Превышения срока"),overruns));});});
        let mut rack_open=self.rack_open;
        if rack_open&&!self.rack_docked{egui::Window::new("Channel Rack").open(&mut rack_open).movable(!self.rack_pin).resizable(true).min_width(360.0).default_size([900.0,540.0]).show(ctx,|ui|self.rack_ui(ui));}
        self.rack_open=rack_open;
            let mut synth_open=self.synth_open;
            if synth_open {egui::Window::new("FL Rust Synth").open(&mut synth_open).default_width(500.0).show(ctx,|ui|{
            let ch=self.selected;
            let old=self.synths[ch];let mut enabled=old.is_some();let mut synth=old.unwrap_or_default();
            ui.horizontal(|ui|{
                ui.checkbox(&mut enabled,"Use FL Rust Synth");
                if enabled{
                    for (i,name) in ["Init","Lead","Pad","Bass"].iter().enumerate(){if ui.button(*name).clicked(){synth=Synth::preset(i);}}
                    if ui.button("Audition").clicked(){self.send(Command::Audition(ch,60,0.8));}
                }
            });
            if enabled{
                ui.horizontal_wrapped(|ui|{
                    for i in 0..2{egui::ComboBox::from_id_salt(("osc",i)).selected_text(format!("OSC {}: {:?}",i+1,synth.waves[i])).show_ui(ui,|ui|{for w in [Wave::Sine,Wave::Triangle,Wave::Saw,Wave::Square]{ui.selectable_value(&mut synth.waves[i],w,format!("{:?}",w));}});}
                    ui.add(egui::Slider::new(&mut synth.mix,0.0..=1.0).text("OSC mix"));
                    for i in 0..2 {
                        ui.add(egui::Slider::new(&mut synth.tune[i],-24.0..=24.0).text(format!("OSC {} semitones",i+1)));
                        ui.add(egui::Slider::new(&mut synth.gain[i],0.0..=1.0).text(format!("OSC {} gain",i+1)));
                    }
                    egui::ComboBox::from_id_salt("synth_filter").selected_text(format!("{:?}",synth.filter)).show_ui(ui,|ui|{
                        for mode in [Filter::Off,Filter::LowPass,Filter::HighPass,Filter::BandPass]{ui.selectable_value(&mut synth.filter,mode,format!("{:?}",mode));}
                    });
                    ui.add(egui::Slider::new(&mut synth.cutoff,20.0..=20000.0).logarithmic(true).text("Cutoff Hz"));
                    ui.add(egui::Slider::new(&mut synth.resonance,0.5..=10.0).text("Resonance Q"));
                    ui.add(egui::Slider::new(&mut synth.noise,0.0..=1.0).text("Noise"));
                });
                ui.horizontal_wrapped(|ui|{
                    ui.add(egui::Slider::new(&mut synth.attack,0.0..=5.0).text("Attack"));
                    ui.add(egui::Slider::new(&mut synth.decay,0.0..=5.0).text("Decay"));
                    ui.add(egui::Slider::new(&mut synth.sustain,0.0..=1.0).text("Sustain"));
                    ui.add(egui::Slider::new(&mut synth.release,0.0..=5.0).text("Release"));
                    ui.add(egui::Slider::new(&mut synth.lfo_hz,0.1..=20.0).text("LFO Hz"));
                    ui.add(egui::Slider::new(&mut synth.lfo_depth,0.0..=1.0).text("Vibrato"));
                    ui.checkbox(&mut synth.unison,"Unison");
                    ui.add(egui::Slider::new(&mut synth.width,0.0..=1.0).text("Stereo width"));
                    ui.add(egui::Slider::new(&mut synth.glide,0.0..=2.0).text("Glide seconds"));
                    ui.add(egui::Slider::new(&mut synth.lfo_filter,0.0..=1.0).text("LFO cutoff"));
                    ui.add(egui::Slider::new(&mut synth.lfo_amp,0.0..=1.0).text("LFO amplitude"));
                    ui.add(egui::Slider::new(&mut synth.detune,0.0..=50.0).text("Detune cents"));
                });
            }
            let next=if enabled{Some(synth)}else{None};
            if next!=old && self.send(Command::Synth(ch,next)){self.synths[ch]=next;}
            });}
            self.synth_open=synth_open;

        if !self.language_chosen {egui::Window::new("Language / Язык").id(egui::Id::new("first_language")).collapsible(false).resizable(false).show(ctx,|ui|{if ui.button("English").clicked(){self.russian=false;self.language_chosen=true;}if ui.button("Русский").clicked(){self.russian=true;self.language_chosen=true;}});}
        self.settings_window(ctx);
        let mut mixer_open=self.mixer_open;
        if mixer_open&&!self.mixer_docked{egui::Window::new("Mixer").open(&mut mixer_open).movable(!self.mixer_pin).resizable(true).min_width(360.0).default_size([1050.0,480.0]).show(ctx,|ui|self.mixer_ui(ui));}
        self.mixer_open=mixer_open;
        if let Some((bus,slot))=self.fx_editor {
            let mut open=true;let mut fx=self.effects[bus][slot];
            egui::Window::new(format!("FX {} / {}",slot+1,if bus==32{"Master".into()}else{format!("Insert {}",bus+1)})).open(&mut open).show(ctx,|ui|{
                egui::ComboBox::from_id_salt("fx_kind").selected_text(format!("{:?}",fx.kind)).show_ui(ui,|ui|{
                    for kind in [Kind::Empty,Kind::Reverb,Kind::Delay,Kind::Compressor,Kind::Limiter,Kind::LowPass,Kind::HighPass]{ui.selectable_value(&mut fx.kind,kind,format!("{kind:?}"));}
                });
                ui.checkbox(&mut fx.enabled,"Enabled");
                ui.add(egui::Slider::new(&mut fx.wet,0.0..=1.0).text("Wet / Dry"));
                let label=match fx.kind{Kind::Reverb=>"Size / feedback",Kind::Delay=>"Time / feedback",Kind::Compressor=>"Compression",Kind::Limiter=>"Ceiling reduction",Kind::LowPass|Kind::HighPass=>"Cutoff",Kind::Empty=>"Amount"};
                ui.add(egui::Slider::new(&mut fx.amount,0.0..=1.0).text(label));
            });
            let old=self.effects[bus][slot];
            if (old.kind!=fx.kind||old.enabled!=fx.enabled||old.wet!=fx.wet||old.amount!=fx.amount)&&self.send(Command::Effect(bus,slot,fx,if old.kind!=fx.kind{Some(Processor::with_buffer(self.meter.rate.load(Ordering::Relaxed),matches!(fx.kind,Kind::Delay|Kind::Reverb)))}else{None})){self.effects[bus][slot]=fx;}
            if !open{self.fx_editor=None;}
        }
        egui::SidePanel::left("pattern_bank").default_width(115.0).resizable(true).show(ctx,|ui|{
            ui.label(egui::RichText::new("Patterns").strong());
            for i in 0..self.bank.len(){if ui.selectable_label(i==self.pattern_id,&self.pattern_names[i]).clicked(){self.choose_pattern(i);}}
        });
        if self.rack_open&&self.rack_docked{egui::TopBottomPanel::bottom("docked_channel_rack").resizable(true).default_height(260.0).min_height(100.0).show(ctx,|ui|{ui.horizontal(|ui|{ui.heading("Channel Rack");if ui.button("Close").clicked(){self.rack_open=false;}});self.rack_ui(ui);});}
        egui::CentralPanel::default().show(ctx,|ui|{
            ui.horizontal(|ui|{ui.selectable_value(&mut self.workspace_tab,0,"Playlist");if self.piano_open&&self.piano_docked{ui.selectable_value(&mut self.workspace_tab,1,"Piano Roll");}if self.mixer_open&&self.mixer_docked{ui.selectable_value(&mut self.workspace_tab,2,"Mixer");}});
            if self.workspace_tab==1&&self.piano_open&&self.piano_docked{self.piano_ui(ui);return;}if self.workspace_tab==2&&self.mixer_open&&self.mixer_docked{self.mixer_ui(ui);return;}self.workspace_tab=0;
                ui.label(egui::RichText::new("Playlist — Arrangement").strong());
                ui.horizontal_wrapped(|ui| {ui.label("Draw / Move").on_hover_text("Click to place; right-click to remove; drag to move.");egui::ComboBox::from_id_salt("playlist_snap").selected_text(format!("Snap: {}",self.playlist_snap)).show_ui(ui,|ui|{for (n,label) in [(1,"Step"),(4,"Beat"),(16,"Bar")]{ui.selectable_value(&mut self.playlist_snap,n,label);}});ui.add(egui::Slider::new(&mut self.timeline_zoom,2.0..=32.0).text("Zoom"));if ui.button(tr(self.russian,"Reset zoom","Сбросить масштаб")).clicked(){self.timeline_zoom=12.0;}});
                egui::ScrollArea::both().show(ui,|ui|{
                    let w=self.timeline_zoom;let h=40.0;
                    ui.allocate_space(egui::vec2(80.0+4096.0*w,18.0));
                    let (r,response)=ui.allocate_exact_size(egui::vec2(80.0+4096.0*w,128.0*h),egui::Sense::click_and_drag());
                    let viewport=ui.clip_rect();
                    let header_x=r.left().max(viewport.left());
                    let ruler_y=(r.top()-18.0).max(viewport.top());
                    let body_clip=egui::Rect::from_min_max(egui::pos2(header_x+80.0,ruler_y+18.0),viewport.max);
                    let painter=ui.painter().with_clip_rect(body_clip);
                    let p=&painter;
                    for t in 0..128 {
                        let y=r.top()+t as f32*h;
                        if y+h<ui.clip_rect().top()||y>ui.clip_rect().bottom(){continue;}
                        
                        for bar in ui::visible_bars(r.left()+80.0,16.0*w,ui.clip_rect()) {p.rect_filled(egui::Rect::from_min_size(egui::pos2(r.left()+80.0+bar as f32*16.0*w,y),egui::vec2(16.0*w-1.0,h-1.0)),0.0,egui::Color32::from_rgb(if bar%2==0{34}else{39},if bar%2==0{42}else{47},if bar%2==0{45}else{50}));}
                    }
                    for step in ui::visible_steps(r.left()+80.0,w,ui.clip_rect()) {let x=r.left()+80.0+step as f32*w;if x<ui.clip_rect().left()||x>ui.clip_rect().right(){continue;}p.line_segment([egui::pos2(x,r.top()),egui::pos2(x,r.bottom())],egui::Stroke::new(if step%16==0{1.5}else{0.5},egui::Color32::from_gray(19)));}
                    for c in &self.clips{
                        let len=if c.pattern==self.pattern_id{self.steps}else{self.bank[c.pattern].steps};
                        let rect=egui::Rect::from_min_size(egui::pos2(r.left()+80.0+c.start as f32*w,r.top()+c.track as f32*h),egui::vec2(len as f32*w-2.0,h-3.0));
                        if !rect.intersects(ui.clip_rect()){continue;}
                        p.rect_filled(rect,2.0,egui::Color32::from_rgb(67,100,92));p.rect_filled(egui::Rect::from_min_size(rect.min,egui::vec2(rect.width(),14.0)),2.0,egui::Color32::from_rgb(89,126,113));
                        p.text(rect.left_top()+egui::vec2(4.0,8.0),egui::Align2::LEFT_CENTER,&self.pattern_names[c.pattern],egui::FontId::proportional(12.0),egui::Color32::WHITE);
                        for ch in 0..32 {let live=c.pattern==self.pattern_id;let notes=self.notes[ch].iter().filter(|_|live).chain(self.bank[c.pattern].notes[ch].iter().flatten().filter(|_|!live));for n in notes{let x=rect.left()+n.step as f32*w;let y=rect.bottom()-4.0-(n.key%24) as f32*0.7;p.line_segment([egui::pos2(x,y),egui::pos2((x+n.length as f32*w).min(rect.right()),y)],egui::Stroke::new(1.0,egui::Color32::LIGHT_GREEN));}}
                    }
                    if self.song {let step=self.meter.step.load(Ordering::Relaxed);if step>0{let x=r.left()+80.0+(step-1) as f32*w;p.line_segment([egui::pos2(x,r.top()),egui::pos2(x,r.bottom())],egui::Stroke::new(2.0,egui::Color32::GOLD));}}
                    let overlay=ui.painter();
                    for t in 0..128 {let y=r.top()+t as f32*h;if y+h<ruler_y+18.0||y>viewport.bottom(){continue;}let headers=overlay.with_clip_rect(egui::Rect::from_min_max(egui::pos2(header_x,ruler_y+18.0),viewport.max));headers.rect_filled(egui::Rect::from_min_size(egui::pos2(header_x,y),egui::vec2(79.0,h-1.0)),0.0,egui::Color32::from_rgb(46,54,57));headers.text(egui::pos2(header_x+4.0,y+18.0),egui::Align2::LEFT_CENTER,format!("Track {}",t+1),egui::FontId::proportional(12.0),egui::Color32::WHITE);}
                    overlay.rect_filled(egui::Rect::from_min_max(egui::pos2(header_x,ruler_y),egui::pos2(viewport.right(),ruler_y+18.0)),0.0,egui::Color32::from_rgb(48,56,59));
                    let ruler=overlay.with_clip_rect(egui::Rect::from_min_max(egui::pos2(header_x+80.0,ruler_y),egui::pos2(viewport.right(),ruler_y+18.0)));
                    for bar in ui::visible_bars(r.left()+80.0,16.0*w,viewport){let x=r.left()+80.0+bar as f32*16.0*w;ruler.text(egui::pos2(x,ruler_y+9.0),egui::Align2::LEFT_CENTER,format!("{}",bar+1),egui::FontId::monospace(11.0),egui::Color32::LIGHT_GRAY);}
                    for t in &self.tempo_map{let x=r.left()+80.0+t.step as f32*w;if x>=header_x+80.0&&x<=viewport.right(){ruler.text(egui::pos2(x,ruler_y),egui::Align2::LEFT_TOP,format!("{:.1} BPM",t.bpm),egui::FontId::monospace(10.0),egui::Color32::GOLD);}}
                    overlay.text(egui::pos2(header_x+4.0,ruler_y+9.0),egui::Align2::LEFT_CENTER,"Tracks",egui::FontId::proportional(11.0),egui::Color32::LIGHT_GRAY);
                    if let Some(pos)=response.interact_pointer_pos(){
                        if !body_clip.contains(pos)&&self.clip_drag.is_none(){return;}
                        let locate=|pos:egui::Pos2|{(((pos.x-r.left()-80.0)/w).floor().clamp(0.0,4095.0) as usize,((pos.y-r.top())/h).floor().clamp(0.0,127.0) as usize)};
                        let (step,track)=locate(pos);
                        let hit=|step:usize,track:usize|self.clips.iter().rposition(|c|c.track==track && step>=c.start && step<c.start+if c.pattern==self.pattern_id{self.steps}else{self.bank[c.pattern].steps});
                        let mut clips=self.clips.clone();
                        if pos.x>=r.left()+80.0 && response.secondary_clicked(){if let Some(i)=hit(step,track){clips.remove(i);self.commit_clips(clips.clone());}}
                        else if pos.x>=r.left()+80.0 && response.clicked() && clips.len()<128 && hit(step,track).is_none(){clips.push(Clip{pattern:self.pattern_id,start:step/self.playlist_snap*self.playlist_snap,track});self.commit_clips(clips.clone());}
                        else if response.drag_started(){let (s,t)=locate(pos-response.drag_delta());if let Some(i)=hit(s,t){self.clip_drag=Some((i,clips[i]));}}
                        if response.dragged(){if let Some((i,c))=self.clip_drag{if i<clips.len(){let snap=self.playlist_snap as i32;let dx=(response.drag_delta().x/w/snap as f32).round() as i32*snap;let dy=(response.drag_delta().y/h).round() as i32;clips[i].start=(c.start as i32+dx).clamp(0,4095-(4095%snap)) as usize;clips[i].track=(c.track as i32+dy).clamp(0,127) as usize;if clips!=self.clips{self.commit_clips(clips);}}}}
                    }
                    if response.drag_stopped(){self.clip_drag=None;}
                });
            });
        let mut open=self.piano_open;
        if open&&!self.piano_docked {
            let mut window=egui::Window::new("Piano Roll").open(&mut open).default_size([1100.0,680.0]).resizable(true).min_width(420.0);
            if self.piano_max{let rect=ctx.available_rect().shrink(8.0);window=window.fixed_pos(rect.min).fixed_size(rect.size()).movable(false).resizable(false);}
            window.show(ctx,|ui|{self.piano_ui(ui);});
        }
        self.piano_open=open;
        ctx.request_repaint_after(std::time::Duration::from_millis(if self.low_performance||self.reduced_motion{if self.meter.step.load(Ordering::Relaxed)==0{500}else{150}}else if self.meter.step.load(Ordering::Relaxed)==0{250}else{33}));
    }
}
fn audio(rx: Consumer<Command>, retired: Producer<Retired>, meter: Arc<Meter>, preferences:&AudioPreferences) -> Result<cpal::Stream, Box<dyn std::error::Error>> {
    let host=cpal::default_host();
    let device=if preferences.device.is_empty(){host.default_output_device()}else{host.output_devices()?.find(|d|d.name().ok().as_deref()==Some(preferences.device.as_str()))}.ok_or("No audio output device")?;
    let supported=if preferences.rate==0{device.default_output_config()?}else{device.supported_output_configs()?.find(|c|c.channels()>=2&&matches!(c.sample_format(),cpal::SampleFormat::F32|cpal::SampleFormat::I16|cpal::SampleFormat::U16)&&c.min_sample_rate().0<=preferences.rate&&c.max_sample_rate().0>=preferences.rate).ok_or("Unsupported sample rate")?.with_sample_rate(cpal::SampleRate(preferences.rate))};
    let mut config=supported.config();
    if preferences.buffer!=0{if let cpal::SupportedBufferSize::Range{min,max}=supported.buffer_size(){if preferences.buffer<*min||preferences.buffer>*max{return Err("Unsupported buffer size".into());}}config.buffer_size=cpal::BufferSize::Fixed(preferences.buffer);}
    meter.rate.store(config.sample_rate.0,Ordering::Relaxed);
    meter.rate.store(config.sample_rate.0,Ordering::Relaxed);
    let stream=match supported.sample_format() {
        cpal::SampleFormat::F32=>output::<f32>(&device,&config,rx,retired,meter)?,
        cpal::SampleFormat::I16=>output::<i16>(&device,&config,rx,retired,meter)?,
        cpal::SampleFormat::U16=>output::<u16>(&device,&config,rx,retired,meter)?,
        f=>return Err(format!("Unsupported format {f:?}").into()),
    };
    stream.play()?; Ok(stream)
}
fn output<T: cpal::SizedSample + cpal::FromSample<f32>>(device:&cpal::Device,config:&cpal::StreamConfig,mut rx:Consumer<Command>,mut retired:Producer<Retired>,meter:Arc<Meter>)->Result<cpal::Stream,cpal::BuildStreamError>{
    let mut engine=Box::new(Engine::new(config.sample_rate.0,120.0));
        engine.enable_parameter_smoothing(true);
    engine.stop();
    let channels=config.channels as usize;
    let rate=config.sample_rate.0 as f64;
    let mut smoothed=0.0_f32;
    let mut preview:Option<Sample>=None;
    let mut preview_pos=0.0_f64;
    let error_meter=meter.clone();
    device.build_output_stream(config,move |data:&mut [T],_|{
        meter.callback_frames.store((data.len()/channels) as u32,Ordering::Relaxed);
        let started=std::time::Instant::now();
        for _ in 0..64 {
            if retired.is_full() { break; }
            let Ok(cmd)=rx.pop() else { break; };
            match cmd {
                Command::BrowserPreview(sample)=>{if let Some(old)=preview.replace(sample){let _=retired.push(Retired::Sample(old));}preview_pos=0.0;},
                Command::StopBrowserPreview=>{if let Some(old)=preview.take(){let _=retired.push(Retired::Sample(old));}},
                Command::Restore(next)=>{let old=std::mem::replace(&mut engine,next);let _=retired.push(Retired::Engine(old));},
                Command::Synth(c,s)=>{engine.set_synth(c,s);}, Command::Effect(b,s,f,p)=>{if let Some(old)=engine.swap_fx(b,s,f,p){let _=retired.push(Retired::Effect(old));}}, Command::SendPre(i,j,v)=>{engine.set_send_pre(i,j,v);},Command::SoloSafe(i,v)=>{engine.set_solo_safe(i,v);},Command::Send(i,j,g)=>{engine.set_send(i,j,g);},Command::Direct(i,v)=>{engine.set_direct(i,v);},Command::Route(c,b)=>{engine.route(c,b);}, Command::MixerBatch(batch)=>{engine.set_mixer_batch(batch);}, Command::Mixer(b,s)=>{engine.set_mixer(b,s);}, Command::Store(i,p)=>{engine.store_pattern(i,*p);}, Command::SelectPattern(i)=>{engine.select_pattern(i);}, Command::Arrangement(c)=>{engine.set_arrangement(c);}, Command::Song(v)=>engine.set_song(v),
                Command::Active(c,v)=>{if let Some(old)=engine.set_channel_active(c,v){let _=retired.push(Retired::Sample(old));}},
                Command::Steps(n)=>{engine.set_steps(n);},
                Command::Mute(c,v)=>engine.set_mute(c,v), Command::Solo(c,v)=>engine.set_solo(c,v),
                Command::LiveOn(c,k,v)=>{engine.note_on(c,k,v,3600.0);},Command::LiveOff(c,k)=>{engine.note_off(c,k);},Command::Notes(c,n)=>{engine.set_notes(c,n);}, Command::Audition(c,k,v)=>{engine.note_on(c,k,v,0.25);}, Command::Sampler(c,v)=>{engine.set_sampler(c,v);}, Command::Preview(c)=>{engine.preview(c);}, Command::Pitch(c,v)=>{engine.set_pitch(c,v);},
                Command::Play=>engine.play(), Command::Stop=>engine.stop(), Command::Loop(v)=>engine.set_loop(v),
                Command::Bpm(v)=>{engine.set_bpm(v);}, Command::Step(c,s,v)=>{engine.set_step(c,s,v);},
                Command::Gain(c,v)=>{engine.set_gain(c,v);}, Command::Pan(c,v)=>{engine.set_pan(c,v);},
                Command::Load(c,s)=>{if let Some(old)=engine.set_sample(c,s){let _=retired.push(Retired::Sample(old));}}
            }
        }
        let mut peak = [0.0_f32; 2];
        let mut scratch=[[0.0_f32;2];128];
        for block in data.chunks_mut(channels*128) {
            let count=block.len().div_ceil(channels);
            engine.render_block(&mut scratch[..count]);
            for (frame,[mut l,mut r]) in block.chunks_mut(channels).zip(scratch[..count].iter().copied()) {
            if let Some(sample)=preview.as_ref(){if let Some([a,b])=sample.frame(preview_pos){l=(l+a*0.35).clamp(-1.0,1.0);r=(r+b*0.35).clamp(-1.0,1.0);preview_pos+=sample.rate as f64/rate;}}
            if preview.as_ref().is_some_and(|sample|preview_pos>=sample.frames.len() as f64)&&!retired.is_full(){if let Some(old)=preview.take(){let _=retired.push(Retired::Sample(old));}}
            peak[0]=peak[0].max(l.abs()); peak[1]=peak[1].max(r.abs());
            for (i,x) in frame.iter_mut().enumerate() { *x=T::from_sample(if channels==1 {(l+r)*0.5} else if i==0 {l} else if i==1 {r} else {0.0}); }
            }
        }
        for (i,p) in engine.take_peaks().into_iter().enumerate(){for k in 0..2{meter.buses[i][k].store(p[k].to_bits(),Ordering::Relaxed);}}
        meter.left.store(peak[0].to_bits(), Ordering::Relaxed);
        meter.right.store(peak[1].to_bits(), Ordering::Relaxed);
        meter.step.store(engine.current_step().map_or(0, |s| s as u32 + 1), Ordering::Relaxed);
        let frames=data.len()/channels;if frames>0{let load=callback_load(started.elapsed().as_secs_f64(),frames,rate);if load>100.0{meter.deadline_overruns.fetch_add(1,Ordering::Relaxed);}meter.peak_load.fetch_max(load.max(0.0).to_bits(),Ordering::Relaxed);smoothed=smoothed*0.9+load*0.1;meter.dsp_load.store(smoothed.to_bits(),Ordering::Relaxed);}
    },move |err|{error_meter.driver_errors.fetch_add(1,Ordering::Relaxed);eprintln!("Audio error: {err}");},None)
}

fn waveform(s:&Sample)->Vec<f32>{
    let chunk=(s.frames.len()/256).max(1);
    s.frames.chunks(chunk).map(|c|c.iter().fold(0.0_f32,|p,f|p.max(f[0].abs()).max(f[1].abs()))).collect()
}
fn drum(kind:usize)->Sample {
    let rate=48000;
    let length=[0.35,0.22,0.09,0.25][kind];
    let mut seed=123456789_u32;
    let mut phase=0.0_f32;
    let mut previous=0.0_f32;
    let frames=(0..(length*rate as f32) as usize).map(|i|{
        let t=i as f32/rate as f32;
        seed=seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let noise=(seed as f64/u32::MAX as f64*2.0-1.0) as f32;
        let high=(noise-previous)*0.5; previous=noise;
        phase+=std::f32::consts::TAU*(45.0+110.0*(-t*35.0).exp())/rate as f32;
        let x=match kind {
            0=>phase.sin()*(-t*15.0).exp(),
            1=>(noise*0.75+(t*180.0*std::f32::consts::TAU).sin()*0.25)*(-t*23.0).exp(),
            2=>high*(-t*65.0).exp(),
            _=>high*(0.6*(-t*20.0).exp()+0.4*(-((t-0.018).abs())*160.0).exp()),
        };
        let fade=(t*1000.0).min(1.0)*((length-t)*200.0).clamp(0.0,1.0);
        [x*fade*0.85;2]
    }).collect();
    Sample{frames,rate}
}

fn knob(ui:&mut egui::Ui,value:&mut f32,min:f32,max:f32,label:&str)->bool {
    let (rect,response)=ui.allocate_exact_size(egui::vec2(48.0,52.0),egui::Sense::drag());
    let old=*value;
    if response.dragged() { *value=(*value-ui.input(|i|i.pointer.delta().y)*(max-min)/150.0).clamp(min,max); }
    let center=rect.center_top()+egui::vec2(0.0,17.0);
    let angle=std::f32::consts::PI*(0.75+1.5*(*value-min)/(max-min));
    let painter=ui.painter();
    painter.circle_filled(center,14.0,egui::Color32::from_gray(65));
    painter.line_segment([center,center+egui::vec2(angle.cos(),angle.sin())*11.0],egui::Stroke::new(2.0,egui::Color32::from_rgb(90,190,160)));
    painter.text(rect.center_bottom(),egui::Align2::CENTER_BOTTOM,format!("{label} {:.2}",*value),egui::FontId::proportional(10.0),egui::Color32::LIGHT_GRAY);
    *value!=old
}

type BrowserCache=std::collections::HashMap<std::path::PathBuf,std::sync::Arc<Vec<(std::path::PathBuf,String,String,bool)>>>;
fn browser_tree(ui:&mut egui::Ui,root:&std::path::Path,search:&str,depth:usize,load:&mut Option<std::path::PathBuf>,preview:&mut Option<std::path::PathBuf>,cache:&mut BrowserCache){
 if depth>16{return;}
 if !cache.contains_key(root){
 if cache.len()>=128{if let Some(key)=cache.keys().next().cloned(){cache.remove(&key);}}
 let Ok(entries)=std::fs::read_dir(root) else {ui.weak("Folder unavailable");return;};
 let mut rows:Vec<_>=entries.filter_map(Result::ok).filter_map(|e|{let kind=e.file_type().ok()?;let path=e.path();if !kind.is_dir()&&!(kind.is_file()&&path.extension().is_some_and(|x|["wav","mp3","flac","ogg","aac","m4a","mp4"].iter().any(|ext|x.eq_ignore_ascii_case(ext)))){return None;}let name=e.file_name().to_string_lossy().into_owned();let lower=name.to_lowercase();Some((path,name,lower,kind.is_dir()))}).take(2000).collect();
 rows.sort_by(|a,b|(!a.3,&a.2).cmp(&(!b.3,&b.2)));cache.insert(root.to_owned(),std::sync::Arc::new(rows));
 }
 let rows=cache[root].clone();
 for (path,name,lower,dir) in rows.iter().filter(|row|row.3||row.2.contains(search)){
 if *dir{egui::CollapsingHeader::new(format!("▸ {name}")).default_open(!search.is_empty() && depth<2).id_salt(path).show(ui,|ui|browser_tree(ui,path,search,depth+1,load,preview,cache));}
 else if lower.contains(search){let response=ui.add(egui::Label::new(format!("♪ {name}")).sense(egui::Sense::click_and_drag()));if response.clicked(){*preview=Some(path.clone());}if response.double_clicked(){*preview=None;*load=Some(path.clone());}if response.drag_started(){response.dnd_set_drag_payload(path.clone());}response.context_menu(|ui|{if ui.button("Preview audio").clicked(){*preview=Some(path.clone());ui.close_menu();}if ui.button("Load into selected channel").clicked(){*load=Some(path.clone());ui.close_menu();}});}
 }
}


fn recovery_path()->std::path::PathBuf{std::env::temp_dir().join("FLRust-untitled-recovery.flrust")}

fn move_group(original:&[PianoNote],indices:&[usize],dx:i32,dy:i32,steps:usize)->Vec<PianoNote>{let mut out=original.to_vec();let mut x=dx;let mut y=dy;for &i in indices{if let Some(n)=original.get(i){x=x.clamp(-(n.step as i32),steps.saturating_sub(n.step+n.length) as i32);y=y.clamp(21-n.key as i32,108-n.key as i32);}}for &i in indices{if let Some(n)=out.get_mut(i){n.step=(n.step as i32+x) as usize;n.key=(n.key as i32+y) as u8;}}out}
#[cfg(test)] mod editing_tests{use super::*;#[test]fn group_preserves_intervals(){let notes=[PianoNote{key:60,step:2,length:1,velocity:0.8},PianoNote{key:64,step:6,length:2,velocity:0.7}];let moved=move_group(&notes,&[0,1],99,99,16);assert_eq!(moved[1].step,14);assert_eq!(moved[1].step-moved[0].step,4);assert_eq!(moved[1].key,108);assert_eq!(moved[1].key-moved[0].key,4);}}

fn callback_load(seconds:f64,frames:usize,rate:f64)->f32{if frames==0||rate<=0.0{return 0.0;} (seconds*rate/frames as f64*100.0) as f32}
#[cfg(test)] mod resource_tests{use super::callback_load;#[test]fn callback_budget(){assert!((callback_load(0.005,480,48000.0)-50.0).abs()<0.001);assert_eq!(callback_load(0.0,0,48000.0),0.0);assert!(callback_load(0.02,480,48000.0)>100.0);}}

fn default_midi_route()->[usize;16]{std::array::from_fn(|i|i)}

fn midi_record_grid(start:usize,duration_us:u64,bpm:f64,offset_ms:f32,steps:usize)->(usize,usize){let step_us=15_000_000.0/bpm.clamp(20.0,300.0);let shift=(offset_ms as f64*1000.0/step_us).round() as usize;let start=start.saturating_sub(shift).min(steps.saturating_sub(1));let length=((duration_us as f64/step_us).round() as usize).max(1).min(steps.saturating_sub(start));(start,length)}
#[cfg(test)]mod midi_timing_tests{use super::midi_record_grid;#[test]fn duration_and_offset(){assert_eq!(midi_record_grid(4,250000,120.0,125.0,16),(3,2));assert_eq!(midi_record_grid(15,1000000,120.0,0.0,16),(15,1));}}

fn in_scale(key:u8,root:usize,mode:usize)->bool{let pitch=(key as usize+12-root%12)%12;match mode{1=>[0,2,4,5,7,9,11].contains(&pitch),2=>[0,2,3,5,7,8,10].contains(&pitch),_=>true}}
fn quantize_step(step:usize,length:usize,steps:usize,grid:usize)->usize{let grid=grid.max(1);((step+grid/2)/grid*grid).min(steps.saturating_sub(length))}
#[cfg(test)]mod piano_tools_tests{use super::*;#[test]fn scales(){assert!(in_scale(60,0,1));assert!(!in_scale(61,0,1));assert!(in_scale(63,0,2));}#[test]fn quantize_bounds(){assert_eq!(quantize_step(7,2,16,4),8);assert_eq!(quantize_step(15,2,16,4),14);}}

fn mixer_fader(ui:&mut egui::Ui,db:&mut f32,height:f32)->(bool,bool) {
 let (r,response)=ui.allocate_exact_size(egui::vec2(24.0,height),egui::Sense::click_and_drag());let old=*db;
 if response.double_clicked(){*db=0.0;}else if (response.clicked()||response.dragged())&&let Some(pos)=response.interact_pointer_pos(){*db=(-60.0+66.0*((r.bottom()-pos.y)/r.height()).clamp(0.0,1.0)).clamp(-60.0,6.0);}
 let p=ui.painter();p.rect_filled(r,3.0,egui::Color32::from_gray(25));p.line_segment([r.center_top(),r.center_bottom()],egui::Stroke::new(3.0,egui::Color32::from_gray(12)));let y=r.bottom()-((*db+60.0)/66.0).clamp(0.0,1.0)*r.height();let cap=egui::Rect::from_center_size(egui::pos2(r.center().x,y),egui::vec2(22.0,12.0));p.rect_filled(cap,2.0,egui::Color32::from_gray(145));p.line_segment([cap.left_center(),cap.right_center()],egui::Stroke::new(1.0,egui::Color32::WHITE));let merge=response.dragged()&&!response.drag_started();response.on_hover_text(format!("{:.1} dB · double click to reset",*db));(old!=*db,merge)
}

fn step_pad(ui:&mut egui::Ui,active:bool,playing:bool,color:egui::Color32,compact:bool)->egui::Response{
 let (r,response)=ui.allocate_exact_size(egui::vec2(if compact{13.0}else{20.0},if compact{18.0}else{23.0}),egui::Sense::click());
 if ui.is_rect_visible(r){let p=ui.painter();p.rect_filled(r,3.0,color);p.rect_filled(egui::Rect::from_min_size(r.min+egui::vec2(2.0,2.0),egui::vec2(r.width()-4.0,3.0)),1.0,if active||playing{egui::Color32::GOLD}else{egui::Color32::from_gray(100)});if response.hovered(){p.rect_stroke(r,3.0,egui::Stroke::new(1.0,egui::Color32::LIGHT_GRAY),egui::StrokeKind::Inside);}}
 response
}

fn apply_workspace_theme(ctx:&egui::Context,theme:usize){
 ui::apply_theme(ctx);if theme==0{return;}let mut style=(*ctx.style()).clone();let (panel,window,accent)=if theme==1{([20,24,34],[29,35,49],[89,125,190])}else{([39,43,48],[51,57,63],[100,150,130])};let color=|c:[u8;3]|egui::Color32::from_rgb(c[0],c[1],c[2]);style.visuals.panel_fill=color(panel);style.visuals.window_fill=color(window);style.visuals.selection.bg_fill=color(accent);style.visuals.widgets.active.bg_fill=color(accent);ctx.set_style(style);
}



#[derive(Clone,Default,serde::Serialize,serde::Deserialize)]
struct AudioPreferences {device:String,rate:u32,buffer:u32}

fn open_audio(p:&AudioPreferences,meter:Arc<Meter>)->Result<(Producer<Command>,Consumer<Retired>,cpal::Stream),Box<dyn std::error::Error>>{
 let (tx,rx)=RingBuffer::new(256);let (retire,retired)=RingBuffer::new(256);let stream=audio(rx,retire,meter,p)?;Ok((tx,retired,stream))
}
fn routing_cable(ui:&mut egui::Ui){
 let (r,_)=ui.allocate_exact_size(egui::vec2(34.0,20.0),egui::Sense::hover());let p=ui.painter();let c=egui::Color32::from_rgb(143,190,75);let y=r.center().y;p.line_segment([egui::pos2(r.left(),y),egui::pos2(r.right()-5.0,y)],egui::Stroke::new(2.0,c));p.add(egui::Shape::convex_polygon(vec![egui::pos2(r.right(),y),egui::pos2(r.right()-7.0,y-4.0),egui::pos2(r.right()-7.0,y+4.0)],c,egui::Stroke::NONE));
}

fn default_shortcuts()->[usize;4]{[4,5,6,8]}
fn shortcut_key(i:usize)->egui::Key{[egui::Key::F1,egui::Key::F2,egui::Key::F3,egui::Key::F4,egui::Key::F5,egui::Key::F6,egui::Key::F7,egui::Key::F8,egui::Key::F9,egui::Key::F10,egui::Key::F11,egui::Key::F12][i.min(11)]}

fn restore_sends(engine:&mut Engine,p:&ProjectFile)->Result<(),String>{
 if (!p.sends.is_empty()&&p.sends.len()!=32)||(!p.direct.is_empty()&&p.direct.len()!=32){return Err("Invalid mixer graph".into());}
 for (i,row) in p.sends.iter().enumerate(){for (j,&g) in row.iter().enumerate(){if g!=0.0&&!engine.set_send(i,j,g){return Err("Invalid mixer graph".into());}}}
 for (i,&v) in p.direct.iter().enumerate(){engine.set_direct(i,v);}for i in 0..32{engine.set_solo_safe(i,p.solo_safe.get(i).copied().unwrap_or(false));for j in 0..32{if i!=j{engine.set_send_pre(i,j,p.pre_masks.get(i).copied().unwrap_or(0)&(1u32<<j)!=0);}}}Ok(())
}
impl Studio{
 fn send_controls(&mut self,ui:&mut egui::Ui){
 let ru=self.russian;let from=self.mixer_selected;if from>=32{return;}
 ui.collapsing(tr(ru,"Mixer sends","Посылы микшера"),|ui|{
 ui.horizontal(|ui|{ui.label(tr(ru,"Name","Название"));let old=self.bus_names[from].clone();if ui.text_edit_singleline(&mut self.bus_names[from]).changed(){self.record_routing(RoutingEdit::Name(from,old,self.bus_names[from].clone()));}let old=self.bus_colors[from];if ui.color_edit_button_srgb(&mut self.bus_colors[from]).changed(){self.record_routing(RoutingEdit::Color(from,old,self.bus_colors[from]));}});
 ui.horizontal(|ui|{ui.label(tr(ru,"Fader group","Группа фейдеров"));let old=self.bus_groups[from];if ui.add(egui::DragValue::new(&mut self.bus_groups[from]).range(0..=8)).changed(){self.record_routing(RoutingEdit::Group(from,old,self.bus_groups[from]));}if ui.add_enabled(!self.routing_undo.is_empty(),egui::Button::new(tr(ru,"Undo routing","Отменить маршрут"))).clicked(){self.routing_history(false);}if ui.add_enabled(!self.routing_redo.is_empty(),egui::Button::new(tr(ru,"Redo routing","Повторить маршрут"))).clicked(){self.routing_history(true);}});
 self.routing_graph(ui,from);
 let mut safe=self.solo_safe[from];if ui.checkbox(&mut safe,tr(ru,"Solo safe","Защита от Solo")).changed()&&self.send(Command::SoloSafe(from,safe)){self.record_routing(RoutingEdit::Safe(from,self.solo_safe[from],safe));self.solo_safe[from]=safe;}
 let mut direct=self.direct[from];if ui.checkbox(&mut direct,tr(ru,"Direct to Master","Выход на мастер")).changed()&&self.send(Command::Direct(from,direct)){self.record_routing(RoutingEdit::Direct(from,self.direct[from],direct));self.direct[from]=direct;}
 egui::ScrollArea::vertical().id_salt("send_controls").max_height(120.0).show(ui,|ui|{
 for to in 0..32{if to==from{continue;}ui.horizontal(|ui|{
 let old=self.sends[from][to];let mut gain=old;let mut enabled=old>0.0;
 if ui.checkbox(&mut enabled,format!("{} {}",tr(ru,"Insert","Канал"),to+1)).changed(){gain=if enabled{1.0}else{0.0};}
 let mut merge=false;if enabled{routing_cable(ui);merge=send_knob(ui,&mut gain).0;let mut pre=self.pre_masks[from]&(1u32<<to)!=0;if ui.checkbox(&mut pre,"Pre").on_hover_text(tr(ru,"Pre-fader send","Посыл до фейдера")).changed()&&self.send(Command::SendPre(from,to,pre)){self.record_routing(RoutingEdit::Pre(from,to,!pre,pre));if pre{self.pre_masks[from]|=1u32<<to;}else{self.pre_masks[from]&=!(1u32<<to);}}}
 if gain!=old{let mut seen=0u32;let mut pending=1u32<<to;while pending!=0{let k=pending.trailing_zeros() as usize;pending&=pending-1;if seen&(1u32<<k)!=0{continue;}seen|=1u32<<k;for j in 0..32{if self.sends[k][j]>0.0&&seen&(1u32<<j)==0{pending|=1u32<<j;}}}
 if gain>0.0&&seen&(1u32<<from)!=0{self.status=tr(ru,"Routing cycle rejected","Циклическое соединение отклонено").into();}else if self.send(Command::Send(from,to,gain)){if !merge||!merge_send_edit(&mut self.routing_undo,from,to,old,gain){self.record_routing(RoutingEdit::Send(from,to,old,gain));}self.routing_redo.clear();self.sends[from][to]=gain;}
 }
 });}
 });});
 }
}

fn send_knob(ui:&mut egui::Ui,gain:&mut f32)->(bool,bool){
 let (r,response)=ui.allocate_exact_size(egui::vec2(34.0,34.0),egui::Sense::click_and_drag());
 if response.dragged(){*gain=(*gain-ui.input(|i|i.pointer.delta().y)*0.008).clamp(0.0,1.0);}
 if response.double_clicked(){*gain=1.0;}
 let p=ui.painter();let c=r.center();p.circle_filled(c,14.0,ui.visuals().widgets.inactive.bg_fill);p.circle_stroke(c,14.0,egui::Stroke::new(1.0,ui.visuals().widgets.inactive.fg_stroke.color));
 let angle=std::f32::consts::PI*(0.75+1.5**gain);p.line_segment([c,c+egui::vec2(angle.cos(),angle.sin())*11.0],egui::Stroke::new(2.0,egui::Color32::LIGHT_GREEN));let state=(response.dragged()&&!response.drag_started(),response.drag_stopped());response.on_hover_text(format!("{:.0}%",*gain*100.0));state
}
impl Studio{
 fn routing_graph(&mut self,ui:&mut egui::Ui,from:usize){
 egui::ScrollArea::horizontal().id_salt("send_graph").show(ui,|ui|{
 let (r,_)=ui.allocate_exact_size(egui::vec2(32.0*34.0,76.0),egui::Sense::hover());
 let source=egui::pos2(r.left()+from as f32*34.0+17.0,r.top()+16.0);
 for to in 0..32{let pos=egui::pos2(r.left()+to as f32*34.0+17.0,r.bottom()-14.0);let gain=self.sends[from][to];let color=if gain>0.0{egui::Color32::LIGHT_GREEN}else{ui.visuals().weak_text_color()};
 if gain>0.0{ui.painter().line_segment([source,egui::pos2(source.x,r.center().y)],egui::Stroke::new(1.5,color));ui.painter().line_segment([egui::pos2(source.x,r.center().y),egui::pos2(pos.x,r.center().y)],egui::Stroke::new(1.5,color));ui.painter().line_segment([egui::pos2(pos.x,r.center().y),pos],egui::Stroke::new(1.5,color));}
 let hit=egui::Rect::from_center_size(pos,egui::vec2(28.0,26.0));let response=ui.interact(hit,ui.id().with(("send_node",to)),egui::Sense::click());ui.painter().circle_stroke(pos,10.0,egui::Stroke::new(1.5,color));ui.painter().text(pos,egui::Align2::CENTER_CENTER,format!("{}",to+1),egui::FontId::proportional(10.0),color);
 if to!=from&&response.clicked(){let next=if gain>0.0{0.0}else{1.0};let mut pending=1u32<<to;let mut seen=0u32;while pending!=0{let k=pending.trailing_zeros() as usize;pending&=pending-1;if seen&(1u32<<k)!=0{continue;}seen|=1u32<<k;for j in 0..32{if self.sends[k][j]>0.0&&seen&(1u32<<j)==0{pending|=1u32<<j;}}}if next>0.0&&seen&(1u32<<from)!=0{self.status=tr(self.russian,"Routing cycle rejected","Циклическое соединение отклонено").into();}else if self.send(Command::Send(from,to,next)){self.record_routing(RoutingEdit::Send(from,to,gain,next));self.sends[from][to]=next;}}
 }
 ui.painter().circle_filled(source,6.0,egui::Color32::LIGHT_GREEN);
 });
 }
}

#[derive(Clone)]
enum RoutingEdit{Batch(usize,[Option<MixerStrip>;33],[Option<MixerStrip>;33]),Notes(usize,usize,Vec<PianoNote>,Vec<PianoNote>),Name(usize,String,String),Color(usize,[u8;3],[u8;3]),Group(usize,u8,u8),Pre(usize,usize,bool,bool),Safe(usize,bool,bool),Send(usize,usize,f32,f32),Direct(usize,bool,bool)}
impl Studio{
 fn record_routing(&mut self,e:RoutingEdit){if self.routing_undo.len()>=256{self.routing_undo.remove(0);}self.routing_undo.push(e);self.routing_redo.clear();}
 fn routing_history(&mut self,redo:bool){
 let edit=if redo{self.routing_redo.last()}else{self.routing_undo.last()}.cloned();let Some(e)=edit else{return;};
 let ok=match e.clone(){RoutingEdit::Batch(_,old,new)=>{let batch=if redo{new}else{old};if self.send(Command::MixerBatch(batch)){for (i,v) in batch.into_iter().enumerate(){if let Some(v)=v{self.mixer[i]=v;}}true}else{false}},RoutingEdit::Notes(id,ch,old,new)=>{if id!=self.pattern_id{self.status="Select the edited pattern before undo/redo".into();false}else{let notes=if redo{new}else{old};let mut packed=[None;128];for (i,n) in notes.iter().take(128).enumerate(){packed[i]=Some(*n);}if self.send(Command::Notes(ch,packed)){self.notes[ch]=notes;self.note_selected=None;true}else{false}}},RoutingEdit::Name(i,old,new)=>{self.bus_names[i]=if redo{new}else{old};true},RoutingEdit::Color(i,old,new)=>{self.bus_colors[i]=if redo{new}else{old};true},RoutingEdit::Group(i,old,new)=>{self.bus_groups[i]=if redo{new}else{old};true},RoutingEdit::Pre(i,j,old,new)=>{let v=if redo{new}else{old};if self.send(Command::SendPre(i,j,v)){if v{self.pre_masks[i]|=1u32<<j;}else{self.pre_masks[i]&=!(1u32<<j);}true}else{false}},RoutingEdit::Safe(i,old,new)=>{let v=if redo{new}else{old};if self.send(Command::SoloSafe(i,v)){self.solo_safe[i]=v;true}else{false}},RoutingEdit::Send(i,j,old,new)=>{let v=if redo{new}else{old};if self.send(Command::Send(i,j,v)){self.sends[i][j]=v;true}else{false}},RoutingEdit::Direct(i,old,new)=>{let v=if redo{new}else{old};if self.send(Command::Direct(i,v)){self.direct[i]=v;true}else{false}}};
 if ok{if redo{self.routing_redo.pop();self.routing_undo.push(e);}else{self.routing_undo.pop();self.routing_redo.push(e);}}
 }
}

fn merge_send_edit(history:&mut [RoutingEdit],from:usize,to:usize,old:f32,new:f32)->bool{
 if let Some(RoutingEdit::Send(i,j,_,last))=history.last_mut(){if *i==from&&*j==to&&*last==old{*last=new;return true;}}false
}
#[cfg(test)]
mod routing_history_tests{
 use super::*;
 #[test]fn continuous_send_drag_preserves_original_value(){let mut h=vec![RoutingEdit::Send(0,1,0.2,0.3)];assert!(merge_send_edit(&mut h,0,1,0.3,0.8));assert!(matches!(&h[0],RoutingEdit::Send(0,1,a,b) if *a==0.2&&*b==0.8));assert!(!merge_send_edit(&mut h,0,2,0.8,0.9));}
}

fn group_batch(mixer:&[MixerStrip;33],groups:&[u8;32],bus:usize,strip:MixerStrip)->[Option<MixerStrip>;33]{
 let mut batch=[None;33];batch[bus]=Some(strip);let old=mixer[bus].gain;
 if bus<32&&groups[bus]!=0&&old!=strip.gain{for i in 0..32{if i!=bus&&groups[i]==groups[bus]{let mut v=mixer[i];v.gain=if old>0.0001{(v.gain*strip.gain/old).clamp(0.0,2.0)}else{strip.gain};batch[i]=Some(v);}}}batch
}
#[cfg(test)]mod mixer_batch_tests{use super::*;#[test]fn linked_group_batch_excludes_other_channels(){let m=[MixerStrip::default();33];let mut g=[0;32];g[0]=1;g[2]=1;let mut v=m[0];v.gain=0.5;let b=group_batch(&m,&g,0,v);assert_eq!(b[0].unwrap().gain,0.5);assert!(b[2].is_some());assert!(b[1].is_none());assert!(b[32].is_none());}}
