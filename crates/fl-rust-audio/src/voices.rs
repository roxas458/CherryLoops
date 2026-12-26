use super::*;
impl Engine {
    pub fn set_steps(&mut self, steps: usize) -> bool {
        if ![16, 32, 64].contains(&steps) {
            return false;
        }
        self.steps = steps;
        self.beat = 0.0;
        self.last_step = None;
        true
    }
    pub fn set_channel_active(&mut self, ch: usize, active: bool) -> Option<Sample> {
        if ch >= 32 || self.active[ch] == active {
            return None;
        }
        self.synths[ch] = None;
        self.last_pitch[ch] = 0.0;
        self.notes[ch] = [None; 128];
        for v in &mut self.poly {
            if v.is_some_and(|n| n.ch == ch) {
                *v = None;
            }
        }
        self.active[ch] = active;
        self.pattern[ch] = [false; 64];
        self.muted[ch] = false;
        self.solo[ch] = false;
        let v = &mut self.voices[ch];
        v.position = None;
        v.envelope = 0.0;
        v.phase = 0.0;
        v.gain = 0.15;
        v.smooth_gain = 0.15;
        v.pan = 0.0;
        v.pitch = 1.0;
        v.settings = SamplerSettings::default();
        v.age = 0.0;
        v.sample.take()
    }
    pub fn set_mute(&mut self, ch: usize, value: bool) {
        if ch < 32 {
            self.muted[ch] = value;
        }
    }
    pub fn set_solo(&mut self, ch: usize, value: bool) {
        if ch < 32 {
            self.solo[ch] = value;
        }
    }
    pub fn set_step(&mut self, channel: usize, step: usize, active: bool) -> bool {
        if channel >= 32 || !self.active[channel] || step >= self.steps {
            return false;
        }
        self.pattern[channel][step] = active;
        true
    }
    pub fn set_gain(&mut self, channel: usize, gain: f32) -> bool {
        if channel >= 32 || !self.active[channel] || !(0.0..=1.0).contains(&gain) {
            return false;
        }
        self.voices[channel].gain = gain;
        true
    }
    pub fn set_sample(&mut self, channel: usize, sample: Sample) -> Option<Sample> {
        if channel >= 32 || !self.active[channel] {
            return Some(sample);
        }
        let voice = self.voices.get_mut(channel)?;
        voice.position = None;
        voice.sample.replace(sample)
    }
    pub fn set_pan(&mut self, channel: usize, pan: f32) -> bool {
        if channel >= 32 || !self.active[channel] || !(-1.0..=1.0).contains(&pan) {
            return false;
        }
        self.voices[channel].pan = pan;
        true
    }
    pub fn set_sampler(&mut self, ch: usize, settings: SamplerSettings) -> bool {
        if ch >= 32 || !self.active[ch] || !settings.valid() {
            return false;
        }
        self.voices[ch].settings = settings;
        true
    }
    pub fn set_pitch(&mut self, ch: usize, semitones: f32) -> bool {
        if ch >= 32 || !self.active[ch] || !(-24.0..=24.0).contains(&semitones) {
            return false;
        }
        self.voices[ch].pitch = 2_f64.powf(semitones as f64 / 12.0);
        true
    }
    pub fn preview(&mut self, ch: usize) -> bool {
        if ch >= 32 || !self.active[ch] || self.voices[ch].sample.is_none() {
            return false;
        }
        self.voices[ch].position = Some(0.0);
        self.voices[ch].age = 0.0;
        self.voices[ch].smooth_gain = self.voices[ch].gain;
        true
    }
    pub fn set_synth(&mut self, ch: usize, s: Option<synth::Synth>) -> bool {
        if ch >= 32 || !self.active[ch] || s.is_some_and(|x| !x.valid()) {
            return false;
        }
        self.synths[ch] = s;
        for n in &mut self.poly {
            if n.is_some_and(|v| v.ch == ch) {
                *n = None;
            }
        }
        self.voices[ch].position = None;
        self.voices[ch].envelope = 0.0;
        true
    }
    pub fn note_on(&mut self, ch: usize, key: u8, velocity: f32, seconds: f64) -> bool {
        if ch >= 32
            || !self.active[ch]
            || key > 127
            || !(0.0..=1.0).contains(&velocity)
            || !seconds.is_finite()
            || seconds <= 0.0
        {
            return false;
        }
        let i = self.poly.iter().position(Option::is_none).unwrap_or(0);
        let mut osc = synth::Osc::new((i as u32 + 1) * 7919);
        osc.set_start_pitch(self.last_pitch[ch]);
        self.last_pitch[ch] =
            261.625565 * 2_f64.powf((key as f64 - 60.0) / 12.0) * self.voices[ch].pitch;
        self.poly[i] = Some(NoteVoice {
            osc,
            ch,
            key,
            phase: 0.0,
            pos: 0.0,
            age: 0.0,
            velocity,
            remaining: seconds,
            release: None,
        });
        true
    }
    pub fn note_off(&mut self, ch: usize, key: u8) {
        for n in self.poly.iter_mut().flatten() {
            if n.ch == ch && n.key == key {
                n.remaining = 0.0;
            }
        }
    }
}
