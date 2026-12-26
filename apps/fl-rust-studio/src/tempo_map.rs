use midly::{MetaMessage, Smf, Timing, TrackEventKind};
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TempoPoint {
    pub step: usize,
    pub bpm: f64,
}
pub fn from_midi(bytes: &[u8]) -> Result<Vec<TempoPoint>, String> {
    let smf = Smf::parse(bytes).map_err(|e| e.to_string())?;
    if smf.header.format == midly::Format::Sequential {
        return Err("Sequential MIDI unsupported".into());
    }
    let Timing::Metrical(ppq) = smf.header.timing else {
        return Err("SMPTE unsupported".into());
    };
    let ppq = ppq.as_int() as u64;
    if ppq == 0 {
        return Err("Invalid MIDI division".into());
    }
    let mut points = std::collections::BTreeMap::new();
    points.insert(0, 120.0);
    for track in &smf.tracks {
        let mut tick = 0u64;
        for event in track {
            tick = tick.saturating_add(event.delta.as_int() as u64);
            if let TrackEventKind::Meta(MetaMessage::Tempo(t)) = event.kind {
                let step = tick.saturating_mul(4).saturating_add(ppq / 2) / ppq;
                let bpm = 60_000_000.0 / t.as_int() as f64;
                if step >= 4096 || !(20.0..=300.0).contains(&bpm) {
                    return Err("Tempo outside supported range".into());
                }
                points.insert(step as usize, bpm);
            }
        }
    }
    Ok(points
        .into_iter()
        .map(|(step, bpm)| TempoPoint { step, bpm })
        .collect())
}
pub fn bpm_at(points: &[TempoPoint], step: usize, default: f64) -> f64 {
    points
        .iter()
        .rev()
        .find(|p| p.step <= step)
        .map_or(default, |p| p.bpm)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lookup() {
        let p = [
            TempoPoint {
                step: 0,
                bpm: 120.0,
            },
            TempoPoint {
                step: 64,
                bpm: 90.0,
            },
        ];
        assert_eq!(bpm_at(&p, 63, 100.0), 120.0);
        assert_eq!(bpm_at(&p, 64, 100.0), 90.0);
        assert_eq!(bpm_at(&[], 0, 100.0), 100.0);
    }
}
