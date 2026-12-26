#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Kind {
    Empty,
    Reverb,
    Delay,
    Compressor,
    Limiter,
    LowPass,
    HighPass,
}
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct Fx {
    pub kind: Kind,
    pub enabled: bool,
    pub wet: f32,
    pub amount: f32,
}
impl Default for Fx {
    fn default() -> Self {
        Self {
            kind: Kind::Empty,
            enabled: true,
            wet: 0.5,
            amount: 0.5,
        }
    }
}
pub struct Processor {
    buffer: Vec<[f32; 2]>,
    cursor: usize,
    valid: usize,
    wet: f32,
    amount: f32,
    smoothing: f32,
    previous: Kind,
    low: [f32; 2],
    env: f32,
}
impl Processor {
    pub fn new(rate: u32) -> Self {
        Self::with_buffer(rate, true)
    }
    pub fn with_buffer(rate: u32, delay: bool) -> Self {
        Self {
            buffer: if delay {
                vec![[0.0; 2]; (rate as usize).max(2)]
            } else {
                Vec::new()
            },
            cursor: 0,
            valid: 0,
            wet: 0.0,
            amount: 0.0,
            smoothing: 1.0 - (-1.0 / (0.01 * rate.max(1) as f32)).exp(),
            previous: Kind::Empty,
            low: [0.0; 2],
            env: 0.0,
        }
    }
    pub fn process(&mut self, x: [f32; 2], fx: Fx, rate: f32) -> [f32; 2] {
        if fx.kind != self.previous {
            self.previous = fx.kind;
            self.low = [0.0; 2];
            self.env = 0.0;
            self.cursor = 0;
            self.valid = 0;
            self.wet = fx.wet;
            self.amount = fx.amount;
        }
        if !fx.enabled || fx.kind == Kind::Empty {
            return x;
        }
        self.amount += (fx.amount - self.amount) * self.smoothing;
        self.wet += (fx.wet - self.wet) * self.smoothing;
        let a = self.amount.clamp(0.0, 1.0);
        let mut y = x;
        match fx.kind {
            Kind::Delay | Kind::Reverb => {
                let seconds = if fx.kind == Kind::Delay {
                    0.05 + 0.7 * a
                } else {
                    0.029 + 0.07 * a
                };
                let len = self.buffer.len();
                if len < 2 {
                    return x;
                }
                let d = ((seconds * rate) as usize).clamp(1, len.max(2) - 1);
                let tap = if d <= self.valid {
                    self.buffer[(self.cursor + len - d % len) % len]
                } else {
                    [0.0; 2]
                };
                let d2 = (d / 2).max(1);
                let second = if d2 <= self.valid {
                    self.buffer[(self.cursor + len - d2 % len) % len]
                } else {
                    [0.0; 2]
                };
                for k in 0..2 {
                    y[k] = if fx.kind == Kind::Reverb {
                        0.65 * tap[k] + 0.35 * second[1 - k]
                    } else {
                        tap[k]
                    };
                    self.buffer[self.cursor][k] = x[k] + y[k] * (0.2 + 0.65 * a);
                }
                self.cursor = (self.cursor + 1) % len;
                self.valid = (self.valid + 1).min(len);
            }
            Kind::LowPass | Kind::HighPass => {
                let cutoff = (40.0 * 400_f32.powf(a)).min(rate * 0.45);
                let alpha = 1.0 - (-std::f32::consts::TAU * cutoff / rate).exp();
                for k in 0..2 {
                    self.low[k] += alpha * (x[k] - self.low[k]);
                    y[k] = if fx.kind == Kind::LowPass {
                        self.low[k]
                    } else {
                        x[k] - self.low[k]
                    };
                }
            }
            Kind::Compressor => {
                let peak = x[0].abs().max(x[1].abs());
                let time = if peak > self.env { 0.005 } else { 0.1 };
                self.env += (peak - self.env) * (1.0 - (-1.0 / (time * rate)).exp());
                let threshold = 0.1 + 0.7 * (1.0 - a);
                let ratio = 2.0 + 8.0 * a;
                let gain = if self.env > threshold {
                    (self.env / threshold).powf(1.0 / ratio - 1.0)
                } else {
                    1.0
                };
                y = x.map(|v| v * gain);
            }
            Kind::Limiter => {
                let ceiling = 0.1 + 0.89 * (1.0 - a);
                let peak = x[0].abs().max(x[1].abs());
                y = x.map(|v| v * (ceiling / peak.max(ceiling)));
            }
            Kind::Empty => {}
        }
        let wet = self.wet.clamp(0.0, 1.0);
        std::array::from_fn(|k| x[k] * (1.0 - wet) + y[k] * wet)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn limiter_and_bypass() {
        let mut p = Processor::new(48000);
        let mut f = Fx {
            kind: Kind::Limiter,
            wet: 1.0,
            amount: 1.0,
            enabled: true,
        };
        assert!((p.process([1.0, -0.5], f, 48000.0)[0] - 0.1).abs() < 1e-6);
        f.enabled = false;
        assert_eq!(p.process([1.0, -0.5], f, 48000.0), [1.0, -0.5]);
    }
    #[test]
    fn delay_impulse() {
        let mut p = Processor::new(1000);
        let f = Fx {
            kind: Kind::Delay,
            wet: 1.0,
            amount: 0.0,
            enabled: true,
        };
        assert_eq!(p.process([1.0; 2], f, 1000.0), [0.0; 2]);
        for _ in 1..50 {
            p.process([0.0; 2], f, 1000.0);
        }
        assert_eq!(p.process([0.0; 2], f, 1000.0), [1.0; 2]);
    }
}

#[cfg(test)]
mod stability_tests {
    use super::*;
    #[test]
    fn dry_is_identity() {
        for kind in [
            Kind::Reverb,
            Kind::Delay,
            Kind::Compressor,
            Kind::Limiter,
            Kind::LowPass,
            Kind::HighPass,
        ] {
            let mut p = Processor::new(48000);
            assert_eq!(
                p.process(
                    [0.3, -0.7],
                    Fx {
                        kind,
                        wet: 0.0,
                        ..Default::default()
                    },
                    48000.0
                ),
                [0.3, -0.7]
            );
        }
    }
    #[test]
    fn filters_dc() {
        for kind in [Kind::LowPass, Kind::HighPass] {
            let mut p = Processor::new(48000);
            let mut y = [0.0; 2];
            for _ in 0..48000 {
                y = p.process(
                    [0.5; 2],
                    Fx {
                        kind,
                        wet: 1.0,
                        ..Default::default()
                    },
                    48000.0,
                );
            }
            let expected = if kind == Kind::LowPass { 0.5 } else { 0.0 };
            assert!((y[0] - expected).abs() < 0.001);
        }
    }
    #[test]
    fn compressor_reduces_sustained_peak() {
        let mut p = Processor::new(48000);
        let mut y = [0.0; 2];
        for _ in 0..48000 {
            y = p.process(
                [1.0; 2],
                Fx {
                    kind: Kind::Compressor,
                    wet: 1.0,
                    amount: 1.0,
                    enabled: true,
                },
                48000.0,
            );
        }
        assert!(y[0] > 0.0 && y[0] < 0.5);
    }
    #[test]
    fn reverb_tail_is_finite() {
        let mut p = Processor::new(1000);
        let f = Fx {
            kind: Kind::Reverb,
            wet: 1.0,
            amount: 0.5,
            enabled: true,
        };
        p.process([1.0; 2], f, 1000.0);
        let mut peak = 0.0_f32;
        for _ in 0..2000 {
            for x in p.process([0.0; 2], f, 1000.0) {
                assert!(x.is_finite());
                peak = peak.max(x.abs());
            }
        }
        assert!(peak > 0.0);
    }
}

#[cfg(test)]
mod chain_tests {
    use super::*;
    #[test]
    fn chain_and_reset() {
        let mut a = Processor::new(1000);
        let mut b = Processor::new(1000);
        let delay = Fx {
            kind: Kind::Delay,
            wet: 1.0,
            amount: 0.0,
            enabled: true,
        };
        let limiter = Fx {
            kind: Kind::Limiter,
            wet: 1.0,
            amount: 1.0,
            enabled: true,
        };
        for i in 0..51 {
            let y = b.process(
                a.process(if i == 0 { [1.0; 2] } else { [0.0; 2] }, delay, 1000.0),
                limiter,
                1000.0,
            );
            assert!((y[0] - if i == 50 { 0.1 } else { 0.0 }).abs() < 1e-6);
        }
        a.process([0.0; 2], Fx::default(), 1000.0);
        for _ in 0..100 {
            assert_eq!(a.process([0.0; 2], delay, 1000.0), [0.0; 2]);
        }
    }
}

#[cfg(test)]
mod memory_tests {
    use super::*;
    #[test]
    fn empty_slot_has_no_delay_buffer() {
        let mut p = Processor::with_buffer(48000, false);
        assert_eq!(p.buffer.capacity(), 0);
        assert_eq!(p.process([0.2; 2], Fx::default(), 48000.0), [0.2; 2]);
    }
}

impl Fx {
 /// Native effects have no mandatory buffering latency. Echo/reverb taps are intentional musical delays, not PDC.
 pub fn latency_samples(&self)->u32 {0}
}
