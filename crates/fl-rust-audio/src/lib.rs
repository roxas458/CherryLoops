pub mod effects;
pub mod synth;
pub mod sampler;
pub mod audio_clip;
use sampler::Sample;
#[derive(Clone,Copy,Debug,serde::Serialize,serde::Deserialize)]
pub struct SamplerSettings {
 pub attack:f32, pub decay:f32, pub sustain:f32, pub release:f32,
 pub start:f32, pub end:f32, pub loop_start:f32, pub loop_end:f32, pub reverse:bool, pub looping:bool,
}
impl Default for SamplerSettings {
 fn default()->Self { Self{attack:0.0,decay:0.0,sustain:1.0,release:0.0,start:0.0,end:1.0,loop_start:0.0,loop_end:1.0,reverse:false,looping:false} }
}
impl SamplerSettings {
 pub fn valid(self)->bool {
 [self.attack,self.decay,self.release].iter().all(|v|(0.0..=5.0).contains(v)) &&
 (0.0..=1.0).contains(&self.sustain) && self.start>=0.0 && self.end<=1.0 && self.start<self.end && self.loop_start>=0.0 && self.loop_end<=1.0 && self.loop_start<self.loop_end
 }
 fn level(self,age:f64,remaining:f64)->f32 {
 let a=self.attack as f64; let d=self.decay as f64;
 let level=if age<a {age/a} else if age<a+d {1.0-(1.0-self.sustain as f64)*(age-a)/d} else {self.sustain as f64};
 let release=if self.release>0.0 && !self.looping {(remaining/self.release as f64).clamp(0.0,1.0)} else {1.0};
 (level*release) as f32
 }
}
#[derive(Clone,Copy,Debug,PartialEq,serde::Serialize,serde::Deserialize)]
pub struct PianoNote { pub key:u8, pub step:usize, pub length:usize, pub velocity:f32 }
#[derive(Clone,Copy)]
struct NoteVoice { osc:synth::Osc, ch:usize,key:u8,phase:f64,pos:f64,age:f64,velocity:f32,remaining:f64,release:Option<(f64,f32)> }
#[derive(Clone,Copy)]
pub struct Pattern {pub steps:usize,pub triggers:[[bool;64];32],pub notes:[[Option<PianoNote>;128];32]}
impl Default for Pattern {fn default()->Self{Self{steps:16,triggers:[[false;64];32],notes:[[None;128];32]}}}
#[derive(Clone,Copy,Debug,PartialEq,serde::Serialize,serde::Deserialize)]
pub struct Clip {pub pattern:usize,pub start:usize,pub track:usize}
#[derive(Clone,Copy,Debug,serde::Serialize,serde::Deserialize)]
pub struct MixerStrip {pub gain:f32,pub pan:f32,pub mute:bool,pub solo:bool,pub eq:[f32;3],pub eq_enabled:bool}
impl Default for MixerStrip {fn default()->Self{Self{gain:1.0,pan:0.0,mute:false,solo:false,eq:[0.0;3],eq_enabled:false}}}
pub struct Engine {
    tempo_map:Vec<(usize,f64)>,base_bpm:f64,
    synths:[Option<synth::Synth>;32],last_pitch:[f64;32],
    fx:[[effects::Fx;10];33], processors:Vec<effects::Processor>,
    pre_masks:[u32;32],solo_safe:[bool;32],direct:[bool;32],sends:[[f32;32];32], send_order:[usize;32], send_masks:[u32;32],
    smooth_gain:[f32;33],smooth_pan:[f32;33],smooth_coeff:f32,smoothing:bool,
    dsp_levels:[u32;32],dsp_level_count:usize,smooth_eq:[[f32;3];33],smooth_sends:[[f32;32];32],
    eq_coeff:[f32;2],eq_gain:[[f32;3];33],
    routing:[usize;32], mixer:[MixerStrip;33], filters:[[[f32;2];2];33], peaks:[[f32;2];33],
    arrangement: [Option<Clip>;128],
    audio_clips: Vec<audio_clip::LoadedClip>,
    patterns: Box<[Pattern]>,
    song:bool,
    last_song_step:Option<usize>,
    notes: [[Option<PianoNote>;128];32],
    poly: [Option<NoteVoice>;64],
    sample_rate: f64,
    beat: f64,
    bpm: f64,
    playing: bool,
    looping: bool,
    last_step: Option<usize>,
    pattern: [[bool; 64]; 32],
    active: [bool; 32],
    muted: [bool; 32],
    solo: [bool; 32],
    steps: usize,
    voices: [Voice; 32],
}
struct Voice {
    phase: f64,
    envelope: f64,
    frequency: f64,
    gain: f32,
    pan: f32,
    sample: Option<Sample>,
    position: Option<f64>,
    pitch: f64,
    settings: SamplerSettings,
    age: f64,
    smooth_gain:f32,
}
impl Engine {
    pub fn new(sample_rate: u32, bpm: f64) -> Self {
        assert!(sample_rate > 0 && bpm.is_finite() && (20.0..=300.0).contains(&bpm));
        let mut pattern = [[false; 64]; 32];
        for step in [0, 4, 8, 12] { pattern[0][step] = true; }
        Self {
            synths:[None;32],last_pitch:[0.0;32],fx:[[effects::Fx::default();10];33],processors:(0..330).map(|_|effects::Processor::with_buffer(sample_rate,false)).collect(),pre_masks:[0;32],solo_safe:[false;32],direct:[true;32],sends:[[0.0;32];32],send_order:std::array::from_fn(|i|i),send_masks:[0;32],routing:std::array::from_fn(|i|i),dsp_levels:{let mut v=[0;32];v[0]=u32::MAX;v},dsp_level_count:1,smooth_eq:[[1.0;3];33],smooth_sends:[[0.0;32];32],smooth_gain:[1.0;33],smooth_pan:[0.0;33],smooth_coeff:1.0-(-1.0/(0.005*sample_rate.max(1) as f32)).exp(),smoothing:false,eq_coeff:[(1.0-(-std::f64::consts::TAU*250.0/sample_rate as f64).exp()) as f32,(1.0-(-std::f64::consts::TAU*4000.0/sample_rate as f64).exp()) as f32],eq_gain:[[1.0;3];33],mixer:[MixerStrip::default();33],filters:[[[0.0;2];2];33],peaks:[[0.0;2];33],arrangement:[None;128],audio_clips:Vec::new(), patterns:vec![Pattern::default();64].into_boxed_slice(), song:false,last_song_step:None,tempo_map:Vec::new(),base_bpm:bpm, notes:[[None;128];32], poly:[None;64], sample_rate: sample_rate as f64, beat: 0.0, bpm,
            playing: true, looping: true, last_step: None, pattern, active: std::array::from_fn(|i| i < 4), muted: [false;32], solo: [false;32], steps:16,
            voices: std::array::from_fn(|i| Voice {
                phase: 0.0, envelope: 0.0,
                frequency: [440.0, 220.0, 880.0, 660.0][i % 4], gain: 0.15, pan: 0.0, sample: None, position: None, pitch: 1.0, settings: SamplerSettings::default(), age:0.0, smooth_gain:0.15,
            }),
        }
    }
    pub fn set_steps(&mut self, steps: usize) -> bool {
        if ![16,32,64].contains(&steps) { return false; }
        self.steps=steps; self.beat=0.0; self.last_step=None; true
    }
    pub fn set_channel_active(&mut self, ch: usize, active: bool) -> Option<Sample> {
        if ch>=32 || self.active[ch]==active { return None; }
        self.synths[ch]=None;self.last_pitch[ch]=0.0; self.notes[ch]=[None;128]; for v in &mut self.poly {if v.is_some_and(|n|n.ch==ch){*v=None;}} self.active[ch]=active; self.pattern[ch]=[false;64]; self.muted[ch]=false; self.solo[ch]=false;
        let v=&mut self.voices[ch]; v.position=None; v.envelope=0.0; v.phase=0.0; v.gain=0.15; v.smooth_gain=0.15; v.pan=0.0; v.pitch=1.0; v.settings=SamplerSettings::default(); v.age=0.0; v.sample.take()
    }
    pub fn set_mute(&mut self,ch:usize,value:bool) { if ch<32 { self.muted[ch]=value; } }
    pub fn set_solo(&mut self,ch:usize,value:bool) { if ch<32 { self.solo[ch]=value; } }
    pub fn set_tempo_map(&mut self, points:Vec<(usize,f64)>)->bool{if points.len()>4096||points.iter().any(|&(s,b)|s>=4096||!(20.0..=300.0).contains(&b))||points.windows(2).any(|w|w[0].0>=w[1].0){return false;}self.tempo_map=points;true}
    pub fn set_bpm(&mut self, bpm: f64) -> bool {
        if !(20.0..=300.0).contains(&bpm) { return false; }
        self.bpm = bpm; self.base_bpm=bpm; true
    }
    pub fn set_step(&mut self, channel: usize, step: usize, active: bool) -> bool {
        if channel >= 32 || !self.active[channel] || step >= self.steps { return false; }
        self.pattern[channel][step] = active; true
    }
    pub fn set_gain(&mut self, channel: usize, gain: f32) -> bool {
        if channel >= 32 || !self.active[channel] || !(0.0..=1.0).contains(&gain) { return false; }
        self.voices[channel].gain = gain; true
    }
    pub fn set_sample(&mut self, channel: usize, sample: Sample) -> Option<Sample> {
        if channel >= 32 || !self.active[channel] { return Some(sample); }
        let voice = self.voices.get_mut(channel)?;
        voice.position = None;
        voice.sample.replace(sample)
    }
    pub fn set_pan(&mut self, channel: usize, pan: f32) -> bool {
        if channel >= 32 || !self.active[channel] || !(-1.0..=1.0).contains(&pan) { return false; }
        self.voices[channel].pan = pan; true
    }
    pub fn set_sampler(&mut self,ch:usize,settings:SamplerSettings)->bool {
        if ch>=32 || !self.active[ch] || !settings.valid(){return false;}
        self.voices[ch].settings=settings; true
    }
    pub fn set_pitch(&mut self,ch:usize,semitones:f32)->bool {
        if ch>=32 || !self.active[ch] || !(-24.0..=24.0).contains(&semitones) { return false; }
        self.voices[ch].pitch=2_f64.powf(semitones as f64/12.0); true
    }
    pub fn preview(&mut self,ch:usize)->bool {
        if ch>=32 || !self.active[ch] || self.voices[ch].sample.is_none() { return false; }
        self.voices[ch].position=Some(0.0); self.voices[ch].age=0.0; self.voices[ch].smooth_gain=self.voices[ch].gain; true
    }
    pub fn set_fx(&mut self,bus:usize,slot:usize,fx:effects::Fx)->bool{if bus>=33||slot>=10||!(0.0..=1.0).contains(&fx.wet)||!(0.0..=1.0).contains(&fx.amount){return false;}if self.fx[bus][slot].kind!=fx.kind{self.processors[bus*10+slot]=effects::Processor::with_buffer(self.sample_rate as u32,matches!(fx.kind,effects::Kind::Delay|effects::Kind::Reverb));}self.fx[bus][slot]=fx;true}
    pub fn swap_fx(&mut self,bus:usize,slot:usize,fx:effects::Fx,processor:Option<effects::Processor>)->Option<effects::Processor>{if bus>=33||slot>=10{return processor;}if !(0.0..=1.0).contains(&fx.wet)||!(0.0..=1.0).contains(&fx.amount){return processor;}let old=if self.fx[bus][slot].kind!=fx.kind{let Some(p)=processor else{return None;};Some(std::mem::replace(&mut self.processors[bus*10+slot],p))}else{processor};self.fx[bus][slot]=fx;old}
    pub fn set_send_pre(&mut self,from:usize,to:usize,pre:bool)->bool{if from>=32||to>=32||from==to{return false;}if pre{self.pre_masks[from]|=1u32<<to;}else{self.pre_masks[from]&=!(1u32<<to);}true}
    pub fn set_solo_safe(&mut self,bus:usize,v:bool)->bool{if bus>=32{return false;}self.solo_safe[bus]=v;true}
    pub fn set_direct(&mut self,bus:usize,enabled:bool)->bool{if bus>=32{return false;}self.direct[bus]=enabled;true}
    pub fn set_send(&mut self,from:usize,to:usize,gain:f32)->bool {
        if from>=32||to>=32||from==to||!(0.0..=1.0).contains(&gain){return false;}
        let mut masks=self.send_masks; if gain==0.0{masks[from]&=!(1u32<<to);}else{masks[from]|=1u32<<to;}
        let mut indegree=[0u8;32];for mask in masks{let mut bits=mask;while bits!=0{let j=bits.trailing_zeros() as usize;bits&=bits-1;indegree[j]+=1;}}
        let mut order=[0usize;32];let mut used=0u32;for slot in &mut order{let Some(i)=(0..32).find(|&i|indegree[i]==0&&used&(1u32<<i)==0)else{return false;};*slot=i;used|=1u32<<i;let mut bits=masks[i];while bits!=0{let j=bits.trailing_zeros() as usize;bits&=bits-1;indegree[j]-=1;}}
        let (levels,count)=dsp_levels(&masks,&order);self.dsp_levels=levels;self.dsp_level_count=count;if gain==0.0{self.smooth_sends[from][to]=0.0;}self.sends[from][to]=gain;self.send_masks=masks;self.send_order=order;true
    }
    pub fn dsp_task_levels(&self)->&[u32]{&self.dsp_levels[..self.dsp_level_count]}
    /// Number of independent inserts in the widest dependency layer.
    pub fn dsp_parallel_width(&self)->usize{self.dsp_task_levels().iter().map(|m|m.count_ones() as usize).max().unwrap_or(0)}
    pub fn send_gain(&self,from:usize,to:usize)->Option<f32>{self.sends.get(from).and_then(|row|row.get(to)).copied()}
    pub fn route(&mut self,ch:usize,bus:usize)->bool{if ch>=32||bus>=32{return false;}self.routing[ch]=bus;true}
    pub fn set_mixer_batch(&mut self,batch:[Option<MixerStrip>;33])->bool{
        if batch.iter().flatten().any(|s| !(0.0..=2.0).contains(&s.gain)||!(-1.0..=1.0).contains(&s.pan)||s.eq.iter().any(|v|!(-12.0..=12.0).contains(v))){return false;}
        for (i,s) in batch.into_iter().enumerate(){if let Some(s)=s{self.set_mixer(i,s);}}true
    }
    pub fn set_mixer(&mut self,bus:usize,s:MixerStrip)->bool{
        if bus>=33 || !(0.0..=2.0).contains(&s.gain)|| !(-1.0..=1.0).contains(&s.pan)||s.eq.iter().any(|v|!(-12.0..=12.0).contains(v)){return false;}
        self.eq_gain[bus]=s.eq.map(|db|10_f32.powf(db/20.0));self.mixer[bus]=s;true
    }
    pub fn take_peaks(&mut self)->[[f32;2];33]{std::mem::replace(&mut self.peaks,[[0.0;2];33])}
    pub fn enable_parameter_smoothing(&mut self,enabled:bool){self.smoothing=enabled;for i in 0..33{self.smooth_gain[i]=self.mixer[i].gain;self.smooth_pan[i]=self.mixer[i].pan;self.smooth_eq[i]=self.eq_gain[i];}self.smooth_sends=self.sends;}
    fn process_bus_pair(&mut self,i:usize,mut frame:[f32;2])->([f32;2],[f32;2]){
        let mut s=self.mixer[i];
        if self.smoothing{self.smooth_gain[i]+=(s.gain-self.smooth_gain[i])*self.smooth_coeff;self.smooth_pan[i]+=(s.pan-self.smooth_pan[i])*self.smooth_coeff;s.gain=self.smooth_gain[i];s.pan=self.smooth_pan[i];}
        if frame==[0.0;2]&&!s.eq_enabled&&self.fx[i].iter().all(|f|f.kind==effects::Kind::Empty){return ([0.0;2],[0.0;2]);}
        if s.eq_enabled {
            let [a,b]=self.eq_coeff;let mut g=self.eq_gain[i];if self.smoothing{for k in 0..3{self.smooth_eq[i][k]+=(g[k]-self.smooth_eq[i][k])*self.smooth_coeff;g[k]=self.smooth_eq[i][k];}}
            for k in 0..2{let low=&mut self.filters[i][0][k];*low+=a*(frame[k]-*low);let l=*low;let upper=&mut self.filters[i][1][k];*upper+=b*(frame[k]-*upper);frame[k]=l*g[0]+(*upper-l)*g[1]+(frame[k]-*upper)*g[2];}
        }
        for slot in 0..10{if self.fx[i][slot].kind==effects::Kind::Empty{continue;}frame=self.processors[i*10+slot].process(frame,self.fx[i][slot],self.sample_rate as f32);}
        let pre=if s.mute{[0.0;2]}else{frame};
        frame[0]*=s.gain*(1.0-s.pan.max(0.0));frame[1]*=s.gain*(1.0+s.pan.min(0.0));
        if s.mute{frame=[0.0;2];}
        for k in 0..2{self.peaks[i][k]=self.peaks[i][k].max(frame[k].abs());}
        (pre,frame)
    }
    fn process_bus(&mut self,i:usize,frame:[f32;2])->[f32;2]{self.process_bus_pair(i,frame).1}
    pub fn select_pattern(&mut self,id:usize)->bool{
        if id>=self.patterns.len(){return false;}
        let p=&self.patterns[id];self.steps=p.steps;self.pattern=p.triggers;self.notes=p.notes;
        if !self.song {self.beat=0.0;self.last_step=None;self.poly=[None;64];}
        true
    }
    pub fn store_pattern(&mut self,id:usize,p:Pattern)->bool{
        if id>=self.patterns.len() || ![16,32,64].contains(&p.steps) || p.notes.iter().flatten().flatten().any(|n|n.key>127 || n.step>=64 || n.length==0 || n.length>64-n.step || !(0.0..=1.0).contains(&n.velocity)){return false;}
        self.patterns[id]=p;true
    }
    pub fn swap_audio_clips(&mut self, clips:Vec<audio_clip::LoadedClip>)->Vec<audio_clip::LoadedClip>{
        if clips.len()>128 || clips.iter().any(|c|!c.clip.valid() || c.sample.rate==0 || c.sample.frames.is_empty()){return clips;}
        std::mem::replace(&mut self.audio_clips,clips)
    }
    pub fn set_arrangement(&mut self,clips:[Option<Clip>;128])->bool{
        if clips.iter().flatten().any(|c|c.pattern>=self.patterns.len() || c.start>=4096 || c.track>=128){return false;}
        self.arrangement=clips;true
    }
    pub fn set_song(&mut self,song:bool){self.stop();self.song=song;self.last_song_step=None;}
    pub fn set_notes(&mut self,ch:usize,notes:[Option<PianoNote>;128])->bool {
        if ch>=32 || !self.active[ch] || notes.iter().flatten().any(|n|n.key>127 || n.step>=64 || n.length==0 || n.length>64-n.step || !(0.0..=1.0).contains(&n.velocity)){return false;}
        self.notes[ch]=notes; true
    }
    pub fn set_synth(&mut self,ch:usize,s:Option<synth::Synth>)->bool{if ch>=32||!self.active[ch]||s.is_some_and(|x|!x.valid()){return false;}self.synths[ch]=s;for n in &mut self.poly{if n.is_some_and(|v|v.ch==ch){*n=None;}}self.voices[ch].position=None;self.voices[ch].envelope=0.0;true}
    pub fn note_on(&mut self,ch:usize,key:u8,velocity:f32,seconds:f64)->bool {
        if ch>=32 || !self.active[ch] || key>127 || !(0.0..=1.0).contains(&velocity) || !seconds.is_finite() || seconds<=0.0{return false;}
        let i=self.poly.iter().position(Option::is_none).unwrap_or(0);
        let mut osc=synth::Osc::new((i as u32+1)*7919);osc.set_start_pitch(self.last_pitch[ch]);self.last_pitch[ch]=261.625565*2_f64.powf((key as f64-60.0)/12.0)*self.voices[ch].pitch;
        self.poly[i]=Some(NoteVoice{osc,ch,key,phase:0.0,pos:0.0,age:0.0,velocity,remaining:seconds,release:None}); true
    }
    pub fn note_off(&mut self,ch:usize,key:u8) {
        for n in self.poly.iter_mut().flatten(){if n.ch==ch && n.key==key {n.remaining=0.0;}}
    }
    pub fn play(&mut self) { self.playing = true; }
    pub fn stop(&mut self) {
        self.bpm=self.base_bpm;self.last_song_step=None; self.poly=[None;64]; self.playing = false; self.beat = 0.0; self.last_step = None;
        for voice in &mut self.voices { voice.envelope = 0.0; voice.phase = 0.0; voice.position = None; }
    }
    pub fn set_loop(&mut self, looping: bool) { self.looping = looping; }
    pub fn next_sample(&mut self) -> f32 { let [l,r] = self.next_frame(); (l+r)*0.5 }
    /// Render into caller-owned memory without allocating a new output buffer.
    pub fn render_block(&mut self, output: &mut [[f32;2]]) {
        // Preserve the exact transport-stop semantics of the frame renderer.
        for frame in output { *frame = self.next_frame(); }
    }
    fn generate_buses(&mut self) -> Option<[[f32;2];32]> {
        if self.playing && !self.song && !self.looping && self.beat >= self.steps as f64 / 4.0 { self.stop(); return None; }
        let step = (self.beat * 4.0).floor() as usize % self.steps;
        if self.playing && !self.song && self.last_step != Some(step) {
            for (i, voice) in self.voices.iter_mut().enumerate() {
                if self.active[i] && self.pattern[i][step] && self.synths[i].is_none() { voice.phase = 0.0; voice.envelope = 1.0; voice.position = Some(0.0); voice.age=0.0; voice.smooth_gain=voice.gain; }
            }
            for ch in 0..32 {
                if self.synths[ch].is_some() && self.pattern[ch][step]{self.note_on(ch,60,0.8,15.0/self.bpm);}
                for n in self.notes[ch] {
                    if let Some(n)=n {if n.step==step {self.note_on(ch,n.key,n.velocity,n.length.min(self.steps-step) as f64*15.0/self.bpm);}}
                }
            }
            self.last_step = Some(step);
        }
        if self.playing && self.song {
            let end=self.arrangement.iter().flatten().map(|c|c.start+self.patterns[c.pattern].steps).chain(self.audio_clips.iter().map(|c|((c.clip.start+c.clip.length)*4.0).ceil() as usize)).max().unwrap_or(0);
            let mut absolute=(self.beat*4.0).floor() as usize;
            if end==0 {self.stop();return None;}
            if absolute>=end {
                if !self.looping {self.stop();return None;}
                self.beat-=end as f64/4.0;absolute=(self.beat*4.0).floor() as usize;self.last_song_step=None;
            }
            if self.last_song_step!=Some(absolute){
                self.bpm=self.tempo_map.iter().rev().find(|p|p.0<=absolute).map_or(self.base_bpm,|p|p.1);
                for clip in self.arrangement.into_iter().flatten(){
                    if absolute<clip.start {continue;}
                    let local=absolute-clip.start;
                    if local>=self.patterns[clip.pattern].steps {continue;}
                    for ch in 0..32 {
                        if !self.active[ch]{continue;}
                        if self.patterns[clip.pattern].triggers[ch][local] {
                            if self.synths[ch].is_some(){self.note_on(ch,60,0.8,15.0/self.bpm);}else{let v=&mut self.voices[ch];v.phase=0.0;v.envelope=1.0;v.position=Some(0.0);v.age=0.0;v.smooth_gain=v.gain;}
                        }
                        for n in self.patterns[clip.pattern].notes[ch] {
                            if let Some(n)=n {if n.step==local {self.note_on(ch,n.key,n.velocity,n.length.min(self.patterns[clip.pattern].steps-local) as f64*15.0/self.bpm);}}
                        }
                    }
                }
                self.last_song_step=Some(absolute);self.last_step=Some(absolute);
            }
        }
        let mut buses=[[0.0_f32;2];32];
        let any_solo = (0..32).any(|i| self.active[i] && self.solo[i]);
        for (i, voice) in self.voices.iter_mut().enumerate() {
            if !self.active[i] { continue; }
            let audible = !self.muted[i] && (!any_solo || self.solo[i]);
            let target=if audible {voice.gain} else {0.0};
            let alpha=self.smooth_coeff;
            voice.smooth_gain+=(target-voice.smooth_gain)*alpha;
            let frame = if self.synths[i].is_some(){[0.0;2]}else if let Some(sample) = &voice.sample {
                if let Some(pos) = voice.position {
                    let cfg=voice.settings;
                    let len=sample.frames.len() as f64;
                    let start=(cfg.start as f64*len).floor();
                    let end=(cfg.end as f64*len).ceil().min(len);
                    let span=end-start;
                    let delta=sample.rate as f64/self.sample_rate*voice.pitch;
                    if span>0.0 && (pos<span || cfg.looping) {
                        let lo=(cfg.loop_start as f64*span).floor();
                        let hi=(cfg.loop_end as f64*span).ceil().min(span);
                        let p=if cfg.looping && pos>=hi {lo+(pos-hi)%(hi-lo).max(1.0)} else {pos};
                        let index=if cfg.reverse {(end-1.0-p).max(start)} else {(start+p).min(end-1.0)};
                        let level=cfg.level(voice.age,(span-p)/delta/self.sample_rate);
                        voice.position=Some(p+delta); voice.age+=1.0/self.sample_rate;
                        let mut frame=sample.frame(index).unwrap_or([0.0;2]);
                        if cfg.looping {
                            let fade=(delta*self.sample_rate*0.003).min((hi-lo)*0.5);
                            if fade>0.0 && p>=hi-fade {
                                let w=((p-(hi-fade))/fade).clamp(0.0,1.0) as f32;
                                let q=lo+p-(hi-fade);
                                let j=if cfg.reverse {(end-1.0-q).max(start)} else {(start+q).min(end-1.0)};
                                let other=sample.frame(j).unwrap_or([0.0;2]);
                                for k in 0..2 {frame[k]=frame[k]*(1.0-w)+other[k]*w;}
                            }
                        }
                        frame.map(|x|x*level)
                    } else {voice.position=None; [0.0;2]}
                } else { [0.0; 2] }
            } else {
                let x = (voice.phase * std::f64::consts::TAU).sin() as f32 * voice.envelope as f32;
                [x; 2]
            };
            buses[self.routing[i]][0] += if audible { frame[0] } else { 0.0 } * voice.smooth_gain * (1.0 - voice.pan.max(0.0));
            buses[self.routing[i]][1] += if audible { frame[1] } else { 0.0 } * voice.smooth_gain * (1.0 + voice.pan.min(0.0));
            voice.phase = (voice.phase + voice.frequency / self.sample_rate).fract();
            voice.envelope = (voice.envelope - 1.0 / (0.04 * self.sample_rate)).max(0.0);
        }
        for slot in &mut self.poly {
            let Some(mut n)=*slot else {continue;};
            let v=&self.voices[n.ch]; let cfg=v.settings;
            let dt=1.0/self.sample_rate;
            let synth=self.synths[n.ch];let held=synth.map_or_else(||cfg.level(n.age,f64::INFINITY),|s|s.envelope(n.age));
            if n.remaining<=0.0 && n.release.is_none(){n.release=Some((0.0,held));}
            let level=if let Some((t,initial))=n.release {
                let duration=(synth.map_or(cfg.release,|s|s.release) as f64).max(0.003);
                if t>=duration {*slot=None;continue;}
                n.release=Some((t+dt,initial)); initial*(1.0-t/duration) as f32
            } else {held};
            let ratio=2_f64.powf((n.key as f64-60.0)/12.0)*v.pitch;
            let frame=if let Some(s)=synth {n.osc.render_stereo(s,261.625565*ratio,n.age,self.sample_rate)}else if let Some(sample)=&v.sample {
                let start=(cfg.start as f64*sample.frames.len() as f64).floor();
                let end=(cfg.end as f64*sample.frames.len() as f64).ceil();
                let span=end-start;
                if span<=0.0 {*slot=None;continue;}
                let lo=(cfg.loop_start as f64*span).floor();let hi=(cfg.loop_end as f64*span).ceil();
                if cfg.looping && n.pos>=hi {n.pos=lo+(n.pos-hi)%(hi-lo).max(1.0);}
                if n.pos>=span {*slot=None;continue;}
                let index=if cfg.reverse {(end-1.0-n.pos).max(start)}else{(start+n.pos).min(end-1.0)};
                n.pos+=sample.rate as f64*dt*ratio;
                sample.frame(index).unwrap_or([0.0;2])
            }else{
                let x=(n.phase*std::f64::consts::TAU).sin() as f32;
                n.phase=(n.phase+261.625565*ratio*dt).fract(); [x;2]
            };
            if !self.muted[n.ch] && (!any_solo || self.solo[n.ch]){
                let gain=level*n.velocity*v.smooth_gain;
                buses[self.routing[n.ch]][0]+=frame[0]*gain*(1.0-v.pan.max(0.0));
                buses[self.routing[n.ch]][1]+=frame[1]*gain*(1.0+v.pan.min(0.0));
            }
            n.age+=dt;n.remaining-=dt;*slot=Some(n);
        }
        if self.playing && self.song {for c in &self.audio_clips {let f=c.frame(self.beat,self.bpm);buses[c.clip.bus][0]+=f[0];buses[c.clip.bus][1]+=f[1];}}
        if self.playing { self.beat += self.bpm / (60.0 * self.sample_rate); }
        Some(buses)
    }
    pub fn next_frame(&mut self) -> [f32;2] {
        let Some(buses)=self.generate_buses() else {return [0.0;2];};
        self.mix_frame(buses)
    }
    fn mix_frame(&mut self,mut buses:[[f32;2];32])->[f32;2] {
        let mut mix=[0.0;2];let solo=self.mixer[..32].iter().any(|s|s.solo);
        let mut audible=0u32;for i in 0..32{if !solo||self.mixer[i].solo||self.solo_safe[i]{audible|=1u32<<i;}else{buses[i]=[0.0;2];}}
        for i in self.send_order{if audible&(1u32<<i)!=0&&!self.mixer[i].mute{audible|=self.send_masks[i];}let (pre,post)=self.process_bus_pair(i,buses[i]);if audible&(1u32<<i)==0{continue;}if self.direct[i]{mix[0]+=post[0];mix[1]+=post[1];}let mut bits=self.send_masks[i];while bits!=0{let j=bits.trailing_zeros() as usize;bits&=bits-1;let mut gain=self.sends[i][j];if self.smoothing{self.smooth_sends[i][j]+=(gain-self.smooth_sends[i][j])*self.smooth_coeff;gain=self.smooth_sends[i][j];}let f=if self.pre_masks[i]&(1u32<<j)!=0{pre}else{post};buses[j][0]+=f[0]*gain;buses[j][1]+=f[1]*gain;}}
        self.process_bus(32,mix).map(|x|x.clamp(-1.0,1.0))
    }
    pub fn current_step(&self) -> Option<usize> { if self.playing { self.last_step } else { None } }
    pub fn beat(&self) -> f64 { self.beat }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clock_and_signal() {
        let mut e = Engine::new(48000, 120.0);
        let mut peak = 0.0_f32;
        for _ in 0..48000 { peak = peak.max(e.next_sample().abs()); }
        assert!((e.beat() - 2.0).abs() < 1e-8);
        assert!(peak > 0.1 && peak <= 0.15);
    }
    #[test]
    fn transport() {
        let mut e = Engine::new(48000, 120.0);
        e.stop(); assert_eq!(e.next_sample(), 0.0); assert_eq!(e.beat(), 0.0);
        e.play(); e.next_sample(); assert!(e.beat() > 0.0);
        e.stop(); e.set_loop(false); e.play();
        for _ in 0..96002 { e.next_sample(); }
        assert_eq!(e.beat(), 0.0);
    }
    #[test]
    fn pattern_and_tempo() {
        let mut e = Engine::new(48000, 120.0);
        assert!(!e.set_step(4, 0, true));
        assert!(!e.set_bpm(f64::NAN));
        assert!(e.set_bpm(60.0));
        for s in 0..16 { e.set_step(0, s, false); }
        for _ in 0..48000 { assert_eq!(e.next_sample(), 0.0); }
        assert!((e.beat()-1.0).abs() < 1e-8);
    }
}

#[cfg(test)]
mod stereo_tests {
    use super::*;
    #[test]
    fn four_channels_mix_and_pan() {
        let mut e = Engine::new(48000, 120.0);
        for c in 0..4 {
            e.set_step(c,0,true);
            e.set_gain(c,0.2);
            e.set_pan(c, -1.0);
            e.set_sample(c, Sample { frames: vec![[0.5,0.5]; 4], rate:48000 });
        }
        let [l,r]=e.next_frame();
        assert!((l-0.4).abs()<1e-6); assert_eq!(r,0.0);
        assert_eq!(e.current_step(),Some(0));
        e.stop(); assert_eq!(e.current_step(),None); assert_eq!(e.next_frame(),[0.0;2]);
    }
}

#[cfg(test)]
mod dynamic_tests {
 use super::*;
 #[test] fn dynamic_channel_and_solo() {
 let mut e=Engine::new(48000,120.0); e.set_channel_active(4,true); assert!(e.set_steps(64)); assert!(e.set_step(4,63,true)); e.set_step(4,0,true); e.set_sample(4,Sample{frames:vec![[1.0;2];4],rate:48000}); e.set_solo(4,true); assert_eq!(e.next_frame(),[0.15;2]); e.set_mute(4,true); assert_eq!(e.next_frame(),[0.0;2]); assert!(e.set_channel_active(4,false).is_some()); assert!(!e.set_step(4,0,true));
 }
}

#[cfg(test)]
mod preview_tests {
 use super::*;
 #[test] fn preview_without_transport_and_pitch() {
 let mut e=Engine::new(48000,120.0); e.stop(); e.set_sample(0,Sample{frames:vec![[0.0;2],[0.5;2],[1.0;2]],rate:48000}); assert!(e.set_pitch(0,12.0)); assert!(e.preview(0)); assert_eq!(e.next_frame(),[0.0;2]); assert_eq!(e.next_frame(),[0.15;2]); assert_eq!(e.next_frame(),[0.0;2]); assert_eq!(e.beat(),0.0); assert!(!e.set_pitch(0,f32::NAN));
 }
}

#[cfg(test)] mod sampler_settings_tests { use super::*; #[test] fn reverse_and_bounds(){let mut e=Engine::new(48000,120.0);e.stop();e.set_sample(0,Sample{frames:vec![[0.0;2],[0.5;2],[1.0;2]],rate:48000});assert!(e.set_sampler(0,SamplerSettings{reverse:true,..Default::default()}));e.preview(0);assert_eq!(e.next_frame(),[0.15;2]);assert_eq!(e.next_frame(),[0.075;2]);} #[test] fn envelope(){let s=SamplerSettings{attack:1.0,decay:1.0,sustain:0.5,release:1.0,..Default::default()};assert_eq!(s.level(0.5,2.0),0.5);assert_eq!(s.level(1.5,2.0),0.75);assert_eq!(s.level(3.0,0.5),0.25);} }

#[cfg(test)] mod poly_tests {use super::*; #[test] fn chord_and_release(){let mut e=Engine::new(48000,120.0);e.stop();e.set_sample(0,Sample{frames:vec![[1.0;2];48000],rate:48000});assert!(e.note_on(0,60,0.5,1.0));assert!(e.note_on(0,64,0.5,1.0));assert!((e.next_frame()[0]-0.15).abs()<1e-6);e.note_off(0,60);e.note_off(0,64);for _ in 0..200{e.next_frame();}assert_eq!(e.next_frame(),[0.0;2]);} }

#[cfg(test)] mod arrangement_tests {use super::*; #[test] fn song_plays_pattern_clip(){let mut e=Engine::new(48000,120.0);let mut p=Pattern::default();p.triggers[0][0]=true;e.store_pattern(1,p);e.set_sample(0,Sample{frames:vec![[1.0;2];4],rate:48000});let mut clips=[None;128];clips[0]=Some(Clip{pattern:1,start:0,track:0});assert!(e.set_arrangement(clips));e.set_song(true);e.play();assert_eq!(e.next_frame(),[0.15;2]);} }

#[cfg(test)] mod mixer_tests{use super::*;#[test]fn routing_and_master(){let mut e=Engine::new(48000,120.0);e.stop();e.set_sample(0,Sample{frames:vec![[1.0;2];8],rate:48000});e.route(0,7);e.set_mixer(7,MixerStrip{gain:0.5,..Default::default()});e.preview(0);assert!((e.next_frame()[0]-0.075).abs()<1e-6);assert!(e.take_peaks()[7][0]>0.0);e.set_mixer(32,MixerStrip{mute:true,..Default::default()});assert_eq!(e.next_frame(),[0.0;2]);}}

#[cfg(test)] mod synth_tests {use super::*;#[test]fn synth_routes_and_releases(){let mut e=Engine::new(48000,120.0);e.stop();assert!(e.set_synth(0,Some(synth::Synth::default())));e.route(0,7);e.note_on(0,60,0.5,0.01);e.note_on(0,64,0.5,0.01);let mut peak=0.0_f32;for _ in 0..1000{peak=peak.max(e.next_sample().abs());}assert!(peak>0.0);assert!(e.take_peaks()[7][0]>0.0);for _ in 0..8000{e.next_frame();}assert_eq!(e.next_frame(),[0.0;2]);}}

#[cfg(test)] mod expanded_fx_tests {use super::*;#[test] fn tenth_slot_on_master(){let mut e=Engine::new(48000,120.0);assert!(e.set_fx(32,9,effects::Fx::default()));assert!(!e.set_fx(32,10,effects::Fx::default()));e.next_frame();}}

#[cfg(test)] mod send_graph_tests {use super::*;
#[test] fn rejects_cycles_without_mutation(){let mut e=Engine::new(48000,120.0);assert!(e.set_send(7,2,0.5));assert!(e.set_send(2,1,1.0));assert!(!e.set_send(1,7,1.0));assert_eq!(e.send_gain(1,7),Some(0.0));assert!(e.set_send(7,2,0.0));assert!(e.set_send(1,7,1.0));assert!(!e.set_send(1,1,1.0));assert!(!e.set_send(1,2,f32::NAN));}
#[test] fn post_fader_send_adds_signal(){let mut e=Engine::new(48000,120.0);e.stop();e.route(0,7);e.set_sample(0,Sample{frames:vec![[1.0;2];8],rate:48000});assert!(e.set_send(7,2,0.5));e.preview(0);assert!((e.next_frame()[0]-0.225).abs()<1e-6);}
}

#[cfg(test)] mod pre_send_tests{use super::*;#[test]fn pre_send_survives_zero_fader(){let mut e=Engine::new(48000,120.0);e.stop();e.route(0,7);e.set_sample(0,Sample{frames:vec![[1.0;2];8],rate:48000});e.set_mixer(7,MixerStrip{gain:0.0,..Default::default()});assert!(e.set_send(7,2,0.5));assert!(e.set_send_pre(7,2,true));e.preview(0);assert!((e.next_frame()[0]-0.075).abs()<1e-6);}}

#[cfg(test)] mod dsp_cache_tests{use super::*;#[test]fn cached_eq_updates(){let mut e=Engine::new(48000,120.0);assert!(e.set_mixer(2,MixerStrip{eq:[6.0,0.0,-6.0],eq_enabled:true,..Default::default()}));assert!((e.eq_gain[2][0]-10.0_f32.powf(0.3)).abs()<1e-6);assert_eq!(e.process_bus_pair(3,[0.0;2]),([0.0;2],[0.0;2]));}}

#[cfg(test)]mod transaction_validation_tests{use super::*;#[test]fn invalid_batch_changes_nothing(){let mut e=Engine::new(48000,120.0);let mut b=[None;33];b[0]=Some(MixerStrip{gain:0.5,..Default::default()});b[1]=Some(MixerStrip{gain:f32::NAN,..Default::default()});assert!(!e.set_mixer_batch(b));assert_eq!(e.mixer[0].gain,1.0);b[1]=Some(MixerStrip{gain:0.25,..Default::default()});assert!(e.set_mixer_batch(b));assert_eq!(e.mixer[0].gain,0.5);assert_eq!(e.mixer[1].gain,0.25);}}

#[cfg(test)]mod smoothing_tests{use super::*;#[test]fn gain_transition_is_gradual(){let mut e=Engine::new(48000,120.0);e.enable_parameter_smoothing(true);e.set_mixer(0,MixerStrip{gain:0.0,..Default::default()});let first=e.process_bus_pair(0,[1.0;2]).1[0];assert!(first>0.9&&first<1.0);for _ in 0..4800{e.process_bus_pair(0,[1.0;2]);}assert!(e.smooth_gain[0]<0.001);}}

#[cfg(test)]mod block_tests{use super::*;#[test]fn block_matches_frame_rendering(){let mut a=Engine::new(48000,120.0);let mut b=Engine::new(48000,120.0);let mut frames=[[0.0;2];128];a.render_block(&mut frames);for f in frames{assert_eq!(f,b.next_frame());}a.render_block(&mut []);assert_eq!(a.next_frame(),b.next_frame());}}

/// Independent nodes at each dependency depth, using fixed-size storage.
fn dsp_levels(masks:&[u32;32],order:&[usize;32])->([u32;32],usize){let mut depth=[0usize;32];let mut levels=[0u32;32];let mut count=0;for &i in order{let d=depth[i];levels[d]|=1u32<<i;count=count.max(d+1);let mut bits=masks[i];while bits!=0{let j=bits.trailing_zeros() as usize;bits&=bits-1;depth[j]=depth[j].max(d+1);}}(levels,count)}
#[cfg(test)]mod task_graph_tests{use super::*;#[test]fn dependency_layers_are_independent(){let mut e=Engine::new(48000,120.0);assert!(e.set_send(0,2,0.5));assert!(e.set_send(1,2,0.5));assert!(e.set_send(2,3,0.5));let l=e.dsp_task_levels();assert_eq!(l.len(),3);assert_eq!(l[0]&3,3);assert_eq!(l[1],1<<2);assert_eq!(l[2],1<<3);assert!(!e.set_send(3,0,1.0));assert_eq!(e.dsp_task_levels().len(),3);}}

/// Mix equally sized interleaved buffers. No allocation or CPU detection in the kernel.
#[derive(Clone,Copy)]
pub struct BlockMixer { avx:bool }
impl BlockMixer {
    pub fn new()->Self {
        #[cfg(any(target_arch="x86",target_arch="x86_64"))]
        {Self{avx:std::is_x86_feature_detected!("avx")}}
        #[cfg(not(any(target_arch="x86",target_arch="x86_64")))]
        {Self{avx:false}}
    }
    pub fn mix(&self,dst:&mut [f32],src:&[f32],gain:f32)->bool{
        if dst.len()!=src.len(){return false;}
        #[cfg(any(target_arch="x86",target_arch="x86_64"))]
        if self.avx {unsafe{mix_avx(dst,src,gain);}return true;}
        for (d,s) in dst.iter_mut().zip(src){*d+=*s*gain;}true
    }
}
#[cfg(any(target_arch="x86",target_arch="x86_64"))]
#[target_feature(enable="avx")]
unsafe fn mix_avx(dst:&mut [f32],src:&[f32],gain:f32){
    #[cfg(target_arch="x86")]use std::arch::x86::*;
    #[cfg(target_arch="x86_64")]use std::arch::x86_64::*;
    let n=dst.len()/8*8;
    unsafe {
        let g=_mm256_set1_ps(gain);
        for i in (0..n).step_by(8){
            let d=_mm256_loadu_ps(dst.as_ptr().add(i));
            let s=_mm256_loadu_ps(src.as_ptr().add(i));
            _mm256_storeu_ps(dst.as_mut_ptr().add(i),_mm256_add_ps(d,_mm256_mul_ps(s,g)));
        }
    }
    for i in n..dst.len(){dst[i]+=src[i]*gain;}
}
#[cfg(test)]mod block_mixer_tests{use super::*;#[test]fn scalar_and_detected_kernel_match(){for n in [0,1,7,8,9,127,256]{let src:Vec<f32>=(0..n).map(|i|i as f32*0.03125).collect();let mut a=vec![0.25;n];let mut b=a.clone();assert!(BlockMixer{avx:false}.mix(&mut a,&src,0.5));assert!(BlockMixer::new().mix(&mut b,&src,0.5));assert_eq!(a,b);}}#[test]fn invalid_length_preserves_destination(){let mut d=[1.0;3];assert!(!BlockMixer::new().mix(&mut d,&[2.0;2],1.0));assert_eq!(d,[1.0;3]);}}
