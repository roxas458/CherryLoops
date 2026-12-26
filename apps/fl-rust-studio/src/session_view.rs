use super::*;
use fl_rust_audio::plugin_host::{Candidate,discover};
#[derive(Default)]
pub(super) struct PluginManager{
 open:bool,
 candidates:Vec<Candidate>,
 pending:Option<std::sync::mpsc::Receiver<Vec<Candidate>>>,
}
impl Studio{
 pub(super) fn session_tools(&mut self,ctx:&egui::Context){
  egui::TopBottomPanel::top("session_tools").show(ctx,|ui|{ui.horizontal(|ui|{
   ui.toggle_value(&mut self.session_open,"Session View");
   ui.toggle_value(&mut self.plugin_manager.open,"Plugin Manager");
  });});
  if self.session_open{
   ctx.request_repaint_after(std::time::Duration::from_millis(50));
   let mut open=self.session_open;
   egui::Window::new("Session View").open(&mut open).show(ctx,|ui|{
    use fl_rust_audio::session::Launch;
    if ui.button("Enter Session mode").clicked(){if self.send(Command::SessionMode(true)){self.song=false;}}
    if ui.button("Return to Arrangement").clicked(){if self.send(Command::Song(true)){self.song=true;}}
    if ui.button("Stop all").clicked(){self.send(Command::Stop);}
    ui.label("Right click to assign. Click to launch at next bar in Session mode.");
    let mut launch=None;
    egui::Grid::new("session_matrix").show(ui,|ui|{
     ui.label("Scene");for t in 0..8{ui.label(format!("Track {}",t+1));}ui.end_row();
     for scene in 0..8{
      if ui.button(format!("Scene {}",scene+1)).clicked(){launch=Some(self.session_slots[scene].map(|p|Some(p.map_or(Launch::Stop,Launch::Pattern))));}
      for track in 0..8{
       let slot=&mut self.session_slots[scene][track];
       let name=slot.and_then(|i|self.pattern_names.get(i)).map(String::as_str).unwrap_or("Empty");
       let state=self.meter.session[track].load(Ordering::Relaxed);
       let active=slot.is_some_and(|p|p as u32+1==state&255);
       let queued=slot.is_some_and(|p|p as u32+1==(state>>8));
       let mut button=egui::Button::new(name);
       if queued{button=button.fill(egui::Color32::from_rgb(125,94,35));}
       else if active{button=button.fill(egui::Color32::from_rgb(35,110,75));}
       let response=ui.add_sized([100.,32.],button);
       if response.clicked(){let mut actions=[None;8];actions[track]=Some(slot.map_or(Launch::Stop,Launch::Pattern));launch=Some(actions);}
       response.context_menu(|ui|{
        if ui.button("Clear").clicked(){*slot=None;ui.close_menu();}
        for (i,name) in self.pattern_names.iter().enumerate(){if ui.button(name).clicked(){*slot=Some(i);ui.close_menu();}}
       });
      }ui.end_row();
     }
    });
    if let Some(a)=launch{if self.save_pattern(){self.send(Command::SessionLaunch(a,4.));}}
   });self.session_open=open;
  }
  let m=&mut self.plugin_manager;
  if let Some(rx)=&m.pending{match rx.try_recv(){
   Ok(v)=>{m.candidates=v;m.pending=None;},
   Err(std::sync::mpsc::TryRecvError::Disconnected)=>{m.pending=None;},
   Err(std::sync::mpsc::TryRecvError::Empty)=>{ctx.request_repaint_after(std::time::Duration::from_millis(100));}
  }}
  if m.open{egui::Window::new("Plugin Manager").open(&mut m.open).show(ctx,|ui|{
   if ui.add_enabled(m.pending.is_none(),egui::Button::new("Scan folder")).clicked(){
    if let Some(path)=rfd::FileDialog::new().pick_folder(){
     let(tx,rx)=std::sync::mpsc::channel();m.pending=Some(rx);
     std::thread::spawn(move||{let _=tx.send(discover(&[path]));});
    }
   }
   if m.pending.is_some(){ui.spinner();}
   ui.label(format!("{} discovered plugins (loading not implemented)",m.candidates.len()));
   egui::ScrollArea::vertical().max_height(350.).show(ui,|ui|{for p in &m.candidates{ui.label(format!("{:?}: {}",p.format,p.path.display()));}});
  });}
 }
}
