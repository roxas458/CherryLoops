//! All project writes use a unique temporary file in the destination directory.
use super::ProjectFile;
use std::{
    io::{Read, Write},
    path::Path,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const LIMIT: u64 = 32 * 1024 * 1024;
pub(super) fn read(path: &Path) -> Result<ProjectFile> {
    let mut data = Vec::new();
    std::fs::File::open(path)?
        .take(LIMIT + 1)
        .read_to_end(&mut data)?;
    if data.len() as u64 > LIMIT {
        return Err("Project too large".into());
    }
    Ok(serde_json::from_slice(&data)?)
}
fn write_bytes(path: &Path, data: &[u8]) -> Result<()> {
    let mut temp = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
    temp.write_all(data)?;
    temp.as_file().sync_all()?;
    temp.persist(path)?;
    Ok(())
}
pub(super) fn write(path: &Path, mut project: ProjectFile, backup: bool) -> Result<()> {
    if let Some(dir) = path.parent() {
        for p in project
            .sample_paths
            .iter_mut()
            .flatten()
            .chain(project.audio.iter_mut().map(|r| &mut r.path))
        {
            if let Ok(local) = p.strip_prefix(dir) {
                *p = local.to_owned();
            }
        }
    }
    let bytes = serde_json::to_vec(&project)?;
    if bytes.len() as u64 > LIMIT {
        return Err("Project exceeds load limit".into());
    }
    if backup && path.try_exists()? {
        let mut old = std::fs::File::open(path)?;
        let mut copy = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
        std::io::copy(&mut old, &mut copy)?;
        copy.as_file().sync_all()?;
        let mut name = path.as_os_str().to_owned();
        name.push(".bak");
        copy.persist(Path::new(&name))?;
    }
    write_bytes(path, &bytes)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_and_portable_audio() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("song.flrust");
        let mut old = serde_json::to_value(ProjectFile::empty()).unwrap();
        old.as_object_mut().unwrap().remove("audio");
        std::fs::write(&path, serde_json::to_vec(&old).unwrap()).unwrap();
        let mut p = read(&path).unwrap();
        assert!(p.audio.is_empty());
        let clip = fl_rust_audio::audio_clip::AudioClip {
            start: 1.,
            length: 4.,
            offset: 0.25,
            track: 100,
            bus: 31,
            gain: 0.75,
            pan: -0.5,
            fade_in: 1.,
            fade_out: 2.,
        };
        p.audio.push(crate::media::Region {
            path: dir.path().join("take.mp3"),
            clip,
        });
        write(&path, p, true).unwrap();
        let saved = read(&path).unwrap();
        assert_eq!(saved.audio[0].clip, clip);
        assert_eq!(saved.audio[0].path, Path::new("take.mp3"));
        assert!(
            read(&path.with_extension("flrust.bak"))
                .unwrap()
                .audio
                .is_empty()
        );
    }
    #[test]
    fn rejects_truncated_json() {
        let f = tempfile::NamedTempFile::new().unwrap();
        assert!(read(f.path()).is_err());
    }
}
