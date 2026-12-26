//! Browser audition uses a bounded stereo FIFO. Replacing the receiver cancels decoding.
use super::*;
use std::{path::PathBuf, sync::mpsc, time::Duration};
pub(super) type Frames = Consumer<[f32; 2]>;
fn produce(
    path: PathBuf,
    rate: u32,
    mut tx: Producer<[f32; 2]>,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut prev = None;
    let mut phase = 0.0;
    let mut emit = |frame| {
        while tx.push(frame).is_err() {
            if tx.is_abandoned() {
                return Err("Preview closed");
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        Ok(())
    };
    fl_rust_audio::sampler::decode(&path, |packet, src| {
        if rate == 0 {
            return Err("Invalid output rate".into());
        }
        let step = src as f64 / rate as f64;
        for &b in packet {
            if let Some(a) = prev.replace(b) {
                while phase < 1.0 {
                    emit(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * phase as f32))?;
                    phase += step;
                }
                phase -= 1.0;
            }
        }
        Ok(())
    })?;
    let last = prev.ok_or("Empty preview")?;
    if phase < 1.0 {
        emit(last)?;
    }
    Ok(())
}
impl Studio {
    pub(super) fn start_preview(&mut self, path: PathBuf) {
        let (tx, rx) = RingBuffer::new(16384);
        let rate = self.meter.rate.load(Ordering::Relaxed);
        let (errors, report) = mpsc::channel();
        if !self.send(Command::BrowserPreview(rx)) {
            return;
        }
        self.preview_report = Some(report);
        if let Err(e) = std::thread::Builder::new()
            .name("browser-preview".into())
            .spawn(move || {
                if let Err(e) = produce(path, rate, tx) {
                    let _ = errors.send(e.to_string());
                }
            })
        {
            self.status = e.to_string();
        }
    }
    pub(super) fn poll_preview(&mut self) {
        if let Some(rx) = &self.preview_report {
            match rx.try_recv() {
                Ok(msg) => {
                    self.status = msg;
                    self.preview_report = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => self.preview_report = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
    }
}
#[test]
#[ignore = "Requires FL_AUDIO_FIXTURES"]
fn incremental_mp3_preview() {
    let path = PathBuf::from(std::env::var_os("FL_AUDIO_FIXTURES").unwrap()).join("tone.mp3");
    let (tx, mut rx) = RingBuffer::new(2048);
    let handle = std::thread::spawn(move || produce(path, 48000, tx).is_ok());
    let mut count = 0;
    let mut peak = 0f32;
    loop {
        match rx.pop() {
            Ok(frame) => {
                count += 1;
                peak = peak.max(frame[0].abs());
            }
            Err(_) if rx.is_abandoned() && rx.is_empty() => break,
            Err(_) => std::thread::sleep(Duration::from_millis(1)),
        }
    }
    assert!(handle.join().unwrap());
    assert!((47000..50000).contains(&count));
    assert!(peak > 0.01);
}
