use std::{fs::File,io::BufWriter,path::Path};
/// Disk-backed recording sink; never called from the input callback.
pub struct WavSink {
    writer: hound::WavWriter<BufWriter<File>>,
    frames: u64,
}
impl WavSink {
    pub fn new(path:&Path,rate:u32)->Result<Self,Box<dyn std::error::Error>>{
        if rate==0{return Err("Invalid sample rate".into());}
        let file=std::fs::OpenOptions::new().write(true).create_new(true).open(path)?;
        let writer=hound::WavWriter::new(BufWriter::new(file),hound::WavSpec{channels:2,sample_rate:rate,bits_per_sample:32,sample_format:hound::SampleFormat::Float})?;
        Ok(Self{writer,frames:0})
    }
    pub fn write(&mut self,f:[f32;2])->Result<(),hound::Error>{
        for x in f{self.writer.write_sample(x)?;}
        self.frames+=1;
        Ok(())
    }
    pub fn finish(self)->Result<u64,hound::Error>{self.writer.finalize()?;Ok(self.frames)}
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn roundtrip(){
        let d=tempfile::tempdir().unwrap();let p=d.path().join("take.wav");
        let mut s=WavSink::new(&p,48000).unwrap();
        s.write([0.25,-0.5]).unwrap();assert_eq!(s.finish().unwrap(),1);
        assert!(WavSink::new(&p,48000).is_err());
        assert_eq!(crate::sampler::Sample::load(p).unwrap().frames,vec![[0.25,-0.5]]);
    }
}
