use super::*;
use fl_rust_audio::{
    audio_clip::AudioClip,
    streaming::{Source, StreamClip},
    timeline::Timeline,
};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::mpsc,
};

#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Region {
    pub path: PathBuf,
    pub clip: AudioClip,
}
type Reply = (PathBuf, Result<Arc<Source>, String>);
pub(super) struct Media {
    _lifetime: Arc<()>,
    timeline: Timeline,
    pub items: Vec<Region>,
    pub sources: HashMap<PathBuf, Arc<Source>>,
    pub selected: Option<usize>,
    pub cursor: f64,
    pub track: usize,
    pub drag: Option<(usize, AudioClip, egui::Pos2, i8)>,
    pending: Vec<(PathBuf, f64, usize)>,
    loading: HashSet<PathBuf>,
    jobs: mpsc::Sender<PathBuf>,
    replies: mpsc::Receiver<Reply>,
    dirty: bool,
}
impl Default for Media {
    fn default() -> Self {
        let (jobs, rx) = mpsc::channel::<PathBuf>();
        let (tx, replies) = mpsc::channel();
        let lifetime = Arc::new(());
        let weak = Arc::downgrade(&lifetime);
        std::thread::spawn(move || {
            for path in rx {
                if weak.strong_count() == 0 {
                    break;
                }
                let result = Source::open_while(&path, || weak.strong_count() > 0)
                    .map(Arc::new)
                    .map_err(|e| e.to_string());
                if tx.send((path, result)).is_err() {
                    break;
                }
            }
        });
        Self {
            _lifetime: lifetime,
            timeline: Timeline::new(120., []),
            items: vec![],
            sources: HashMap::new(),
            selected: None,
            cursor: 0.,
            track: 0,
            drag: None,
            pending: vec![],
            loading: HashSet::new(),
            jobs,
            replies,
            dirty: false,
        }
    }
}
impl Media {
    pub fn restore(mut items: Vec<Region>, project: &Path) -> Self {
        let mut m = Self::default();
        for r in &mut items {
            if r.path.is_relative() {
                r.path = project.parent().unwrap_or(Path::new(".")).join(&r.path);
            }
            m.load(&r.path);
        }
        m.items = items;
        m
    }
    fn load(&mut self, path: &Path) {
        if !self.sources.contains_key(path) && self.loading.insert(path.to_owned()) {
            let _ = self.jobs.send(path.to_owned());
        }
    }
    pub fn streams(&self) -> Vec<StreamClip> {
        self.items
            .iter()
            .filter_map(|r| {
                let source = self.sources.get(&r.path)?.clone();
                source.cue(r.clip.offset);
                Some(StreamClip {
                    clip: r.clip,
                    source,
                })
            })
            .collect()
    }
    pub fn importing(&self) -> bool {
        !self.pending.is_empty()
    }
    pub fn busy(&self) -> bool {
        !self.loading.is_empty() || !self.pending.is_empty()
    }
    pub fn loading(&self, path: &Path) -> bool {
        self.loading.contains(path)
    }
    pub fn replace(&mut self, items: Vec<Region>) {
        self.items = items;
        self.dirty = true;
        self.sources.retain(|p, _| {
            self.items.iter().any(|r| &r.path == p) || self.pending.iter().any(|r| &r.0 == p)
        });
        for i in 0..self.items.len() {
            let path = self.items[i].path.clone();
            self.load(&path);
        }
        self.selected = self.selected.filter(|i| *i < self.items.len());
        self.drag = None;
    }
}
impl Studio {
    pub(super) fn timeline(&self) -> &Timeline {
        &self.media.timeline
    }
    pub(super) fn refresh_timeline(&mut self) {
        self.media.timeline =
            Timeline::new(self.bpm, self.tempo_map.iter().map(|p| (p.step, p.bpm)));
    }
    pub(super) fn import_audio(&mut self, path: PathBuf, start: f64, track: usize) {
        if self.media.items.len() + self.media.pending.len() >= 128 {
            self.status = "Playlist audio limit: 128".into();
            return;
        }
        self.media.load(&path);
        self.media.pending.push((path, start, track));
    }
    pub(super) fn edit_regions(&mut self, items: Vec<Region>) {
        if items == self.media.items || items.len() > 128 || items.iter().any(|r| !r.clip.valid()) {
            return;
        }
        self.record_edit(Edit::Audio(self.media.items.clone(), items.clone()));
        self.media.replace(items);
    }
    pub(super) fn poll_audio(&mut self, ctx: &egui::Context) {
        while let Ok((path, res)) = self.media.replies.try_recv() {
            self.media.loading.remove(&path);
            match res {
                Ok(src) => {
                    if self.media.items.iter().any(|r| r.path == path)
                        || self.media.pending.iter().any(|r| r.0 == path)
                    {
                        self.media.sources.insert(path, src);
                        self.media.dirty = true;
                    }
                }
                Err(e) => {
                    self.media.pending.retain(|r| r.0 != path);
                    self.status = format!("{}: {e}", path.display());
                }
            }
        }
        if self.media.drag.is_none() {
            while let Some(i) = self
                .media
                .pending
                .iter()
                .position(|r| self.media.sources.contains_key(&r.0))
            {
                let (path, start, track) = self.media.pending.remove(i);
                if self.media.items.len() >= 128 {
                    self.status = "Playlist audio limit: 128".into();
                    continue;
                }
                let t = self.timeline();
                let length = t.beat(t.time(start) + self.media.sources[&path].seconds()) - start;
                let clip = AudioClip {
                    start,
                    length,
                    offset: 0.,
                    track,
                    bus: track.min(31),
                    gain: 1.,
                    pan: 0.,
                    fade_in: 0.,
                    fade_out: 0.,
                };
                let mut items = self.media.items.clone();
                items.push(Region { path, clip });
                self.edit_regions(items);
                self.media.selected = self.media.items.len().checked_sub(1);
                self.status = "Audio imported".into();
                if !self.song && self.save_pattern() && self.send(Command::Song(true)) {
                    self.song = true;
                }
            }
        }
        if self.media.dirty
            && self._stream.is_some()
            && self.send(Command::Streams(self.media.streams()))
        {
            self.media.dirty = false;
        }
        if self.media.busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(40));
        }
    }
}

#[test]
#[ignore = "Requires FL_AUDIO_FIXTURES"]
fn playlist_mp3_round_trip() {
    let (tx, _) = RingBuffer::new(1);
    let (_, retired) = RingBuffer::new(1);
    let mut app = Studio::from_device(
        Default::default(),
        Arc::new(Meter::default()),
        tx,
        retired,
        None,
        String::new(),
    );
    let ctx = egui::Context::default();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("song.flrust");
    let mp3 = dir.path().join("sample.mp3");
    std::fs::copy(
        PathBuf::from(std::env::var_os("FL_AUDIO_FIXTURES").unwrap()).join("tone.mp3"),
        &mp3,
    )
    .unwrap();
    let loaded = |app: &mut Studio| {
        for _ in 0..500 {
            app.poll_audio(&ctx);
            if !app.media.busy() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(4));
        }
        assert_eq!(app.media.sources.len(), 1, "{}", app.status);
        let clips = app.media.streams();
        assert_eq!(clips.len(), 2);
        assert!(Arc::ptr_eq(&clips[0].source, &clips[1].source));
        let mut e = Engine::new(48000, app.bpm);
        e.swap_streams(clips);
        e.set_song(true);
        e.play();
        let mut out = [[0.; 2]; 512];
        e.render_block(&mut out);
        assert!(out.iter().any(|f| f[0].abs() > 0.01));
        let output = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.playlist_ui(ui));
        });
        assert!(!output.shapes.is_empty());
    };
    app.import_audio(mp3.clone(), 0., 0);
    app.import_audio(mp3, 4., 1);
    loaded(&mut app);
    storage::write(&path, app.project_data(), true).unwrap();
    app.restore_project(storage::read(&path).unwrap(), &path)
        .unwrap();
    loaded(&mut app);
    assert_eq!(app.media.items[1].clip.start, 4.);
}
