use std::path::Path;

pub struct Sample {
    pub frames: Vec<[f32; 2]>,
    pub rate: u32,
}
impl Sample {
    pub fn load(path: impl AsRef<Path>) -> Result<Self, Box<dyn std::error::Error>> {
        let mut reader = hound::WavReader::open(path)?;
        let spec = reader.spec();
        if !(1..=2).contains(&spec.channels) || spec.sample_rate == 0 {
            return Err("Expected mono or stereo WAV".into());
        }
        let values: Vec<f32> = match spec.sample_format {
            hound::SampleFormat::Float => reader.samples::<f32>().collect::<Result<_, _>>()?,
            hound::SampleFormat::Int => {
                let scale = 2_f64.powi(i32::from(spec.bits_per_sample) - 1);
                reader.samples::<i32>().map(|v| v.map(|x| (x as f64 / scale) as f32)).collect::<Result<_, _>>()?
            }
        };
        let frames = values.chunks_exact(spec.channels as usize).map(|c| {
            let clean = |x: f32| if x.is_finite() { x.clamp(-1.0, 1.0) } else { 0.0 };
            [clean(c[0]), clean(*c.get(1).unwrap_or(&c[0]))]
        }).collect::<Vec<_>>();
        if frames.is_empty() { return Err("Empty WAV".into()); }
        Ok(Self { frames, rate: spec.sample_rate })
    }
    pub fn frame(&self, position: f64) -> Option<[f32; 2]> {
        if !position.is_finite() || position < 0.0 { return None; }
        let i = position.floor() as usize;
        let a = *self.frames.get(i)?;
        let b = self.frames.get(i + 1).copied().unwrap_or(a);
        let t = position.fract() as f32;
        Some([a[0] + (b[0]-a[0])*t, a[1] + (b[1]-a[1])*t])
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stereo_interpolation() {
        let s = Sample { frames: vec![[0.0, 1.0], [1.0, 0.0]], rate: 22050 };
        assert_eq!(s.frame(0.5), Some([0.5, 0.5]));
        assert_eq!(s.frame(2.0), None);
    }
}
