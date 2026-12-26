//! Feed-forward mixer latency planning. Latencies are reported in samples.
pub const MAX_LATENCY:u32=65536;
#[derive(Debug,PartialEq,Eq)]
pub struct Plan {pub input:[u32;32],pub output:[u32;32],pub master:u32}
impl Plan {
 pub fn build(order:[usize;32],edges:[u32;32],direct:[bool;32],latency:[u32;32])->Option<Self>{
  let mut seen=0u32;let mut p=Self{input:[0;32],output:[0;32],master:0};
  for i in order{
   if i>=32||seen&(1<<i)!=0||edges[i]&(seen|(1<<i))!=0{return None;}
   seen|=1<<i;
   p.output[i]=p.input[i].checked_add(latency[i])?;
   if p.output[i]>MAX_LATENCY{return None;}
   if direct[i]{p.master=p.master.max(p.output[i]);}
   let mut mask=edges[i];
   while mask!=0{let j=mask.trailing_zeros() as usize;mask&=mask-1;p.input[j]=p.input[j].max(p.output[i]);}
  }
  Some(p)
 }
 pub fn send_delay(&self,from:usize,to:usize)->Option<u32>{self.input.get(to)?.checked_sub(*self.output.get(from)?)}
 pub fn direct_delay(&self,bus:usize)->Option<u32>{self.master.checked_sub(*self.output.get(bus)?)}
}
pub struct Delay {frames:Vec<[f32;2]>,cursor:usize}
impl Delay {
 pub fn new(samples:u32)->Option<Self>{if samples>MAX_LATENCY{return None;}Some(Self{frames:vec![[0.;2];samples as usize],cursor:0})}
 pub fn process(&mut self,frame:[f32;2])->[f32;2]{if self.frames.is_empty(){return frame;}let out=std::mem::replace(&mut self.frames[self.cursor],frame);self.cursor=(self.cursor+1)%self.frames.len();out}
 pub fn clear(&mut self){self.frames.fill([0.;2]);self.cursor=0;}
}
#[cfg(test)]
mod tests{
 use super::*;
 #[test]fn parallel_paths(){let mut edges=[0;32];edges[0]=1<<2;edges[1]=1<<2;let mut latency=[0;32];latency[0]=128;latency[2]=64;let p=Plan::build(std::array::from_fn(|i|i),edges,[true;32],latency).unwrap();assert_eq!(p.send_delay(1,2),Some(128));assert_eq!(p.master,192);assert_eq!(p.direct_delay(0),Some(64));}
 #[test]fn impulse(){let mut d=Delay::new(2).unwrap();assert_eq!(d.process([1.;2]),[0.;2]);assert_eq!(d.process([0.;2]),[0.;2]);assert_eq!(d.process([0.;2]),[1.;2]);}
}

pub struct Runtime {
 local: [Delay;32],
 sends: Vec<(usize,usize,Delay)>,
 direct: [Delay;32],
}
impl Runtime {
 pub fn new(order:[usize;32],edges:[u32;32],direct:[bool;32],latency:[u32;32])->Option<Self>{
  let p=Plan::build(order,edges,direct,latency)?;
  let mut budget=0u64;
  let mut make=|n:u32|{budget+=n as u64;if budget>4_000_000{return None;}Delay::new(n)};
  let mut local=Vec::new();let mut outputs=Vec::new();let mut sends=Vec::new();
  for i in 0..32{
   local.push(make(p.input[i])?);
   outputs.push(make(if direct[i]{p.direct_delay(i)?}else{0})?);
   for j in 0..32{if edges[i]&(1<<j)!=0{sends.push((i,j,make(p.send_delay(i,j)?)?));}}
  }
  Some(Self{local:local.try_into().ok()?,direct:outputs.try_into().ok()?,sends})
 }
 pub(crate) fn local(&mut self,i:usize,f:[f32;2])->[f32;2]{self.local[i].process(f)}
 pub(crate) fn direct(&mut self,i:usize,f:[f32;2])->[f32;2]{self.direct[i].process(f)}
 pub(crate) fn send(&mut self,i:usize,j:usize,f:[f32;2])->[f32;2]{self.sends.iter_mut().find(|(a,b,_)|*a==i&&*b==j).map_or(f,|(_,_,d)|d.process(f))}
}
impl crate::Engine {
 /// Prepare off the audio thread; latency values describe processors already delaying their signal.
 pub fn prepare_pdc(&self,latency:[u32;32])->Option<Runtime>{Runtime::new(self.send_order,self.send_masks,self.direct,latency)}
 pub fn swap_pdc(&mut self,next:Option<Runtime>)->Option<Runtime>{std::mem::replace(&mut self.pdc,next)}
}

impl crate::Engine {
 pub fn native_latency_samples(&self)->[u32;32]{std::array::from_fn(|i|self.buses[i].fx.iter().filter(|f|f.enabled).map(|f|f.latency_samples()).sum())}
 pub fn prepare_native_pdc(&self)->Option<Runtime>{let latency=self.native_latency_samples();if latency.iter().all(|&n|n==0){None}else{self.prepare_pdc(latency)}}
}

#[cfg(test)]
#[test] fn rejects_feedback_and_excess_latency(){let order=std::array::from_fn(|i|i);let mut edges=[0;32];edges[1]=1;assert!(Plan::build(order,edges,[true;32],[0;32]).is_none());assert!(Plan::build(order,[0;32],[true;32],[MAX_LATENCY+1;32]).is_none());}
