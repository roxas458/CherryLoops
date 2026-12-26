use super::*;
impl Studio {
    pub(super) fn settings_window(&mut self, ctx: &egui::Context) {
        let mut open = self.settings_open;
        if !open {
            return;
        }
        let ru = self.russian;
        egui::Window::new(tr(ru, "Settings", "Настройки"))
            .id(egui::Id::new("studio_settings"))
            .open(&mut open)
            .default_size([580.0, 520.0])
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for (i, (en, rs)) in [
                        ("MIDI", "MIDI"),
                        ("Audio", "Аудио"),
                        ("General", "Общие"),
                        ("File", "Файлы"),
                        ("Theme", "Тема"),
                        ("Shortcuts", "Горячие клавиши"),
                        ("About", "О программе"),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        ui.selectable_value(&mut self.settings_tab, i, tr(ru, en, rs));
                    }
                });
                ui.separator();
                egui::ScrollArea::vertical().show(ui, |ui| match self.settings_tab {
                    0 => {
                        ui.menu_button(tr(self.russian, "MIDI input", "Вход MIDI"), |ui| {
                            if let Ok(input) = midir::MidiInput::new("FL Rust Ports") {
                                for (i, port) in input.ports().iter().enumerate() {
                                    if ui
                                        .button(
                                            input
                                                .port_name(port)
                                                .unwrap_or_else(|_| format!("MIDI {}", i + 1)),
                                        )
                                        .clicked()
                                    {
                                        self.connect_midi(i);
                                    }
                                }
                            }
                            if ui
                                .button(tr(self.russian, "Disconnect", "Отключить"))
                                .clicked()
                            {
                                self.disconnect_midi();
                            }
                            ui.add(egui::Slider::new(&mut self.midi_filter, 0..=16).text(tr(
                                self.russian,
                                "Channel (0 = all)",
                                "Канал (0 = все)",
                            )));
                            ui.checkbox(
                                &mut self.midi_record,
                                tr(self.russian, "Record notes", "Запись нот"),
                            );
                            ui.checkbox(
                                &mut self.midi_clock_follow,
                                tr(
                                    self.russian,
                                    "Follow external MIDI clock",
                                    "Внешняя синхронизация MIDI",
                                ),
                            );
                            ui.add(
                                egui::Slider::new(&mut self.midi_latency_ms, 0.0..=200.0).text(tr(
                                    self.russian,
                                    "Recording offset (ms)",
                                    "Смещение записи (мс)",
                                )),
                            );
                            ui.checkbox(
                                &mut self.midi_fixed_route,
                                tr(
                                    self.russian,
                                    "Route MIDI channels independently",
                                    "Раздельная маршрутизация MIDI",
                                ),
                            );
                            if self.midi_fixed_route {
                                for i in 0..16 {
                                    ui.add(
                                        egui::Slider::new(&mut self.midi_route[i], 0..=31)
                                            .text(format!("MIDI {} → Rack (zero-based)", i + 1)),
                                    );
                                }
                            }
                            if ui
                                .button(tr(self.russian, "Panic / disconnect", "Сброс MIDI"))
                                .clicked()
                            {
                                self.disconnect_midi();
                            }
                        });
                    }
                    1 => {
                        ui.label(tr(ru, "Audio configuration", "Настройки аудио"));
                        egui::ComboBox::from_id_salt("audio_device")
                            .selected_text(if self.audio_preferences.device.is_empty() {
                                tr(ru, "System default", "Системное устройство")
                            } else {
                                &self.audio_preferences.device
                            })
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut self.audio_preferences.device,
                                    String::new(),
                                    tr(ru, "System default", "Системное устройство"),
                                );
                                if let Ok(devices) = cpal::default_host().output_devices() {
                                    for device in devices {
                                        if let Ok(name) = device.name() {
                                            ui.selectable_value(
                                                &mut self.audio_preferences.device,
                                                name.clone(),
                                                name,
                                            );
                                        }
                                    }
                                }
                            });
                        egui::ComboBox::from_id_salt("audio_rate")
                            .selected_text(format!("{} Hz", self.audio_preferences.rate))
                            .show_ui(ui, |ui| {
                                for rate in [0, 44100, 48000, 88200, 96000, 192000] {
                                    ui.selectable_value(
                                        &mut self.audio_preferences.rate,
                                        rate,
                                        if rate == 0 {
                                            tr(ru, "Default", "По умолчанию").to_owned()
                                        } else {
                                            format!("{rate} Hz")
                                        },
                                    );
                                }
                            });
                        egui::ComboBox::from_id_salt("audio_buffer")
                            .selected_text(format!("{}", self.audio_preferences.buffer))
                            .show_ui(ui, |ui| {
                                for frames in [0, 64, 128, 256, 512, 1024, 2048] {
                                    ui.selectable_value(
                                        &mut self.audio_preferences.buffer,
                                        frames,
                                        if frames == 0 {
                                            tr(ru, "Default", "По умолчанию").to_owned()
                                        } else {
                                            format!("{frames}")
                                        },
                                    );
                                }
                            });
                        let workers = &mut self.audio_preferences.workers;
                        egui::ComboBox::from_id_salt("dsp_workers")
                            .selected_text(format!("DSP × {}", (*workers).max(1)))
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    workers,
                                    0,
                                    tr(ru, "Single thread", "Один поток"),
                                );
                                for n in [2, 4, 8, 16] {
                                    ui.selectable_value(workers, n, format!("DSP × {n}"));
                                }
                            });
                        ui.label(format!(
                            "{}: {}",
                            tr(ru, "Audio cache misses", "Промахи кэша аудио"),
                            self.media
                                .sources
                                .values()
                                .map(|s| s.misses())
                                .sum::<usize>()
                        ));
                        if ui
                            .button(tr(ru, "Reset audio preferences", "Сбросить аудионастройки"))
                            .clicked()
                        {
                            self.audio_preferences = AudioPreferences::default();
                        }
                        if ui
                            .button(tr(ru, "Apply audio settings", "Применить аудионастройки"))
                            .clicked()
                        {
                            self.status = match self.apply_audio_preferences() {
                                Ok(()) => "Audio ready".into(),
                                Err(e) => format!("Audio switch failed: {e}"),
                            };
                        }
                        ui.label(format!(
                            "{}: {} Hz",
                            tr(ru, "Active sample rate", "Текущая частота"),
                            self.meter.rate.load(Ordering::Relaxed)
                        ));
                        ui.label(format!(
                            "{}: {:.1}%",
                            tr(ru, "Peak DSP load", "Пиковая нагрузка DSP"),
                            f32::from_bits(self.meter.peak_load.load(Ordering::Relaxed))
                        ));
                        ui.label(format!(
                            "{}: {}",
                            tr(
                                ru,
                                "Callback deadline overruns",
                                "Превышения срока обработки"
                            ),
                            self.meter.deadline_overruns.load(Ordering::Relaxed)
                        ));
                        ui.label(format!(
                            "{}: {}",
                            tr(ru, "Driver errors", "Ошибки драйвера"),
                            self.meter.driver_errors.load(Ordering::Relaxed)
                        ));
                        if ui
                            .button(tr(ru, "Reset diagnostics", "Сбросить диагностику"))
                            .clicked()
                        {
                            self.meter.peak_load.store(0, Ordering::Relaxed);
                            self.meter.deadline_overruns.store(0, Ordering::Relaxed);
                            self.meter.driver_errors.store(0, Ordering::Relaxed);
                        }
                        let frames = self.meter.callback_frames.load(Ordering::Relaxed);
                        let rate = self.meter.rate.load(Ordering::Relaxed).max(1);
                        ui.label(format!(
                            "{}: {} / {:.2} ms",
                            tr(
                                ru,
                                "Callback frames / duration",
                                "Кадры / длительность блока"
                            ),
                            frames,
                            1000.0 * frames as f64 / rate as f64
                        ));
                        if let Some(device) = cpal::default_host().default_output_device() {
                            ui.label(device.name().unwrap_or_default());
                            if let Ok(cfg) = device.default_output_config() {
                                ui.label(format!(
                                    "{}: {}",
                                    tr(ru, "Channels", "Каналы"),
                                    cfg.channels()
                                ));
                                ui.label(format!(
                                    "{}: {:?}",
                                    tr(ru, "Supported buffer", "Поддерживаемый буфер"),
                                    cfg.buffer_size()
                                ));
                            }
                        }
                    }
                    2 => {
                        ui.heading(tr(ru, "Display", "Экран"));
                        if ui
                            .add(egui::Slider::new(&mut self.zoom, 0.8..=1.6).text(tr(
                                ru,
                                "UI scale",
                                "Масштаб интерфейса",
                            )))
                            .changed()
                        {
                            ctx.set_zoom_factor(self.zoom);
                        }
                        ui.checkbox(
                            &mut self.low_performance,
                            tr(ru, "Low performance mode", "Режим слабого ПК"),
                        );
                        ui.checkbox(
                            &mut self.reduced_motion,
                            tr(
                                ru,
                                "Reduced animation refresh",
                                "Сниженная частота анимаций",
                            ),
                        );
                        ui.separator();
                        ui.heading(tr(ru, "Language", "Язык"));
                        ui.radio_value(&mut self.russian, false, "English");
                        ui.radio_value(&mut self.russian, true, "Русский");
                    }
                    3 => {
                        if ui
                            .button(tr(ru, "Choose sample folder", "Выбрать папку сэмплов"))
                            .clicked()
                        {
                            self.pick_folder();
                            self.browser_cache.clear();
                        }
                    }
                    4 => {
                        let old = self.theme;
                        for (i, name) in ["Graphite", "Midnight", "Slate"].iter().enumerate() {
                            ui.radio_value(&mut self.theme, i, *name);
                        }
                        if old != self.theme {
                            apply_workspace_theme(ctx, self.theme);
                        }
                    }
                    5 => {
                        for (i, (en, rs)) in [
                            ("Playlist", "Плейлист"),
                            ("Channel Rack", "Стойка каналов"),
                            ("Piano Roll", "Редактор нот"),
                            ("Mixer", "Микшер"),
                        ]
                        .into_iter()
                        .enumerate()
                        {
                            ui.horizontal(|ui| {
                                ui.label(tr(ru, en, rs));
                                let mut key = self.shortcuts[i];
                                egui::ComboBox::from_id_salt(("shortcut", i))
                                    .selected_text(format!("F{}", key + 1))
                                    .show_ui(ui, |ui| {
                                        for k in 0..12 {
                                            ui.selectable_value(&mut key, k, format!("F{}", k + 1));
                                        }
                                    });
                                if key != self.shortcuts[i] {
                                    if let Some(other) =
                                        self.shortcuts.iter().position(|&k| k == key)
                                    {
                                        self.shortcuts.swap(i, other);
                                    } else {
                                        self.shortcuts[i] = key;
                                    }
                                }
                            });
                        }
                        if ui
                            .button(tr(ru, "Reset shortcuts", "Сбросить клавиши"))
                            .clicked()
                        {
                            self.shortcuts = default_shortcuts();
                        }
                    }
                    _ => {
                        ui.heading(concat!("FL Rust Studio ", env!("CARGO_PKG_VERSION")));
                        ui.label(tr(ru, "Development preview", "Версия в разработке"));
                    }
                });
            });
        self.settings_open = open;
    }
}
