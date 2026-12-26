//! Quantized clip launch scheduler. No allocations during transport updates.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Launch { Pattern(usize), Stop }
#[derive(Clone,Copy,Debug,PartialEq)]
struct Pending { action:Launch, beat:f64 }
pub struct Session {
 active:[Option<usize>;32],
 pending:[Option<Pending>;32],
}
impl Default for Session {fn default()->Self{Self{active:[None;32],pending:[None;32]}}}
impl Session {
 pub fn queue(&mut self,track:usize,action:Launch,beat:f64,quantum:f64)->bool{
  if track>=32||!beat.is_finite()||beat<0.||!quantum.is_finite()||quantum<=0.||matches!(action,Launch::Pattern(p) if p>=64){return false;}
  let at=(beat/quantum).ceil()*quantum;
  if !at.is_finite(){return false;}
  self.pending[track]=Some(Pending{action,beat:at});true
 }
 pub fn advance(&mut self,beat:f64)->[Option<Launch>;32]{
  let mut changes=[None;32];
  if !beat.is_finite(){return changes;}
  for i in 0..32{if let Some(p)=self.pending[i]{if beat>=p.beat{
   self.active[i]=match p.action{Launch::Pattern(n)=>Some(n),Launch::Stop=>None};
   self.pending[i]=None;changes[i]=Some(p.action);
  }}}changes
 }
 pub fn active(&self,track:usize)->Option<usize>{self.active.get(track).copied().flatten()}
 pub fn pending(&self,track:usize)->Option<Launch>{self.pending.get(track).copied().flatten().map(|p|p.action)}
 pub fn has_pending(&self)->bool{self.pending.iter().any(Option::is_some)}
 pub fn reset(&mut self){*self=Self::default();}
}
#[test]fn quantized_launch(){let mut s=Session::default();assert!(s.queue(0,Launch::Pattern(3),1.2,4.));assert_eq!(s.advance(3.9)[0],None);assert_eq!(s.advance(4.)[0],Some(Launch::Pattern(3)));assert_eq!(s.active(0),Some(3));assert!(s.queue(0,Launch::Stop,4.1,1.));s.advance(5.);assert_eq!(s.active(0),None);}

#[test]fn replacement_and_reset(){let mut s=Session::default();assert!(s.queue(1,Launch::Pattern(2),1.,4.));assert!(s.queue(1,Launch::Pattern(4),2.,4.));assert_eq!(s.pending(1),Some(Launch::Pattern(4)));assert_eq!(s.advance(4.)[1],Some(Launch::Pattern(4)));assert!(!s.has_pending());s.reset();assert_eq!(s.active(1),None);assert!(!s.queue(32,Launch::Stop,0.,1.));}
