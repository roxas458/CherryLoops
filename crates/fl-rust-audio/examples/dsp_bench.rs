use fl_rust_audio::{
    Engine, MixerStrip,
    effects::{Fx, Kind},
};
use std::{hint::black_box, time::Instant};
fn main() {
    for count in [4, 32] {
        for workers in [0, 1, 2, 4] {
            let mut e = Engine::new(48000, 120.);
            e.set_workers(workers).unwrap();
            for i in 0..count {
                e.set_channel_active(i, true);
                e.set_step(i, 0, true);
                e.set_mixer(
                    i,
                    MixerStrip {
                        eq_enabled: true,
                        ..Default::default()
                    },
                );
                for slot in 0..4 {
                    e.set_fx(
                        i,
                        slot,
                        Fx {
                            kind: Kind::LowPass,
                            ..Default::default()
                        },
                    );
                }
            }
            let mut buf = [[0.; 2]; 128];
            let mut runs = Vec::new();
            for _ in 0..6 {
                let start = Instant::now();
                for _ in 0..375 {
                    if workers == 0 {
                        for x in &mut buf {
                            *x = e.next_frame();
                        }
                    } else {
                        e.render_block(&mut buf);
                    }
                    black_box(&buf);
                }
                runs.push(start.elapsed().as_secs_f64() * 1000.);
            }
            runs.remove(0);
            runs.sort_by(f64::total_cmp);
            println!(
                "{count} inserts, mode {workers}: {:.2} ms / second",
                runs[2]
            );
        }
    }
}
