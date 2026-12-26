use fl_rust_audio::PianoNote;
use midly::num::{u4, u7, u15, u28};
use midly::{Format, Header, MetaMessage, MidiMessage, Smf, Timing, TrackEvent, TrackEventKind};
pub fn import_tracks(bytes: &[u8], steps: usize) -> Result<Vec<(String, Vec<PianoNote>)>, String> {
    let smf = Smf::parse(bytes).map_err(|e| e.to_string())?;
    if smf.header.format == Format::Sequential {
        return Err("Sequential MIDI format unsupported".into());
    }
    let Timing::Metrical(ppq) = smf.header.timing else {
        return Err("SMPTE timing unsupported".into());
    };
    let ppq = ppq.as_int() as u64;
    if ppq == 0 {
        return Err("Invalid MIDI division".into());
    }
    let quant = |tick: u64| (tick.saturating_mul(4).saturating_add(ppq / 2) / ppq) as usize;
    let mut tracks = Vec::new();
    for (index, track) in smf.tracks.iter().enumerate() {
        let mut groups: [Vec<PianoNote>; 16] = std::array::from_fn(|_| Vec::new());
        let mut tick = 0u64;
        let mut held =
            std::collections::HashMap::<(u8, u8), std::collections::VecDeque<(u64, u8)>>::new();
        for event in track {
            tick = tick.saturating_add(event.delta.as_int() as u64);
            if let TrackEventKind::Midi { channel, message } = event.kind {
                let ch = channel.as_int();
                match message {
                    MidiMessage::NoteOn { key, vel } if vel.as_int() > 0 => {
                        held.entry((ch, key.as_int()))
                            .or_default()
                            .push_back((tick, vel.as_int()));
                    }
                    MidiMessage::NoteOff { key, .. } | MidiMessage::NoteOn { key, .. } => {
                        if let Some((start, vel)) = held
                            .get_mut(&(ch, key.as_int()))
                            .and_then(|q| q.pop_front())
                        {
                            let step = quant(start);
                            let end = quant(tick).max(step.saturating_add(1));
                            if step >= steps || end > steps || !(21..=108).contains(&key.as_int()) {
                                return Err(
                                    "MIDI exceeds current pattern length or piano range".into()
                                );
                            }
                            let notes = &mut groups[ch as usize];
                            if notes.len() >= if steps > 64 { 8192 } else { 128 } {
                                return Err("MIDI exceeds 128 notes per channel".into());
                            }
                            notes.push(PianoNote {
                                key: key.as_int(),
                                step,
                                length: end - step,
                                velocity: vel as f32 / 127.0,
                            });
                        }
                    }
                    _ => {}
                }
            }
        }
        if held.values().any(|q| !q.is_empty()) {
            return Err("MIDI contains unfinished notes".into());
        }
        for (channel, mut notes) in groups.into_iter().enumerate() {
            if !notes.is_empty() {
                notes.sort_by_key(|n| (n.step, n.key));
                tracks.push((format!("Track {} / MIDI {}", index + 1, channel + 1), notes));
                if tracks.len() > 32 {
                    return Err("MIDI exceeds 32 instrument groups".into());
                }
            }
        }
    }
    Ok(tracks)
}
pub fn import(bytes: &[u8], steps: usize) -> Result<Vec<PianoNote>, String> {
    let mut notes: Vec<_> = import_tracks(bytes, steps)?
        .into_iter()
        .flat_map(|(_, n)| n)
        .collect();
    if notes.len() > 128 {
        return Err("MIDI exceeds 128 notes per channel".into());
    }
    notes.sort_by_key(|n| (n.step, n.key));
    Ok(notes)
}
pub fn export(notes: &[PianoNote], bpm: f64) -> Result<Vec<u8>, String> {
    let mut events = Vec::new();
    for n in notes {
        if n.key > 127 || n.length == 0 || n.step > 64 || n.length > 64 || !n.velocity.is_finite() {
            return Err("Invalid note".into());
        }
        let key = u7::new(n.key);
        let vel = u7::new((n.velocity.clamp(0.0, 1.0) * 127.0).round().max(1.0) as u8);
        events.push((n.step * 120, 1, MidiMessage::NoteOn { key, vel }));
        events.push((
            (n.step + n.length) * 120,
            0,
            MidiMessage::NoteOff {
                key,
                vel: u7::new(0),
            },
        ));
    }
    events.sort_by_key(|e| (e.0, e.1));
    let tempo = (60_000_000.0 / bpm.clamp(20.0, 300.0)).round() as u32;
    let mut track = vec![TrackEvent {
        delta: u28::new(0),
        kind: TrackEventKind::Meta(MetaMessage::Tempo(midly::num::u24::new(tempo))),
    }];
    let mut prev = 0;
    for (tick, _, message) in events {
        track.push(TrackEvent {
            delta: u28::new((tick - prev) as u32),
            kind: TrackEventKind::Midi {
                channel: u4::new(0),
                message,
            },
        });
        prev = tick;
    }
    track.push(TrackEvent {
        delta: u28::new(0),
        kind: TrackEventKind::Meta(MetaMessage::EndOfTrack),
    });
    let smf = Smf {
        header: Header::new(Format::SingleTrack, Timing::Metrical(u15::new(480))),
        tracks: vec![track],
    };
    let mut bytes = Vec::new();
    smf.write_std(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip() {
        let notes = [PianoNote {
            key: 60,
            step: 2,
            length: 4,
            velocity: 1.0,
        }];
        let bytes = export(&notes, 120.0).unwrap();
        assert_eq!(import(&bytes, 16).unwrap(), notes);
        assert!(import(&bytes, 4).is_err());
    }
    #[test]
    fn invalid_file() {
        assert!(import(b"invalid", 16).is_err());
    }
}

pub fn split_composition(
    bytes: &[u8],
) -> Result<(Vec<String>, Vec<fl_rust_audio::Pattern>), String> {
    let groups = import_tracks(bytes, 4096)?;
    let mut bank = Vec::new();
    let mut names = Vec::new();
    for (ch, (name, notes)) in groups.into_iter().enumerate() {
        names.push(name);
        for n in notes {
            let mut start = n.step;
            let end = start + n.length;
            while start < end {
                let id = start / 64;
                while bank.len() <= id {
                    let mut p = fl_rust_audio::Pattern::default();
                    p.steps = 64;
                    bank.push(p);
                }
                let length = (end - start).min(64 - start % 64);
                let slot = bank[id].notes[ch]
                    .iter_mut()
                    .find(|s| s.is_none())
                    .ok_or("Too many notes in a pattern channel")?;
                *slot = Some(PianoNote {
                    step: start % 64,
                    length,
                    ..n
                });
                start += length;
            }
        }
    }
    if bank.is_empty() {
        return Err("No MIDI notes".into());
    }
    Ok((names, bank))
}

#[cfg(test)]
mod composition_tests {
    use super::*;
    #[test]
    fn splits_boundary() {
        let bytes = export(
            &[PianoNote {
                key: 60,
                step: 62,
                length: 4,
                velocity: 1.0,
            }],
            120.0,
        )
        .unwrap();
        let (names, bank) = split_composition(&bytes).unwrap();
        assert_eq!(names.len(), 1);
        assert_eq!(bank.len(), 2);
        let a = bank[0].notes[0][0].unwrap();
        let b = bank[1].notes[0][0].unwrap();
        assert_eq!((a.step, a.length, b.step, b.length), (62, 2, 0, 2));
    }
    #[test]
    fn invalid_composition() {
        assert!(split_composition(b"invalid").is_err());
    }
}
