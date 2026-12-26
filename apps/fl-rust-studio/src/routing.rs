use super::*;
pub(super) fn restore_sends(engine: &mut Engine, p: &ProjectFile) -> Result<(), String> {
    if (!p.sends.is_empty() && p.sends.len() != 32)
        || (!p.direct.is_empty() && p.direct.len() != 32)
    {
        return Err("Invalid mixer graph".into());
    }
    for (i, row) in p.sends.iter().enumerate() {
        for (j, &g) in row.iter().enumerate() {
            if g != 0.0 && !engine.set_send(i, j, g) {
                return Err("Invalid mixer graph".into());
            }
        }
    }
    for (i, &v) in p.direct.iter().enumerate() {
        engine.set_direct(i, v);
    }
    for i in 0..32 {
        engine.set_solo_safe(i, p.solo_safe.get(i).copied().unwrap_or(false));
        for j in 0..32 {
            if i != j {
                engine.set_send_pre(
                    i,
                    j,
                    p.pre_masks.get(i).copied().unwrap_or(0) & (1u32 << j) != 0,
                );
            }
        }
    }
    Ok(())
}
impl Studio {
    pub(super) fn send_controls(&mut self, ui: &mut egui::Ui) {
        let ru = self.russian;
        let from = self.mixer_selected;
        if from >= 32 {
            return;
        }
        ui.collapsing(tr(ru, "Mixer sends", "Посылы микшера"), |ui| {
            ui.horizontal(|ui| {
                ui.label(tr(ru, "Name", "Название"));
                let old = self.bus_names[from].clone();
                if ui.text_edit_singleline(&mut self.bus_names[from]).changed() {
                    self.record_edit(Edit::Name(from, old, self.bus_names[from].clone()));
                }
                let old = self.bus_colors[from];
                if ui
                    .color_edit_button_srgb(&mut self.bus_colors[from])
                    .changed()
                {
                    self.record_edit(Edit::Color(from, old, self.bus_colors[from]));
                }
            });
            ui.horizontal(|ui| {
                ui.label(tr(ru, "Fader group", "Группа фейдеров"));
                let old = self.bus_groups[from];
                if ui
                    .add(egui::DragValue::new(&mut self.bus_groups[from]).range(0..=8))
                    .changed()
                {
                    self.record_edit(Edit::Group(from, old, self.bus_groups[from]));
                }
                if ui
                    .add_enabled(
                        !self.undo_stack.is_empty(),
                        egui::Button::new(tr(ru, "Undo routing", "Отменить маршрут")),
                    )
                    .clicked()
                {
                    self.apply_history(false);
                }
                if ui
                    .add_enabled(
                        !self.redo_stack.is_empty(),
                        egui::Button::new(tr(ru, "Redo routing", "Повторить маршрут")),
                    )
                    .clicked()
                {
                    self.apply_history(true);
                }
            });
            self.routing_graph(ui, from);
            let mut safe = self.solo_safe[from];
            if ui
                .checkbox(&mut safe, tr(ru, "Solo safe", "Защита от Solo"))
                .changed()
                && self.send(Command::SoloSafe(from, safe))
            {
                self.record_edit(Edit::Safe(from, self.solo_safe[from], safe));
                self.solo_safe[from] = safe;
            }
            let mut direct = self.direct[from];
            if ui
                .checkbox(&mut direct, tr(ru, "Direct to Master", "Выход на мастер"))
                .changed()
                && self.send(Command::Direct(from, direct))
            {
                self.record_edit(Edit::Direct(from, self.direct[from], direct));
                self.direct[from] = direct;
            }
            egui::ScrollArea::vertical()
                .id_salt("send_controls")
                .max_height(120.0)
                .show(ui, |ui| {
                    for to in 0..32 {
                        if to == from {
                            continue;
                        }
                        ui.horizontal(|ui| {
                            let old = self.sends[from][to];
                            let mut gain = old;
                            let mut enabled = old > 0.0;
                            if ui
                                .checkbox(
                                    &mut enabled,
                                    format!("{} {}", tr(ru, "Insert", "Канал"), to + 1),
                                )
                                .changed()
                            {
                                gain = if enabled { 1.0 } else { 0.0 };
                            }
                            let mut merge = false;
                            if enabled {
                                routing_cable(ui);
                                merge = send_knob(ui, &mut gain).0;
                                let mut pre = self.pre_masks[from] & (1u32 << to) != 0;
                                if ui
                                    .checkbox(&mut pre, "Pre")
                                    .on_hover_text(tr(ru, "Pre-fader send", "Посыл до фейдера"))
                                    .changed()
                                    && self.send(Command::SendPre(from, to, pre))
                                {
                                    self.record_edit(Edit::Pre(from, to, !pre, pre));
                                    if pre {
                                        self.pre_masks[from] |= 1u32 << to;
                                    } else {
                                        self.pre_masks[from] &= !(1u32 << to);
                                    }
                                }
                            }
                            if gain != old {
                                let mut seen = 0u32;
                                let mut pending = 1u32 << to;
                                while pending != 0 {
                                    let k = pending.trailing_zeros() as usize;
                                    pending &= pending - 1;
                                    if seen & (1u32 << k) != 0 {
                                        continue;
                                    }
                                    seen |= 1u32 << k;
                                    for j in 0..32 {
                                        if self.sends[k][j] > 0.0 && seen & (1u32 << j) == 0 {
                                            pending |= 1u32 << j;
                                        }
                                    }
                                }
                                if gain > 0.0 && seen & (1u32 << from) != 0 {
                                    self.status = tr(
                                        ru,
                                        "Routing cycle rejected",
                                        "Циклическое соединение отклонено",
                                    )
                                    .into();
                                } else if self.send(Command::Send(from, to, gain)) {
                                    if !merge
                                        || !merge_send_edit(
                                            &mut self.undo_stack,
                                            from,
                                            to,
                                            old,
                                            gain,
                                        )
                                    {
                                        self.record_edit(Edit::Send(from, to, old, gain));
                                    }
                                    self.redo_stack.clear();
                                    self.sends[from][to] = gain;
                                }
                            }
                        });
                    }
                });
        });
    }
}

pub(super) fn send_knob(ui: &mut egui::Ui, gain: &mut f32) -> (bool, bool) {
    let (r, response) =
        ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::click_and_drag());
    if response.dragged() {
        *gain = (*gain - ui.input(|i| i.pointer.delta().y) * 0.008).clamp(0.0, 1.0);
    }
    if response.double_clicked() {
        *gain = 1.0;
    }
    let p = ui.painter();
    let c = r.center();
    p.circle_filled(c, 14.0, ui.visuals().widgets.inactive.bg_fill);
    p.circle_stroke(
        c,
        14.0,
        egui::Stroke::new(1.0_f32, ui.visuals().widgets.inactive.fg_stroke.color),
    );
    let angle = std::f32::consts::PI * (0.75 + 1.5 * *gain);
    p.line_segment(
        [c, c + egui::vec2(angle.cos(), angle.sin()) * 11.0],
        egui::Stroke::new(2.0_f32, egui::Color32::LIGHT_GREEN),
    );
    let state = (
        response.dragged() && !response.drag_started(),
        response.drag_stopped(),
    );
    response.on_hover_text(format!("{:.0}%", *gain * 100.0));
    state
}
impl Studio {
    pub(super) fn routing_graph(&mut self, ui: &mut egui::Ui, from: usize) {
        egui::ScrollArea::horizontal()
            .id_salt("send_graph")
            .show(ui, |ui| {
                let (r, _) =
                    ui.allocate_exact_size(egui::vec2(32.0 * 34.0, 76.0), egui::Sense::hover());
                let source = egui::pos2(r.left() + from as f32 * 34.0 + 17.0, r.top() + 16.0);
                for to in 0..32 {
                    let pos = egui::pos2(r.left() + to as f32 * 34.0 + 17.0, r.bottom() - 14.0);
                    let gain = self.sends[from][to];
                    let color = if gain > 0.0 {
                        egui::Color32::LIGHT_GREEN
                    } else {
                        ui.visuals().weak_text_color()
                    };
                    if gain > 0.0 {
                        ui.painter().line_segment(
                            [source, egui::pos2(source.x, r.center().y)],
                            egui::Stroke::new(1.5_f32, color),
                        );
                        ui.painter().line_segment(
                            [
                                egui::pos2(source.x, r.center().y),
                                egui::pos2(pos.x, r.center().y),
                            ],
                            egui::Stroke::new(1.5_f32, color),
                        );
                        ui.painter().line_segment(
                            [egui::pos2(pos.x, r.center().y), pos],
                            egui::Stroke::new(1.5_f32, color),
                        );
                    }
                    let hit = egui::Rect::from_center_size(pos, egui::vec2(28.0, 26.0));
                    let response =
                        ui.interact(hit, ui.id().with(("send_node", to)), egui::Sense::click());
                    ui.painter()
                        .circle_stroke(pos, 10.0, egui::Stroke::new(1.5_f32, color));
                    ui.painter().text(
                        pos,
                        egui::Align2::CENTER_CENTER,
                        format!("{}", to + 1),
                        egui::FontId::proportional(10.0),
                        color,
                    );
                    if to != from && response.clicked() {
                        let next = if gain > 0.0 { 0.0 } else { 1.0 };
                        let mut pending = 1u32 << to;
                        let mut seen = 0u32;
                        while pending != 0 {
                            let k = pending.trailing_zeros() as usize;
                            pending &= pending - 1;
                            if seen & (1u32 << k) != 0 {
                                continue;
                            }
                            seen |= 1u32 << k;
                            for j in 0..32 {
                                if self.sends[k][j] > 0.0 && seen & (1u32 << j) == 0 {
                                    pending |= 1u32 << j;
                                }
                            }
                        }
                        if next > 0.0 && seen & (1u32 << from) != 0 {
                            self.status = tr(
                                self.russian,
                                "Routing cycle rejected",
                                "Циклическое соединение отклонено",
                            )
                            .into();
                        } else if self.send(Command::Send(from, to, next)) {
                            self.record_edit(Edit::Send(from, to, gain, next));
                            self.sends[from][to] = next;
                        }
                    }
                }
                ui.painter()
                    .circle_filled(source, 6.0, egui::Color32::LIGHT_GREEN);
            });
    }
}

pub(super) fn merge_send_edit(
    history: &mut [Edit],
    from: usize,
    to: usize,
    old: f32,
    new: f32,
) -> bool {
    if let Some(Edit::Send(i, j, _, last)) = history.last_mut() {
        if *i == from && *j == to && *last == old {
            *last = new;
            return true;
        }
    }
    false
}
#[cfg(test)]
mod apply_history_tests {
    use super::*;
    #[test]
    fn continuous_send_drag_preserves_original_value() {
        let mut h = vec![Edit::Send(0, 1, 0.2, 0.3)];
        assert!(merge_send_edit(&mut h, 0, 1, 0.3, 0.8));
        assert!(matches!(&h[0],Edit::Send(0,1,a,b) if *a==0.2&&*b==0.8));
        assert!(!merge_send_edit(&mut h, 0, 2, 0.8, 0.9));
    }
}

pub(super) fn group_batch(
    mixer: &[MixerStrip; 33],
    groups: &[u8; 32],
    bus: usize,
    strip: MixerStrip,
) -> [Option<MixerStrip>; 33] {
    let mut batch = [None; 33];
    batch[bus] = Some(strip);
    let old = mixer[bus].gain;
    if bus < 32 && groups[bus] != 0 && old != strip.gain {
        for i in 0..32 {
            if i != bus && groups[i] == groups[bus] {
                let mut v = mixer[i];
                v.gain = if old > 0.0001 {
                    (v.gain * strip.gain / old).clamp(0.0, 2.0)
                } else {
                    strip.gain
                };
                batch[i] = Some(v);
            }
        }
    }
    batch
}
#[cfg(test)]
mod mixer_batch_tests {
    use super::*;
    #[test]
    fn linked_group_batch_excludes_other_channels() {
        let m = [MixerStrip::default(); 33];
        let mut g = [0; 32];
        g[0] = 1;
        g[2] = 1;
        let mut v = m[0];
        v.gain = 0.5;
        let b = group_batch(&m, &g, 0, v);
        assert_eq!(b[0].unwrap().gain, 0.5);
        assert!(b[2].is_some());
        assert!(b[1].is_none());
        assert!(b[32].is_none());
    }
}
