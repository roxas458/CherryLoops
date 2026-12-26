use super::*;
use fl_rust_audio::automation::{Lane,Point,Target};
impl Studio {
 pub(super) fn automation_window(&mut self,ctx:&egui::Context){
  if !self.automation_open{return;}
  let mut open=self.automation_open;
  let mut lanes=self.automation.clone();
  let mut changed=false;
  egui::Window::new("Mixer Automation").open(&mut open).default_width(520.).show(ctx,|ui|{
   let bus=self.mixer_selected.min(32);
   ui.label(format!("Selected mixer channel: {}",if bus==32{"Master".into()}else{format!("Insert {}",bus+1)}));
   ui.horizontal(|ui|{
    let mut targets=vec![("Add gain".to_string(),Target::Gain),("Add pan".to_string(),Target::Pan)];
    for slot in 0..10{if self.effects[bus][slot].kind!=fl_rust_audio::effects::Kind::Empty{targets.push((format!("FX {} wet",slot+1),Target::FxWet(slot)));targets.push((format!("FX {} amount",slot+1),Target::FxAmount(slot)));}}
    ui.horizontal_wrapped(|ui|{for (name,target) in targets{
     if ui.add_enabled(!lanes.iter().any(|l|l.bus==bus&&l.target==target),egui::Button::new(name)).clicked(){
      let value=match target{Target::Gain=>self.mixer[bus].gain,Target::Pan=>self.mixer[bus].pan,Target::FxWet(s)=>self.effects[bus][s].wet,Target::FxAmount(s)=>self.effects[bus][s].amount,_=>0.0};
      lanes.push(Lane{bus,target,points:vec![Point{beat:0.,value},Point{beat:4.,value}]});changed=true;
     }
    }
    });
   });
   let ch=self.selected.min(31);
   if let Some(s)=self.synths[ch]{
    ui.label(format!("Synth channel {}",ch+1));
    ui.horizontal_wrapped(|ui|{
     for (name,target,value) in [("Cutoff",Target::SynthCutoff,s.cutoff),("Resonance",Target::SynthResonance,s.resonance),("Osc mix",Target::SynthMix,s.mix),("Noise",Target::SynthNoise,s.noise)]{
      if ui.add_enabled(!lanes.iter().any(|l|l.bus==ch&&l.target==target),egui::Button::new(name)).clicked(){lanes.push(Lane{bus:ch,target,points:vec![Point{beat:0.,value},Point{beat:4.,value}]});changed=true;}
     }
    });
   }
   let mut remove=None;
   egui::ScrollArea::vertical().max_height(440.).show(ui,|ui|{
    for (i,l) in lanes.iter_mut().enumerate(){
     ui.push_id(i,|ui|{
      ui.horizontal(|ui|{ui.label(format!("Bus {} / {:?}",l.bus+1,l.target));if ui.button("Remove lane").clicked(){remove=Some(i);}});
      let range=match l.target{Target::Gain=>0.0..=2.0,Target::Pan=>-1.0..=1.0,Target::SynthCutoff=>20.0..=20000.0,Target::SynthResonance=>0.5..=10.0,_=>0.0..=1.0};
      let mut delete=None;
      for j in 0..l.points.len(){
       let lo=if j==0{0.}else{l.points[j-1].beat+0.001};
       let hi=if j+1==l.points.len(){4096.}else{l.points[j+1].beat-0.001};
       ui.push_id(j,|ui|ui.horizontal(|ui|{
        if lo<=hi{changed|=ui.add(egui::DragValue::new(&mut l.points[j].beat).range(lo..=hi).speed(0.1).prefix("Beat ")).changed();}
        changed|=ui.add(egui::DragValue::new(&mut l.points[j].value).range(range.clone()).speed(0.01)).changed();
        if ui.add_enabled(l.points.len()>1,egui::Button::new("×")).clicked(){delete=Some(j);}
       }));
      }
      if let Some(j)=delete{l.points.remove(j);changed=true;}
      if l.points.len()<4096 && l.points.last().unwrap().beat<4095. && ui.button("Add point").clicked(){let p=*l.points.last().unwrap();l.points.push(Point{beat:p.beat+1.,value:p.value});changed=true;}
      let (r,_)=ui.allocate_exact_size(egui::vec2(ui.available_width(),80.),egui::Sense::hover());
      let end=l.points.last().unwrap().beat.max(4.);
      let pos=|p:Point|egui::pos2(r.left()+r.width()*(p.beat/end) as f32,r.bottom()-r.height()*(p.value-*range.start())/(*range.end()-*range.start()));
      for pair in l.points.windows(2){ui.painter().line_segment([pos(pair[0]),pos(pair[1])],egui::Stroke::new(2.,egui::Color32::LIGHT_GREEN));}
      for p in &l.points{ui.painter().circle_filled(pos(*p),3.,egui::Color32::LIGHT_GREEN);}
      ui.separator();
     });
    }
   });
   if let Some(i)=remove{lanes.remove(i);changed=true;}
   ui.label("Automation is active in SONG playback.");
  });
  self.automation_open=open;
  if changed && lanes.iter().all(Lane::valid) && self.send(Command::Automation(lanes.clone())){self.automation=lanes;}
 }
}
