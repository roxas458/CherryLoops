use super::*;
impl Engine {
    fn refresh_end(&mut self) {
        self.song_end = self
            .arrangement
            .iter()
            .flatten()
            .map(|c| c.start + self.patterns[c.pattern].steps)
            .chain(
                self.audio_clips
                    .iter()
                    .map(|c| ((c.clip.start + c.clip.length) * 4.0).ceil() as usize),
            )
            .chain(
                self.streams
                    .iter()
                    .map(|c| ((c.clip.start + c.clip.length) * 4.).ceil() as usize),
            )
            .max()
            .unwrap_or(0);
    }
    pub fn swap_streams(
        &mut self,
        mut clips: Vec<streaming::StreamClip>,
    ) -> Vec<streaming::StreamClip> {
        if clips.len() <= 128 && clips.iter().all(|c| c.clip.valid()) {
            std::mem::swap(&mut self.streams, &mut clips);
            self.refresh_end();
        }
        clips
    }
    pub fn select_pattern(&mut self, id: usize) -> bool {
        if id >= self.patterns.len() {
            return false;
        }
        let p = &self.patterns[id];
        self.steps = p.steps;
        self.pattern = p.triggers;
        self.notes = p.notes;
        if !self.song && !self.session_mode {
            self.beat = 0.0;
            self.last_step = None;
            self.poly = [None; 64];
        }
        true
    }
    pub fn store_pattern(&mut self, id: usize, p: Pattern) -> bool {
        if id >= self.patterns.len()
            || ![16, 32, 64].contains(&p.steps)
            || p.notes.iter().flatten().flatten().any(|n| {
                n.key > 127
                    || n.step >= 64
                    || n.length == 0
                    || n.length > 64 - n.step
                    || !(0.0..=1.0).contains(&n.velocity)
            })
        {
            return false;
        }
        self.patterns[id] = p;
        self.refresh_end();
        true
    }
    pub fn swap_audio_clips(
        &mut self,
        clips: Vec<audio_clip::LoadedClip>,
    ) -> Vec<audio_clip::LoadedClip> {
        if clips.len() > 128
            || clips
                .iter()
                .any(|c| !c.clip.valid() || c.sample.rate == 0 || c.sample.frames.is_empty())
        {
            return clips;
        }
        let old = std::mem::replace(&mut self.audio_clips, clips);
        self.refresh_end();
        old
    }
    pub fn set_arrangement(&mut self, clips: [Option<Clip>; 128]) -> bool {
        if clips
            .iter()
            .flatten()
            .any(|c| c.pattern >= self.patterns.len() || c.start >= 4096 || c.track >= 128)
        {
            return false;
        }
        self.arrangement = clips;
        self.refresh_end();
        true
    }
    pub fn set_song(&mut self, song: bool) {
        self.stop();
        self.session_mode=false;
        self.song = song;
        self.last_song_step = None;
    }
    pub fn set_notes(&mut self, ch: usize, notes: [Option<PianoNote>; 128]) -> bool {
        if ch >= 32
            || !self.active[ch]
            || notes.iter().flatten().any(|n| {
                n.key > 127
                    || n.step >= 64
                    || n.length == 0
                    || n.length > 64 - n.step
                    || !(0.0..=1.0).contains(&n.velocity)
            })
        {
            return false;
        }
        self.notes[ch] = notes;
        true
    }
    pub fn play(&mut self) {
        self.playing = true;
    }
    pub fn stop(&mut self) {
        self.session.reset();
        self.bpm = self.base_bpm;
        self.last_song_step = None;
        self.poly = [None; 64];
        self.playing = false;
        self.beat = 0.0;
        self.last_step = None;
        for voice in &mut self.voices {
            voice.envelope = 0.0;
            voice.phase = 0.0;
            voice.position = None;
        }
    }
    pub fn set_loop(&mut self, looping: bool) {
        self.looping = looping;
    }
    pub fn current_step(&self) -> Option<usize> {
        if self.playing { self.last_step } else { None }
    }
    pub fn beat(&self) -> f64 {
        self.beat
    }
}

impl Engine {
 pub fn set_session_mode(&mut self,on:bool){self.stop();self.session_mode=on;if on{self.song=false;}}
 pub fn session_status(&self,track:usize)->(Option<usize>,Option<session::Launch>){if self.session_mode{(self.session.active(track),self.session.pending(track))}else{(None,None)}}
 pub fn launch_scene(&mut self,actions:[Option<session::Launch>;8],quantum:f64){
  if !self.session_mode{return;}
  for (i,a) in actions.into_iter().enumerate(){if let Some(a)=a{self.session.queue(i,a,self.beat,quantum);}}
  self.play();
 }
 pub(super) fn render_session_step(&mut self){
  let absolute=(self.beat*4.).floor() as usize;
  if self.last_step==Some(absolute)&&!self.session.has_pending(){return;}
  let changes=self.session.advance(self.beat);
  for (i,c) in changes.iter().enumerate(){if c.is_some(){self.session_start[i]=absolute;}}
  if self.last_step==Some(absolute)&&changes.iter().all(Option::is_none){return;}
  for track in 0..8{
   if self.last_step==Some(absolute)&&changes[track].is_none(){continue;}
   let Some(id)=self.session.active(track) else{continue;};
   let local=(absolute-self.session_start[track])%self.patterns[id].steps;
   for ch in 0..32{
    if !self.active[ch]{continue;}
    if self.patterns[id].triggers[ch][local]{
     if self.synths[ch].is_some(){self.note_on(ch,60,0.8,15./self.bpm);}
     else{let v=&mut self.voices[ch];v.phase=0.;v.envelope=1.;v.position=Some(0.);v.age=0.;v.smooth_gain=v.gain;}
    }
    for n in self.patterns[id].notes[ch]{if let Some(n)=n{if n.step==local{self.note_on(ch,n.key,n.velocity,n.length.min(self.patterns[id].steps-local) as f64*15./self.bpm);}}}
   }
  }
  self.last_step=Some(absolute);
 }
}
