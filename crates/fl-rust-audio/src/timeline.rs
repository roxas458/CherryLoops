//! Each sequencer step is a sixteenth note. Source offsets always use seconds.
pub struct Timeline {
    seconds: Box<[f64]>,
}
impl Timeline {
    pub fn new(base: f64, points: impl IntoIterator<Item = (usize, f64)>) -> Self {
        let mut t = Self {
            seconds: vec![0.; 4097].into_boxed_slice(),
        };
        t.update(base, points);
        t
    }
    pub(crate) fn update(&mut self, mut bpm: f64, points: impl IntoIterator<Item = (usize, f64)>) {
        let mut changes = points.into_iter().peekable();
        for i in 0..4096 {
            if let Some((_, b)) = changes.next_if(|p| p.0 == i) {
                bpm = b;
            }
            self.seconds[i + 1] = self.seconds[i] + 15. / bpm;
        }
    }
    pub fn time(&self, beat: f64) -> f64 {
        let p = (beat * 4.).clamp(0., 4096.);
        let i = (p as usize).min(4095);
        self.seconds[i] + (self.seconds[i + 1] - self.seconds[i]) * (p - i as f64)
    }
    pub fn beat(&self, t: f64) -> f64 {
        let i = self
            .seconds
            .partition_point(|s| *s <= t)
            .saturating_sub(1)
            .min(4095);
        (i as f64 + ((t - self.seconds[i]) / (self.seconds[i + 1] - self.seconds[i])).clamp(0., 1.))
            / 4.
    }
}
#[test]
fn tempo_change() {
    let t = Timeline::new(120., [(4, 60.)]);
    assert_eq!(t.time(2.), 1.5);
    assert_eq!(t.beat(1.), 1.5);
}
