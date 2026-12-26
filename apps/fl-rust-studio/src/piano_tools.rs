pub(super) fn in_scale(key: u8, root: usize, mode: usize) -> bool {
    let pitch = (key as usize + 12 - root % 12) % 12;
    match mode {
        1 => [0, 2, 4, 5, 7, 9, 11].contains(&pitch),
        2 => [0, 2, 3, 5, 7, 8, 10].contains(&pitch),
        _ => true,
    }
}
pub(super) fn quantize_step(step: usize, length: usize, steps: usize, grid: usize) -> usize {
    let grid = grid.max(1);
    ((step + grid / 2) / grid * grid).min(steps.saturating_sub(length))
}
#[cfg(test)]
mod piano_tools_tests {
    use super::*;
    #[test]
    fn scales() {
        assert!(in_scale(60, 0, 1));
        assert!(!in_scale(61, 0, 1));
        assert!(in_scale(63, 0, 2));
    }
    #[test]
    fn quantize_bounds() {
        assert_eq!(quantize_step(7, 2, 16, 4), 8);
        assert_eq!(quantize_step(15, 2, 16, 4), 14);
    }
}
