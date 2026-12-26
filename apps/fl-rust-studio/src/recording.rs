use super::*;
use std::{path::PathBuf, sync::atomic::AtomicBool, thread::JoinHandle};
use fl_rust_audio::recording::WavSink;

#[derive(Default)]
pub(super) struct Recorder {
    pub open: bool,
    device: usize,
    latency_ms: f64,
    monitoring: bool,
    active: Option<Take>,
}
struct Take {
    stream: cpal::Stream,
    worker: JoinHandle<Result<u64,String>>,
    stop: Arc<AtomicBool>,
    error: Arc<AtomicBool>,
    peak: Arc<AtomicU32>,
    path: PathBuf,
    beat: f64,
    track: usize,
}
impl Take {
    fn finish(self) -> Result<(PathBuf,f64,usize,u64),String> {
        drop(self.stream);
        self.stop.store(true,Ordering::Release);
        let count = self.worker.join().map_err(|_| "Recording worker panicked".to_string())??;
        if self.error.load(Ordering::Acquire) { return Err(format!("Recording interrupted; partial file: {}",self.path.display())); }
        Ok((self.path,self.beat,self.track,count))
    }
}
impl Drop for Recorder {
    fn drop(&mut self) { if let Some(t)=self.active.take() { let _=t.finish(); } }
}
fn capture<T: cpal::SizedSample + Copy>(device: &cpal::Device, config: &cpal::StreamConfig, mut tx: Producer<[f32;2]>, mut monitor: Option<Producer<[f32;2]>>, peak: Arc<AtomicU32>, error: Arc<AtomicBool>, convert: impl Fn(T)->f32 + Send + 'static) -> Result<cpal::Stream,cpal::BuildStreamError> {
    let channels=config.channels as usize;
    let fault=error.clone();
    device.build_input_stream(config,move |data:&[T],_| {
        let mut p=0.0_f32;
        for f in data.chunks_exact(channels) {
            let clean=|x:f32| if x.is_finite(){x.clamp(-1.,1.)}else{0.};
            let l=clean(convert(f[0]));
            let r=if channels>1 {clean(convert(f[1]))}else{l};
            p=p.max(l.abs()).max(r.abs());
            if let Some(m)=monitor.as_mut(){let _=m.push([l*0.25,r*0.25]);}
            if tx.push([l,r]).is_err(){error.store(true,Ordering::Release);}
        }
        peak.store(p.to_bits(),Ordering::Relaxed);
    },move |_| {fault.store(true,Ordering::Release);},None)
}
impl Recorder {
    fn start(&mut self, device: &cpal::Device, path: PathBuf, beat:f64, track:usize, output_rate:u32) -> Result<Option<Consumer<[f32;2]>>,Box<dyn std::error::Error>> {
        let supported=device.default_input_config()?;
        let config=supported.config();
        if config.channels==0 || config.channels>2 {return Err("Select a mono or stereo input".into());}
        let (tx,mut rx)=RingBuffer::new(config.sample_rate.0 as usize*2);
        let (monitor,monitor_rx)=if self.monitoring && config.sample_rate.0==output_rate {let (tx,rx)=RingBuffer::new(2048);(Some(tx),Some(rx))}else{(None,None)};
        let peak=Arc::new(AtomicU32::new(0));
        let error=Arc::new(AtomicBool::new(false));
        let stop=Arc::new(AtomicBool::new(false));
        let stream=match supported.sample_format(){
            cpal::SampleFormat::F32=>capture(device,&config,tx,monitor,peak.clone(),error.clone(),|v:f32|v)?,
            cpal::SampleFormat::I16=>capture(device,&config,tx,monitor,peak.clone(),error.clone(),|v:i16|v as f32/32768.)?,
            cpal::SampleFormat::U16=>capture(device,&config,tx,monitor,peak.clone(),error.clone(),|v:u16|(v as f32-32768.)/32768.)?,
            _=>return Err("Unsupported input format".into()),
        };
        let mut sink=WavSink::new(&path,config.sample_rate.0)?;
        stream.play()?;
        let flag=stop.clone();
        let worker=std::thread::spawn(move || {
            loop {
                while let Ok(f)=rx.pop(){sink.write(f).map_err(|e|e.to_string())?;}
                if flag.load(Ordering::Acquire){
                    while let Ok(f)=rx.pop(){sink.write(f).map_err(|e|e.to_string())?;}
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(4));
            }
            sink.finish().map_err(|e|e.to_string())
        });
        self.active=Some(Take{stream,worker,stop,error,peak,path,beat,track});
        Ok(monitor_rx)
    }
}
impl Studio {
    pub(super) fn recording_window(&mut self,ctx:&egui::Context){
        let mut open=self.recorder.open;
        if !open && self.recorder.active.is_none(){return;}
        egui::Window::new("Audio Recording").open(&mut open).show(ctx,|ui|{
            if let Some(t)=&self.recorder.active {
                let peak=f32::from_bits(t.peak.load(Ordering::Relaxed));
                ui.add(egui::ProgressBar::new(peak).text("Input level"));
                let failed=t.error.load(Ordering::Acquire)||t.worker.is_finished();
                if failed {ui.label("Input error / buffer overrun");}
                if ui.button("Stop and import").clicked() || failed {
                    let t=self.recorder.active.take().unwrap();
                    match t.finish(){
                        Ok((path,beat,track,n)) if n>0=>self.import_audio(path,beat,track),
                        Ok(_)=>self.status="Empty recording".into(),
                        Err(e)=>self.status=e,
                    }
                }
                ctx.request_repaint_after(std::time::Duration::from_millis(33));
                return;
            }
            let host=cpal::default_host();
            let devices:Vec<_>=host.input_devices().map(|d|d.collect()).unwrap_or_default();
            if devices.is_empty(){ui.label("No input devices");return;}
            self.recorder.device=self.recorder.device.min(devices.len()-1);
            egui::ComboBox::from_id_salt("record_input").selected_text(devices[self.recorder.device].name().unwrap_or_default()).show_ui(ui,|ui|{
                for (i,d) in devices.iter().enumerate(){ui.selectable_value(&mut self.recorder.device,i,d.name().unwrap_or_default());}
            });
            ui.add(egui::DragValue::new(&mut self.recorder.latency_ms).range(0.0..=500.0).suffix(" ms latency"));
            ui.checkbox(&mut self.recorder.monitoring,"Monitor input (headphones, -12 dB)");
            ui.label("Monitoring requires matching input/output sample rates");
            if ui.button("Record WAV...").clicked(){
                if let Some(path)=rfd::FileDialog::new().set_file_name("take.wav").add_filter("WAV",&["wav"]).save_file(){
                    let position=if self.song && self.meter.step.load(Ordering::Relaxed)>0 {f32::from_bits(self.meter.beat.load(Ordering::Relaxed)) as f64}else{self.media.cursor};
                    let beat=self.timeline().beat((self.timeline().time(position)-self.recorder.latency_ms/1000.).max(0.));
                    match self.recorder.start(&devices[self.recorder.device],path,beat,self.media.track,self.meter.rate.load(Ordering::Relaxed)){
                        Ok(Some(rx))=>{self.send(Command::Monitor(rx,self.media.track.min(31)));}
                        Ok(None)=>{}
                        Err(e)=>self.status=e.to_string(),
                    }
                }
            }
        });
        self.recorder.open=open || self.recorder.active.is_some();
    }
}
