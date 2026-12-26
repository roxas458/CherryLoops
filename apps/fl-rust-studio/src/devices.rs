use super::*;
impl Studio {
    pub(super) fn apply_audio_preferences(&mut self) -> Result<(), String> {
        let mut p = self.project_data();
        let path = self
            .project_path
            .clone()
            .unwrap_or_else(|| std::path::PathBuf::from("Untitled.flrust"));
        let meter = Arc::new(Meter::default());
        let (mut tx, retired, stream) =
            open_audio(&self.audio_preferences, meter.clone()).map_err(|e| e.to_string())?;
        let mut engine = Box::new(Engine::new(meter.rate.load(Ordering::Relaxed), p.bpm));
        engine.enable_parameter_smoothing(true);
        if !engine.set_tempo_map(p.tempo_map.iter().map(|t| (t.step, t.bpm)).collect()) {
            return Err("Invalid tempo map".into());
        }

        restore_sends(&mut engine, &p)?;
        for ch in 0..32 {
            engine.set_channel_active(ch, p.active[ch]);
            if !engine.route(ch, p.routing[ch]) {
                return Err("Invalid routing".into());
            }
            if p.active[ch] {
                if !engine.set_gain(ch, p.gain[ch])
                    || !engine.set_pan(ch, p.pan[ch])
                    || !engine.set_sampler(ch, p.sampler[ch])
                    || !engine.set_synth(ch, p.synths[ch])
                {
                    return Err("Invalid channel parameters".into());
                }
                engine.set_pitch(ch, p.pitch.get(ch).copied().unwrap_or(0.0));
                engine.set_mute(ch, p.muted.get(ch).copied().unwrap_or(false));
                engine.set_solo(ch, p.solo.get(ch).copied().unwrap_or(false));
                if let Some(kind) = p.drums.get(ch).copied().flatten() {
                    let s = drum(kind);
                    engine.set_sample(ch, s);
                } else if let Some(file) = &p.sample_paths[ch] {
                    let resolved = if file.is_absolute() {
                        file.clone()
                    } else {
                        path.parent()
                            .unwrap_or(std::path::Path::new("."))
                            .join(file)
                    };
                    match Sample::load(&resolved) {
                        Ok(s) => {
                            engine.set_sample(ch, s);
                        }
                        Err(e) => return Err(format!("Sample reload failed: {e}")),
                    }
                }
            }
        }
        for row in &mut p.effects {
            row.resize(10, Fx::default());
        }
        for bus in 0..33 {
            if !engine.set_mixer(bus, p.mixer[bus]) {
                return Err("Invalid mixer".into());
            }
            for slot in 0..10 {
                if !engine.set_fx(bus, slot, p.effects[bus][slot]) {
                    return Err("Invalid effect".into());
                }
            }
        }
        for (i, pat) in self.bank.iter().enumerate() {
            if !engine.store_pattern(
                i,
                if i == self.pattern_id {
                    self.snapshot()
                } else {
                    *pat
                },
            ) {
                return Err("Invalid pattern bank".into());
            }
        }
        let mut clips = [None; 128];
        for (i, c) in p.clips.iter().enumerate() {
            clips[i] = Some(*c);
        }
        if !engine.set_arrangement(clips) || !engine.select_pattern(self.pattern_id) {
            return Err("Invalid arrangement".into());
        }

        engine.swap_streams(self.media.streams());
        engine.set_song(self.song);
        engine.set_loop(self.looping);
        engine.stop();
        tx.push(Command::Restore(engine))
            .map_err(|_| "Audio command queue unavailable".to_owned())?;
        let old = self._stream.take();
        drop(old);
        self.tx = tx;
        self.retired = retired;
        self.meter = meter;
        self._stream = Some(stream);
        self.midi_held.clear();
        self.midi_deferred.clear();
        Ok(())
    }
}
