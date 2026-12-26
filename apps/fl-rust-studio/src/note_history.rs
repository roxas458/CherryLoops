use super::*;
impl Studio {
    pub(super) fn commit_notes(&mut self, ch: usize, notes: Vec<PianoNote>) {
        let mut packed = [None; 128];
        for (i, n) in notes.iter().take(128).enumerate() {
            packed[i] = Some(*n);
        }
        if notes != self.notes[ch] && self.send(Command::Notes(ch, packed)) {
            let old = std::mem::replace(&mut self.notes[ch], notes);
            if self
                .group_drag
                .as_ref()
                .is_none_or(|(_, original, _)| *original == old)
            {
                self.record_routing(RoutingEdit::Notes(
                    self.pattern_id,
                    ch,
                    old,
                    self.notes[ch].clone(),
                ));
            }
            self.routing_redo.clear();
        }
    }
    pub(super) fn history(&mut self, redo: bool) {
        self.routing_history(redo);
    }
}
