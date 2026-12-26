use super::*;

pub(super) fn waveform(s: &Sample) -> Vec<f32> {
    let chunk = (s.frames.len() / 256).max(1);
    s.frames
        .chunks(chunk)
        .map(|c| {
            c.iter()
                .fold(0.0_f32, |p, f| p.max(f[0].abs()).max(f[1].abs()))
        })
        .collect()
}
pub(super) fn drum(kind: usize) -> Sample {
    let rate = 48000;
    let length = [0.35, 0.22, 0.09, 0.25][kind];
    let mut seed = 123456789_u32;
    let mut phase = 0.0_f32;
    let mut previous = 0.0_f32;
    let frames = (0..(length * rate as f32) as usize)
        .map(|i| {
            let t = i as f32 / rate as f32;
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let noise = (seed as f64 / u32::MAX as f64 * 2.0 - 1.0) as f32;
            let high = (noise - previous) * 0.5;
            previous = noise;
            phase += std::f32::consts::TAU * (45.0 + 110.0 * (-t * 35.0).exp()) / rate as f32;
            let x = match kind {
                0 => phase.sin() * (-t * 15.0).exp(),
                1 => {
                    (noise * 0.75 + (t * 180.0 * std::f32::consts::TAU).sin() * 0.25)
                        * (-t * 23.0).exp()
                }
                2 => high * (-t * 65.0).exp(),
                _ => high * (0.6 * (-t * 20.0).exp() + 0.4 * (-((t - 0.018).abs()) * 160.0).exp()),
            };
            let fade = (t * 1000.0).min(1.0) * ((length - t) * 200.0).clamp(0.0, 1.0);
            [x * fade * 0.85; 2]
        })
        .collect();
    Sample { frames, rate }
}
