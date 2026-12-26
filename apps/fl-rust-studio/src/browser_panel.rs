use super::*;
impl Studio {
    pub(super) fn browser_panel(&mut self, ctx: &egui::Context) {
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
    }
}
