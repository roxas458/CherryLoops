//! Validated, sample-position evaluated mixer automation.
#[derive(Clone,Copy,Debug,PartialEq,serde::Serialize,serde::Deserialize)]
pub enum Target { Gain, Pan, FxWet(usize), FxAmount(usize), SynthCutoff, SynthResonance, SynthMix, SynthNoise }
#[derive(Clone,Copy,Debug,PartialEq,serde::Serialize,serde::Deserialize)]
pub struct Point { pub beat:f64, pub value:f32 }
#[derive(Clone,Debug,PartialEq,serde::Serialize,serde::Deserialize)]
pub struct Lane { pub bus:usize, pub target:Target, pub points:Vec<Point> }
impl Lane {
 pub fn valid(&self)->bool {
  self.bus<33 && match self.target {Target::FxWet(s)|Target::FxAmount(s)=>s<10,Target::SynthCutoff|Target::SynthResonance|Target::SynthMix|Target::SynthNoise=>self.bus<32,_=>true} && !self.points.is_empty() && self.points.len()<=4096 &&
  self.points.iter().all(|p|p.beat.is_finite()&&p.beat>=0.&&match self.target{Target::Gain=>(0.0..=2.0).contains(&p.value),Target::Pan=>(-1.0..=1.0).contains(&p.value),Target::SynthCutoff=>(20.0..=20000.0).contains(&p.value),Target::SynthResonance=>(0.5..=10.0).contains(&p.value),_ => (0.0..=1.0).contains(&p.value)}) &&
  self.points.windows(2).all(|p|p[0].beat<p[1].beat)
 }
 /// Move without crossing adjacent points; reject invalid edits atomically.
 pub fn move_point(&mut self,index:usize,beat:f64,value:f32)->bool{
  if index>=self.points.len()||!beat.is_finite()||!value.is_finite(){return false;}
  let lo=if index==0{0.}else{self.points[index-1].beat+0.000001};
  let hi=self.points.get(index+1).map_or(f64::MAX,|p|p.beat-0.000001);
  if lo>hi{return false;}
  let old=self.points[index];let next=Point{beat:beat.clamp(lo,hi),value};
  if old==next{return false;}
  self.points[index]=next;
  if !self.valid(){self.points[index]=old;return false;}true
 }
 pub fn value(&self,beat:f64)->Option<f32>{
  let i=self.points.partition_point(|p|p.beat<=beat);
  if i==0{return None;}
  let a=self.points[i-1];
  Some(if let Some(b)=self.points.get(i){a.value+(b.value-a.value)*((beat-a.beat)/(b.beat-a.beat)).clamp(0.,1.) as f32}else{a.value})
 }
}
impl crate::Engine {
 pub fn swap_automation(&mut self,lanes:Vec<Lane>)->Vec<Lane>{
  if lanes.len()>854 || lanes.iter().any(|l|!l.valid()) || lanes.iter().enumerate().any(|(i,l)|lanes[..i].iter().any(|a|a.bus==l.bus&&a.target==l.target)){return lanes;}
  std::mem::replace(&mut self.automation,lanes)
 }
 pub(super) fn automated_strip(&self,bus:usize)->crate::MixerStrip{
  Self::strip_at(self.mixer[bus],bus,&self.automation,if self.song&&self.playing {Some(self.automation_beat)}else{None})
 }
 pub(super) fn strip_at(mut s:crate::MixerStrip,bus:usize,lanes:&[Lane],beat:Option<f64>)->crate::MixerStrip{
  if let Some(beat)=beat {
   for l in lanes {
    if l.bus==bus {if let Some(v)=l.value(beat){match l.target{Target::Gain=>s.gain=v,Target::Pan=>s.pan=v,_=>{}}}}
   }
  }
  s
 }
}
#[cfg(test)]
mod tests{
 use super::*;
 #[test]fn interpolation(){let l=Lane{bus:0,target:Target::Gain,points:vec![Point{beat:1.,value:0.},Point{beat:3.,value:2.}]};assert!(l.valid());assert_eq!(l.value(0.),None);assert_eq!(l.value(2.),Some(1.));assert_eq!(l.value(4.),Some(2.));}
}

pub(super) fn fx_at(mut fx:crate::effects::Fx,bus:usize,slot:usize,lanes:&[Lane],beat:Option<f64>)->crate::effects::Fx{
 if let Some(beat)=beat {for l in lanes.iter().filter(|l|l.bus==bus){match l.target{
 Target::FxWet(s) if s==slot=>{if let Some(v)=l.value(beat){fx.wet=v;}},
 Target::FxAmount(s) if s==slot=>{if let Some(v)=l.value(beat){fx.amount=v;}},
 _=>{}
 }}}
 fx
}

pub(super) fn synth_at(mut s:crate::synth::Synth,ch:usize,lanes:&[Lane],beat:Option<f64>)->crate::synth::Synth{
 if let Some(beat)=beat {for l in lanes.iter().filter(|l|l.bus==ch){if let Some(v)=l.value(beat){match l.target{
 Target::SynthCutoff=>s.cutoff=v,Target::SynthResonance=>s.resonance=v,Target::SynthMix=>s.mix=v,Target::SynthNoise=>s.noise=v,_=>{}
 }}}} s
}
#[cfg(test)]
#[test] fn synth_automation_bounds(){
 let l=Lane{bus:0,target:Target::SynthCutoff,points:vec![Point{beat:0.,value:100.},Point{beat:2.,value:900.}]};
 assert!(l.valid());assert_eq!(synth_at(crate::synth::Synth::default(),0,&[l],Some(1.)).cutoff,500.);
}

#[cfg(test)]
#[test] fn point_move_preserves_order(){let mut l=Lane{bus:0,target:Target::Gain,points:vec![Point{beat:0.,value:1.},Point{beat:2.,value:1.},Point{beat:4.,value:1.}]};assert!(l.move_point(1,8.,0.5));assert!(l.valid());assert!(l.points[1].beat<4.);assert!(!l.move_point(1,1.,99.));assert!(l.valid());}
