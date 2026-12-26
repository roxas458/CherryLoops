pub mod latency;
pub mod automation;
pub mod stretch;
pub mod recording;
pub mod editing;
mod dsp;
mod mixer;
#[cfg(test)]
mod regression;
mod render;
mod sequencer;
mod simd;
pub mod streaming;
pub mod timeline;
mod voices;
pub use simd::BlockMixer;
pub mod audio_clip;
pub mod effects;
pub mod sampler;
pub mod synth;
use sampler::Sample;
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct SamplerSettings {
    pub attack: f32,
    pub decay: f32,
    pub sustain: f32,
    pub release: f32,
    pub start: f32,
    pub end: f32,
    pub loop_start: f32,
    pub loop_end: f32,
    pub reverse: bool,
    pub looping: bool,
}
impl Default for SamplerSettings {
    fn default() -> Self {
        Self {
            attack: 0.0,
            decay: 0.0,
            sustain: 1.0,
            release: 0.0,
            start: 0.0,
            end: 1.0,
            loop_start: 0.0,
            loop_end: 1.0,
            reverse: false,
            looping: false,
        }
    }
}
impl SamplerSettings {
    pub fn valid(self) -> bool {
        [self.attack, self.decay, self.release]
            .iter()
            .all(|v| (0.0..=5.0).contains(v))
            && (0.0..=1.0).contains(&self.sustain)
            && self.start >= 0.0
            && self.end <= 1.0
            && self.start < self.end
            && self.loop_start >= 0.0
            && self.loop_end <= 1.0
            && self.loop_start < self.loop_end
    }
    fn level(self, age: f64, remaining: f64) -> f32 {
        let a = self.attack as f64;
        let d = self.decay as f64;
        let level = if age < a {
            age / a
        } else if age < a + d {
            1.0 - (1.0 - self.sustain as f64) * (age - a) / d
        } else {
            self.sustain as f64
        };
        let release = if self.release > 0.0 && !self.looping {
            (remaining / self.release as f64).clamp(0.0, 1.0)
        } else {
            1.0
        };
        (level * release) as f32
    }
}
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PianoNote {
    pub key: u8,
    pub step: usize,
    pub length: usize,
    pub velocity: f32,
}
#[derive(Clone, Copy)]
struct NoteVoice {
    osc: synth::Osc,
    ch: usize,
    key: u8,
    phase: f64,
    pos: f64,
    age: f64,
    velocity: f32,
    remaining: f64,
    release: Option<(f64, f32)>,
}
#[derive(Clone, Copy)]
pub struct Pattern {
    pub steps: usize,
    pub triggers: [[bool; 64]; 32],
    pub notes: [[Option<PianoNote>; 128]; 32],
}
impl Default for Pattern {
    fn default() -> Self {
        Self {
            steps: 16,
            triggers: [[false; 64]; 32],
            notes: [[None; 128]; 32],
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Clip {
    pub pattern: usize,
    pub start: usize,
    pub track: usize,
}
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct MixerStrip {
    pub gain: f32,
    pub pan: f32,
    pub mute: bool,
    pub solo: bool,
    pub eq: [f32; 3],
    pub eq_enabled: bool,
}
impl Default for MixerStrip {
    fn default() -> Self {
        Self {
            gain: 1.0,
            pan: 0.0,
            mute: false,
            solo: false,
            eq: [0.0; 3],
            eq_enabled: false,
        }
    }
}
pub struct Engine {
    session_mode:bool,
    session:session::Session,
    session_start:[usize;32],
    pdc: Option<latency::Runtime>,
    automation: Vec<automation::Lane>,
    automation_beat:f64,
    monitor: Option<(usize, [f32;2])>,
    tempo_map: Vec<(usize, f64)>,
    base_bpm: f64,
    synths: [Option<synth::Synth>; 32],
    last_pitch: [f64; 32],
    buses: Vec<dsp::Bus>,
    pool: Option<rayon::ThreadPool>,
    kernel: BlockMixer,
    pre_masks: [u32; 32],
    solo_safe: [bool; 32],
    direct: [bool; 32],
    sends: [[f32; 32]; 32],
    send_order: [usize; 32],
    send_masks: [u32; 32],
    smooth_coeff: f32,
    smoothing: bool,
    dsp_levels: [u32; 32],
    dsp_level_count: usize,
    smooth_sends: [[f32; 32]; 32],
    eq_coeff: [f32; 2],
    eq_gain: [[f32; 3]; 33],
    routing: [usize; 32],
    mixer: [MixerStrip; 33],
    arrangement: [Option<Clip>; 128],
    timeline: timeline::Timeline,
    streams: Vec<streaming::StreamClip>,
    song_end: usize,
    audio_clips: Vec<audio_clip::LoadedClip>,
    patterns: Box<[Pattern]>,
    song: bool,
    last_song_step: Option<usize>,
    notes: [[Option<PianoNote>; 128]; 32],
    poly: [Option<NoteVoice>; 64],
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
    smooth_gain: f32,
}
impl Engine {
    pub fn new(sample_rate: u32, bpm: f64) -> Self {
        assert!(sample_rate > 0 && bpm.is_finite() && (20.0..=300.0).contains(&bpm));
        let mut pattern = [[false; 64]; 32];
        for step in [0, 4, 8, 12] {
            pattern[0][step] = true;
        }
        Self {
            pdc:None,
            automation:vec![],
            session_mode:false,
            session:session::Session::default(),
            session_start:[0;32],
            automation_beat:0.,
            monitor: None,
            synths: [None; 32],
            last_pitch: [0.0; 32],
            buses: (0..33).map(|_| dsp::Bus::new(sample_rate)).collect(),
            pool: None,
            kernel: BlockMixer::new(),
            pre_masks: [0; 32],
            solo_safe: [false; 32],
            direct: [true; 32],
            sends: [[0.0; 32]; 32],
            send_order: std::array::from_fn(|i| i),
            send_masks: [0; 32],
            routing: std::array::from_fn(|i| i),
            dsp_levels: {
                let mut v = [0; 32];
                v[0] = u32::MAX;
                v
            },
            dsp_level_count: 1,
            smooth_sends: [[0.0; 32]; 32],
            smooth_coeff: 1.0 - (-1.0 / (0.005 * sample_rate.max(1) as f32)).exp(),
            smoothing: false,
            eq_coeff: [
                (1.0 - (-std::f64::consts::TAU * 250.0 / sample_rate as f64).exp()) as f32,
                (1.0 - (-std::f64::consts::TAU * 4000.0 / sample_rate as f64).exp()) as f32,
            ],
            eq_gain: [[1.0; 3]; 33],
            mixer: [MixerStrip::default(); 33],
            arrangement: [None; 128],
            timeline: timeline::Timeline::new(bpm, []),
            streams: vec![],
            song_end: 0,
            audio_clips: Vec::new(),
            patterns: vec![Pattern::default(); 64].into_boxed_slice(),
            song: false,
            last_song_step: None,
            tempo_map: Vec::new(),
            base_bpm: bpm,
            notes: [[None; 128]; 32],
            poly: [None; 64],
            sample_rate: sample_rate as f64,
            beat: 0.0,
            bpm,
            playing: true,
            looping: true,
            last_step: None,
            pattern,
            active: std::array::from_fn(|i| i < 4),
            muted: [false; 32],
            solo: [false; 32],
            steps: 16,
            voices: std::array::from_fn(|i| Voice {
                phase: 0.0,
                envelope: 0.0,
                frequency: [440.0, 220.0, 880.0, 660.0][i % 4],
                gain: 0.15,
                pan: 0.0,
                sample: None,
                position: None,
                pitch: 1.0,
                settings: SamplerSettings::default(),
                age: 0.0,
                smooth_gain: 0.15,
            }),
        }
    }
    pub fn set_monitor_frame(&mut self, bus:usize, frame:[f32;2]) {
        self.monitor=if bus<32 {Some((bus,frame.map(|x| if x.is_finite(){x.clamp(-1.,1.)}else{0.})))}else{None};
    }
    pub fn set_tempo_map(&mut self, points: Vec<(usize, f64)>) -> bool {
        if points.len() > 4096
            || points
                .iter()
                .any(|&(s, b)| s >= 4096 || !(20.0..=300.0).contains(&b))
            || points.windows(2).any(|w| w[0].0 >= w[1].0)
        {
            return false;
        }
        self.timeline.update(self.base_bpm, points.iter().copied());
        self.tempo_map = points;
        true
    }
    pub fn set_bpm(&mut self, bpm: f64) -> bool {
        if !(20.0..=300.0).contains(&bpm) {
            return false;
        }
        self.timeline.update(bpm, self.tempo_map.iter().copied());
        self.bpm = if self.song {
            self.tempo_map
                .iter()
                .rev()
                .find(|p| p.0 <= self.last_song_step.unwrap_or(0))
                .map_or(bpm, |p| p.1)
        } else {
            bpm
        };
        self.base_bpm = bpm;
        true
    }
}
/// Independent nodes at each dependency depth, using fixed-size storage.
fn dsp_levels(masks: &[u32; 32], order: &[usize; 32]) -> ([u32; 32], usize) {
    let mut depth = [0usize; 32];
    let mut levels = [0u32; 32];
    let mut count = 0;
    for &i in order {
        let d = depth[i];
        levels[d] |= 1u32 << i;
        count = count.max(d + 1);
        let mut bits = masks[i];
        while bits != 0 {
            let j = bits.trailing_zeros() as usize;
            bits &= bits - 1;
            depth[j] = depth[j].max(d + 1);
        }
    }
    (levels, count)
}

pub mod session;
pub mod plugin_host;
