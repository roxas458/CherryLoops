use super::*;

pub(super) fn move_group(
    original: &[PianoNote],
    indices: &[usize],
    dx: i32,
    dy: i32,
    steps: usize,
) -> Vec<PianoNote> {
    let mut out = original.to_vec();
    let mut x = dx;
    let mut y = dy;
    for &i in indices {
        if let Some(n) = original.get(i) {
            x = x.clamp(
                -(n.step as i32),
                steps.saturating_sub(n.step + n.length) as i32,
            );
            y = y.clamp(21 - n.key as i32, 108 - n.key as i32);
        }
    }
    for &i in indices {
        if let Some(n) = out.get_mut(i) {
            n.step = (n.step as i32 + x) as usize;
            n.key = (n.key as i32 + y) as u8;
        }
    }
    out
}
#[cfg(test)]
mod editing_tests {
    use super::*;
    #[test]
    fn group_preserves_intervals() {
        let notes = [
            PianoNote {
                key: 60,
                step: 2,
                length: 1,
                velocity: 0.8,
            },
            PianoNote {
                key: 64,
                step: 6,
                length: 2,
                velocity: 0.7,
            },
        ];
        let moved = move_group(&notes, &[0, 1], 99, 99, 16);
        assert_eq!(moved[1].step, 14);
        assert_eq!(moved[1].step - moved[0].step, 4);
        assert_eq!(moved[1].key, 108);
        assert_eq!(moved[1].key - moved[0].key, 4);
    }
}
