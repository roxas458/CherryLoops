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
        self.poll_preview();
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
                if let Err(e) = storage::write(&path, self.project_data(), false) {
                    self.status = format!("Autosave failed: {e}");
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
        self.shortcuts(ctx);
        self.menu_bar(ctx);
        self.transport(ctx);
        self.browser_panel(ctx);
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
        self.synth_editor(ctx);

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
        self.audio_editor_window(ctx);
        self.automation_window(ctx);
        self.session_tools(ctx);
        self.recording_window(ctx);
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
        self.effect_editor(ctx);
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
