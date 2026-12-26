use std::path::Path;

pub struct Sample {
    pub frames: Vec<[f32; 2]>,
    pub rate: u32,
}
impl Sample {
    pub fn load(path: impl AsRef<Path>) -> Result<Self, Box<dyn std::error::Error>> {
        let path = path.as_ref();
        if !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("wav"))
        {
            return Self::load_compressed(path);
        }
        let mut reader = hound::WavReader::open(path)?;
        let spec = reader.spec();
        if reader.duration() > 32_000_000 {
            return Err("Audio exceeds sampler limit; use Playlist".into());
        }
        if !(1..=2).contains(&spec.channels) || spec.sample_rate == 0 {
            return Err("Expected mono or stereo WAV".into());
        }
        let values: Vec<f32> = match spec.sample_format {
            hound::SampleFormat::Float => reader.samples::<f32>().collect::<Result<_, _>>()?,
            hound::SampleFormat::Int => {
                let scale = 2_f64.powi(i32::from(spec.bits_per_sample) - 1);
                reader
                    .samples::<i32>()
                    .map(|v| v.map(|x| (x as f64 / scale) as f32))
                    .collect::<Result<_, _>>()?
            }
        };
        let frames = values
            .chunks_exact(spec.channels as usize)
            .map(|c| {
                let clean = |x: f32| {
                    if x.is_finite() {
                        x.clamp(-1.0, 1.0)
                    } else {
                        0.0
                    }
                };
                [clean(c[0]), clean(*c.get(1).unwrap_or(&c[0]))]
            })
            .collect::<Vec<_>>();
        if frames.is_empty() {
            return Err("Empty WAV".into());
        }
        Ok(Self {
            frames,
            rate: spec.sample_rate,
        })
    }
    fn load_compressed(path: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        let mut frames = Vec::new();
        let rate = decode(path, |packet, _| {
            if frames.len() + packet.len() > 32_000_000 {
                return Err("Audio exceeds sampler limit; use Playlist".into());
            }
            frames.try_reserve(packet.len())?;
            frames.extend_from_slice(packet);
            Ok(())
        })?;
        if frames.is_empty() {
            return Err("Empty audio".into());
        }
        Ok(Self { frames, rate })
    }
    pub fn frame(&self, position: f64) -> Option<[f32; 2]> {
        if !position.is_finite() || position < 0.0 {
            return None;
        }
        let i = position.floor() as usize;
        let a = *self.frames.get(i)?;
        let b = self.frames.get(i + 1).copied().unwrap_or(a);
        let t = position.fract() as f32;
        Some([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t])
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stereo_interpolation() {
        let s = Sample {
            frames: vec![[0.0, 1.0], [1.0, 0.0]],
            rate: 22050,
        };
        assert_eq!(s.frame(0.5), Some([0.5, 0.5]));
        assert_eq!(s.frame(2.0), None);
    }
}

/// Stream decoded interleaved stereo frames one bounded packet at a time.
pub fn decode(
    path: &Path,
    mut emit: impl FnMut(&[[f32; 2]], u32) -> Result<(), Box<dyn std::error::Error>>,
) -> Result<u32, Box<dyn std::error::Error>> {
    use symphonia::core::{
        audio::SampleBuffer, codecs::DecoderOptions, errors::Error, formats::FormatOptions,
        io::MediaSourceStream, meta::MetadataOptions, probe::Hint,
    };
    let source = MediaSourceStream::new(Box::new(std::fs::File::open(path)?), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let mut format = symphonia::default::get_probe()
        .format(
            &hint,
            source,
            &FormatOptions {
                enable_gapless: true,
                ..Default::default()
            },
            &MetadataOptions::default(),
        )?
        .format;
    let track = format.default_track().ok_or("No audio track")?;
    let id = track.id;
    let mut decoder =
        symphonia::default::get_codecs().make(&track.codec_params, &DecoderOptions::default())?;
    let mut frames = Vec::new();
    let mut rate = 0;
    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(Error::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(e.into()),
        };
        if packet.track_id() != id {
            continue;
        }
        let decoded = decoder.decode(&packet)?;
        let spec = *decoded.spec();
        let channels = spec.channels.count();
        if !(1..=2).contains(&channels) || spec.rate == 0 {
            return Err("Expected mono or stereo audio".into());
        }
        if rate != 0 && rate != spec.rate {
            return Err("Changing sample rate is unsupported".into());
        }
        rate = spec.rate;
        let mut buffer = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
        buffer.copy_interleaved_ref(decoded);
        let clean = |x: f32| {
            if x.is_finite() {
                x.clamp(-1.0, 1.0)
            } else {
                0.0
            }
        };
        frames.clear();
        let count = buffer.samples().len() / channels;

        frames.try_reserve(count)?;
        for c in buffer.samples().chunks_exact(channels) {
            frames.push([clean(c[0]), clean(*c.get(1).unwrap_or(&c[0]))]);
        }
        emit(&frames, rate)?;
    }
    Ok(rate)
}
