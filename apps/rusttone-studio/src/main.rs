use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use rusttone_audio::Engine;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let host = cpal::default_host();
    let device = host.default_output_device().ok_or("No audio output device")?;
    let supported = device.default_output_config()?;
    let config = supported.config();
    let stream = match supported.sample_format() {
        cpal::SampleFormat::F32 => output::<f32>(&device, &config)?,
        cpal::SampleFormat::I16 => output::<i16>(&device, &config)?,
        cpal::SampleFormat::U16 => output::<u16>(&device, &config)?,
        format => return Err(format!("Unsupported sample format: {format:?}").into()),
    };
    stream.play()?;
    println!("RustTone Studio 0.1.0 | 120 BPM | Press Enter to stop");
    std::io::stdin().read_line(&mut String::new())?;
    Ok(())
}
fn output<T: cpal::SizedSample + cpal::FromSample<f32>>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
) -> Result<cpal::Stream, cpal::BuildStreamError> {
    let mut engine = Engine::new(config.sample_rate.0, 120.0);
    let channels = config.channels as usize;
    device.build_output_stream(config, move |data: &mut [T], _| {
        for frame in data.chunks_mut(channels) {
            let sample = engine.next_sample();
            for channel in frame { *channel = T::from_sample(sample); }
        }
    }, |err| eprintln!("Audio stream error: {err}"), None)
}
