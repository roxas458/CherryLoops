//! CL Synth: bounded, allocation-free oscillator voice.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Wave { Sine, Triangle, Saw, Square }
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Synth {
 pub waves:[Wave;2], pub mix:f32, pub noise:f32, pub attack:f32,pub decay:f32,pub sustain:f32,pub release:f32,
 pub lfo_hz:f32,pub lfo_depth:f32,pub unison:bool,pub detune:f32,
}
impl Default for Synth {fn default()->Self{Self{waves:[Wave::Sine,Wave::Triangle],mix:0.25,noise:0.0,attack:0.01,decay:0.1,sustain:0.7,release:0.15,lfo_hz:5.0,lfo_depth:0.0,unison:false,detune:8.0}}}
impl Synth {
 pub fn preset(i:usize)->Self{match i{1=>Self{waves:[Wave::Saw,Wave::Square],unison:true,mix:0.4,..Self::default()},2=>Self{waves:[Wave::Triangle,Wave::Sine],attack:0.4,release:0.8,unison:true,..Self::default()},3=>Self{waves:[Wave::Square,Wave::Triangle],noise:0.15,decay:0.08,sustain:0.3,..Self::default()},_=>Self::default()}}
 pub fn valid(self)->bool{[self.mix,self.noise,self.sustain,self.lfo_depth].iter().all(|x|(0.0..=1.0).contains(x))&&[self.attack,self.decay,self.release].iter().all(|x|(0.0..=5.0).contains(x))&&(0.1..=20.0).contains(&self.lfo_hz)&&(0.0..=50.0).contains(&self.detune)}
 pub fn envelope(self,t:f64)->f32{let a=self.attack as f64;let d=self.decay as f64;if t<a{(t/a) as f32}else if t<a+d{1.0-(1.0-self.sustain)*((t-a)/d) as f32}else{self.sustain}}
}
#[derive(Clone,Copy)]
pub struct Osc {phase:[f64;4],rng:u32}
impl Osc {
 pub fn new(seed:u32)->Self{Self{phase:[0.0;4],rng:seed.max(1)}}
 fn wave(w:Wave,p:f64)->f32{match w{Wave::Sine=>(p*std::f64::consts::TAU).sin() as f32,Wave::Triangle=>1.0-4.0*(p as f32-0.5).abs(),Wave::Saw=>2.0*p as f32-1.0,Wave::Square=>if p<0.5{1.0}else{-1.0}}}
 pub fn render(&mut self,s:Synth,hz:f64,age:f64,rate:f64)->f32{
 let vibrato=2_f64.powf((age*std::f64::consts::TAU*s.lfo_hz as f64).sin()*s.lfo_depth as f64/12.0);
 let mut out=0.0;let count=if s.unison{4}else{2};
 for i in 0..count{let detune=if s.unison{if i<2{-s.detune}else{s.detune}}else{0.0};let f=hz*vibrato*2_f64.powf(detune as f64/1200.0);let weight=if i%2==0{1.0-s.mix}else{s.mix};if f<rate*0.49{out+=Self::wave(s.waves[i%2],self.phase[i])*weight;}self.phase[i]=(self.phase[i]+f/rate).fract();}
 if s.unison{out*=0.5;}self.rng^=self.rng<<13;self.rng^=self.rng>>17;self.rng^=self.rng<<5;let noise=self.rng as f32/u32::MAX as f32*2.0-1.0;out*(1.0-s.noise)+noise*s.noise
 }
}
#[cfg(test)] mod tests{use super::*;#[test]fn presets_bounded(){for i in 0..4{let s=Synth::preset(i);assert!(s.valid());let mut o=Osc::new(1);for n in 0..1000{let x=o.render(s,440.0,n as f64/48000.0,48000.0);assert!(x.is_finite()&&x.abs()<=1.001);}}}}
