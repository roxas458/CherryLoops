use super::*;
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clock_and_signal() {
        let mut e = Engine::new(48000, 120.0);
        let mut peak = 0.0_f32;
        for _ in 0..48000 {
            peak = peak.max(e.next_sample().abs());
        }
        assert!((e.beat() - 2.0).abs() < 1e-8);
        assert!(peak > 0.1 && peak <= 0.15);
    }
    #[test]
    fn transport() {
        let mut e = Engine::new(48000, 120.0);
        e.stop();
        assert_eq!(e.next_sample(), 0.0);
        assert_eq!(e.beat(), 0.0);
        e.play();
        e.next_sample();
        assert!(e.beat() > 0.0);
        e.stop();
        e.set_loop(false);
        e.play();
        for _ in 0..96002 {
            e.next_sample();
        }
        assert_eq!(e.beat(), 0.0);
    }
    #[test]
    fn pattern_and_tempo() {
        let mut e = Engine::new(48000, 120.0);
        assert!(!e.set_step(4, 0, true));
        assert!(!e.set_bpm(f64::NAN));
        assert!(e.set_bpm(60.0));
        for s in 0..16 {
            e.set_step(0, s, false);
        }
        for _ in 0..48000 {
            assert_eq!(e.next_sample(), 0.0);
        }
        assert!((e.beat() - 1.0).abs() < 1e-8);
    }
}

#[cfg(test)]
mod stereo_tests {
    use super::*;
    #[test]
    fn four_channels_mix_and_pan() {
        let mut e = Engine::new(48000, 120.0);
        for c in 0..4 {
            e.set_step(c, 0, true);
            e.set_gain(c, 0.2);
            e.set_pan(c, -1.0);
            e.set_sample(
                c,
                Sample {
                    frames: vec![[0.5, 0.5]; 4],
                    rate: 48000,
                },
            );
        }
        let [l, r] = e.next_frame();
        assert!((l - 0.4).abs() < 1e-6);
        assert_eq!(r, 0.0);
        assert_eq!(e.current_step(), Some(0));
        e.stop();
        assert_eq!(e.current_step(), None);
        assert_eq!(e.next_frame(), [0.0; 2]);
    }
}

#[cfg(test)]
mod dynamic_tests {
    use super::*;
    #[test]
    fn dynamic_channel_and_solo() {
        let mut e = Engine::new(48000, 120.0);
        e.set_channel_active(4, true);
        assert!(e.set_steps(64));
        assert!(e.set_step(4, 63, true));
        e.set_step(4, 0, true);
        e.set_sample(
            4,
            Sample {
                frames: vec![[1.0; 2]; 4],
                rate: 48000,
            },
        );
        e.set_solo(4, true);
        assert_eq!(e.next_frame(), [0.15; 2]);
        e.set_mute(4, true);
        assert_eq!(e.next_frame(), [0.0; 2]);
        assert!(e.set_channel_active(4, false).is_some());
        assert!(!e.set_step(4, 0, true));
    }
}

#[cfg(test)]
mod preview_tests {
    use super::*;
    #[test]
    fn preview_without_transport_and_pitch() {
        let mut e = Engine::new(48000, 120.0);
        e.stop();
        e.set_sample(
            0,
            Sample {
                frames: vec![[0.0; 2], [0.5; 2], [1.0; 2]],
                rate: 48000,
            },
        );
        assert!(e.set_pitch(0, 12.0));
        assert!(e.preview(0));
        assert_eq!(e.next_frame(), [0.0; 2]);
        assert_eq!(e.next_frame(), [0.15; 2]);
        assert_eq!(e.next_frame(), [0.0; 2]);
        assert_eq!(e.beat(), 0.0);
        assert!(!e.set_pitch(0, f32::NAN));
    }
}

#[cfg(test)]
mod sampler_settings_tests {
    use super::*;
    #[test]
    fn reverse_and_bounds() {
        let mut e = Engine::new(48000, 120.0);
        e.stop();
        e.set_sample(
            0,
            Sample {
                frames: vec![[0.0; 2], [0.5; 2], [1.0; 2]],
                rate: 48000,
            },
        );
        assert!(e.set_sampler(
            0,
            SamplerSettings {
                reverse: true,
                ..Default::default()
            }
        ));
        e.preview(0);
        assert_eq!(e.next_frame(), [0.15; 2]);
        assert_eq!(e.next_frame(), [0.075; 2]);
    }
    #[test]
    fn envelope() {
        let s = SamplerSettings {
            attack: 1.0,
            decay: 1.0,
            sustain: 0.5,
            release: 1.0,
            ..Default::default()
        };
        assert_eq!(s.level(0.5, 2.0), 0.5);
        assert_eq!(s.level(1.5, 2.0), 0.75);
        assert_eq!(s.level(3.0, 0.5), 0.25);
    }
}

#[cfg(test)]
mod poly_tests {
    use super::*;
    #[test]
    fn chord_and_release() {
        let mut e = Engine::new(48000, 120.0);
        e.stop();
        e.set_sample(
            0,
            Sample {
                frames: vec![[1.0; 2]; 48000],
                rate: 48000,
            },
        );
        assert!(e.note_on(0, 60, 0.5, 1.0));
        assert!(e.note_on(0, 64, 0.5, 1.0));
        assert!((e.next_frame()[0] - 0.15).abs() < 1e-6);
        e.note_off(0, 60);
        e.note_off(0, 64);
        for _ in 0..200 {
            e.next_frame();
        }
        assert_eq!(e.next_frame(), [0.0; 2]);
    }
}

#[cfg(test)]
mod arrangement_tests {
    use super::*;
    #[test]
    fn song_plays_pattern_clip() {
        let mut e = Engine::new(48000, 120.0);
        let mut p = Pattern::default();
        p.triggers[0][0] = true;
        e.store_pattern(1, p);
        e.set_sample(
            0,
            Sample {
                frames: vec![[1.0; 2]; 4],
                rate: 48000,
            },
        );
        let mut clips = [None; 128];
        clips[0] = Some(Clip {
            pattern: 1,
            start: 0,
            track: 0,
        });
        assert!(e.set_arrangement(clips));
        e.set_song(true);
        e.play();
        assert_eq!(e.next_frame(), [0.15; 2]);
    }
}

#[cfg(test)]
mod mixer_tests {
    use super::*;
    #[test]
    fn routing_and_master() {
        let mut e = Engine::new(48000, 120.0);
        e.stop();
        e.set_sample(
            0,
            Sample {
                frames: vec![[1.0; 2]; 8],
                rate: 48000,
            },
        );
        e.route(0, 7);
        e.set_mixer(
            7,
            MixerStrip {
                gain: 0.5,
                ..Default::default()
            },
        );
        e.preview(0);
        assert!((e.next_frame()[0] - 0.075).abs() < 1e-6);
        assert!(e.take_peaks()[7][0] > 0.0);
        e.set_mixer(
            32,
            MixerStrip {
                mute: true,
                ..Default::default()
            },
        );
        assert_eq!(e.next_frame(), [0.0; 2]);
    }
}

#[cfg(test)]
mod synth_tests {
    use super::*;
    #[test]
    fn synth_routes_and_releases() {
        let mut e = Engine::new(48000, 120.0);
        e.stop();
        assert!(e.set_synth(0, Some(synth::Synth::default())));
        e.route(0, 7);
        e.note_on(0, 60, 0.5, 0.01);
        e.note_on(0, 64, 0.5, 0.01);
        let mut peak = 0.0_f32;
        for _ in 0..1000 {
            peak = peak.max(e.next_sample().abs());
        }
        assert!(peak > 0.0);
        assert!(e.take_peaks()[7][0] > 0.0);
        for _ in 0..8000 {
            e.next_frame();
        }
        assert_eq!(e.next_frame(), [0.0; 2]);
    }
}

#[cfg(test)]
mod expanded_fx_tests {
    use super::*;
    #[test]
    fn tenth_slot_on_master() {
        let mut e = Engine::new(48000, 120.0);
        assert!(e.set_fx(32, 9, effects::Fx::default()));
        assert!(!e.set_fx(32, 10, effects::Fx::default()));
        e.next_frame();
    }
}

#[cfg(test)]
mod send_graph_tests {
    use super::*;
    #[test]
    fn rejects_cycles_without_mutation() {
        let mut e = Engine::new(48000, 120.0);
        assert!(e.set_send(7, 2, 0.5));
        assert!(e.set_send(2, 1, 1.0));
        assert!(!e.set_send(1, 7, 1.0));
        assert_eq!(e.send_gain(1, 7), Some(0.0));
        assert!(e.set_send(7, 2, 0.0));
        assert!(e.set_send(1, 7, 1.0));
        assert!(!e.set_send(1, 1, 1.0));
        assert!(!e.set_send(1, 2, f32::NAN));
    }
    #[test]
    fn post_fader_send_adds_signal() {
        let mut e = Engine::new(48000, 120.0);
        e.stop();
        e.route(0, 7);
        e.set_sample(
            0,
            Sample {
                frames: vec![[1.0; 2]; 8],
                rate: 48000,
            },
        );
        assert!(e.set_send(7, 2, 0.5));
        e.preview(0);
        assert!((e.next_frame()[0] - 0.225).abs() < 1e-6);
    }
}

#[cfg(test)]
mod pre_send_tests {
    use super::*;
    #[test]
    fn pre_send_survives_zero_fader() {
        let mut e = Engine::new(48000, 120.0);
        e.stop();
        e.route(0, 7);
        e.set_sample(
            0,
            Sample {
                frames: vec![[1.0; 2]; 8],
                rate: 48000,
            },
        );
        e.set_mixer(
            7,
            MixerStrip {
                gain: 0.0,
                ..Default::default()
            },
        );
        assert!(e.set_send(7, 2, 0.5));
        assert!(e.set_send_pre(7, 2, true));
        e.preview(0);
        assert!((e.next_frame()[0] - 0.075).abs() < 1e-6);
    }
}

#[cfg(test)]
mod dsp_cache_tests {
    use super::*;
    #[test]
    fn cached_eq_updates() {
        let mut e = Engine::new(48000, 120.0);
        assert!(e.set_mixer(
            2,
            MixerStrip {
                eq: [6.0, 0.0, -6.0],
                eq_enabled: true,
                ..Default::default()
            }
        ));
        assert!((e.eq_gain[2][0] - 10.0_f32.powf(0.3)).abs() < 1e-6);
        assert_eq!(e.process_bus_pair(3, [0.0; 2]), ([0.0; 2], [0.0; 2]));
    }
}

#[cfg(test)]
mod transaction_validation_tests {
    use super::*;
    #[test]
    fn invalid_batch_changes_nothing() {
        let mut e = Engine::new(48000, 120.0);
        let mut b = [None; 33];
        b[0] = Some(MixerStrip {
            gain: 0.5,
            ..Default::default()
        });
        b[1] = Some(MixerStrip {
            gain: f32::NAN,
            ..Default::default()
        });
        assert!(!e.set_mixer_batch(b));
        assert_eq!(e.mixer[0].gain, 1.0);
        b[1] = Some(MixerStrip {
            gain: 0.25,
            ..Default::default()
        });
        assert!(e.set_mixer_batch(b));
        assert_eq!(e.mixer[0].gain, 0.5);
        assert_eq!(e.mixer[1].gain, 0.25);
    }
}

#[cfg(test)]
mod smoothing_tests {
    use super::*;
    #[test]
    fn gain_transition_is_gradual() {
        let mut e = Engine::new(48000, 120.0);
        e.enable_parameter_smoothing(true);
        e.set_mixer(
            0,
            MixerStrip {
                gain: 0.0,
                ..Default::default()
            },
        );
        let first = e.process_bus_pair(0, [1.0; 2]).1[0];
        assert!(first > 0.9 && first < 1.0);
        for _ in 0..4800 {
            e.process_bus_pair(0, [1.0; 2]);
        }
        assert!(e.buses[0].smooth_gain < 0.001);
    }
}

#[cfg(test)]
mod block_tests {
    use super::*;
    #[test]
    fn block_matches_frame_rendering() {
        let mut a = Engine::new(48000, 120.0);
        let mut b = Engine::new(48000, 120.0);
        let mut frames = [[0.0; 2]; 128];
        a.render_block(&mut frames);
        for f in frames {
            assert_eq!(f, b.next_frame());
        }
        a.render_block(&mut []);
        assert_eq!(a.next_frame(), b.next_frame());
    }
}

#[cfg(test)]
mod task_graph_tests {
    use super::*;
    #[test]
    fn dependency_layers_are_independent() {
        let mut e = Engine::new(48000, 120.0);
        assert!(e.set_send(0, 2, 0.5));
        assert!(e.set_send(1, 2, 0.5));
        assert!(e.set_send(2, 3, 0.5));
        let l = e.dsp_task_levels();
        assert_eq!(l.len(), 3);
        assert_eq!(l[0] & 3, 3);
        assert_eq!(l[1], 1 << 2);
        assert_eq!(l[2], 1 << 3);
        assert!(!e.set_send(3, 0, 1.0));
        assert_eq!(e.dsp_task_levels().len(), 3);
    }
}
