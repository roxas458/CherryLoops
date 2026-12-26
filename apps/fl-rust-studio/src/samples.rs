use super::*;
impl Studio {
    pub(super) fn pick_folder(&mut self) {
        if let Some(path) = rfd::FileDialog::new().pick_folder() {
            match std::fs::read_dir(&path) {
                Ok(entries) => {
                    self.files = entries
                        .filter_map(Result::ok)
                        .map(|e| e.path())
                        .filter(|p| {
                            p.is_file()
                                && p.extension().is_some_and(|e| {
                                    ["wav", "mp3", "flac", "ogg", "aac", "m4a", "mp4"]
                                        .iter()
                                        .any(|ext| e.eq_ignore_ascii_case(ext))
                                })
                        })
                        .collect();
                    self.files.sort();
                    self.folder = Some(path);
                }
                Err(e) => self.status = e.to_string(),
            }
        }
    }
    pub(super) fn load_sample(&mut self, ch: usize, path: std::path::PathBuf) {
        match Sample::load(&path) {
            Ok(s) => {
                let wave = waveform(&s);
                let info = (s.frames.len(), s.rate);
                if self.send(Command::Load(ch, s)) {
                    self.info[ch] = info;
                    self.waves[ch] = wave;
                    self.drums[ch] = None;
                    self.sample_paths[ch] = Some(path.clone());
                    self.names[ch] = path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned();
                }
            }
            Err(e) => self.status = e.to_string(),
        }
    }
}
