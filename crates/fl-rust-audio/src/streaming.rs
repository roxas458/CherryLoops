//! Decode once on an import worker. Only atomics are accessed by the renderer.
use crate::audio_clip::AudioClip;
use std::{
    fs::File,
    io::{BufWriter, Read, Seek, SeekFrom, Write},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicU64, AtomicUsize, Ordering::SeqCst},
    },
    thread,
    time::Duration,
};
const PAGE: usize = 8192;
const SLOTS: usize = 16;
const EMPTY: usize = usize::MAX;
const WANTED: usize = EMPTY - 1;

struct Slot {
    tag: AtomicUsize,
    pcm: Box<[AtomicU64]>,
}
struct Cache {
    slots: Vec<Slot>,
    index: Vec<AtomicUsize>,
    queued: AtomicUsize,
    failed: std::sync::atomic::AtomicBool,
    misses: AtomicUsize,
}
impl Cache {
    fn request(&self, page: usize) {
        if let Some(entry) = self.index.get(page) {
            if entry.load(SeqCst) == EMPTY
                && entry
                    .compare_exchange(EMPTY, WANTED, SeqCst, SeqCst)
                    .is_ok()
            {
                self.queued.fetch_add(1, SeqCst);
            }
        }
    }
    fn read(&self, i: usize) -> Option<[f32; 2]> {
        let page = i / PAGE;
        let idx = self.index.get(page)?.load(SeqCst);
        if let Some(slot) = self.slots.get(idx) {
            if slot.tag.load(SeqCst) == page {
                let bits = slot.pcm[i % PAGE].load(SeqCst);
                if slot.tag.load(SeqCst) == page {
                    return Some([
                        f32::from_bits(bits as u32),
                        f32::from_bits((bits >> 32) as u32),
                    ]);
                }
            }
        }
        self.request(page);
        self.misses.fetch_add(1, SeqCst);
        None
    }
    fn load(&self, file: &mut File, page: usize, idx: usize, len: usize) -> std::io::Result<()> {
        let start = page * PAGE;
        file.seek(SeekFrom::Start(start as u64 * 8))?;
        let mut bytes = vec![0; PAGE.min(len - start) * 8];
        file.read_exact(&mut bytes)?;
        let slot = &self.slots[idx];
        let old = slot.tag.swap(EMPTY, SeqCst);
        if old != EMPTY {
            self.index[old].store(EMPTY, SeqCst);
        }
        for (dst, b) in slot.pcm.iter().zip(bytes.chunks_exact(8)) {
            dst.store(u64::from_le_bytes(b.try_into().unwrap()), SeqCst);
        }
        slot.tag.store(page, SeqCst);
        self.index[page].store(idx, SeqCst);
        Ok(())
    }
}
// A single background pager services all long sources. The registry lock is only
// taken on the decoding thread. Sleep indefinitely once the last cache expires.
struct Reader {
    cache: std::sync::Weak<Cache>,
    file: File,
    next: usize,
    len: usize,
}
impl Reader {
    fn poll(&mut self) -> bool {
        let Some(c) = self.cache.upgrade() else {
            return false;
        };
        if c.queued.load(SeqCst) == 0 {
            return true;
        }
        for (page, entry) in c.index.iter().enumerate() {
            if entry.load(SeqCst) == WANTED {
                if c.load(&mut self.file, page, self.next, self.len).is_err() {
                    c.failed.store(true, SeqCst);
                    return false;
                }
                c.queued.fetch_sub(1, SeqCst);
                self.next = if self.next + 1 == SLOTS {
                    2
                } else {
                    self.next + 1
                };
            }
        }
        true
    }
}
fn register(reader: Reader) -> std::io::Result<()> {
    use std::sync::{Mutex, mpsc};
    static SERVICE: Mutex<Option<mpsc::Sender<Reader>>> = Mutex::new(None);
    let mut service = SERVICE.lock().unwrap_or_else(|e| e.into_inner());
    if service.is_none() {
        let (tx, rx) = mpsc::channel::<Reader>();
        thread::Builder::new()
            .name("playlist-read".into())
            .spawn(move || {
                while let Ok(first) = rx.recv() {
                    let mut readers = vec![first];
                    while !readers.is_empty() {
                        readers.extend(rx.try_iter());
                        readers.retain_mut(Reader::poll);
                        thread::sleep(Duration::from_millis(4));
                    }
                }
            })?;
        *service = Some(tx);
    }
    service
        .as_ref()
        .unwrap()
        .send(reader)
        .map_err(|_| std::io::Error::other("Audio pager unavailable"))
}
// Versioned waveform cache. PCM remains temporary; stale metadata is ignored.
fn waveform_key(path: &Path) -> Option<std::path::PathBuf> {
    use std::hash::{Hash, Hasher};
    let path = path.canonicalize().ok()?;
    let meta = path.metadata().ok()?;
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut hash);
    meta.len().hash(&mut hash);
    meta.modified().ok()?.hash(&mut hash);
    let root = std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("XDG_CACHE_HOME")).map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir).join("FLRust-waveforms-v1");
    std::fs::create_dir_all(&root).ok()?;
    Some(root.join(format!("{:016x}.bin", hash.finish())))
}
fn read_waveform(path: &Path) -> Option<(usize, Vec<f32>)> {
    let mut file = File::open(path).ok()?;
    let size = file.metadata().ok()?.len();
    if !(12..=131084).contains(&size) || (size-8)%4!=0 {return None;}
    let mut header=[0;8];file.read_exact(&mut header).ok()?;
    let stride=u64::from_le_bytes(header) as usize;
    if stride<128 || !stride.is_power_of_two(){return None;}
    let mut peaks=Vec::with_capacity((size as usize-8)/4);
    for _ in 0..(size-8)/4 {
        let mut b=[0;4];file.read_exact(&mut b).ok()?;
        let v=f32::from_le_bytes(b);
        if !v.is_finite() || v<0. {return None;}
        peaks.push(v);
    }
    Some((stride,peaks))
}
fn save_waveform(path:&Path,stride:usize,peaks:&[f32])->std::io::Result<()>{
    let mut tmp=tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
    tmp.write_all(&(stride as u64).to_le_bytes())?;
    for p in peaks{tmp.write_all(&p.to_le_bytes())?;}
    tmp.persist(path).map_err(|e|e.error)?;
    Ok(())
}

pub struct Source {
    cache: Arc<Cache>,
    rate: u32,
    len: usize,
    peaks: Vec<f32>,
    stride: usize,
}
impl Source {
    pub fn open(path: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        Self::open_while(path, || true)
    }
    pub fn open_while(
        path: &Path,
        keep: impl Fn() -> bool,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let mut writer = BufWriter::with_capacity(65536, tempfile::tempfile()?);
        let mut len = 0usize;
        let mut peaks = Vec::<f32>::new();
        let mut stride = 128;
        let key=waveform_key(path);
        let cached=key.as_deref().and_then(read_waveform);
        let rate = crate::sampler::decode(path, |packet, rate| {
            if !keep() {
                return Err("Import cancelled".into());
            }
            if (len + packet.len()) as u64 > rate as u64 * 3600 * 6 {
                return Err("Audio exceeds six hours".into());
            }
            for &[l, r] in packet {
                if cached.is_none() {
                if len % stride == 0 {
                    if peaks.len() == 32768 {
                        for i in 0..16384 {
                            peaks[i] = peaks[2 * i].max(peaks[2 * i + 1]);
                        }
                        peaks.truncate(16384);
                        stride *= 2;
                    }
                    peaks.push(0.);
                }
                let peak = peaks.last_mut().unwrap();
                *peak = peak.max(l.abs()).max(r.abs());
                }
                writer.write_all(&l.to_le_bytes())?;
                writer.write_all(&r.to_le_bytes())?;
                len += 1;
            }
            Ok(())
        })?;
        if len == 0 {
            return Err("Empty audio".into());
        }
        if let Some((cached_stride,cached_peaks))=cached {
            if cached_peaks.len()!=len.div_ceil(cached_stride){
                if let Some(p)=key.as_ref(){let _=std::fs::remove_file(p);}
                return Err("Invalid waveform cache; retry import".into());
            }
            stride=cached_stride;peaks=cached_peaks;
        }else if let Some(p)=key.as_ref(){
            let _=save_waveform(p,stride,&peaks);
        }
        let mut file = writer.into_inner()?;
        let pages = len.div_ceil(PAGE);
        let cache = Arc::new(Cache {
            slots: (0..pages.min(SLOTS))
                .map(|_| Slot {
                    tag: AtomicUsize::new(EMPTY),
                    pcm: (0..PAGE).map(|_| AtomicU64::new(0)).collect(),
                })
                .collect(),
            index: (0..pages).map(|_| AtomicUsize::new(EMPTY)).collect(),
            queued: AtomicUsize::new(0),
            failed: std::sync::atomic::AtomicBool::new(false),
            misses: AtomicUsize::new(0),
        });
        for i in 0..pages.min(SLOTS) {
            cache.load(&mut file, i, i, len)?;
        }
        if pages > SLOTS {
            register(Reader {
                cache: Arc::downgrade(&cache),
                file,
                next: 2,
                len,
            })?;
        }
        Ok(Self {
            cache,
            rate,
            len,
            peaks,
            stride,
        })
    }
    pub fn seconds(&self) -> f64 {
        self.len as f64 / self.rate as f64
    }
    pub fn failed(&self) -> bool {
        self.cache.failed.load(SeqCst)
    }
    pub fn misses(&self) -> usize {
        self.cache.misses.load(SeqCst)
    }
    pub fn peak(&self, from: f64, to: f64) -> f32 {
        let bin = |t: f64| (t * self.rate as f64) as usize / self.stride;
        self.peaks
            .get(bin(from)..bin(to).saturating_add(1).min(self.peaks.len()))
            .unwrap_or_default()
            .iter()
            .copied()
            .fold(0., f32::max)
    }
    pub fn cue(&self, seconds: f64) {
        let page = (seconds * self.rate as f64) as usize / PAGE;
        self.cache.request(page);
        self.cache.request(page + 1);
    }
    pub fn frame(&self, seconds: f64) -> Option<[f32; 2]> {
        let pos = seconds * self.rate as f64;
        let i = pos as usize;
        if !seconds.is_finite() || seconds < 0. || i >= self.len {
            return None;
        }
        self.cache.request(i / PAGE + 1);
        let a = self.cache.read(i)?;
        let b = self.cache.read((i + 1).min(self.len - 1)).unwrap_or(a);
        Some(std::array::from_fn(|k| {
            a[k] + (b[k] - a[k]) * pos.fract() as f32
        }))
    }
}
pub struct StreamClip {
    pub clip: AudioClip,
    pub source: Arc<Source>,
}

#[cfg(test)]
mod waveform_cache_tests {
 use super::*;
 #[test] fn roundtrip_and_invalid(){let d=tempfile::tempdir().unwrap();let p=d.path().join("peaks");save_waveform(&p,128,&[0.1,0.5]).unwrap();assert_eq!(read_waveform(&p),Some((128,vec![0.1,0.5])));std::fs::write(&p,[0;12]).unwrap();assert!(read_waveform(&p).is_none());}
}
