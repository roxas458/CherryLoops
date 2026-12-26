use super::*;
impl Engine {
    pub fn set_fx(&mut self, bus: usize, slot: usize, fx: effects::Fx) -> bool {
        if bus >= 33
            || slot >= 10
            || !(0.0..=1.0).contains(&fx.wet)
            || !(0.0..=1.0).contains(&fx.amount)
        {
            return false;
        }
        if self.fx[bus][slot].kind != fx.kind {
            self.processors[bus * 10 + slot] = effects::Processor::with_buffer(
                self.sample_rate as u32,
                matches!(fx.kind, effects::Kind::Delay | effects::Kind::Reverb),
            );
        }
        self.fx[bus][slot] = fx;
        true
    }
    pub fn swap_fx(
        &mut self,
        bus: usize,
        slot: usize,
        fx: effects::Fx,
        processor: Option<effects::Processor>,
    ) -> Option<effects::Processor> {
        if bus >= 33 || slot >= 10 {
            return processor;
        }
        if !(0.0..=1.0).contains(&fx.wet) || !(0.0..=1.0).contains(&fx.amount) {
            return processor;
        }
        let old = if self.fx[bus][slot].kind != fx.kind {
            let Some(p) = processor else {
                return None;
            };
            Some(std::mem::replace(&mut self.processors[bus * 10 + slot], p))
        } else {
            processor
        };
        self.fx[bus][slot] = fx;
        old
    }
    pub fn set_send_pre(&mut self, from: usize, to: usize, pre: bool) -> bool {
        if from >= 32 || to >= 32 || from == to {
            return false;
        }
        if pre {
            self.pre_masks[from] |= 1u32 << to;
        } else {
            self.pre_masks[from] &= !(1u32 << to);
        }
        true
    }
    pub fn set_solo_safe(&mut self, bus: usize, v: bool) -> bool {
        if bus >= 32 {
            return false;
        }
        self.solo_safe[bus] = v;
        true
    }
    pub fn set_direct(&mut self, bus: usize, enabled: bool) -> bool {
        if bus >= 32 {
            return false;
        }
        self.direct[bus] = enabled;
        true
    }
    pub fn set_send(&mut self, from: usize, to: usize, gain: f32) -> bool {
        if from >= 32 || to >= 32 || from == to || !(0.0..=1.0).contains(&gain) {
            return false;
        }
        let mut masks = self.send_masks;
        if gain == 0.0 {
            masks[from] &= !(1u32 << to);
        } else {
            masks[from] |= 1u32 << to;
        }
        let mut indegree = [0u8; 32];
        for mask in masks {
            let mut bits = mask;
            while bits != 0 {
                let j = bits.trailing_zeros() as usize;
                bits &= bits - 1;
                indegree[j] += 1;
            }
        }
        let mut order = [0usize; 32];
        let mut used = 0u32;
        for slot in &mut order {
            let Some(i) = (0..32).find(|&i| indegree[i] == 0 && used & (1u32 << i) == 0) else {
                return false;
            };
            *slot = i;
            used |= 1u32 << i;
            let mut bits = masks[i];
            while bits != 0 {
                let j = bits.trailing_zeros() as usize;
                bits &= bits - 1;
                indegree[j] -= 1;
            }
        }
        let (levels, count) = dsp_levels(&masks, &order);
        self.dsp_levels = levels;
        self.dsp_level_count = count;
        if gain == 0.0 {
            self.smooth_sends[from][to] = 0.0;
        }
        self.sends[from][to] = gain;
        self.send_masks = masks;
        self.send_order = order;
        true
    }
    pub fn dsp_task_levels(&self) -> &[u32] {
        &self.dsp_levels[..self.dsp_level_count]
    }
    /// Number of independent inserts in the widest dependency layer.
    pub fn dsp_parallel_width(&self) -> usize {
        self.dsp_task_levels()
            .iter()
            .map(|m| m.count_ones() as usize)
            .max()
            .unwrap_or(0)
    }
    pub fn send_gain(&self, from: usize, to: usize) -> Option<f32> {
        self.sends.get(from).and_then(|row| row.get(to)).copied()
    }
    pub fn route(&mut self, ch: usize, bus: usize) -> bool {
        if ch >= 32 || bus >= 32 {
            return false;
        }
        self.routing[ch] = bus;
        true
    }
    pub fn set_mixer_batch(&mut self, batch: [Option<MixerStrip>; 33]) -> bool {
        if batch.iter().flatten().any(|s| {
            !(0.0..=2.0).contains(&s.gain)
                || !(-1.0..=1.0).contains(&s.pan)
                || s.eq.iter().any(|v| !(-12.0..=12.0).contains(v))
        }) {
            return false;
        }
        for (i, s) in batch.into_iter().enumerate() {
            if let Some(s) = s {
                self.set_mixer(i, s);
            }
        }
        true
    }
    pub fn set_mixer(&mut self, bus: usize, s: MixerStrip) -> bool {
        if bus >= 33
            || !(0.0..=2.0).contains(&s.gain)
            || !(-1.0..=1.0).contains(&s.pan)
            || s.eq.iter().any(|v| !(-12.0..=12.0).contains(v))
        {
            return false;
        }
        self.eq_gain[bus] = s.eq.map(|db| 10_f32.powf(db / 20.0));
        self.mixer[bus] = s;
        true
    }
    pub fn take_peaks(&mut self) -> [[f32; 2]; 33] {
        std::mem::replace(&mut self.peaks, [[0.0; 2]; 33])
    }
    pub fn enable_parameter_smoothing(&mut self, enabled: bool) {
        self.smoothing = enabled;
        for i in 0..33 {
            self.smooth_gain[i] = self.mixer[i].gain;
            self.smooth_pan[i] = self.mixer[i].pan;
            self.smooth_eq[i] = self.eq_gain[i];
        }
        self.smooth_sends = self.sends;
    }
    pub(super) fn process_bus_pair(
        &mut self,
        i: usize,
        mut frame: [f32; 2],
    ) -> ([f32; 2], [f32; 2]) {
        let mut s = self.mixer[i];
        if self.smoothing {
            self.smooth_gain[i] += (s.gain - self.smooth_gain[i]) * self.smooth_coeff;
            self.smooth_pan[i] += (s.pan - self.smooth_pan[i]) * self.smooth_coeff;
            s.gain = self.smooth_gain[i];
            s.pan = self.smooth_pan[i];
        }
        if frame == [0.0; 2]
            && !s.eq_enabled
            && self.fx[i].iter().all(|f| f.kind == effects::Kind::Empty)
        {
            return ([0.0; 2], [0.0; 2]);
        }
        if s.eq_enabled {
            let [a, b] = self.eq_coeff;
            let mut g = self.eq_gain[i];
            if self.smoothing {
                for k in 0..3 {
                    self.smooth_eq[i][k] += (g[k] - self.smooth_eq[i][k]) * self.smooth_coeff;
                    g[k] = self.smooth_eq[i][k];
                }
            }
            for k in 0..2 {
                let low = &mut self.filters[i][0][k];
                *low += a * (frame[k] - *low);
                let l = *low;
                let upper = &mut self.filters[i][1][k];
                *upper += b * (frame[k] - *upper);
                frame[k] = l * g[0] + (*upper - l) * g[1] + (frame[k] - *upper) * g[2];
            }
        }
        for slot in 0..10 {
            if self.fx[i][slot].kind == effects::Kind::Empty {
                continue;
            }
            frame = self.processors[i * 10 + slot].process(
                frame,
                self.fx[i][slot],
                self.sample_rate as f32,
            );
        }
        let pre = if s.mute { [0.0; 2] } else { frame };
        frame[0] *= s.gain * (1.0 - s.pan.max(0.0));
        frame[1] *= s.gain * (1.0 + s.pan.min(0.0));
        if s.mute {
            frame = [0.0; 2];
        }
        for k in 0..2 {
            self.peaks[i][k] = self.peaks[i][k].max(frame[k].abs());
        }
        (pre, frame)
    }
    pub(super) fn process_bus(&mut self, i: usize, frame: [f32; 2]) -> [f32; 2] {
        self.process_bus_pair(i, frame).1
    }
    pub(super) fn mix_frame(&mut self, mut buses: [[f32; 2]; 32]) -> [f32; 2] {
        let mut mix = [0.0; 2];
        let solo = self.mixer[..32].iter().any(|s| s.solo);
        let mut audible = 0u32;
        for i in 0..32 {
            if !solo || self.mixer[i].solo || self.solo_safe[i] {
                audible |= 1u32 << i;
            } else {
                buses[i] = [0.0; 2];
            }
        }
        for i in self.send_order {
            if audible & (1u32 << i) != 0 && !self.mixer[i].mute {
                audible |= self.send_masks[i];
            }
            let (pre, post) = self.process_bus_pair(i, buses[i]);
            if audible & (1u32 << i) == 0 {
                continue;
            }
            if self.direct[i] {
                mix[0] += post[0];
                mix[1] += post[1];
            }
            let mut bits = self.send_masks[i];
            while bits != 0 {
                let j = bits.trailing_zeros() as usize;
                bits &= bits - 1;
                let mut gain = self.sends[i][j];
                if self.smoothing {
                    self.smooth_sends[i][j] += (gain - self.smooth_sends[i][j]) * self.smooth_coeff;
                    gain = self.smooth_sends[i][j];
                }
                let f = if self.pre_masks[i] & (1u32 << j) != 0 {
                    pre
                } else {
                    post
                };
                buses[j][0] += f[0] * gain;
                buses[j][1] += f[1] * gain;
            }
        }
        self.process_bus(32, mix).map(|x| x.clamp(-1.0, 1.0))
    }
}
