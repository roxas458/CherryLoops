use super::*;
impl Engine {
    pub fn next_sample(&mut self) -> f32 {
        let [l, r] = self.next_frame();
        (l + r) * 0.5
    }
    /// Render into caller-owned memory without allocating a new output buffer.
    pub fn render_block(&mut self, output: &mut [[f32; 2]]) {
        if self.pdc.is_some(){for f in output{*f=self.next_frame();}}else{self.mix_blocks(output);}
    }
    pub(super) fn generate_buses(&mut self) -> Option<[[f32; 2]; 32]> {
        if self.playing && !self.session_mode && !self.song && !self.looping && self.beat >= self.steps as f64 / 4.0 {
            self.stop();
            return None;
        }
        let step = (self.beat * 4.0).floor() as usize % self.steps;
        if self.playing && self.session_mode {self.render_session_step();}
        if self.playing && !self.session_mode && !self.song && self.last_step != Some(step) {
            for (i, voice) in self.voices.iter_mut().enumerate() {
                if self.active[i] && self.pattern[i][step] && self.synths[i].is_none() {
                    voice.phase = 0.0;
                    voice.envelope = 1.0;
                    voice.position = Some(0.0);
                    voice.age = 0.0;
                    voice.smooth_gain = voice.gain;
                }
            }
            for ch in 0..32 {
                if self.synths[ch].is_some() && self.pattern[ch][step] {
                    self.note_on(ch, 60, 0.8, 15.0 / self.bpm);
                }
                for n in self.notes[ch] {
                    if let Some(n) = n {
                        if n.step == step {
                            self.note_on(
                                ch,
                                n.key,
                                n.velocity,
                                n.length.min(self.steps - step) as f64 * 15.0 / self.bpm,
                            );
                        }
                    }
                }
            }
            self.last_step = Some(step);
        }
        if self.playing && self.song {
            let end = self.song_end;
            let mut absolute = (self.beat * 4.0).floor() as usize;
            if end == 0 {
                self.stop();
                return None;
            }
            if absolute >= end {
                if !self.looping {
                    self.stop();
                    return None;
                }
                self.beat %= end as f64 / 4.0;
                absolute = (self.beat * 4.0).floor() as usize;
                self.last_song_step = None;
            }
            if self.last_song_step != Some(absolute) {
                self.bpm = self
                    .tempo_map
                    .iter()
                    .rev()
                    .find(|p| p.0 <= absolute)
                    .map_or(self.base_bpm, |p| p.1);
                for clip in self.arrangement.into_iter().flatten() {
                    if absolute < clip.start {
                        continue;
                    }
                    let local = absolute - clip.start;
                    if local >= self.patterns[clip.pattern].steps {
                        continue;
                    }
                    for ch in 0..32 {
                        if !self.active[ch] {
                            continue;
                        }
                        if self.patterns[clip.pattern].triggers[ch][local] {
                            if self.synths[ch].is_some() {
                                self.note_on(ch, 60, 0.8, 15.0 / self.bpm);
                            } else {
                                let v = &mut self.voices[ch];
                                v.phase = 0.0;
                                v.envelope = 1.0;
                                v.position = Some(0.0);
                                v.age = 0.0;
                                v.smooth_gain = v.gain;
                            }
                        }
                        for n in self.patterns[clip.pattern].notes[ch] {
                            if let Some(n) = n {
                                if n.step == local {
                                    self.note_on(
                                        ch,
                                        n.key,
                                        n.velocity,
                                        n.length.min(self.patterns[clip.pattern].steps - local)
                                            as f64
                                            * 15.0
                                            / self.bpm,
                                    );
                                }
                            }
                        }
                    }
                }
                self.last_song_step = Some(absolute);
                self.last_step = Some(absolute);
            }
        }
        let mut buses = [[0.0_f32; 2]; 32];
        let any_solo = (0..32).any(|i| self.active[i] && self.solo[i]);
        for (i, voice) in self.voices.iter_mut().enumerate() {
            if !self.active[i] {
                continue;
            }
            let audible = !self.muted[i] && (!any_solo || self.solo[i]);
            let target = if audible { voice.gain } else { 0.0 };
            let alpha = self.smooth_coeff;
            voice.smooth_gain += (target - voice.smooth_gain) * alpha;
            let frame = if self.synths[i].is_some() {
                [0.0; 2]
            } else if let Some(sample) = &voice.sample {
                if let Some(pos) = voice.position {
                    let cfg = voice.settings;
                    let len = sample.frames.len() as f64;
                    let start = (cfg.start as f64 * len).floor();
                    let end = (cfg.end as f64 * len).ceil().min(len);
                    let span = end - start;
                    let delta = sample.rate as f64 / self.sample_rate * voice.pitch;
                    if span > 0.0 && (pos < span || cfg.looping) {
                        let lo = (cfg.loop_start as f64 * span).floor();
                        let hi = (cfg.loop_end as f64 * span).ceil().min(span);
                        let p = if cfg.looping && pos >= hi {
                            lo + (pos - hi) % (hi - lo).max(1.0)
                        } else {
                            pos
                        };
                        let index = if cfg.reverse {
                            (end - 1.0 - p).max(start)
                        } else {
                            (start + p).min(end - 1.0)
                        };
                        let level = cfg.level(voice.age, (span - p) / delta / self.sample_rate);
                        voice.position = Some(p + delta);
                        voice.age += 1.0 / self.sample_rate;
                        let mut frame = sample.frame(index).unwrap_or([0.0; 2]);
                        if cfg.looping {
                            let fade = (delta * self.sample_rate * 0.003).min((hi - lo) * 0.5);
                            if fade > 0.0 && p >= hi - fade {
                                let w = ((p - (hi - fade)) / fade).clamp(0.0, 1.0) as f32;
                                let q = lo + p - (hi - fade);
                                let j = if cfg.reverse {
                                    (end - 1.0 - q).max(start)
                                } else {
                                    (start + q).min(end - 1.0)
                                };
                                let other = sample.frame(j).unwrap_or([0.0; 2]);
                                for k in 0..2 {
                                    frame[k] = frame[k] * (1.0 - w) + other[k] * w;
                                }
                            }
                        }
                        frame.map(|x| x * level)
                    } else {
                        voice.position = None;
                        [0.0; 2]
                    }
                } else {
                    [0.0; 2]
                }
            } else {
                let x = (voice.phase * std::f64::consts::TAU).sin() as f32 * voice.envelope as f32;
                [x; 2]
            };
            buses[self.routing[i]][0] += if audible { frame[0] } else { 0.0 }
                * voice.smooth_gain
                * (1.0 - voice.pan.max(0.0));
            buses[self.routing[i]][1] += if audible { frame[1] } else { 0.0 }
                * voice.smooth_gain
                * (1.0 + voice.pan.min(0.0));
            voice.phase = (voice.phase + voice.frequency / self.sample_rate).fract();
            voice.envelope = (voice.envelope - 1.0 / (0.04 * self.sample_rate)).max(0.0);
        }
        for slot in &mut self.poly {
            let Some(mut n) = *slot else {
                continue;
            };
            let v = &self.voices[n.ch];
            let cfg = v.settings;
            let dt = 1.0 / self.sample_rate;
            let synth = self.synths[n.ch].map(|s|automation::synth_at(s,n.ch,&self.automation,if self.playing&&self.song{Some(self.beat)}else{None}));
            let held = synth.map_or_else(|| cfg.level(n.age, f64::INFINITY), |s| s.envelope(n.age));
            if n.remaining <= 0.0 && n.release.is_none() {
                n.release = Some((0.0, held));
            }
            let level = if let Some((t, initial)) = n.release {
                let duration = (synth.map_or(cfg.release, |s| s.release) as f64).max(0.003);
                if t >= duration {
                    *slot = None;
                    continue;
                }
                n.release = Some((t + dt, initial));
                initial * (1.0 - t / duration) as f32
            } else {
                held
            };
            let ratio = 2_f64.powf((n.key as f64 - 60.0) / 12.0) * v.pitch;
            let frame = if let Some(s) = synth {
                n.osc
                    .render_stereo(s, 261.625565 * ratio, n.age, self.sample_rate)
            } else if let Some(sample) = &v.sample {
                let start = (cfg.start as f64 * sample.frames.len() as f64).floor();
                let end = (cfg.end as f64 * sample.frames.len() as f64).ceil();
                let span = end - start;
                if span <= 0.0 {
                    *slot = None;
                    continue;
                }
                let lo = (cfg.loop_start as f64 * span).floor();
                let hi = (cfg.loop_end as f64 * span).ceil();
                if cfg.looping && n.pos >= hi {
                    n.pos = lo + (n.pos - hi) % (hi - lo).max(1.0);
                }
                if n.pos >= span {
                    *slot = None;
                    continue;
                }
                let index = if cfg.reverse {
                    (end - 1.0 - n.pos).max(start)
                } else {
                    (start + n.pos).min(end - 1.0)
                };
                n.pos += sample.rate as f64 * dt * ratio;
                sample.frame(index).unwrap_or([0.0; 2])
            } else {
                let x = (n.phase * std::f64::consts::TAU).sin() as f32;
                n.phase = (n.phase + 261.625565 * ratio * dt).fract();
                [x; 2]
            };
            if !self.muted[n.ch] && (!any_solo || self.solo[n.ch]) {
                let gain = level * n.velocity * v.smooth_gain;
                buses[self.routing[n.ch]][0] += frame[0] * gain * (1.0 - v.pan.max(0.0));
                buses[self.routing[n.ch]][1] += frame[1] * gain * (1.0 + v.pan.min(0.0));
            }
            n.age += dt;
            n.remaining -= dt;
            *slot = Some(n);
        }
        if self.playing && self.song {
            let now = self.timeline.time(self.beat);
            for (clip, source) in self.streams.iter().map(|x| (x.clip, &x.source)) {
                let t = self.beat - clip.start;
                if t >= 0. && t < clip.length {
                    let pos = clip.offset + (now - self.timeline.time(clip.start));
                    let f = clip.mix(t, source.frame(pos).unwrap_or_default());
                    buses[clip.bus][0] += f[0];
                    buses[clip.bus][1] += f[1];
                } else if t < 0. && t > -0.5 {
                    source.cue(clip.offset);
                }
            }
            for c in &self.audio_clips {
                let t = self.beat - c.clip.start;
                if t >= 0. && t < c.clip.length {
                    let pos = c.clip.offset + (now - self.timeline.time(c.clip.start));
                    let f = c.clip.mix(
                        t,
                        c.sample
                            .frame(pos * c.sample.rate as f64)
                            .unwrap_or_default(),
                    );
                    buses[c.clip.bus][0] += f[0];
                    buses[c.clip.bus][1] += f[1];
                }
            }
        }
        self.automation_beat=self.beat;
        if self.playing {
            self.beat += self.bpm / (60.0 * self.sample_rate);
        }
        if let Some((bus,frame))=self.monitor.take(){for c in 0..2{buses[bus][c]+=frame[c];}}
        Some(buses)
    }
    pub fn next_frame(&mut self) -> [f32; 2] {
        let Some(buses) = self.generate_buses() else {
            return [0.0; 2];
        };
        self.mix_frame(buses)
    }
}
