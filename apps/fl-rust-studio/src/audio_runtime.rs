use super::*;

pub(super) fn audio(
    rx: Consumer<Command>,
    retired: Producer<Retired>,
    meter: Arc<Meter>,
    preferences: &AudioPreferences,
) -> Result<cpal::Stream, Box<dyn std::error::Error>> {
    let host = cpal::default_host();
    let device = if preferences.device.is_empty() {
        host.default_output_device()
    } else {
        host.output_devices()?
            .find(|d| d.name().ok().as_deref() == Some(preferences.device.as_str()))
    }
    .ok_or("No audio output device")?;
    let supported = if preferences.rate == 0 {
        device.default_output_config()?
    } else {
        device
            .supported_output_configs()?
            .find(|c| {
                c.channels() >= 2
                    && matches!(
                        c.sample_format(),
                        cpal::SampleFormat::F32 | cpal::SampleFormat::I16 | cpal::SampleFormat::U16
                    )
                    && c.min_sample_rate().0 <= preferences.rate
                    && c.max_sample_rate().0 >= preferences.rate
            })
            .ok_or("Unsupported sample rate")?
            .with_sample_rate(cpal::SampleRate(preferences.rate))
    };
    let mut config = supported.config();
    if preferences.buffer != 0 {
        if let cpal::SupportedBufferSize::Range { min, max } = supported.buffer_size() {
            if preferences.buffer < *min || preferences.buffer > *max {
                return Err("Unsupported buffer size".into());
            }
        }
        config.buffer_size = cpal::BufferSize::Fixed(preferences.buffer);
    }

    meter.rate.store(config.sample_rate.0, Ordering::Relaxed);
    let mut engine = Box::new(Engine::new(config.sample_rate.0, 120.0));
    engine.enable_parameter_smoothing(true);
    engine.stop();
    engine.set_workers(preferences.workers)?;
    let stream = match supported.sample_format() {
        cpal::SampleFormat::F32 => output::<f32>(&device, &config, rx, retired, meter, engine)?,
        cpal::SampleFormat::I16 => output::<i16>(&device, &config, rx, retired, meter, engine)?,
        cpal::SampleFormat::U16 => output::<u16>(&device, &config, rx, retired, meter, engine)?,
        f => return Err(format!("Unsupported format {f:?}").into()),
    };
    stream.play()?;
    Ok(stream)
}
fn output<T: cpal::SizedSample + cpal::FromSample<f32>>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    mut rx: Consumer<Command>,
    mut retired: Producer<Retired>,
    meter: Arc<Meter>,
    mut engine: Box<Engine>,
) -> Result<cpal::Stream, cpal::BuildStreamError> {
    let channels = config.channels as usize;
    let rate = config.sample_rate.0 as f64;
    let mut smoothed = 0.0_f32;
    let mut monitor: Option<(Consumer<[f32;2]>,usize)> = None;
    let mut preview: Option<preview::Frames> = None;

    let error_meter = meter.clone();
    device.build_output_stream(
        config,
        move |data: &mut [T], _| {
            meter
                .callback_frames
                .store((data.len() / channels) as u32, Ordering::Relaxed);
            let started = std::time::Instant::now();
            for _ in 0..64 {
                if retired.is_full() {
                    break;
                }
                let Ok(cmd) = rx.pop() else {
                    break;
                };
                match cmd {
                    Command::SessionMode(v)=>engine.set_session_mode(v),
                    Command::SessionLaunch(a,q)=>engine.launch_scene(a,q),
                    Command::Automation(v)=>{let _=retired.push(Retired::Automation(engine.swap_automation(v)));}
                    Command::Monitor(rx,bus)=>{
                        if let Some((old,_))=monitor.replace((rx,bus)){let _=retired.push(Retired::Monitor(old));}
                    }
                    Command::Streams(v) => {
                        let _ = retired.push(Retired::Streams(engine.swap_streams(v)));
                    }
                    Command::BrowserPreview(sample) => {
                        if let Some(old) = preview.replace(sample) {
                            let _ = retired.push(Retired::Preview(old));
                        }
                    }
                    Command::StopBrowserPreview => {
                        if let Some(old) = preview.take() {
                            let _ = retired.push(Retired::Preview(old));
                        }
                    }
                    Command::Restore(mut next) => {
                        engine.swap_workers(&mut next);
                        let old = std::mem::replace(&mut engine, next);
                        let _ = retired.push(Retired::Engine(old));
                    }
                    Command::Synth(c, s) => {
                        engine.set_synth(c, s);
                    }
                    Command::Effect(b, s, f, p) => {
                        if let Some(old) = engine.swap_fx(b, s, f, p) {
                            let _ = retired.push(Retired::Effect(old));
                        }
                    }
                    Command::SendPre(i, j, v) => {
                        engine.set_send_pre(i, j, v);
                    }
                    Command::SoloSafe(i, v) => {
                        engine.set_solo_safe(i, v);
                    }
                    Command::Send(i, j, g) => {
                        engine.set_send(i, j, g);
                    }
                    Command::Direct(i, v) => {
                        engine.set_direct(i, v);
                    }
                    Command::Route(c, b) => {
                        engine.route(c, b);
                    }
                    Command::MixerBatch(batch) => {
                        engine.set_mixer_batch(batch);
                    }
                    Command::Store(i, p) => {
                        engine.store_pattern(i, *p);
                        let _ = retired.push(Retired::Pattern(p));
                    }
                    Command::SelectPattern(i) => {
                        engine.select_pattern(i);
                    }
                    Command::Arrangement(c) => {
                        engine.set_arrangement(c);
                    }
                    Command::Song(v) => engine.set_song(v),
                    Command::Active(c, v) => {
                        if let Some(old) = engine.set_channel_active(c, v) {
                            let _ = retired.push(Retired::Sample(old));
                        }
                    }
                    Command::Steps(n) => {
                        engine.set_steps(n);
                    }
                    Command::Mute(c, v) => engine.set_mute(c, v),
                    Command::Solo(c, v) => engine.set_solo(c, v),
                    Command::LiveOn(c, k, v) => {
                        engine.note_on(c, k, v, 3600.0);
                    }
                    Command::LiveOff(c, k) => {
                        engine.note_off(c, k);
                    }
                    Command::Notes(c, n) => {
                        engine.set_notes(c, n);
                    }
                    Command::Audition(c, k, v) => {
                        engine.note_on(c, k, v, 0.25);
                    }
                    Command::Sampler(c, v) => {
                        engine.set_sampler(c, v);
                    }
                    Command::Preview(c) => {
                        engine.preview(c);
                    }
                    Command::Pitch(c, v) => {
                        engine.set_pitch(c, v);
                    }
                    Command::Play => engine.play(),
                    Command::Stop => engine.stop(),
                    Command::Loop(v) => engine.set_loop(v),
                    Command::Bpm(v) => {
                        engine.set_bpm(v);
                    }
                    Command::Step(c, s, v) => {
                        engine.set_step(c, s, v);
                    }
                    Command::Gain(c, v) => {
                        engine.set_gain(c, v);
                    }
                    Command::Pan(c, v) => {
                        engine.set_pan(c, v);
                    }
                    Command::Load(c, s) => {
                        if let Some(old) = engine.set_sample(c, s) {
                            let _ = retired.push(Retired::Sample(old));
                        }
                    }
                }
            }
            let mut peak = [0.0_f32; 2];
            let mut scratch = [[0.0_f32; 2]; 128];
            for block in data.chunks_mut(channels * 128) {
                let count = block.len().div_ceil(channels);
                if let Some((rx,bus))=monitor.as_mut(){
                    for f in &mut scratch[..count]{
                        engine.set_monitor_frame(*bus,rx.pop().unwrap_or_default());
                        *f=engine.next_frame();
                    }
                }else{engine.render_block(&mut scratch[..count]);}
                if monitor.as_ref().is_some_and(|(rx,_)|rx.is_abandoned()&&rx.is_empty())&&!retired.is_full(){
                    if let Some((old,_))=monitor.take(){let _=retired.push(Retired::Monitor(old));}
                }
                for (frame, [mut l, mut r]) in block
                    .chunks_mut(channels)
                    .zip(scratch[..count].iter().copied())
                {
                    if let Some(rx) = preview.as_mut() {
                        if let Ok([a, b]) = rx.pop() {
                            l = (l + a * 0.35).clamp(-1., 1.);
                            r = (r + b * 0.35).clamp(-1., 1.);
                        } else if rx.is_abandoned() && rx.is_empty() && !retired.is_full() {
                            if let Some(old) = preview.take() {
                                let _ = retired.push(Retired::Preview(old));
                            }
                        }
                    }
                    peak[0] = peak[0].max(l.abs());
                    peak[1] = peak[1].max(r.abs());
                    for (i, x) in frame.iter_mut().enumerate() {
                        *x = T::from_sample(if channels == 1 {
                            (l + r) * 0.5
                        } else if i == 0 {
                            l
                        } else if i == 1 {
                            r
                        } else {
                            0.0
                        });
                    }
                }
            }
            for (i, p) in engine.take_peaks().into_iter().enumerate() {
                for k in 0..2 {
                    meter.buses[i][k].store(p[k].to_bits(), Ordering::Relaxed);
                }
            }
            for i in 0..8{let (active,pending)=engine.session_status(i);let a=active.map_or(0,|p|p as u32+1);let q=match pending{None=>0,Some(fl_rust_audio::session::Launch::Stop)=>65,Some(fl_rust_audio::session::Launch::Pattern(p))=>p as u32+1};meter.session[i].store(a|(q<<8),Ordering::Relaxed);}
            meter.left.store(peak[0].to_bits(), Ordering::Relaxed);
            meter.right.store(peak[1].to_bits(), Ordering::Relaxed);
            meter
                .beat
                .store((engine.beat() as f32).to_bits(), Ordering::Relaxed);
            meter.step.store(
                engine.current_step().map_or(0, |s| s as u32 + 1),
                Ordering::Relaxed,
            );
            let frames = data.len() / channels;
            if frames > 0 {
                let load = callback_load(started.elapsed().as_secs_f64(), frames, rate);
                if load > 100.0 {
                    meter.deadline_overruns.fetch_add(1, Ordering::Relaxed);
                }
                meter
                    .peak_load
                    .fetch_max(load.max(0.0).to_bits(), Ordering::Relaxed);
                smoothed = smoothed * 0.9 + load * 0.1;
                meter.dsp_load.store(smoothed.to_bits(), Ordering::Relaxed);
            }
        },
        move |err| {
            error_meter.driver_errors.fetch_add(1, Ordering::Relaxed);
            eprintln!("Audio error: {err}");
        },
        None,
    )
}
