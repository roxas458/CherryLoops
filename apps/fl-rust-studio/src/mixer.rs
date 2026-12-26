use super::*;
impl Studio {
    pub(super) fn mixer_ui(&mut self, ui: &mut egui::Ui) {
        self.send_controls(ui);
        let ru = self.russian;
        ui.horizontal(|ui| {
            ui.label(tr(ru, "Mixer", "Микшер"));
            ui.checkbox(&mut self.mixer_docked, tr(ru, "Dock", "Закрепить"));
            ui.checkbox(&mut self.mixer_pin, tr(ru, "Lock", "Фиксация"));
        });
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(&self.names[self.selected]);
            routing_cable(ui);
            let mut bus = self.routing[self.selected];
            egui::ComboBox::from_id_salt("routing_destination")
                .selected_text(format!("{} {}", tr(ru, "Insert", "Канал"), bus + 1))
                .show_ui(ui, |ui| {
                    for i in 0..32 {
                        ui.selectable_value(
                            &mut bus,
                            i,
                            format!("{} {}", tr(ru, "Insert", "Канал"), i + 1),
                        );
                    }
                });
            if bus != self.routing[self.selected] && self.send(Command::Route(self.selected, bus)) {
                self.routing[self.selected] = bus;
            }
            routing_cable(ui);
            ui.label(
                egui::RichText::new(tr(ru, "Master", "Мастер")).color(egui::Color32::LIGHT_GREEN),
            );
        });
        let height = ui.available_height().max(260.0);
        ui.horizontal_top(|ui| {
            let width = (ui.available_width() - 190.0).max(100.0);
            ui.allocate_ui_with_layout(
                egui::vec2(width, height),
                egui::Layout::left_to_right(egui::Align::Min),
                |ui| {
                    self.mixer_strip_ui(ui, 32, height);
                    egui::ScrollArea::horizontal()
                        .id_salt("mixer_inserts")
                        .max_width((width - 60.0).max(40.0))
                        .show(ui, |ui| {
                            ui.horizontal_top(|ui| {
                                for bus in 0..32 {
                                    self.mixer_strip_ui(ui, bus, height);
                                }
                            });
                        });
                },
            );
            ui.separator();
            let bus = self.mixer_selected.min(32);
            let mut strip = self.mixer[bus];
            let mut changed = false;
            ui.vertical(|ui| {
                ui.set_width(170.0);
                ui.heading(if bus == 32 {
                    tr(ru, "Master", "Мастер").to_owned()
                } else {
                    format!("{} {}", tr(ru, "Insert", "Канал"), bus + 1)
                });
                ui.separator();
                ui.label(egui::RichText::new("EFFECT CHAIN").strong());
                ui.small(tr(self.russian, "Equalizer", "Эквалайзер"));
                changed |= ui
                    .checkbox(
                        &mut strip.eq_enabled,
                        tr(self.russian, "Enabled", "Включено"),
                    )
                    .changed();
                for (i, name) in ["Low", "Mid", "High"].into_iter().enumerate() {
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut strip.eq[i])
                                .range(-12.0..=12.0)
                                .prefix(name)
                                .suffix(" dB")
                                .speed(0.1),
                        )
                        .changed();
                }
                for slot in 0..10 {
                    if ui
                        .add(
                            egui::Button::new(format!(
                                "{:02}  {:?}{}",
                                slot + 1,
                                self.effects[bus][slot].kind,
                                if self.effects[bus][slot].enabled {
                                    " •"
                                } else {
                                    ""
                                }
                            ))
                            .fill(
                                if self.effects[bus][slot].kind != Kind::Empty
                                    && self.effects[bus][slot].enabled
                                {
                                    egui::Color32::from_rgb(55, 90, 75)
                                } else {
                                    egui::Color32::from_gray(40)
                                },
                            ),
                        )
                        .clicked()
                    {
                        self.fx_editor = Some((bus, slot));
                    }
                }
            });
            if changed {
                let old = self.mixer[bus].gain;
                let mut batch = [None; 33];
                batch[bus] = Some(strip);
                if bus < 32 && self.bus_groups[bus] != 0 && old != strip.gain {
                    let group = self.bus_groups[bus];
                    for i in 0..32 {
                        if i != bus && self.bus_groups[i] == group {
                            let mut other = self.mixer[i];
                            other.gain = if old > 0.0001 {
                                (other.gain * strip.gain / old).clamp(0.0, 2.0)
                            } else {
                                strip.gain
                            };
                            batch[i] = Some(other);
                        }
                    }
                }
                if self.send(Command::MixerBatch(batch)) {
                    for (i, v) in batch.into_iter().enumerate() {
                        if let Some(v) = v {
                            self.mixer[i] = v;
                        }
                    }
                }
            }
        });
    }
    pub(super) fn mixer_strip_ui(&mut self, ui: &mut egui::Ui, bus: usize, height: f32) {
        let mut strip = self.mixer[bus];
        let mut changed = false;
        let mut merge = false;
        let ru = self.russian;
        ui.push_id(bus, |ui| {
            ui.vertical(|ui| {
                ui.set_width(46.0);
                let name = if bus == 32 {
                    tr(ru, "Master", "Мастер").to_owned()
                } else {
                    self.bus_names[bus].clone()
                };
                let color = if bus == 32 {
                    ui.visuals().text_color()
                } else {
                    let [r, g, b] = self.bus_colors[bus];
                    egui::Color32::from_rgb(r, g, b)
                };
                if ui
                    .selectable_label(
                        self.mixer_selected == bus,
                        egui::RichText::new(if bus == 32 {
                            "M".to_owned()
                        } else {
                            format!("{}", bus + 1)
                        })
                        .color(color),
                    )
                    .on_hover_text(&name)
                    .clicked()
                {
                    self.mixer_selected = bus;
                }
                ui.label(
                    egui::RichText::new(name.chars().take(7).collect::<String>())
                        .size(10.0)
                        .color(color),
                );
                ui.horizontal(|ui| {
                    for k in 0..2 {
                        let peak = f32::from_bits(self.meter.buses[bus][k].load(Ordering::Relaxed));
                        let (r, _) = ui.allocate_exact_size(
                            egui::vec2(12.0, (height * 0.34).clamp(70.0, 300.0)),
                            egui::Sense::hover(),
                        );
                        let p = ui.painter();
                        p.rect_filled(r, 2.0, egui::Color32::from_gray(20));
                        let h = ((20.0 * peak.max(0.001).log10() + 60.0) / 60.0).clamp(0.0, 1.0)
                            * r.height();
                        p.rect_filled(
                            egui::Rect::from_min_max(
                                egui::pos2(r.left(), r.bottom() - h),
                                r.right_bottom(),
                            ),
                            1.0,
                            if peak >= 1.0 {
                                egui::Color32::RED
                            } else {
                                egui::Color32::from_rgb(125, 190, 65)
                            },
                        );
                    }
                });
                if ui
                    .selectable_label(!strip.mute, "●")
                    .on_hover_text(tr(ru, "Mute", "Отключить звук"))
                    .clicked()
                {
                    strip.mute = !strip.mute;
                    changed = true;
                }
                changed |= knob(ui, &mut strip.pan, -1.0, 1.0, tr(ru, "Pan", "Пан"));
                let mut db = 20.0 * strip.gain.max(0.001).log10();
                let (fader_changed, continuing) =
                    mixer_fader(ui, &mut db, (height * 0.40).clamp(90.0, 340.0));
                merge = continuing;
                if fader_changed {
                    strip.gain = if db <= -60.0 {
                        0.0
                    } else {
                        10.0_f32.powf(db / 20.0)
                    };
                    changed = true;
                }
                if bus != 32 {
                    changed |= ui.checkbox(&mut strip.solo, "S").changed();
                    if ui
                        .button("↗")
                        .on_hover_text(tr(
                            ru,
                            "Route selected instrument here",
                            "Направить выбранный инструмент сюда",
                        ))
                        .clicked()
                        && self.send(Command::Route(self.selected, bus))
                    {
                        self.routing[self.selected] = bus;
                    }
                }
            });
        });
        if changed {
            let batch = group_batch(&self.mixer, &self.bus_groups, bus, strip);
            let before = std::array::from_fn(|i| batch[i].map(|_| self.mixer[i]));
            if self.send(Command::MixerBatch(batch)) {
                for (i, v) in batch.into_iter().enumerate() {
                    if let Some(v) = v {
                        self.mixer[i] = v;
                    }
                }
                if merge {
                    if let Some(RoutingEdit::Batch(b, _, after)) = self.routing_undo.last_mut() {
                        if *b == bus {
                            *after = batch;
                            self.routing_redo.clear();
                            return;
                        }
                    }
                }
                self.record_routing(RoutingEdit::Batch(bus, before, batch));
            }
        }
    }
}
