use super::*;
impl Studio {
    pub(super) fn effect_editor(&mut self, ctx: &egui::Context) {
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
    }
}
