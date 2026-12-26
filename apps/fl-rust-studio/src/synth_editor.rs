use super::*;
impl Studio {
    pub(super) fn synth_editor(&mut self, ctx: &egui::Context) {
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
    }
}
