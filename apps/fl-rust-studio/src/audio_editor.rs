use super::*;
use fl_rust_audio::editing::{self, Operation};
#[derive(Default)]
pub(super) struct AudioEditor {
    pub open: bool,
    sample: Option<Sample>,
    selection: [usize; 2],
    peaks: Vec<f32>,
}
impl AudioEditor {
    fn refresh(&mut self) {
        self.peaks = self.sample.as_ref().map(waveform).unwrap_or_default();
    }
}
impl Studio {
    pub(super) fn audio_editor_window(&mut self, ctx: &egui::Context) {
        let mut open = self.audio_editor.open;
        if !open { return; }
        egui::Window::new("Audio Editor").open(&mut open).default_width(650.0).show(ctx, |ui| {
            if ui.button("Open audio...").clicked() {
                if let Some(path) = rfd::FileDialog::new().add_filter("Audio", &["wav","mp3","flac","ogg","m4a"]).pick_file() {
                    match Sample::load(path) {
                        Ok(sample) => {
                            self.audio_editor.selection = [0, sample.frames.len()];
                            self.audio_editor.sample = Some(sample);
                            self.audio_editor.refresh();
                        }
                        Err(e) => self.status = e.to_string(),
                    }
                }
            }
            let Some(sample) = self.audio_editor.sample.as_ref() else { return; };
            let n = sample.frames.len();
            ui.label(format!("{:.2} s | {} Hz", n as f64 / sample.rate as f64, sample.rate));
            let (r, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 160.0), egui::Sense::click_and_drag());
            let p = ui.painter();
            p.rect_filled(r, 2.0, egui::Color32::from_gray(25));
            let peaks = &self.audio_editor.peaks;
            for (i, v) in peaks.iter().enumerate() {
                let x = r.left() + r.width() * i as f32 / peaks.len().max(1) as f32;
                let h = v.abs().min(1.0) * r.height() * 0.5;
                p.line_segment([egui::pos2(x,r.center().y-h),egui::pos2(x,r.center().y+h)], egui::Stroke::new(1.0,egui::Color32::LIGHT_GREEN));
            }
            if let Some(pos) = response.interact_pointer_pos() {
                let index = (((pos.x-r.left())/r.width().max(1.0)).clamp(0.0,1.0)*n as f32) as usize;
                if response.drag_started() || response.clicked() { self.audio_editor.selection = [index,index]; }
                if response.dragged() { self.audio_editor.selection[1] = index; }
            }
            let [a,b] = self.audio_editor.selection;
            let (a,b) = (a.min(b),a.max(b));
            let x = |i: usize| r.left()+r.width()*i as f32/n.max(1) as f32;
            p.rect_filled(egui::Rect::from_min_max(egui::pos2(x(a),r.top()),egui::pos2(x(b),r.bottom())),0.0,egui::Color32::from_rgba_unmultiplied(100,160,230,65));
            if ui.button("Select all").clicked() { self.audio_editor.selection = [0,n]; }
            let mut op = None;
            ui.horizontal_wrapped(|ui| {
                for (name, action) in [("Reverse",Operation::Reverse),("Normalize",Operation::Normalize),("Remove DC",Operation::RemoveDc),("Fade in",Operation::FadeIn),("Fade out",Operation::FadeOut),("Silence",Operation::Silence),("Delete",Operation::Delete)] {
                    if ui.add_enabled(a<b,egui::Button::new(name)).clicked() { op = Some(action); }
                }
            });
            if let Some(op) = op {
                if let Some(s) = self.audio_editor.sample.as_mut() {
                    if editing::apply(s,a..b,op) {
                        self.audio_editor.selection = [a.min(s.frames.len()),b.min(s.frames.len())];
                        self.audio_editor.refresh();
                    }
                }
            }
            if ui.button("Export new WAV...").clicked() {
                if let Some(path) = rfd::FileDialog::new().set_file_name("edited.wav").add_filter("WAV",&["wav"]).save_file() {
                    match editing::export(self.audio_editor.sample.as_ref().unwrap(), &path) {
                        Ok(()) => self.status = format!("Exported {}",path.display()),
                        Err(e) => self.status = e.to_string(),
                    }
                }
            }
        });
        self.audio_editor.open = open;
    }
}
