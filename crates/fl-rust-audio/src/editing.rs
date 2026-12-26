use crate::sampler::Sample;
use std::{ops::Range, path::Path};

/// Destructive operations on a separate, in-memory audio document.
#[derive(Clone, Copy, Debug)]
pub enum Operation {
    Reverse,
    Normalize,
    RemoveDc,
    FadeIn,
    FadeOut,
    Silence,
    Delete,
}
pub fn apply(sample: &mut Sample, range: Range<usize>, op: Operation) -> bool {
    if range.start >= range.end || range.end > sample.frames.len() {
        return false;
    }
    if matches!(op, Operation::Delete) {
        if range.len() == sample.frames.len() { return false; }
        sample.frames.drain(range);
        return true;
    }
    let frames = &mut sample.frames[range];
    match op {
        Operation::Reverse => frames.reverse(),
        Operation::Normalize => {
            let peak = frames.iter().flatten().fold(0.0_f32, |p, x| p.max(x.abs()));
            if peak > 0.0 { for x in frames.iter_mut().flatten() { *x /= peak; } }
        }
        Operation::RemoveDc => {
            let mut sum = [0.0_f64; 2];
            for f in frames.iter() { for c in 0..2 { sum[c] += f[c] as f64; } }
            let n = frames.len() as f64;
            for f in frames.iter_mut() { for c in 0..2 { f[c] = (f[c] - (sum[c]/n) as f32).clamp(-1.0, 1.0); } }
        }
        Operation::FadeIn | Operation::FadeOut => {
            let n = frames.len().saturating_sub(1).max(1) as f32;
            for (i, f) in frames.iter_mut().enumerate() {
                let t = i as f32 / n;
                let gain = if matches!(op, Operation::FadeIn) { t } else { 1.0-t };
                for x in f { *x *= gain; }
            }
        }
        Operation::Silence => frames.fill([0.0; 2]),
        Operation::Delete => unreachable!(),
    }
    true
}
/// Create a new floating-point WAV without overwriting an existing source.
pub fn export(sample: &Sample, path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    if sample.rate == 0 || sample.frames.is_empty() { return Err("Empty audio".into()); }
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    {
        let mut writer = hound::WavWriter::new(tmp.as_file_mut(), hound::WavSpec {
            channels: 2, sample_rate: sample.rate, bits_per_sample: 32, sample_format: hound::SampleFormat::Float,
        })?;
        for x in sample.frames.iter().flatten() { writer.write_sample(*x)?; }
        writer.finalize()?;
    }
    tmp.as_file().sync_all()?;
    tmp.persist_noclobber(path)?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edit_and_export() {
        let mut s = Sample { frames: vec![[0.25;2], [0.5;2], [-0.25;2]], rate: 48000 };
        assert!(apply(&mut s, 0..2, Operation::Reverse));
        assert_eq!(s.frames[0], [0.5;2]);
        assert!(apply(&mut s, 0..2, Operation::Normalize));
        assert_eq!(s.frames[0], [1.0;2]);
        assert!(!apply(&mut s, 0..4, Operation::Delete));
        assert!(apply(&mut s, 1..3, Operation::FadeOut));
        assert_eq!(s.frames[2], [0.0;2]);
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("edit.wav");
        export(&s, &p).unwrap();
        assert_eq!(Sample::load(&p).unwrap().frames, s.frames);
        assert!(export(&s, &p).is_err());
    }
}

/// Windowed 1024-point spectrum, bounded work on the editor thread.
pub fn spectrum(frames:&[[f32;2]])->Vec<f32>{
    const N:usize=1024;
    let mut x=[0.0_f64;N];
    for (i,f) in frames.iter().take(N).enumerate(){
        x[i]=(f[0] as f64+f[1] as f64)*0.5*(0.5-0.5*(std::f64::consts::TAU*i as f64/(N-1) as f64).cos());
    }
    (0..=N/2).map(|k|{
        let (mut re,mut im)=(0.,0.);
        for (i,v) in x.iter().enumerate(){let a=std::f64::consts::TAU*k as f64*i as f64/N as f64;re+=v*a.cos();im-=v*a.sin();}
        (re.hypot(im)*4./N as f64) as f32
    }).collect()
}
#[test]
fn spectrum_tone(){
    let f:Vec<_>=(0..1024).map(|i|[(std::f32::consts::TAU*32.*i as f32/1024.).sin();2]).collect();
    let bins=spectrum(&f);
    assert_eq!(bins.iter().enumerate().max_by(|a,b|a.1.total_cmp(b.1)).unwrap().0,32);
}
