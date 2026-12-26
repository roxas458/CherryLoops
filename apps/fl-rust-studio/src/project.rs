use super::*;
impl Studio {
    pub(super) fn project_data(&self) -> ProjectFile {
        let patterns = self
            .bank
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let p = if i == self.pattern_id {
                    self.snapshot()
                } else {
                    *p
                };
                ProjectPattern {
                    steps: p.steps,
                    triggers: p.triggers.iter().map(|r| r.to_vec()).collect(),
                    notes: p
                        .notes
                        .iter()
                        .map(|r| r.iter().flatten().copied().collect())
                        .collect(),
                }
            })
            .collect();
        ProjectFile {
            audio: self.media.items.clone(),
            pre_masks: self.pre_masks.to_vec(),
            solo_safe: self.solo_safe.to_vec(),
            bus_groups: self.bus_groups.to_vec(),
            bus_names: self.bus_names.to_vec(),
            bus_colors: self.bus_colors.to_vec(),
            sends: self.sends.to_vec(),
            direct: self.direct.to_vec(),
            tempo_map: self.tempo_map.clone(),
            drums: self.drums.to_vec(),
            pitch: self.pitch.to_vec(),
            muted: self.muted.to_vec(),
            solo: self.solo.to_vec(),
            format_version: 1,
            bpm: self.bpm,
            patterns,
            pattern_names: self.pattern_names.clone(),
            clips: self.clips.clone(),
            names: self.names.to_vec(),
            active: self.active.to_vec(),
            gain: self.gain.to_vec(),
            pan: self.pan.to_vec(),
            routing: self.routing.to_vec(),
            mixer: self.mixer.to_vec(),
            effects: self.effects.iter().map(|r| r.to_vec()).collect(),
            synths: self.synths.to_vec(),
            sampler: self.settings.to_vec(),
            sample_paths: self.sample_paths.to_vec(),
        }
    }
    pub(super) fn save_project(&mut self, as_new: bool) {
        let path = if as_new || self.project_path.is_none() {
            rfd::FileDialog::new()
                .add_filter("FL Rust project", &["flrust"])
                .set_file_name("Untitled.flrust")
                .save_file()
        } else {
            self.project_path.clone()
        };
        let Some(mut path) = path else {
            return;
        };
        if path.extension().is_none() {
            path.set_extension("flrust");
        }
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            let bytes = serde_json::to_vec_pretty(&self.project_data())?;
            let temp = path.with_extension("flrust.tmp");
            std::fs::write(&temp, bytes)?;
            if path.exists() {
                std::fs::copy(&path, path.with_extension("flrust.bak"))?;
            }
            std::fs::rename(&temp, &path)?;
            Ok(())
        })();
        match result {
            Ok(()) => {
                self.status = format!("Saved {}", path.display());
                self.project_path = Some(path);
                self.saved_snapshot = serde_json::to_vec(&self.project_data()).ok();
            }
            Err(e) => self.status = format!("Save failed: {e}"),
        }
    }
    pub(super) fn recover(&mut self, path: &std::path::Path) {
        let result = (|| -> Result<ProjectFile, Box<dyn std::error::Error>> {
            if std::fs::metadata(path)?.len() > 32 * 1024 * 1024 {
                return Err("Recovery file too large".into());
            }
            Ok(serde_json::from_slice(&std::fs::read(path)?)?)
        })();
        match result {
            Ok(p) => match self.restore_project(p, path) {
                Ok(()) => {
                    self.project_path = None;
                    self.saved_snapshot = None;
                    self.status = "Recovered project; use Save As".into();
                }
                Err(e) => self.status = e,
            },
            Err(e) => self.status = e.to_string(),
        }
    }
    pub(super) fn dirty(&self) -> bool {
        serde_json::to_vec(&self.project_data()).ok() != self.saved_snapshot
    }
    pub(super) fn confirm_replace(&self) -> bool {
        (!self.media.busy() && !self.dirty())
            || rfd::MessageDialog::new()
                .set_title("Unsaved project")
                .set_description("Discard unsaved changes? Save your project first if needed.")
                .set_buttons(rfd::MessageButtons::YesNo)
                .show()
                == rfd::MessageDialogResult::Yes
    }
    pub(super) fn new_project(&mut self) {
        if !self.confirm_replace() {
            return;
        }
        let p = ProjectFile {
            audio: vec![],
            pre_masks: Vec::new(),
            solo_safe: Vec::new(),
            bus_groups: Vec::new(),
            bus_names: Vec::new(),
            bus_colors: Vec::new(),
            sends: Vec::new(),
            direct: Vec::new(),
            tempo_map: Vec::new(),
            format_version: 1,
            drums: vec![None; 32],
            pitch: vec![0.0; 32],
            muted: vec![false; 32],
            solo: vec![false; 32],
            bpm: 120.0,
            patterns: vec![ProjectPattern {
                steps: 16,
                triggers: vec![vec![false; 64]; 32],
                notes: vec![Vec::new(); 32],
            }],
            pattern_names: vec!["Pattern 01".into()],
            clips: Vec::new(),
            names: (1..=32).map(|i| format!("Channel {i}")).collect(),
            active: (0..32).map(|i| i < 4).collect(),
            gain: vec![0.15; 32],
            pan: vec![0.0; 32],
            routing: (0..32).collect(),
            mixer: vec![MixerStrip::default(); 33],
            effects: vec![vec![Fx::default(); 10]; 33],
            synths: vec![None; 32],
            sampler: vec![SamplerSettings::default(); 32],
            sample_paths: vec![None; 32],
        };
        match self.restore_project(p, std::path::Path::new("Untitled.flrust")) {
            Ok(()) => {
                self.project_path = None;
                self.saved_snapshot = serde_json::to_vec(&self.project_data()).ok();
                self.status = "New project".into();
            }
            Err(e) => self.status = e,
        }
    }
    pub(super) fn open_project(&mut self) {
        if !self.confirm_replace() {
            return;
        }
        let Some(path) = rfd::FileDialog::new()
            .add_filter("FL Rust project", &["flrust"])
            .pick_file()
        else {
            return;
        };
        let result = (|| -> Result<ProjectFile, Box<dyn std::error::Error>> {
            if std::fs::metadata(&path)?.len() > 32 * 1024 * 1024 {
                return Err("Project too large".into());
            }
            Ok(serde_json::from_slice(&std::fs::read(&path)?)?)
        })();
        match result {
            Ok(p) => match self.restore_project(p, &path) {
                Ok(()) => {
                    self.project_path = Some(path);
                    self.saved_snapshot = serde_json::to_vec(&self.project_data()).ok();
                }
                Err(e) => self.status = format!("Open failed: {e}"),
            },
            Err(e) => self.status = format!("Open failed: {e}"),
        }
    }
    pub(super) fn restore_project(
        &mut self,
        mut p: ProjectFile,
        path: &std::path::Path,
    ) -> Result<(), String> {
        if [p.drums.len(), p.pitch.len(), p.muted.len(), p.solo.len()]
            .iter()
            .any(|&n| n != 0 && n != 32)
            || p.drums.iter().flatten().any(|&d| d >= 4)
            || p.pitch.iter().any(|v| !(-24.0..=24.0).contains(v))
        {
            return Err("Invalid channel metadata".into());
        }
        if p.format_version != 1
            || !(20.0..=300.0).contains(&p.bpm)
            || p.patterns.is_empty()
            || p.patterns.len() > 64
            || p.pattern_names.len() != p.patterns.len()
            || p.clips.len() > 128
            || [
                p.names.len(),
                p.active.len(),
                p.gain.len(),
                p.pan.len(),
                p.routing.len(),
                p.synths.len(),
                p.sampler.len(),
                p.sample_paths.len(),
            ]
            .iter()
            .any(|&n| n != 32)
            || p.mixer.len() != 33
            || p.effects.len() != 33
            || p.effects.iter().any(|r| r.len() != 8 && r.len() != 10)
        {
            return Err("Invalid project dimensions or version".into());
        }
        let mut bank = Vec::new();
        for src in &p.patterns {
            if ![16, 32, 64].contains(&src.steps)
                || src.triggers.len() != 32
                || src.notes.len() != 32
                || src.triggers.iter().any(|r| r.len() != 64)
                || src.notes.iter().any(|r| {
                    r.len() > 128
                        || r.iter().any(|n| {
                            n.key > 127
                                || n.step >= src.steps
                                || n.length == 0
                                || n.length > src.steps
                                || !(0.0..=1.0).contains(&n.velocity)
                        })
                })
            {
                return Err("Invalid pattern".into());
            }
            let mut pat = Pattern::default();
            pat.steps = src.steps;
            for ch in 0..32 {
                pat.triggers[ch].copy_from_slice(&src.triggers[ch]);
                for (i, n) in src.notes[ch].iter().enumerate() {
                    pat.notes[ch][i] = Some(*n);
                }
            }
            bank.push(pat);
        }
        if p.clips
            .iter()
            .any(|c| c.pattern >= bank.len() || c.track >= 128 || c.start >= 4096)
        {
            return Err("Invalid playlist clip".into());
        }
        let mut engine = Box::new(Engine::new(self.meter.rate.load(Ordering::Relaxed), p.bpm));
        engine.enable_parameter_smoothing(true);
        if !engine.set_tempo_map(p.tempo_map.iter().map(|t| (t.step, t.bpm)).collect()) {
            return Err("Invalid tempo map".into());
        }
        let mut waves = std::array::from_fn(|_| Vec::new());
        let mut info = [(0, 0); 32];
        let mut missing = 0;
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
                    waves[ch] = waveform(&s);
                    info[ch] = (s.frames.len(), s.rate);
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
                            waves[ch] = waveform(&s);
                            info[ch] = (s.frames.len(), s.rate);
                            engine.set_sample(ch, s);
                        }
                        Err(_) => missing += 1,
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
        for (i, pat) in bank.iter().enumerate() {
            if !engine.store_pattern(i, *pat) {
                return Err("Invalid pattern bank".into());
            }
        }
        let mut clips = [None; 128];
        for (i, c) in p.clips.iter().enumerate() {
            clips[i] = Some(*c);
        }
        if !engine.set_arrangement(clips) || !engine.select_pattern(0) {
            return Err("Invalid arrangement".into());
        }
        if p.audio.len() > 128
            || p.audio
                .iter()
                .any(|r| !r.clip.valid() || r.path.as_os_str().is_empty())
        {
            return Err("Invalid audio clip".into());
        }
        engine.stop();
        engine.set_loop(true);
        engine.set_song(!p.audio.is_empty());
        if !self.send(Command::Restore(engine)) {
            return Err("Audio command queue unavailable".into());
        }
        self.disconnect_midi();
        self.media = media::Media::restore(p.audio, path);
        self.tempo_map = p.tempo_map;
        self.bpm = p.bpm;
        self.bank = bank;
        self.pattern_names = p.pattern_names;
        self.pattern_id = 0;
        self.steps = self.bank[0].steps;
        self.pattern = self.bank[0].triggers;
        self.notes =
            std::array::from_fn(|ch| self.bank[0].notes[ch].iter().flatten().copied().collect());
        self.clips = p.clips;
        self.names = p.names.try_into().unwrap();
        self.active.copy_from_slice(&p.active);
        self.gain.copy_from_slice(&p.gain);
        self.pan.copy_from_slice(&p.pan);
        self.pre_masks =
            std::array::from_fn(|i| p.pre_masks.get(i).copied().unwrap_or(0) & !(1u32 << i));
        self.solo_safe = std::array::from_fn(|i| p.solo_safe.get(i).copied().unwrap_or(false));
        self.routing_undo.clear();
        self.routing_redo.clear();
        self.bus_groups = std::array::from_fn(|i| p.bus_groups.get(i).copied().unwrap_or(0).min(8));
        self.bus_names = std::array::from_fn(|i| {
            p.bus_names
                .get(i)
                .cloned()
                .unwrap_or_else(|| format!("Insert {}", i + 1))
        });
        self.bus_colors =
            std::array::from_fn(|i| p.bus_colors.get(i).copied().unwrap_or([100, 145, 110]));
        self.routing.copy_from_slice(&p.routing);
        self.sends = std::array::from_fn(|i| p.sends.get(i).copied().unwrap_or([0.0; 32]));
        self.direct = std::array::from_fn(|i| p.direct.get(i).copied().unwrap_or(true));
        self.mixer.copy_from_slice(&p.mixer);
        for bus in 0..33 {
            self.effects[bus].copy_from_slice(&p.effects[bus]);
        }
        self.synths.copy_from_slice(&p.synths);
        self.settings.copy_from_slice(&p.sampler);
        self.sample_paths = p.sample_paths.try_into().unwrap();
        self.waves = waves;
        self.info = info;
        self.drums = std::array::from_fn(|i| p.drums.get(i).copied().flatten());
        self.pitch = std::array::from_fn(|i| p.pitch.get(i).copied().unwrap_or(0.0));
        self.muted = std::array::from_fn(|i| p.muted.get(i).copied().unwrap_or(false));
        self.solo = std::array::from_fn(|i| p.solo.get(i).copied().unwrap_or(false));
        self.song = !self.media.items.is_empty();
        self.looping = true;
        self.selected = self.active.iter().position(|v| *v).unwrap_or(0);
        self.undo.clear();
        self.redo.clear();
        self.multi.clear();
        self.note_selected = None;
        self.note_drag = None;
        self.clip_drag = None;
        self.status = format!("Project loaded; missing samples: {missing}");
        Ok(())
    }
}
