//! FL Rust Synth: bounded, allocation-free oscillator voice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Wave {
    Sine,
    Triangle,
    Saw,
    Square,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Filter {
    Off,
    LowPass,
    HighPass,
    BandPass,
}
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Synth {
    pub width: f32,
    pub lfo_filter: f32,
    pub lfo_amp: f32,
    pub glide: f32,
    pub filter: Filter,
    pub cutoff: f32,
    pub resonance: f32,
    pub tune: [f32; 2],
    pub gain: [f32; 2],
    pub waves: [Wave; 2],
    pub mix: f32,
    pub noise: f32,
    pub attack: f32,
    pub decay: f32,
    pub sustain: f32,
    pub release: f32,
    pub lfo_hz: f32,
    pub lfo_depth: f32,
    pub unison: bool,
    pub detune: f32,
}
impl Default for Synth {
    fn default() -> Self {
        Self {
            width: 0.8,
            lfo_filter: 0.0,
            lfo_amp: 0.0,
            glide: 0.0,
            filter: Filter::Off,
            cutoff: 8000.0,
            resonance: 0.707,
            tune: [0.0; 2],
            gain: [1.0; 2],
            waves: [Wave::Sine, Wave::Triangle],
            mix: 0.25,
            noise: 0.0,
            attack: 0.01,
            decay: 0.1,
            sustain: 0.7,
            release: 0.15,
            lfo_hz: 5.0,
            lfo_depth: 0.0,
            unison: false,
            detune: 8.0,
        }
    }
}
impl Synth {
    pub fn preset(i: usize) -> Self {
        match i {
            1 => Self {
                waves: [Wave::Saw, Wave::Square],
                unison: true,
                mix: 0.4,
                ..Self::default()
            },
            2 => Self {
                waves: [Wave::Triangle, Wave::Sine],
                attack: 0.4,
                release: 0.8,
                unison: true,
                ..Self::default()
            },
            3 => Self {
                waves: [Wave::Square, Wave::Triangle],
                noise: 0.15,
                decay: 0.08,
                sustain: 0.3,
                ..Self::default()
            },
            _ => Self::default(),
        }
    }
    pub fn valid(self) -> bool {
        [self.width, self.lfo_filter, self.lfo_amp]
            .iter()
            .all(|x| (0.0..=1.0).contains(x))
            && (0.0..=2.0).contains(&self.glide)
            && (20.0..=20000.0).contains(&self.cutoff)
            && (0.5..=10.0).contains(&self.resonance)
            && self.tune.iter().all(|x| (-24.0..=24.0).contains(x))
            && self.gain.iter().all(|x| (0.0..=1.0).contains(x))
            && [self.mix, self.noise, self.sustain, self.lfo_depth]
                .iter()
                .all(|x| (0.0..=1.0).contains(x))
            && [self.attack, self.decay, self.release]
                .iter()
                .all(|x| (0.0..=5.0).contains(x))
            && (0.1..=20.0).contains(&self.lfo_hz)
            && (0.0..=50.0).contains(&self.detune)
    }
    pub fn envelope(self, t: f64) -> f32 {
        let a = self.attack as f64;
        let d = self.decay as f64;
        if t < a {
            (t / a) as f32
        } else if t < a + d {
            1.0 - (1.0 - self.sustain) * ((t - a) / d) as f32
        } else {
            self.sustain
        }
    }
}
#[derive(Clone, Copy)]
pub struct Osc {
    phase: [f64; 4],
    rng: u32,
    ic1: [f64; 2],
    ic2: [f64; 2],
    hz: f64,
}
impl Osc {
    pub fn new(seed: u32) -> Self {
        Self {
            phase: [0.0; 4],
            rng: seed.max(1),
            ic1: [0.0; 2],
            ic2: [0.0; 2],
            hz: 0.0,
        }
    }
    fn blep(p: f64, d: f64) -> f64 {
        if d <= 0.0 {
            return 0.0;
        }
        if p < d {
            let t = p / d;
            t + t - t * t - 1.0
        } else if p > 1.0 - d {
            let t = (p - 1.0) / d;
            t * t + t + t + 1.0
        } else {
            0.0
        }
    }
    fn wave(w: Wave, p: f64, d: f64) -> f32 {
        match w {
            Wave::Sine => (p * std::f64::consts::TAU).sin() as f32,
            Wave::Triangle => 1.0 - 4.0 * (p as f32 - 0.5).abs(),
            Wave::Saw => (2.0 * p - 1.0 - Self::blep(p, d)) as f32,
            Wave::Square => {
                ((if p < 0.5 { 1.0 } else { -1.0 }) + Self::blep(p, d)
                    - Self::blep((p + 0.5).fract(), d)) as f32
            }
        }
    }
    pub fn set_start_pitch(&mut self, hz: f64) {
        self.hz = hz;
    }
    pub fn render(&mut self, s: Synth, hz: f64, age: f64, rate: f64) -> f32 {
        let [l, r] = self.render_stereo(s, hz, age, rate);
        (l + r) * 0.5
    }
    pub fn render_stereo(&mut self, s: Synth, hz: f64, age: f64, rate: f64) -> [f32; 2] {
        if self.hz <= 0.0 || s.glide == 0.0 {
            self.hz = hz;
        } else {
            self.hz += (hz - self.hz) * (1.0 - (-1.0 / (rate * s.glide as f64)).exp());
        }
        let lfo = (age * std::f64::consts::TAU * s.lfo_hz as f64).sin();
        let vibrato = if s.lfo_depth == 0.0 {
            1.0
        } else {
            2_f64.powf(lfo * s.lfo_depth as f64 / 12.0)
        };
        let mut out = [0.0_f32; 2];
        let count = if s.unison { 4 } else { 2 };
        for i in 0..count {
            let detune = if s.unison {
                if i < 2 { -s.detune } else { s.detune }
            } else {
                0.0
            };
            let f = self.hz
                * vibrato
                * 2_f64.powf(detune as f64 / 1200.0 + s.tune[i % 2] as f64 / 12.0);
            let weight = if i % 2 == 0 { 1.0 - s.mix } else { s.mix };
            if f < rate * 0.49 {
                let x =
                    Self::wave(s.waves[i % 2], self.phase[i], f / rate) * weight * s.gain[i % 2];
                let pan = if s.unison {
                    if i < 2 { -s.width } else { s.width }
                } else {
                    0.0
                };
                out[0] += x * (1.0 - pan.max(0.0));
                out[1] += x * (1.0 + pan.min(0.0));
            }
            self.phase[i] = (self.phase[i] + f / rate).fract();
        }
        let norm = if s.unison { 1.0 / (2.0 - s.width) } else { 1.0 };
        let g = if s.filter == Filter::Off {
            0.0
        } else {
            (std::f64::consts::PI
                * (s.cutoff as f64 * 2_f64.powf(lfo * s.lfo_filter as f64 * 3.0))
                    .clamp(20.0, rate * 0.45)
                / rate)
                .tan()
        };
        let k = 1.0 / s.resonance as f64;
        let a = 1.0 / (1.0 + g * (g + k));
        for i in 0..2 {
            let noise = if s.noise > 0.0 {
                self.rng ^= self.rng << 13;
                self.rng ^= self.rng >> 17;
                self.rng ^= self.rng << 5;
                self.rng as f32 / u32::MAX as f32 * 2.0 - 1.0
            } else {
                0.0
            };
            let x = (out[i] * norm * (1.0 - s.noise) + noise * s.noise)
                * (1.0 - s.lfo_amp * (0.5 - 0.5 * lfo as f32));
            out[i] = if s.filter == Filter::Off {
                x
            } else {
                let v3 = x as f64 - self.ic2[i];
                let v1 = a * (self.ic1[i] + g * v3);
                let v2 = self.ic2[i] + g * v1;
                self.ic1[i] = 2.0 * v1 - self.ic1[i];
                self.ic2[i] = 2.0 * v2 - self.ic2[i];
                match s.filter {
                    Filter::LowPass => v2 as f32,
                    Filter::HighPass => (x as f64 - k * v1 - v2) as f32,
                    Filter::BandPass => v1 as f32,
                    Filter::Off => x,
                }
            };
        }
        out
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn presets_bounded() {
        for i in 0..4 {
            let s = Synth::preset(i);
            assert!(s.valid());
            let mut o = Osc::new(1);
            for n in 0..1000 {
                let x = o.render(s, 440.0, n as f64 / 48000.0, 48000.0);
                assert!(x.is_finite() && x.abs() <= 1.001);
            }
        }
    }
}

#[cfg(test)]
mod filter_tests {
    use super::*;
    #[test]
    fn stable_filters() {
        for filter in [Filter::LowPass, Filter::HighPass, Filter::BandPass] {
            let s = Synth {
                filter,
                cutoff: 19000.0,
                resonance: 10.0,
                ..Synth::default()
            };
            let mut o = Osc::new(1);
            for n in 0..48000 {
                assert!(o.render(s, 440.0, n as f64 / 48000.0, 48000.0).is_finite());
            }
        }
    }
}

#[cfg(test)]
mod stereo_tests {
    use super::*;
    #[test]
    fn stereo_unison() {
        let mut o = Osc::new(1);
        let s = Synth {
            unison: true,
            width: 1.0,
            ..Synth::default()
        };
        assert!((0..1000).any(|n| {
            let [l, r] = o.render_stereo(s, 440.0, n as f64 / 48000.0, 48000.0);
            (l - r).abs() > 0.01
        }));
    }
}
