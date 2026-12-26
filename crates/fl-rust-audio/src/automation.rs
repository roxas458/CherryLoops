//! Validated, sample-position evaluated mixer automation.
#[derive(Clone,Copy,Debug,PartialEq,serde::Serialize,serde::Deserialize)]
pub enum Target { Gain, Pan }
#[derive(Clone,Copy,Debug,PartialEq,serde::Serialize,serde::Deserialize)]
pub struct Point { pub beat:f64, pub value:f32 }
#[derive(Clone,Debug,PartialEq,serde::Serialize,serde::Deserialize)]
pub struct Lane { pub bus:usize, pub target:Target, pub points:Vec<Point> }
impl Lane {
 pub fn valid(&self)->bool {
  self.bus<33 && !self.points.is_empty() && self.points.len()<=4096 &&
  self.points.iter().all(|p|p.beat.is_finite()&&p.beat>=0.&&match self.target{Target::Gain=>(0.0..=2.0).contains(&p.value),Target::Pan=>(-1.0..=1.0).contains(&p.value)}) &&
  self.points.windows(2).all(|p|p[0].beat<p[1].beat)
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
  if lanes.len()>66 || lanes.iter().any(|l|!l.valid()) || lanes.iter().enumerate().any(|(i,l)|lanes[..i].iter().any(|a|a.bus==l.bus&&a.target==l.target)){return lanes;}
  std::mem::replace(&mut self.automation,lanes)
 }
 pub(super) fn automated_strip(&self,bus:usize)->crate::MixerStrip{
  Self::strip_at(self.mixer[bus],bus,&self.automation,if self.song&&self.playing {Some(self.automation_beat)}else{None})
 }
 pub(super) fn strip_at(mut s:crate::MixerStrip,bus:usize,lanes:&[Lane],beat:Option<f64>)->crate::MixerStrip{
  if let Some(beat)=beat {
   for l in lanes {
    if l.bus==bus {if let Some(v)=l.value(beat){match l.target{Target::Gain=>s.gain=v,Target::Pan=>s.pan=v}}}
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
