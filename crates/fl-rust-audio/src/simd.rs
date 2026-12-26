/// Mix equally sized interleaved buffers. No allocation or CPU detection in the kernel.
#[derive(Clone, Copy)]
pub struct BlockMixer {
    avx: bool,
}
impl BlockMixer {
    pub fn new() -> Self {
        #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
        {
            Self {
                avx: std::is_x86_feature_detected!("avx"),
            }
        }
        #[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
        {
            Self { avx: false }
        }
    }
    pub fn mix(&self, dst: &mut [f32], src: &[f32], gain: f32) -> bool {
        if dst.len() != src.len() {
            return false;
        }
        #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
        if self.avx {
            unsafe {
                mix_avx(dst, src, gain);
            }
            return true;
        }
        for (d, s) in dst.iter_mut().zip(src) {
            *d += *s * gain;
        }
        true
    }
}
#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
#[target_feature(enable = "avx")]
unsafe fn mix_avx(dst: &mut [f32], src: &[f32], gain: f32) {
    #[cfg(target_arch = "x86")]
    use std::arch::x86::*;
    #[cfg(target_arch = "x86_64")]
    use std::arch::x86_64::*;
    let n = dst.len() / 8 * 8;
    unsafe {
        let g = _mm256_set1_ps(gain);
        for i in (0..n).step_by(8) {
            let d = _mm256_loadu_ps(dst.as_ptr().add(i));
            let s = _mm256_loadu_ps(src.as_ptr().add(i));
            _mm256_storeu_ps(
                dst.as_mut_ptr().add(i),
                _mm256_add_ps(d, _mm256_mul_ps(s, g)),
            );
        }
    }
    for i in n..dst.len() {
        dst[i] += src[i] * gain;
    }
}
#[cfg(test)]
mod block_mixer_tests {
    use super::*;
    #[test]
    fn scalar_and_detected_kernel_match() {
        for n in [0, 1, 7, 8, 9, 127, 256] {
            let src: Vec<f32> = (0..n).map(|i| i as f32 * 0.03125).collect();
            let mut a = vec![0.25; n];
            let mut b = a.clone();
            assert!(BlockMixer { avx: false }.mix(&mut a, &src, 0.5));
            assert!(BlockMixer::new().mix(&mut b, &src, 0.5));
            assert_eq!(a, b);
        }
    }
    #[test]
    fn invalid_length_preserves_destination() {
        let mut d = [1.0; 3];
        assert!(!BlockMixer::new().mix(&mut d, &[2.0; 2], 1.0));
        assert_eq!(d, [1.0; 3]);
    }
}
