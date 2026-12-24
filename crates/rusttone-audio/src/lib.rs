pub struct Engine {
    sample_rate: f64,
    phase: f64,
    beat: f64,
    bpm: f64,
}
impl Engine {
    pub fn new(sample_rate: u32, bpm: f64) -> Self {
        assert!(sample_rate > 0 && bpm.is_finite() && bpm > 0.0);
        Self { sample_rate: sample_rate as f64, phase: 0.0, beat: 0.0, bpm }
    }
    pub fn next_sample(&mut self) -> f32 {
        let envelope = (1.0 - self.beat.fract() * 12.0).max(0.0);
        let sample = (self.phase * std::f64::consts::TAU).sin() * envelope * 0.15;
        self.phase = (self.phase + 440.0 / self.sample_rate).fract();
        self.beat += self.bpm / (60.0 * self.sample_rate);
        sample as f32
    }
    pub fn beat(&self) -> f64 { self.beat }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clock_and_signal() {
        let mut engine = Engine::new(48000, 120.0);
        let mut peak = 0.0_f32;
        for _ in 0..48000 {
            peak = peak.max(engine.next_sample().abs());
        }
        assert!((engine.beat() - 2.0).abs() < 1e-8);
        assert!(peak > 0.1 && peak <= 0.15);
    }
}
