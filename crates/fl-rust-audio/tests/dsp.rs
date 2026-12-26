use fl_rust_audio::{
    Engine, MixerStrip,
    effects::{Fx, Kind},
};
fn engine(n: usize) -> Engine {
    let mut e = Engine::new(48000, 120.);
    e.set_workers(n).unwrap();
    e.enable_parameter_smoothing(true);
    for i in 0..8 {
        e.set_channel_active(i, true);
        e.set_step(i, 0, true);
        e.set_pan(i, i as f32 / 8.);
        e.set_mixer(
            i,
            MixerStrip {
                eq_enabled: true,
                eq: [1., -2., 3.],
                gain: 0.45,
                pan: -0.2,
                ..Default::default()
            },
        );
        e.set_fx(
            i,
            0,
            Fx {
                kind: Kind::LowPass,
                ..Default::default()
            },
        );
    }
    for (a, b) in [(7, 1), (3, 2), (1, 5), (2, 5), (0, 5), (5, 4)] {
        assert!(e.set_send(a, b, 0.3));
    }
    e.set_send_pre(1, 5, true);
    e.set_direct(7, false);
    e.set_solo_safe(0, true);
    e
}
#[test]
fn parallel_matches_scalar_with_graph_and_automation() {
    for n in [1, 2, 4] {
        let mut a = engine(1);
        let mut b = engine(n);
        for len in [1, 31, 32, 127, 128, 129, 511] {
            if len == 128 {
                for e in [&mut a, &mut b] {
                    e.set_mixer(
                        7,
                        MixerStrip {
                            solo: true,
                            ..Default::default()
                        },
                    );
                    e.set_send(2, 5, 0.7);
                }
            }
            let mut output = vec![[0.; 2]; len];
            b.render_block(&mut output);
            for f in output {
                assert_eq!(a.next_frame(), f);
            }
            assert_eq!(a.take_peaks(), b.take_peaks());
            assert_eq!(a.beat(), b.beat());
        }
    }
}
#[test]
fn stop_in_middle_of_block() {
    let mut a = Engine::new(1000, 120.);
    let mut b = Engine::new(1000, 120.);
    a.set_loop(false);
    b.set_loop(false);
    let mut output = vec![[0.; 2]; 2100];
    b.render_block(&mut output);
    for f in output {
        assert_eq!(a.next_frame(), f);
    }
}
