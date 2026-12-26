use super::*;
impl Studio {
    pub(super) fn disconnect_midi(&mut self) {
        self.midi_connection = None;
        self.midi_rx = None;
        self.midi_clock_last = None;
        self.midi_clock_count = 0;
        self.midi_clock_interval = 0.0;
        self.midi_sustain = [false; 16];
        for (_, ch, key) in std::mem::take(&mut self.midi_deferred) {
            self.send(Command::LiveOff(ch, key));
        }
        let held = std::mem::take(&mut self.midi_held);
        for ((_, key), (ch, _, _, _)) in held {
            self.send(Command::LiveOff(ch, key));
        }
    }
    pub(super) fn connect_midi(&mut self, index: usize) {
        self.disconnect_midi();
        let result = (|| -> Result<_, String> {
            let mut input = midir::MidiInput::new("FL Rust Studio").map_err(|e| e.to_string())?;
            input.ignore(midir::Ignore::None);
            let ports = input.ports();
            let port = ports.get(index).ok_or("MIDI port unavailable")?;
            let (tx, rx) = std::sync::mpsc::sync_channel(1024);
            let connection = input
                .connect(
                    port,
                    "FL Rust Input",
                    move |stamp, msg, _| {
                        if msg.len() == 3 {
                            let _ = tx.try_send((stamp, [msg[0], msg[1], msg[2]]));
                        } else if msg.len() == 1 {
                            let _ = tx.try_send((stamp, [msg[0], 0, 0]));
                        }
                    },
                    (),
                )
                .map_err(|e| e.to_string())?;
            Ok((connection, rx))
        })();
        match result {
            Ok((connection, rx)) => {
                self.midi_connection = Some(connection);
                self.midi_rx = Some(rx);
                self.status = "MIDI connected".into();
            }
            Err(e) => self.status = e,
        }
    }
    pub(super) fn poll_midi(&mut self) {
        for _ in 0..128 {
            let Some((stamp, [status, key, vel])) =
                self.midi_rx.as_ref().and_then(|r| r.try_recv().ok())
            else {
                break;
            };
            if status >= 248 {
                if self.midi_clock_follow {
                    match status {
                        248 => {
                            if let Some(last) = self.midi_clock_last {
                                let dt = stamp.saturating_sub(last) as f64;
                                if (8000.0..=125000.0).contains(&dt) {
                                    self.midi_clock_interval = if self.midi_clock_interval == 0.0 {
                                        dt
                                    } else {
                                        self.midi_clock_interval * 0.9 + dt * 0.1
                                    };
                                    self.midi_clock_count += 1;
                                    if self.midi_clock_count % 24 == 0 {
                                        let bpm = (60_000_000.0
                                            / (24.0 * self.midi_clock_interval))
                                            .clamp(20.0, 300.0);
                                        if self.send(Command::Bpm(bpm)) {
                                            self.bpm = bpm;
                                            self.refresh_timeline();
                                        }
                                    }
                                }
                            }
                            self.midi_clock_last = Some(stamp);
                        }
                        250 => {
                            self.send(Command::Stop);
                            if self.save_pattern() {
                                self.send(Command::Play);
                            }
                        }
                        251 => {
                            if self.save_pattern() {
                                self.send(Command::Play);
                            }
                        }
                        252 => {
                            self.send(Command::Stop);
                        }
                        _ => {}
                    }
                }
                continue;
            }
            let channel = status & 15;
            let kind = status & 240;
            if key > 127 || vel > 127 {
                continue;
            }
            if kind == 176 && key == 64 {
                self.midi_sustain[channel as usize] = vel >= 64;
                if vel < 64 {
                    let pending = std::mem::take(&mut self.midi_deferred);
                    for (source, ch, k) in pending {
                        if source == channel {
                            self.send(Command::LiveOff(ch, k));
                        } else {
                            self.midi_deferred.push((source, ch, k));
                        }
                    }
                }
                continue;
            }
            if kind == 144 && vel > 0 {
                if self.midi_filter != 0 && self.midi_filter != channel as usize + 1 {
                    continue;
                }
                let ch = if self.midi_fixed_route {
                    self.midi_route[channel as usize]
                } else {
                    self.selected
                };
                if !self.active[ch] {
                    continue;
                }
                if let Some((old, _, _, _)) = self.midi_held.remove(&(channel, key)) {
                    self.send(Command::LiveOff(old, key));
                }
                self.midi_deferred.retain(|&(source, target, k)| {
                    !(source == channel && target == ch && k == key)
                });
                let step = (self.meter.step.load(Ordering::Relaxed).saturating_sub(1) as usize)
                    % self.steps;
                let velocity = vel as f32 / 127.0;
                if self.send(Command::LiveOn(ch, key, velocity)) {
                    self.midi_held
                        .insert((channel, key), (ch, step, velocity, stamp));
                }
            } else if kind == 128 || kind == 144 {
                if let Some((ch, start, velocity, started)) = self.midi_held.remove(&(channel, key))
                {
                    if self.midi_sustain[channel as usize] {
                        if !self.midi_deferred.contains(&(channel, ch, key)) {
                            self.midi_deferred.push((channel, ch, key));
                        }
                    } else {
                        self.send(Command::LiveOff(ch, key));
                    }
                    if self.midi_record
                        && self.active[ch]
                        && (21..=108).contains(&key)
                        && self.notes[ch].len() < 128
                    {
                        let (start, length) = midi_record_grid(
                            start,
                            stamp.saturating_sub(started),
                            self.bpm,
                            self.midi_latency_ms,
                            self.steps,
                        );
                        let mut notes = self.notes[ch].clone();
                        notes.push(PianoNote {
                            key,
                            step: start,
                            length,
                            velocity,
                        });
                        self.commit_notes(ch, notes);
                    }
                }
            }
        }
    }
    pub(super) fn import_composition(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("MIDI", &["mid", "midi"])
            .pick_file()
        else {
            return;
        };
        let result = (|| -> Result<(), String> {
            if std::fs::metadata(&path).map_err(|e| e.to_string())?.len() > 8 * 1024 * 1024 {
                return Err("MIDI file too large".into());
            }
            let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
            let (names, bank) = midi::split_composition(&bytes)?;
            let tempo = tempo_map::from_midi(&bytes)?;
            if !self.confirm_replace() {
                return Ok(());
            }
            let mut p = self.project_data();
            p.audio.clear();
            p.tempo_map = tempo;
            p.bpm = tempo_map::bpm_at(&p.tempo_map, 0, 120.0);
            p.patterns = bank
                .iter()
                .map(|pat| ProjectPattern {
                    steps: pat.steps,
                    triggers: pat.triggers.iter().map(|r| r.to_vec()).collect(),
                    notes: pat
                        .notes
                        .iter()
                        .map(|r| r.iter().flatten().copied().collect())
                        .collect(),
                })
                .collect();
            p.pattern_names = (0..bank.len())
                .map(|i| format!("MIDI {:02}", i + 1))
                .collect();
            p.clips = (0..bank.len())
                .map(|i| Clip {
                    pattern: i,
                    start: i * 64,
                    track: 0,
                })
                .collect();
            p.names = (0..32)
                .map(|i| {
                    names
                        .get(i)
                        .cloned()
                        .unwrap_or_else(|| format!("Channel {}", i + 1))
                })
                .collect();
            p.active = (0..32).map(|i| i < names.len()).collect();
            p.drums = vec![None; 32];
            p.sample_paths = vec![None; 32];
            p.synths = vec![None; 32];
            p.pitch = vec![0.0; 32];
            p.muted = vec![false; 32];
            p.solo = vec![false; 32];
            p.gain = vec![0.15; 32];
            p.pan = vec![0.0; 32];
            p.sampler = vec![SamplerSettings::default(); 32];
            self.restore_project(p, &path)?;
            self.project_path = None;
            self.saved_snapshot = None;
            self.status = "MIDI composition imported; save as a new project".into();
            Ok(())
        })();
        if let Err(e) = result {
            self.status = e;
        }
    }
    pub(super) fn import_midi_tracks(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("MIDI", &["mid", "midi"])
            .pick_file()
        else {
            return;
        };
        let result = (|| -> Result<_, String> {
            if std::fs::metadata(&path).map_err(|e| e.to_string())?.len() > 8 * 1024 * 1024 {
                return Err("MIDI file too large".into());
            }
            midi::import_tracks(&std::fs::read(path).map_err(|e| e.to_string())?, self.steps)
        })();
        let tracks = match result {
            Ok(t) => t,
            Err(e) => {
                self.status = e;
                return;
            }
        };
        let slots: Vec<_> = (0..32).filter(|&ch| !self.active[ch]).collect();
        if tracks.len() > slots.len() {
            self.status = "Not enough free Channel Rack slots".into();
            return;
        }
        let total = tracks.len();
        let mut imported = 0;
        for ((name, notes), ch) in tracks.into_iter().zip(slots) {
            if !self.send(Command::Active(ch, true)) {
                break;
            }
            self.active[ch] = true;
            self.names[ch] = name;
            self.pattern[ch] = [false; 64];
            self.notes[ch].clear();
            self.sample_paths[ch] = None;
            self.drums[ch] = None;
            self.synths[ch] = None;
            self.waves[ch].clear();
            self.info[ch] = (0, 0);
            self.commit_notes(ch, notes.clone());
            if self.notes[ch] != notes {
                break;
            }
            imported += 1;
            self.selected = ch;
        }
        self.rack_open = true;
        self.piano_open = true;
        self.status = format!("Imported {imported}/{total} MIDI groups");
    }
    pub(super) fn import_midi(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("MIDI", &["mid", "midi"])
            .pick_file()
        {
            let result = (|| -> Result<Vec<PianoNote>, String> {
                if std::fs::metadata(&path).map_err(|e| e.to_string())?.len() > 8 * 1024 * 1024 {
                    return Err("MIDI file too large".into());
                }
                midi::import(
                    &std::fs::read(&path).map_err(|e| e.to_string())?,
                    self.steps,
                )
            })();
            match result {
                Ok(notes) => {
                    let ch = self.selected;
                    if !self.notes[ch].is_empty()
                        && rfd::MessageDialog::new()
                            .set_title("Import MIDI")
                            .set_description("Replace notes in selected channel?")
                            .set_buttons(rfd::MessageButtons::YesNo)
                            .show()
                            != rfd::MessageDialogResult::Yes
                    {
                        return;
                    }
                    let count = notes.len();
                    self.commit_notes(ch, notes.clone());
                    if self.notes[ch] == notes {
                        self.multi.clear();
                        self.note_selected = None;
                        self.piano_open = true;
                        self.status = format!("Imported {count} MIDI notes");
                    }
                }
                Err(e) => self.status = e,
            }
        }
    }
    pub(super) fn export_midi(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("MIDI", &["mid"])
            .set_file_name("pattern.mid")
            .save_file()
        {
            match midi::export(&self.notes[self.selected], self.bpm)
                .and_then(|bytes| std::fs::write(path, bytes).map_err(|e| e.to_string()))
            {
                Ok(()) => self.status = "MIDI exported".into(),
                Err(e) => self.status = e,
            }
        }
    }
}
