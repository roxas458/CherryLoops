use super::*;
impl Studio {
    pub(super) fn rack_ui(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.rack_docked, tr(self.russian, "Dock", "Закрепить"));
                ui.checkbox(
                    &mut self.rack_compact,
                    tr(self.russian, "Compact", "Компактный"),
                );
                if !self.rack_docked {
                    ui.checkbox(
                        &mut self.rack_pin,
                        tr(self.russian, "Lock position", "Фиксация позиции"),
                    );
                }
                if ui.button("Piano Roll (F7)").clicked() {
                    self.piano_open = true;
                }
                ui.label(format!(
                    "{} / 32 channels",
                    self.active.iter().filter(|&&v| v).count()
                ));
            });
            ui.horizontal_wrapped(|ui| {
                egui::ComboBox::from_id_salt("pattern_select")
                    .selected_text(&self.pattern_names[self.pattern_id])
                    .show_ui(ui, |ui| {
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            for i in 0..self.bank.len() {
                                let response = ui.selectable_label(
                                    i == self.pattern_id,
                                    format!("▸ {}", self.pattern_names[i]),
                                );
                                if response.clicked() {
                                    self.choose_pattern(i);
                                }
                                response.context_menu(|ui| {
                                    if ui.button("Select pattern").clicked() {
                                        self.choose_pattern(i);
                                        ui.close_menu();
                                    }
                                    ui.label("Rename pattern");
                                    ui.text_edit_singleline(&mut self.pattern_names[i]);
                                });
                            }
                        });
                    });
                for copy in [false, true] {
                    if ui
                        .add_enabled(
                            self.bank.len() < 64,
                            egui::Button::new(if copy { "Duplicate" } else { "+ Pattern" }),
                        )
                        .clicked()
                        && self.save_pattern()
                    {
                        let id = self.bank.len();
                        let p = if copy {
                            self.snapshot()
                        } else {
                            Pattern::default()
                        };
                        if self.send(Command::Store(id, Box::new(p))) {
                            self.bank.push(p);
                            self.pattern_names.push(format!("Pattern {:02}", id + 1));
                            self.choose_pattern(id);
                        }
                    }
                }
                ui.text_edit_singleline(&mut self.pattern_names[self.pattern_id]);
                if ui
                    .button(tr(self.russian, "Load drum kit", "Загрузить ударные"))
                    .clicked()
                {
                    for (ch, name) in ["Kick", "Snare", "Hi-Hat", "Clap"].into_iter().enumerate() {
                        if !self.active[ch] {
                            if !self.send(Command::Active(ch, true)) {
                                continue;
                            }
                            self.active[ch] = true;
                            self.pattern[ch] = [false; 64];
                            self.muted[ch] = false;
                            self.solo[ch] = false;
                            self.gain[ch] = 0.15;
                            self.pan[ch] = 0.0;
                        }
                        let sample = drum(ch);
                        let wave = waveform(&sample);
                        let info = (sample.frames.len(), sample.rate);
                        if self.send(Command::Load(ch, sample)) {
                            self.drums[ch] = Some(ch);
                            self.sample_paths[ch] = None;
                            self.names[ch] = name.into();
                            self.waves[ch] = wave;
                            self.info[ch] = info;
                        }
                    }
                }
                for n in [16, 32, 64] {
                    if ui
                        .selectable_label(self.steps == n, format!("{n} steps"))
                        .clicked()
                        && self.send(Command::Steps(n))
                    {
                        self.steps = n;
                    }
                }
                if ui
                    .button(tr(self.russian, "+ Channel", "+ Канал"))
                    .clicked()
                {
                    if let Some(ch) = self.active.iter().position(|v| !v) {
                        if self.send(Command::Active(ch, true)) {
                            self.active[ch] = true;
                            self.selected = ch;
                            self.pattern[ch] = [false; 64];
                            self.gain[ch] = 0.15;
                            self.pan[ch] = 0.0;
                            self.muted[ch] = false;
                            self.solo[ch] = false;
                            self.drums[ch] = None;
                            self.sample_paths[ch] = None;
                            self.names[ch] = format!("Channel {}", ch + 1);
                            self.notes[ch].clear();
                            self.waves[ch].clear();
                            self.info[ch] = (0, 0);
                            self.pitch[ch] = 0.0;
                            self.settings[ch] = SamplerSettings::default();
                            self.synths[ch] = None;
                        }
                    }
                }
                if ui
                    .button(tr(self.russian, "Remove selected", "Удалить выбранный"))
                    .clicked()
                    && self.active.iter().filter(|v| **v).count() > 1
                {
                    let ch = self.selected;
                    if self.send(Command::Active(ch, false)) {
                        self.active[ch] = false;
                        self.selected = self.active.iter().position(|v| *v).unwrap_or(0);
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.label("Channel name");
                ui.text_edit_singleline(&mut self.names[self.selected]);
            });
            egui::ScrollArea::horizontal().show(ui, |ui| {
                let current = self.meter.step.load(Ordering::Relaxed);
                ui.horizontal(|ui| {
                    for (label, value) in [("L", &self.meter.left), ("R", &self.meter.right)] {
                        ui.label(label);
                        ui.add(
                            egui::ProgressBar::new(f32::from_bits(value.load(Ordering::Relaxed)))
                                .desired_width(150.0),
                        );
                    }
                });
                for ch in 0..32 {
                    if !self.active[ch] {
                        continue;
                    }
                    ui.horizontal(|ui| {
                        let channel_color = if self.synths[ch].is_some() {
                            egui::Color32::from_rgb(112, 180, 220)
                        } else if self.drums[ch].is_some() {
                            egui::Color32::from_rgb(224, 156, 95)
                        } else if self.sample_paths[ch].is_some() {
                            egui::Color32::from_rgb(125, 194, 150)
                        } else {
                            egui::Color32::GRAY
                        };
                        let target = ui.selectable_label(
                            self.selected == ch,
                            egui::RichText::new(format!("{:02}", ch + 1)).color(channel_color),
                        );
                        if target.clicked() {
                            self.selected = ch;
                        }
                        target.context_menu(|ui| {
                            if ui.button("Open Piano Roll").clicked() {
                                self.selected = ch;
                                self.piano_open = true;
                                ui.close_menu();
                            }
                            if ui.button("Open Mixer").clicked() {
                                self.selected = ch;
                                self.mixer_open = true;
                                ui.close_menu();
                            }
                            if ui.button("Preview channel").clicked() {
                                self.send(Command::Preview(ch));
                                ui.close_menu();
                            }
                        });
                        if let Some(path) = target.dnd_release_payload::<std::path::PathBuf>() {
                            self.load_sample(ch, (*path).clone());
                        }
                        if ui
                            .add_sized(
                                [if self.rack_compact { 84.0 } else { 120.0 }, 22.0],
                                egui::Button::new(&self.names[ch]),
                            )
                            .clicked()
                        {
                            self.selected = ch;
                            if let Some(path) = rfd::FileDialog::new()
                                .add_filter(
                                    "Audio",
                                    &["wav", "mp3", "flac", "ogg", "aac", "m4a", "mp4"],
                                )
                                .pick_file()
                            {
                                self.load_sample(ch, path);
                            }
                        }
                        let m = !self.muted[ch];
                        let solo = !self.solo[ch];
                        if ui.selectable_label(self.muted[ch], "M").clicked()
                            && self.send(Command::Mute(ch, m))
                        {
                            self.muted[ch] = m;
                        }
                        if ui.selectable_label(self.solo[ch], "S").clicked()
                            && self.send(Command::Solo(ch, solo))
                        {
                            self.solo[ch] = solo;
                        }
                        for step in 0..self.steps {
                            let active = self.pattern[ch][step];
                            let color = if current == step as u32 + 1 {
                                egui::Color32::from_rgb(190, 130, 45)
                            } else if active {
                                egui::Color32::from_rgb(205, 121, 77)
                            } else if step / 4 % 2 == 0 {
                                egui::Color32::DARK_GRAY
                            } else {
                                egui::Color32::from_rgb(65, 76, 80)
                            };
                            if step_pad(
                                ui,
                                active,
                                current == step as u32 + 1,
                                color,
                                self.rack_compact,
                            )
                            .clicked()
                                && self.send(Command::Step(ch, step, !active))
                            {
                                self.pattern[ch][step] = !active;
                            }
                        }
                        let mut gain = self.gain[ch];
                        if knob(ui, &mut gain, 0.0, 1.0, "Vol")
                            && self.send(Command::Gain(ch, gain))
                        {
                            self.gain[ch] = gain;
                        }
                        let mut pan = self.pan[ch];
                        if knob(ui, &mut pan, -1.0, 1.0, "Pan") && self.send(Command::Pan(ch, pan))
                        {
                            self.pan[ch] = pan;
                        }
                    });
                }
            });
            if self.rack_compact {
                return;
            }
            ui.separator();
            ui.label(egui::RichText::new("CHANNEL SETTINGS").strong());
            ui.small("Click a channel name to load audio; drag samples from Browser.");
            ui.horizontal(|ui| {
                let ch = self.selected;
                let mut bus = self.routing[ch];
                egui::ComboBox::from_id_salt("mixer_route")
                    .selected_text(format!("Mixer {}", bus + 1))
                    .show_ui(ui, |ui| {
                        for i in 0..32 {
                            ui.selectable_value(&mut bus, i, format!("Insert {}", i + 1));
                        }
                    });
                if bus != self.routing[ch] && self.send(Command::Route(ch, bus)) {
                    self.routing[ch] = bus;
                }
            });
            if ui.button("Open FL Rust Synth").clicked() {
                self.synth_open = true;
            }
            ui.separator();
            ui.heading("Sampler envelope");
            let ch = self.selected;
            let mut cfg = self.settings[ch];
            let mut changed = false;
            ui.horizontal(|ui| {
                changed |= ui
                    .add(egui::Slider::new(&mut cfg.attack, 0.0..=5.0).text("Attack s"))
                    .changed();
                changed |= ui
                    .add(egui::Slider::new(&mut cfg.decay, 0.0..=5.0).text("Decay s"))
                    .changed();
                changed |= ui
                    .add(egui::Slider::new(&mut cfg.sustain, 0.0..=1.0).text("Sustain"))
                    .changed();
                changed |= ui
                    .add(egui::Slider::new(&mut cfg.release, 0.0..=5.0).text("Release s"))
                    .changed();
            });
            let (r, _) = ui
                .allocate_exact_size(egui::vec2(ui.available_width(), 90.0), egui::Sense::hover());
            let total = cfg.attack + cfg.decay + cfg.release + 1.0;
            let x = |t: f32| r.left() + r.width() * t / total;
            let y = |v: f32| r.bottom() - v * r.height();
            let pts = vec![
                egui::pos2(x(0.0), y(0.0)),
                egui::pos2(x(cfg.attack), y(1.0)),
                egui::pos2(x(cfg.attack + cfg.decay), y(cfg.sustain)),
                egui::pos2(x(total - cfg.release), y(cfg.sustain)),
                egui::pos2(x(total), y(0.0)),
            ];
            ui.painter()
                .rect_filled(r, 4.0, egui::Color32::from_gray(25));
            ui.painter().add(egui::Shape::line(
                pts,
                egui::Stroke::new(2.0_f32, egui::Color32::from_rgb(90, 190, 160)),
            ));
            ui.horizontal(|ui| {
                changed |= ui
                    .add(
                        egui::Slider::new(&mut cfg.start, 0.0..=(cfg.end - 0.001).max(0.0))
                            .text("Start"),
                    )
                    .changed();
                changed |= ui
                    .add(
                        egui::Slider::new(&mut cfg.end, (cfg.start + 0.001).min(1.0)..=1.0)
                            .text("End"),
                    )
                    .changed();
                changed |= ui.checkbox(&mut cfg.reverse, "Reverse").changed();
                changed |= ui.checkbox(&mut cfg.looping, "Loop sample").changed();
            });
            if cfg.looping {
                ui.horizontal(|ui| {
                    changed |= ui
                        .add(
                            egui::Slider::new(
                                &mut cfg.loop_start,
                                0.0..=(cfg.loop_end - 0.001).max(0.0),
                            )
                            .text("Loop start"),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::Slider::new(
                                &mut cfg.loop_end,
                                (cfg.loop_start + 0.001).min(1.0)..=1.0,
                            )
                            .text("Loop end"),
                        )
                        .changed();
                });
            }
            if changed && cfg.valid() && self.send(Command::Sampler(ch, cfg)) {
                self.settings[ch] = cfg;
            }
            ui.heading("Sample waveform");
            let ch = self.selected;
            let (frames, rate) = self.info[ch];
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(rate > 0, egui::Button::new("Preview"))
                    .clicked()
                {
                    self.send(Command::Preview(ch));
                }
                if rate > 0 {
                    ui.label(format!(
                        "{:.3} s | {} Hz",
                        frames as f64 / rate as f64,
                        rate
                    ));
                }
                let mut pitch = self.pitch[ch];
                if ui
                    .add(
                        egui::DragValue::new(&mut pitch)
                            .range(-24.0..=24.0)
                            .speed(0.1)
                            .suffix(" st")
                            .prefix("Pitch "),
                    )
                    .changed()
                    && self.send(Command::Pitch(ch, pitch))
                {
                    self.pitch[ch] = pitch;
                }
            });
            let (rect, _) = ui.allocate_exact_size(
                egui::vec2(ui.available_width(), 100.0),
                egui::Sense::hover(),
            );
            let painter = ui.painter();
            painter.rect_filled(rect, 4.0, egui::Color32::from_rgb(18, 22, 28));
            let wave = &self.waves[self.selected];
            for (i, v) in wave.iter().enumerate() {
                let x = rect.left() + rect.width() * (i as f32 + 0.5) / wave.len() as f32;
                let h = v * rect.height() * 0.45;
                painter.line_segment(
                    [
                        egui::pos2(x, rect.center().y - h),
                        egui::pos2(x, rect.center().y + h),
                    ],
                    egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(90, 190, 160)),
                );
            }
        });
    }
}
