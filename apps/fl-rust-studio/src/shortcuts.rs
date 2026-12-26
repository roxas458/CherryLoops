use super::*;
impl Studio {
    pub(super) fn shortcuts(&mut self, ctx: &egui::Context) {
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
    }
}
