use super::*;
impl eframe::App for Studio {
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(
            storage,
            "workspace_v1",
            &Workspace {
                shortcuts: self.shortcuts,
                audio_preferences: self.audio_preferences.clone(),
                language_chosen: self.language_chosen,
                reduced_motion: self.reduced_motion,
                russian: self.russian,
                theme: self.theme,
                midi_filter: self.midi_filter,
                midi_fixed_route: self.midi_fixed_route,
                midi_route: self.midi_route,
                mixer_docked: self.mixer_docked,
                piano_docked: self.piano_docked,
                workspace_tab: self.workspace_tab,
                rack_docked: self.rack_docked,
                rack_compact: self.rack_compact,
                piano_max: self.piano_max,
                rack_pin: self.rack_pin,
                mixer_pin: self.mixer_pin,
                folder: self.folder.clone(),
                zoom: self.zoom,
                low: self.low_performance,
                browser: self.browser,
                rack: self.rack_open,
                piano: self.piano_open,
                mixer: self.mixer_open,
                synth: self.synth_open,
            },
        );
    }
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.poll_audio(ctx);
        self.poll_midi();
        if self.midi_connection.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(8));
        }
        while let Ok(sample) = self.retired.pop() {
            drop(sample);
        }
        if self.last_backup.elapsed().as_secs() >= 120 {
            self.last_backup = std::time::Instant::now();
            if self.dirty() {
                let path = self
                    .project_path
                    .as_ref()
                    .map(|p| p.with_extension("autosave.flrust"))
                    .unwrap_or_else(recovery_path);
                if let Ok(bytes) = serde_json::to_vec(&self.project_data()) {
                    let tmp = path.with_extension("tmp");
                    if let Err(e) =
                        std::fs::write(&tmp, bytes).and_then(|_| std::fs::rename(&tmp, &path))
                    {
                        self.status = format!("Autosave failed: {e}");
                    }
                }
            }
        }
        if self.resource_at.elapsed().as_secs() >= 1 {
            self.resource_at = std::time::Instant::now();
            if let Ok(pid) = sysinfo::get_current_pid() {
                self.resources
                    .refresh_processes(sysinfo::ProcessesToUpdate::Some(&[pid]), true);
                if let Some(p) = self.resources.process(pid) {
                    self.cpu_percent = p.cpu_usage();
                    self.ram_bytes = p.memory();
                }
            }
        }
        ctx.request_repaint_after(std::time::Duration::from_secs(1));
        if !ctx.wants_keyboard_input() {
            if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::N)) {
                self.new_project();
            }
            if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::O)) {
                self.open_project();
            }
            if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S)) {
                self.save_project(ctx.input(|i| i.modifiers.shift));
            }
            if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Z)) {
                self.history(ctx.input(|i| i.modifiers.shift));
            }
            if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Y)) {
                self.history(true);
            }
            if self.piano_open && ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::C))
            {
                self.clipboard = if self.multi_channel == self.selected && !self.multi.is_empty() {
                    self.multi
                        .iter()
                        .filter_map(|&i| self.notes[self.selected].get(i).copied())
                        .collect()
                } else {
                    self.note_selected
                        .and_then(|(c, i)| self.notes[c].get(i).copied())
                        .into_iter()
                        .collect()
                };
            }
            if self.piano_open && ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::V))
            {
                let ch = self.selected;
                let mut notes = self.notes[ch].clone();
                for n in &self.clipboard {
                    if notes.len() < 128 && n.step + n.length <= self.steps {
                        notes.push(*n);
                    }
                }
                self.commit_notes(ch, notes);
            }

            if ctx.input(|i| i.key_pressed(shortcut_key(self.shortcuts[0]))) {
                self.playlist = true;
            }
            if ctx.input(|i| i.key_pressed(shortcut_key(self.shortcuts[1]))) {
                self.rack_open = !self.rack_open;
            }
            if ctx.input(|i| i.key_pressed(shortcut_key(self.shortcuts[2]))) {
                self.piano_open = !self.piano_open;
            }
            if ctx.input(|i| i.key_pressed(shortcut_key(self.shortcuts[3]))) {
                self.mixer_open = !self.mixer_open;
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.send(Command::Stop);
            }
        }
        egui::TopBottomPanel::top("menu").show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                ui.menu_button(tr(self.russian, "File", "Файл"), |ui| {
                    if ui
                        .button(tr(
                            self.russian,
                            "Recover Project...",
                            "Восстановить проект...",
                        ))
                        .clicked()
                    {
                        if self.confirm_replace() {
                            if let Some(path) = rfd::FileDialog::new()
                                .add_filter("FL Rust recovery", &["flrust", "bak"])
                                .pick_file()
                            {
                                self.recover(&path);
                            }
                        }
                        ui.close_menu();
                    }
                    if ui
                        .button(tr(self.russian, "New Project", "Новый проект"))
                        .clicked()
                    {
                        self.new_project();
                        ui.close_menu();
                    }
                    if ui
                        .button(tr(self.russian, "Open Project...", "Открыть проект..."))
                        .clicked()
                    {
                        self.open_project();
                        ui.close_menu();
                    }
                    if ui
                        .button(tr(self.russian, "Save Project", "Сохранить проект"))
                        .clicked()
                    {
                        self.save_project(false);
                        ui.close_menu();
                    }
                    if ui
                        .button(tr(self.russian, "Save Project As...", "Сохранить как..."))
                        .clicked()
                    {
                        self.save_project(true);
                        ui.close_menu();
                    }
                    if ui
                        .button(tr(
                            self.russian,
                            "Import MIDI composition...",
                            "Импорт MIDI-композиции...",
                        ))
                        .clicked()
                    {
                        self.import_composition();
                        ui.close_menu();
                    }
                    if ui
                        .button(tr(
                            self.russian,
                            "Import MIDI tracks...",
                            "Импорт MIDI-дорожек...",
                        ))
                        .clicked()
                    {
                        self.import_midi_tracks();
                        ui.close_menu();
                    }
                    if ui
                        .button(tr(
                            self.russian,
                            "Import MIDI into channel...",
                            "Импорт MIDI в канал...",
                        ))
                        .clicked()
                    {
                        self.import_midi();
                        ui.close_menu();
                    }
                    if ui
                        .button(tr(
                            self.russian,
                            "Export channel MIDI...",
                            "Экспорт MIDI канала...",
                        ))
                        .clicked()
                    {
                        self.export_midi();
                        ui.close_menu();
                    }
                    if ui
                        .button(tr(
                            self.russian,
                            "Open sample folder",
                            "Открыть папку сэмплов",
                        ))
                        .clicked()
                    {
                        self.pick_folder();
                        ui.close_menu();
                    }
                    if ui.button(tr(self.russian, "Exit", "Выход")).clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
                ui.menu_button(tr(self.russian, "Edit", "Правка"), |ui| {
                    if ui
                        .button(tr(self.russian, "Undo (Ctrl+Z)", "Отменить (Ctrl+Z)"))
                        .clicked()
                    {
                        self.history(false);
                    }
                    if ui
                        .button(tr(self.russian, "Redo (Ctrl+Y)", "Повторить (Ctrl+Y)"))
                        .clicked()
                    {
                        self.history(true);
                    }
                    if ui
                        .button(tr(
                            self.russian,
                            "Clear selected pattern",
                            "Очистить паттерн",
                        ))
                        .clicked()
                    {
                        for i in 0..self.steps {
                            if self.send(Command::Step(self.selected, i, false)) {
                                self.pattern[self.selected][i] = false;
                            }
                        }
                    }
                });
                ui.menu_button(tr(self.russian, "View", "Вид"), |ui| {
                    ui.checkbox(
                        &mut self.browser,
                        tr(self.russian, "Sample browser", "Браузер сэмплов"),
                    );
                    ui.checkbox(
                        &mut self.rack_open,
                        tr(self.russian, "Channel Rack", "Стойка каналов"),
                    );
                    ui.checkbox(
                        &mut self.piano_open,
                        tr(self.russian, "Piano Roll", "Редактор нот"),
                    );
                    ui.checkbox(&mut self.mixer_open, tr(self.russian, "Mixer", "Микшер"));
                    if ui
                        .button(tr(self.russian, "Dock all", "Закрепить все"))
                        .clicked()
                    {
                        self.rack_docked = true;
                        self.piano_docked = true;
                        self.mixer_docked = true;
                        self.rack_open = true;
                        self.piano_open = true;
                        self.mixer_open = true;
                    }
                    if ui
                        .button(tr(self.russian, "Float all", "Открепить все"))
                        .clicked()
                    {
                        self.rack_docked = false;
                        self.piano_docked = false;
                        self.mixer_docked = false;
                    }
                });
                ui.menu_button(tr(self.russian, "Options", "Настройки"), |ui| {
                    if ui
                        .button(tr(self.russian, "Settings", "Параметры"))
                        .clicked()
                    {
                        self.settings_open = true;
                        ui.close_menu();
                    }
                });
                ui.menu_button(tr(self.russian, "Help", "Справка"), |ui| {
                    ui.label(concat!(
                        "FL Rust Studio ",
                        env!("CARGO_PKG_VERSION"),
                        " development preview"
                    ));
                    ui.label("Click a channel to load audio; toggle steps and press Play.");
                });
            });
        });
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
                ui.separator();
                let mut looping = self.looping;
                if ui.checkbox(&mut looping, "Loop").changed() && self.send(Command::Loop(looping))
                {
                    self.looping = looping;
                }
                let step = self.meter.step.load(Ordering::Relaxed).saturating_sub(1);
                let secs = step as f64 * 15.0 / self.bpm;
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
        if self.browser {
            egui::SidePanel::left("browser")
                .default_width(280.0)
                .resizable(true)
                .show(ctx, |ui| {
                    ui.label(egui::RichText::new("Browser").strong());
                    ui.horizontal_wrapped(|ui| {
                        for (i, name) in ["ALL", "PROJECT", "PLUGINS", "SOUNDS"]
                            .into_iter()
                            .enumerate()
                        {
                            ui.selectable_value(&mut self.browser_tab, i, name);
                        }
                    });
                    if self.browser_tab == 0 || self.browser_tab == 1 {
                        ui.collapsing("Current project", |ui| {
                            ui.label(format!("{} patterns", self.bank.len()));
                            ui.label(format!(
                                "{} channels",
                                self.active.iter().filter(|v| **v).count()
                            ));
                        });
                    }
                    if self.browser_tab == 0 || self.browser_tab == 2 {
                        ui.collapsing("Instruments", |ui| {
                            if ui.button("FL Rust Synth").clicked() {
                                self.synth_open = true;
                            }
                        });
                    }
                    if self.browser_tab == 0 || self.browser_tab == 3 {
                        ui.separator();
                        ui.horizontal(|ui| {
                            if ui
                                .button(tr(self.russian, "Open folder", "Открыть папку"))
                                .clicked()
                            {
                                self.pick_folder();
                                self.browser_cache.clear();
                            }
                            if ui.button(tr(self.russian, "Refresh", "Обновить")).clicked()
                            {
                                self.browser_cache.clear();
                            }
                            if ui
                                .button(tr(self.russian, "Clear search", "Очистить поиск"))
                                .clicked()
                            {
                                self.search.clear();
                            }
                        });
                        if let Some(folder) = &self.folder {
                            ui.label(folder.display().to_string());
                        }
                        ui.label(format!("Load into channel {}", self.selected + 1));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.search)
                                .hint_text("Search audio files"),
                        );
                        let mut load = None;
                        let mut preview = None;
                        if ui
                            .button(tr(
                                self.russian,
                                "Stop preview",
                                "Остановить предпрослушивание",
                            ))
                            .clicked()
                        {
                            self.send(Command::StopBrowserPreview);
                        }
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            if let Some(root) = &self.folder {
                                browser_tree(
                                    ui,
                                    root,
                                    &self.search.to_lowercase(),
                                    0,
                                    &mut load,
                                    &mut preview,
                                    &mut self.browser_cache,
                                );
                            }
                        });
                        if let Some(path) = preview {
                            match Sample::load(&path) {
                                Ok(sample) => {
                                    self.send(Command::BrowserPreview(sample));
                                }
                                Err(e) => self.status = e.to_string(),
                            }
                        }
                        if let Some(path) = load {
                            self.load_sample(self.selected, path);
                        }
                    }
                });
        }
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(status_text(self.russian, &self.status));
                ui.separator();
                ui.label(format!("CPU {:.1}% (one core = 100%)", self.cpu_percent));
                ui.label(format!("RAM {:.1} MiB", self.ram_bytes as f64 / 1048576.0));
                let load = f32::from_bits(self.meter.dsp_load.load(Ordering::Relaxed));
                ui.label(format!("DSP {:.1}%", load));
                let overruns = self.meter.deadline_overruns.load(Ordering::Relaxed);
                let errors = self.meter.driver_errors.load(Ordering::Relaxed);
                if load >= 100.0 || errors > 0 {
                    ui.colored_label(
                        egui::Color32::LIGHT_RED,
                        tr(
                            self.russian,
                            "Audio overload / error",
                            "Перегрузка / ошибка аудио",
                        ),
                    );
                }
                ui.label(format!(
                    "{}: {}",
                    tr(self.russian, "Overruns", "Превышения срока"),
                    overruns
                ));
            });
        });
        let mut rack_open = self.rack_open;
        if rack_open && !self.rack_docked {
            egui::Window::new("Channel Rack")
                .open(&mut rack_open)
                .movable(!self.rack_pin)
                .resizable(true)
                .min_width(360.0)
                .default_size([900.0, 540.0])
                .show(ctx, |ui| self.rack_ui(ui));
        }
        self.rack_open = rack_open;
        let mut synth_open = self.synth_open;
        if synth_open {
            egui::Window::new("FL Rust Synth")
                .open(&mut synth_open)
                .default_width(500.0)
                .show(ctx, |ui| {
                    let ch = self.selected;
                    let old = self.synths[ch];
                    let mut enabled = old.is_some();
                    let mut synth = old.unwrap_or_default();
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut enabled, "Use FL Rust Synth");
                        if enabled {
                            for (i, name) in ["Init", "Lead", "Pad", "Bass"].iter().enumerate() {
                                if ui.button(*name).clicked() {
                                    synth = Synth::preset(i);
                                }
                            }
                            if ui.button("Audition").clicked() {
                                self.send(Command::Audition(ch, 60, 0.8));
                            }
                        }
                    });
                    if enabled {
                        ui.horizontal_wrapped(|ui| {
                            for i in 0..2 {
                                egui::ComboBox::from_id_salt(("osc", i))
                                    .selected_text(format!("OSC {}: {:?}", i + 1, synth.waves[i]))
                                    .show_ui(ui, |ui| {
                                        for w in
                                            [Wave::Sine, Wave::Triangle, Wave::Saw, Wave::Square]
                                        {
                                            ui.selectable_value(
                                                &mut synth.waves[i],
                                                w,
                                                format!("{:?}", w),
                                            );
                                        }
                                    });
                            }
                            ui.add(egui::Slider::new(&mut synth.mix, 0.0..=1.0).text("OSC mix"));
                            for i in 0..2 {
                                ui.add(
                                    egui::Slider::new(&mut synth.tune[i], -24.0..=24.0)
                                        .text(format!("OSC {} semitones", i + 1)),
                                );
                                ui.add(
                                    egui::Slider::new(&mut synth.gain[i], 0.0..=1.0)
                                        .text(format!("OSC {} gain", i + 1)),
                                );
                            }
                            egui::ComboBox::from_id_salt("synth_filter")
                                .selected_text(format!("{:?}", synth.filter))
                                .show_ui(ui, |ui| {
                                    for mode in [
                                        Filter::Off,
                                        Filter::LowPass,
                                        Filter::HighPass,
                                        Filter::BandPass,
                                    ] {
                                        ui.selectable_value(
                                            &mut synth.filter,
                                            mode,
                                            format!("{:?}", mode),
                                        );
                                    }
                                });
                            ui.add(
                                egui::Slider::new(&mut synth.cutoff, 20.0..=20000.0)
                                    .logarithmic(true)
                                    .text("Cutoff Hz"),
                            );
                            ui.add(
                                egui::Slider::new(&mut synth.resonance, 0.5..=10.0)
                                    .text("Resonance Q"),
                            );
                            ui.add(egui::Slider::new(&mut synth.noise, 0.0..=1.0).text("Noise"));
                        });
                        ui.horizontal_wrapped(|ui| {
                            ui.add(egui::Slider::new(&mut synth.attack, 0.0..=5.0).text("Attack"));
                            ui.add(egui::Slider::new(&mut synth.decay, 0.0..=5.0).text("Decay"));
                            ui.add(
                                egui::Slider::new(&mut synth.sustain, 0.0..=1.0).text("Sustain"),
                            );
                            ui.add(
                                egui::Slider::new(&mut synth.release, 0.0..=5.0).text("Release"),
                            );
                            ui.add(egui::Slider::new(&mut synth.lfo_hz, 0.1..=20.0).text("LFO Hz"));
                            ui.add(
                                egui::Slider::new(&mut synth.lfo_depth, 0.0..=1.0).text("Vibrato"),
                            );
                            ui.checkbox(&mut synth.unison, "Unison");
                            ui.add(
                                egui::Slider::new(&mut synth.width, 0.0..=1.0).text("Stereo width"),
                            );
                            ui.add(
                                egui::Slider::new(&mut synth.glide, 0.0..=2.0)
                                    .text("Glide seconds"),
                            );
                            ui.add(
                                egui::Slider::new(&mut synth.lfo_filter, 0.0..=1.0)
                                    .text("LFO cutoff"),
                            );
                            ui.add(
                                egui::Slider::new(&mut synth.lfo_amp, 0.0..=1.0)
                                    .text("LFO amplitude"),
                            );
                            ui.add(
                                egui::Slider::new(&mut synth.detune, 0.0..=50.0)
                                    .text("Detune cents"),
                            );
                        });
                    }
                    let next = if enabled { Some(synth) } else { None };
                    if next != old && self.send(Command::Synth(ch, next)) {
                        self.synths[ch] = next;
                    }
                });
        }
        self.synth_open = synth_open;

        if !self.language_chosen {
            egui::Window::new("Language / Язык")
                .id(egui::Id::new("first_language"))
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    if ui.button("English").clicked() {
                        self.russian = false;
                        self.language_chosen = true;
                    }
                    if ui.button("Русский").clicked() {
                        self.russian = true;
                        self.language_chosen = true;
                    }
                });
        }
        self.settings_window(ctx);
        let mut mixer_open = self.mixer_open;
        if mixer_open && !self.mixer_docked {
            egui::Window::new("Mixer")
                .open(&mut mixer_open)
                .movable(!self.mixer_pin)
                .resizable(true)
                .min_width(360.0)
                .default_size([1050.0, 480.0])
                .show(ctx, |ui| self.mixer_ui(ui));
        }
        self.mixer_open = mixer_open;
        if let Some((bus, slot)) = self.fx_editor {
            let mut open = true;
            let mut fx = self.effects[bus][slot];
            egui::Window::new(format!(
                "FX {} / {}",
                slot + 1,
                if bus == 32 {
                    "Master".into()
                } else {
                    format!("Insert {}", bus + 1)
                }
            ))
            .open(&mut open)
            .show(ctx, |ui| {
                egui::ComboBox::from_id_salt("fx_kind")
                    .selected_text(format!("{:?}", fx.kind))
                    .show_ui(ui, |ui| {
                        for kind in [
                            Kind::Empty,
                            Kind::Reverb,
                            Kind::Delay,
                            Kind::Compressor,
                            Kind::Limiter,
                            Kind::LowPass,
                            Kind::HighPass,
                        ] {
                            ui.selectable_value(&mut fx.kind, kind, format!("{kind:?}"));
                        }
                    });
                ui.checkbox(&mut fx.enabled, "Enabled");
                ui.add(egui::Slider::new(&mut fx.wet, 0.0..=1.0).text("Wet / Dry"));
                let label = match fx.kind {
                    Kind::Reverb => "Size / feedback",
                    Kind::Delay => "Time / feedback",
                    Kind::Compressor => "Compression",
                    Kind::Limiter => "Ceiling reduction",
                    Kind::LowPass | Kind::HighPass => "Cutoff",
                    Kind::Empty => "Amount",
                };
                ui.add(egui::Slider::new(&mut fx.amount, 0.0..=1.0).text(label));
            });
            let old = self.effects[bus][slot];
            if (old.kind != fx.kind
                || old.enabled != fx.enabled
                || old.wet != fx.wet
                || old.amount != fx.amount)
                && self.send(Command::Effect(
                    bus,
                    slot,
                    fx,
                    if old.kind != fx.kind {
                        Some(Processor::with_buffer(
                            self.meter.rate.load(Ordering::Relaxed),
                            matches!(fx.kind, Kind::Delay | Kind::Reverb),
                        ))
                    } else {
                        None
                    },
                ))
            {
                self.effects[bus][slot] = fx;
            }
            if !open {
                self.fx_editor = None;
            }
        }
        egui::SidePanel::left("pattern_bank")
            .default_width(115.0)
            .resizable(true)
            .show(ctx, |ui| {
                ui.label(egui::RichText::new("Patterns").strong());
                for i in 0..self.bank.len() {
                    if ui
                        .selectable_label(i == self.pattern_id, &self.pattern_names[i])
                        .clicked()
                    {
                        self.choose_pattern(i);
                    }
                }
            });
        if self.rack_open && self.rack_docked {
            egui::TopBottomPanel::bottom("docked_channel_rack")
                .resizable(true)
                .default_height(260.0)
                .min_height(100.0)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.heading("Channel Rack");
                        if ui.button("Close").clicked() {
                            self.rack_open = false;
                        }
                    });
                    self.rack_ui(ui);
                });
        }
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.workspace_tab, 0, "Playlist");
                if self.piano_open && self.piano_docked {
                    ui.selectable_value(&mut self.workspace_tab, 1, "Piano Roll");
                }
                if self.mixer_open && self.mixer_docked {
                    ui.selectable_value(&mut self.workspace_tab, 2, "Mixer");
                }
            });
            if self.workspace_tab == 1 && self.piano_open && self.piano_docked {
                self.piano_ui(ui);
                return;
            }
            if self.workspace_tab == 2 && self.mixer_open && self.mixer_docked {
                self.mixer_ui(ui);
                return;
            }
            self.workspace_tab = 0;
            self.playlist_ui(ui);
        });
        let mut open = self.piano_open;
        if open && !self.piano_docked {
            let mut window = egui::Window::new("Piano Roll")
                .open(&mut open)
                .default_size([1100.0, 680.0])
                .resizable(true)
                .min_width(420.0);
            if self.piano_max {
                let rect = ctx.available_rect().shrink(8.0);
                window = window
                    .fixed_pos(rect.min)
                    .fixed_size(rect.size())
                    .movable(false)
                    .resizable(false);
            }
            window.show(ctx, |ui| {
                self.piano_ui(ui);
            });
        }
        self.piano_open = open;
        ctx.request_repaint_after(std::time::Duration::from_millis(
            if self.low_performance || self.reduced_motion {
                if self.meter.step.load(Ordering::Relaxed) == 0 {
                    500
                } else {
                    150
                }
            } else if self.meter.step.load(Ordering::Relaxed) == 0 {
                250
            } else {
                33
            },
        ));
    }
}
