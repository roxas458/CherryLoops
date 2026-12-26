use super::*;
impl Studio {
    pub(super) fn snapshot(&self) -> Pattern {
        let mut p = Pattern::default();
        p.steps = self.steps;
        p.triggers = self.pattern;
        for ch in 0..32 {
            for (i, n) in self.notes[ch].iter().take(128).enumerate() {
                p.notes[ch][i] = Some(*n);
            }
        }
        p
    }
    pub(super) fn save_pattern(&mut self) -> bool {
        let p = self.snapshot();
        if self.send(Command::Store(self.pattern_id, Box::new(p))) {
            self.bank[self.pattern_id] = p;
            true
        } else {
            false
        }
    }
    pub(super) fn choose_pattern(&mut self, id: usize) {
        if id == self.pattern_id || !self.save_pattern() {
            return;
        }
        let p = self.bank[id];
        if self.send(Command::SelectPattern(id)) {
            self.pattern_id = id;
            self.steps = p.steps;
            self.pattern = p.triggers;
            self.notes = std::array::from_fn(|ch| p.notes[ch].iter().flatten().copied().collect());
            self.note_selected = None;
            self.note_drag = None;
        }
    }
    pub(super) fn commit_clips(&mut self, clips: Vec<Clip>) {
        let old = self.clips.clone();
        if self.apply_clips(clips) && self.clip_drag.is_none() && self.clips != old {
            self.record_edit(Edit::Arrangement(old, self.clips.clone()));
        }
    }
    pub(super) fn apply_clips(&mut self, clips: Vec<Clip>) -> bool {
        if clips.len() > 128
            || clips
                .iter()
                .any(|c| c.pattern >= self.bank.len() || c.track >= 128 || c.start >= 4096)
        {
            self.status = "Invalid playlist clip".into();
            return false;
        }
        let mut packed = [None; 128];
        for (i, c) in clips.iter().take(128).enumerate() {
            packed[i] = Some(*c);
        }
        if self.send(Command::Arrangement(packed)) {
            self.clips = clips;
            true
        } else {
            false
        }
    }
}
