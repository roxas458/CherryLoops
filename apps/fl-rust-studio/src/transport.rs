use super::*;
impl Studio {
    pub(super) fn transport(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("transport").show(ctx, |ui| {
            ui.horizontal(|ui| {
                for song in [false, true] {
                    if ui
                        .selectable_label(self.song == song, if song { "SONG" } else { "PAT" })
                        .clicked()
                        && self.save_pattern()
                        && self.send(Command::Song(song))
                    {
                        self.song = song;
                    }
                }
                if toolbar_icon(ui, 0, false, "Play").clicked() && self.save_pattern() {
                    self.send(Command::Play);
                }
                if toolbar_icon(ui, 1, false, "Stop").clicked() {
                    self.send(Command::Stop);
                }
                if ui
                    .selectable_label(self.midi_record, "REC")
                    .on_hover_text("Record MIDI notes")
                    .clicked()
                {
                    self.midi_record = !self.midi_record;
                }
                if ui.button("Automation").clicked(){self.automation_open=true;}
                if ui.button("Audio REC").clicked() { self.recorder.open = true; }
                ui.separator();
                let mut looping = self.looping;
                if ui.checkbox(&mut looping, "Loop").changed() && self.send(Command::Loop(looping))
                {
                    self.looping = looping;
                }
                let beat = f32::from_bits(self.meter.beat.load(Ordering::Relaxed)) as f64;
                let secs = if self.song {
                    self.timeline().time(beat)
                } else {
                    beat * 60. / self.bpm
                };
                ui.label(
                    egui::RichText::new(format!(
                        "{:02}:{:02}.{:03}",
                        secs as u64 / 60,
                        secs as u64 % 60,
                        (secs.fract() * 1000.0) as u64
                    ))
                    .monospace()
                    .size(24.0),
                );
                let mut bpm = self.bpm;
                if ui
                    .add(
                        egui::DragValue::new(&mut bpm)
                            .range(20.0..=300.0)
                            .suffix(" BPM"),
                    )
                    .changed()
                    && self.send(Command::Bpm(bpm))
                {
                    self.bpm = bpm;
                    self.refresh_timeline();
                }
            });
            ui.separator();
            ui.horizontal(|ui| {
                if toolbar_icon(ui, 2, self.playlist, "Playlist (F5)").clicked() {
                    self.playlist = true;
                }
                if toolbar_icon(ui, 3, self.rack_open, "Channel Rack (F6)").clicked() {
                    self.rack_open = !self.rack_open;
                }
                if toolbar_icon(ui, 4, self.piano_open, "Piano Roll (F7)").clicked() {
                    self.piano_open = !self.piano_open;
                }
                if toolbar_icon(ui, 5, self.mixer_open, "Mixer (F9)").clicked() {
                    self.mixer_open = !self.mixer_open;
                }
                if toolbar_icon(ui, 6, self.synth_open, "FL Rust Synth").clicked() {
                    self.synth_open = !self.synth_open;
                }
                ui.separator();
                let mut selected = self.pattern_id;
                egui::ComboBox::from_id_salt("transport_pattern")
                    .selected_text(&self.pattern_names[self.pattern_id])
                    .show_ui(ui, |ui| {
                        for (i, name) in self.pattern_names.iter().enumerate() {
                            ui.selectable_value(&mut selected, i, name);
                        }
                    });
                if selected != self.pattern_id {
                    self.choose_pattern(selected);
                }
                ui.label(format!("{} Hz", self.meter.rate.load(Ordering::Relaxed)));
            });
        });
    }
}
