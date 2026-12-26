use super::*;
#[derive(Clone)]
pub(super) enum Edit {
    Arrangement(Vec<Clip>, Vec<Clip>),
    Audio(Vec<media::Region>, Vec<media::Region>),
    Batch(usize, [Option<MixerStrip>; 33], [Option<MixerStrip>; 33]),
    Notes(usize, usize, Vec<PianoNote>, Vec<PianoNote>),
    Name(usize, String, String),
    Color(usize, [u8; 3], [u8; 3]),
    Group(usize, u8, u8),
    Pre(usize, usize, bool, bool),
    Safe(usize, bool, bool),
    Send(usize, usize, f32, f32),
    Direct(usize, bool, bool),
}
impl Studio {
    pub(super) fn record_edit(&mut self, e: Edit) {
        if self.undo_stack.len() >= 256 {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(e);
        self.redo_stack.clear();
    }
    pub(super) fn apply_history(&mut self, redo: bool) {
        if self.clip_drag.is_some() || self.media.drag.is_some() {
            return;
        }
        let edit = if redo {
            self.redo_stack.last()
        } else {
            self.undo_stack.last()
        }
        .cloned();
        let Some(e) = edit else {
            return;
        };
        let ok = match e.clone() {
            Edit::Arrangement(old, new) => self.apply_clips(if redo { new } else { old }),
            Edit::Audio(old, new) => {
                self.media.replace(if redo { new } else { old });
                true
            }
            Edit::Batch(_, old, new) => {
                let batch = if redo { new } else { old };
                if self.send(Command::MixerBatch(batch)) {
                    for (i, v) in batch.into_iter().enumerate() {
                        if let Some(v) = v {
                            self.mixer[i] = v;
                        }
                    }
                    true
                } else {
                    false
                }
            }
            Edit::Notes(id, ch, old, new) => {
                if id != self.pattern_id {
                    self.status = "Select the edited pattern before undo/redo".into();
                    false
                } else {
                    let notes = if redo { new } else { old };
                    let mut packed = [None; 128];
                    for (i, n) in notes.iter().take(128).enumerate() {
                        packed[i] = Some(*n);
                    }
                    if self.send(Command::Notes(ch, packed)) {
                        self.notes[ch] = notes;
                        self.note_selected = None;
                        true
                    } else {
                        false
                    }
                }
            }
            Edit::Name(i, old, new) => {
                self.bus_names[i] = if redo { new } else { old };
                true
            }
            Edit::Color(i, old, new) => {
                self.bus_colors[i] = if redo { new } else { old };
                true
            }
            Edit::Group(i, old, new) => {
                self.bus_groups[i] = if redo { new } else { old };
                true
            }
            Edit::Pre(i, j, old, new) => {
                let v = if redo { new } else { old };
                if self.send(Command::SendPre(i, j, v)) {
                    if v {
                        self.pre_masks[i] |= 1u32 << j;
                    } else {
                        self.pre_masks[i] &= !(1u32 << j);
                    }
                    true
                } else {
                    false
                }
            }
            Edit::Safe(i, old, new) => {
                let v = if redo { new } else { old };
                if self.send(Command::SoloSafe(i, v)) {
                    self.solo_safe[i] = v;
                    true
                } else {
                    false
                }
            }
            Edit::Send(i, j, old, new) => {
                let v = if redo { new } else { old };
                if self.send(Command::Send(i, j, v)) {
                    self.sends[i][j] = v;
                    true
                } else {
                    false
                }
            }
            Edit::Direct(i, old, new) => {
                let v = if redo { new } else { old };
                if self.send(Command::Direct(i, v)) {
                    self.direct[i] = v;
                    true
                } else {
                    false
                }
            }
        };
        if ok {
            if redo {
                self.redo_stack.pop();
                self.undo_stack.push(e);
            } else {
                self.undo_stack.pop();
                self.redo_stack.push(e);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn offline_project_and_playlist() {
        let (tx, _) = RingBuffer::new(1);
        let (_, retired) = RingBuffer::new(1);
        let mut studio = Studio::from_device(
            Default::default(),
            Arc::new(Meter::default()),
            tx,
            retired,
            None,
            String::new(),
        );
        let path = std::path::Path::new("offline.flrust");
        studio.restore_project(ProjectFile::empty(), path).unwrap();
        let clip = Clip {
            pattern: 0,
            start: 16,
            track: 3,
        };
        studio.commit_clips(vec![clip]);
        studio.history(false);
        assert!(studio.clips.is_empty());
        studio.history(true);
        assert_eq!(studio.clips, [clip]);
        let mut saved = studio.project_data();
        saved.clips[0].track = 128;
        assert!(studio.restore_project(saved, path).is_err());
        assert_eq!(studio.clips, [clip]);
        let mut project = studio.project_data();
        project.audio.push(media::Region {
            path: "missing.wav".into(),
            clip: fl_rust_audio::audio_clip::AudioClip {
                start: 0.,
                length: 2.,
                offset: 0.,
                track: 2,
                bus: 1,
                gain: 1.,
                pan: 0.,
                fade_in: 0.,
                fade_out: 0.,
            },
        });
        studio.restore_project(project, path).unwrap();
        assert!(studio.song);
        let ctx = egui::Context::default();
        let output = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| studio.playlist_ui(ui));
        });
        assert!(!output.shapes.is_empty());
        studio.edit_regions(vec![]);
        studio.history(false);
        assert_eq!(studio.project_data().audio.len(), 1);
    }
}
