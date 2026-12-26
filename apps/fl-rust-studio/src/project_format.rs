use super::*;
#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct ProjectPattern {
    pub(super) steps: usize,
    pub(super) triggers: Vec<Vec<bool>>,
    pub(super) notes: Vec<Vec<PianoNote>>,
}
#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct ProjectFile {
    #[serde(default)]
    pub(super) session_slots: [[Option<usize>;8];8],
    #[serde(default)]
    pub(super) automation: Vec<fl_rust_audio::automation::Lane>,
    #[serde(default)]
    pub(super) audio: Vec<media::Region>,
    #[serde(default)]
    pub(super) pre_masks: Vec<u32>,
    #[serde(default)]
    pub(super) solo_safe: Vec<bool>,
    #[serde(default)]
    pub(super) bus_groups: Vec<u8>,
    #[serde(default)]
    pub(super) bus_names: Vec<String>,
    #[serde(default)]
    pub(super) bus_colors: Vec<[u8; 3]>,
    #[serde(default)]
    pub(super) sends: Vec<[f32; 32]>,
    #[serde(default)]
    pub(super) direct: Vec<bool>,
    #[serde(default)]
    pub(super) tempo_map: Vec<tempo_map::TempoPoint>,
    #[serde(default)]
    pub(super) drums: Vec<Option<usize>>,
    #[serde(default)]
    pub(super) pitch: Vec<f32>,
    #[serde(default)]
    pub(super) muted: Vec<bool>,
    #[serde(default)]
    pub(super) solo: Vec<bool>,
    pub(super) format_version: u32,
    pub(super) bpm: f64,
    pub(super) patterns: Vec<ProjectPattern>,
    pub(super) pattern_names: Vec<String>,
    pub(super) clips: Vec<Clip>,
    pub(super) names: Vec<String>,
    pub(super) active: Vec<bool>,
    pub(super) gain: Vec<f32>,
    pub(super) pan: Vec<f32>,
    pub(super) routing: Vec<usize>,
    pub(super) mixer: Vec<MixerStrip>,
    pub(super) effects: Vec<Vec<Fx>>,
    pub(super) synths: Vec<Option<Synth>>,
    pub(super) sampler: Vec<SamplerSettings>,
    pub(super) sample_paths: Vec<Option<std::path::PathBuf>>,
}
impl ProjectFile {
    pub(super) fn empty() -> Self {
        ProjectFile {
            session_slots:[[None;8];8],
            audio: vec![],
            automation:vec![],
            pre_masks: Vec::new(),
            solo_safe: Vec::new(),
            bus_groups: Vec::new(),
            bus_names: Vec::new(),
            bus_colors: Vec::new(),
            sends: Vec::new(),
            direct: Vec::new(),
            tempo_map: Vec::new(),
            format_version: 1,
            drums: vec![None; 32],
            pitch: vec![0.0; 32],
            muted: vec![false; 32],
            solo: vec![false; 32],
            bpm: 120.0,
            patterns: vec![ProjectPattern {
                steps: 16,
                triggers: vec![vec![false; 64]; 32],
                notes: vec![Vec::new(); 32],
            }],
            pattern_names: vec!["Pattern 01".into()],
            clips: Vec::new(),
            names: (1..=32).map(|i| format!("Channel {i}")).collect(),
            active: (0..32).map(|i| i < 4).collect(),
            gain: vec![0.15; 32],
            pan: vec![0.0; 32],
            routing: (0..32).collect(),
            mixer: vec![MixerStrip::default(); 33],
            effects: vec![vec![Fx::default(); 10]; 33],
            synths: vec![None; 32],
            sampler: vec![SamplerSettings::default(); 32],
            sample_paths: vec![None; 32],
        }
    }
}
