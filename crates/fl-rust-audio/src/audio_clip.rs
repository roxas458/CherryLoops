use crate::sampler::Sample;
use std::sync::Arc;
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AudioClip {
    pub start: f64,
    pub length: f64,
    pub offset: f64,
    pub track: usize,
    pub bus: usize,
    pub gain: f32,
    pub pan: f32,
    pub fade_in: f64,
    pub fade_out: f64,
}
impl AudioClip {
    pub fn valid(&self) -> bool {
        [
            self.start,
            self.length,
            self.offset,
            self.fade_in,
            self.fade_out,
        ]
        .iter()
        .all(|v| v.is_finite() && *v >= 0.0)
            && self.length > 0.0
            && self.start + self.length <= 1024.0
            && self.track < 128
            && self.bus < 32
            && (0.0..=2.0).contains(&self.gain)
            && (-1.0..=1.0).contains(&self.pan)
            && self.fade_in + self.fade_out <= self.length
    }
    pub fn split(self, beat: f64, bpm: f64) -> Option<(Self, Self)> {
        if !self.valid()
            || !(20.0..=300.0).contains(&bpm)
            || !(beat > self.start && beat < self.start + self.length)
        {
            return None;
        }
        let left_len = beat - self.start;
        let right_len = self.length - left_len;
        Some((
            Self {
                length: left_len,
                fade_in: self.fade_in.min(left_len),
                fade_out: 0.0,
                ..self
            },
            Self {
                start: beat,
                length: right_len,
                offset: self.offset + left_len * 60.0 / bpm,
                fade_in: 0.0,
                fade_out: self.fade_out.min(right_len),
                ..self
            },
        ))
    }
}
pub struct LoadedClip {
    pub clip: AudioClip,
    pub sample: Arc<Sample>,
}
impl LoadedClip {
    pub fn frame(&self, beat: f64, bpm: f64) -> [f32; 2] {
        let c = self.clip;
        let t = beat - c.start;
        if t < 0.0 || t >= c.length {
            return [0.0; 2];
        }
        let pos = (c.offset + t * 60.0 / bpm) * self.sample.rate as f64;
        c.mix(t, self.sample.frame(pos).unwrap_or_default())
    }
}
impl AudioClip {
    pub(crate) fn mix(self, t: f64, [l, r]: [f32; 2]) -> [f32; 2] {
        let c = self;
        let fade = if c.fade_in > 0.0 {
            (t / c.fade_in).min(1.0)
        } else {
            1.0
        } * if c.fade_out > 0.0 {
            ((c.length - t) / c.fade_out).min(1.0)
        } else {
            1.0
        };
        let g = c.gain * fade as f32;
        [
            l * g * (1.0 - c.pan.max(0.0)),
            r * g * (1.0 + c.pan.min(0.0)),
        ]
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clip_split_and_fades() {
        let c = AudioClip {
            start: 2.0,
            length: 4.0,
            offset: 0.0,
            track: 0,
            bus: 0,
            gain: 1.0,
            pan: 0.0,
            fade_in: 1.0,
            fade_out: 1.0,
        };
        let (a, b) = c.split(4.0, 120.0).unwrap();
        assert_eq!(a.length, 2.0);
        assert_eq!(b.offset, 1.0);
        let l = LoadedClip {
            clip: c,
            sample: Arc::new(Sample {
                frames: vec![[1.0; 2]; 100],
                rate: 10,
            }),
        };
        assert_eq!(l.frame(2.5, 120.0), [0.5; 2]);
        assert_eq!(l.frame(6.0, 120.0), [0.0; 2]);
    }
}
