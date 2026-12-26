use super::*;
impl Studio {
    pub(super) fn menu_bar(&mut self, ctx: &egui::Context) {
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
                    ui.checkbox(&mut self.audio_editor.open, "Audio Editor");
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
    }
}
