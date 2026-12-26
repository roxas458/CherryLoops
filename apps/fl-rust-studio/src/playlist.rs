use super::*;
impl Studio {
    pub(super) fn playlist_ui(&mut self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new("Playlist — Arrangement").strong());
        ui.horizontal_wrapped(|ui| {
            ui.label("Draw / Move")
                .on_hover_text("Click to place; right-click to remove; drag to move.");
            egui::ComboBox::from_id_salt("playlist_snap")
                .selected_text(format!("Snap: {}", self.playlist_snap))
                .show_ui(ui, |ui| {
                    for (n, label) in [(1, "Step"), (4, "Beat"), (16, "Bar")] {
                        ui.selectable_value(&mut self.playlist_snap, n, label);
                    }
                });
            ui.add(egui::Slider::new(&mut self.timeline_zoom, 2.0..=32.0).text("Zoom"));
            if ui
                .button(tr(self.russian, "Reset zoom", "Сбросить масштаб"))
                .clicked()
            {
                self.timeline_zoom = 12.0;
            }
        });
        self.audio_controls(ui);
        // Separate timeline rows avoid intercepting pattern/audio clip gestures.
        if !self.automation.is_empty(){
            let mut lanes=self.automation.clone();
            let mut changed=false;
            egui::ScrollArea::both().id_salt("automation_timeline").max_height(240.).show(ui,|ui|{
                let scale=self.timeline_zoom*4.;
                for (i,lane) in lanes.iter_mut().enumerate(){
                    if lane.points.is_empty(){continue;}
                    ui.push_id(i,|ui|{
                        ui.label(format!("{:?} / {}",lane.target,lane.bus+1));
                        let (r,response)=ui.allocate_exact_size(egui::vec2(scale*1024.,48.),egui::Sense::click_and_drag());
                        let (lo,hi)=match lane.target{
                            fl_rust_audio::automation::Target::Gain=>(0.,2.),
                            fl_rust_audio::automation::Target::Pan=>(-1.,1.),
                            fl_rust_audio::automation::Target::SynthCutoff=>(20.,20000.),
                            fl_rust_audio::automation::Target::SynthResonance=>(0.5,10.),
                            _=>(0.,1.),
                        };
                        let pos=|p:&fl_rust_audio::automation::Point|egui::pos2(r.left()+p.beat as f32*scale,r.bottom()-r.height()*(p.value-lo)/(hi-lo));
                        let painter=ui.painter();
                        painter.rect_filled(r,2.,egui::Color32::from_gray(35));
                        let view=ui.clip_rect();
                        for pair in lane.points.windows(2){let a=pos(&pair[0]);let b=pos(&pair[1]);if a.x<=view.right()&&b.x>=view.left(){painter.line_segment([a,b],egui::Stroke::new(2.,egui::Color32::LIGHT_BLUE));}}
                        for p in &lane.points{let at=pos(p);if view.expand(4.).contains(at){painter.circle_filled(at,4.,egui::Color32::LIGHT_BLUE);}}
                        let drag_id=response.id.with("point_drag");
                        let nearest=|pointer:egui::Pos2|lane.points.iter().enumerate()
                            .filter_map(|(j,p)|{let d=pos(p).distance(pointer);(d<=9.).then_some((j,d))})
                            .min_by(|a,b|a.1.total_cmp(&b.1)).map(|(j,_)|j);
                        if response.drag_started(){
                            let hit=ui.input(|i|i.pointer.press_origin()).and_then(nearest);
                            ui.data_mut(|d|{d.remove::<usize>(drag_id);if let Some(j)=hit{d.insert_temp(drag_id,j);}});
                        }
                        let remove=if response.secondary_clicked(){response.interact_pointer_pos().and_then(nearest)}else{None};
                        if let Some(j)=remove{if lane.points.len()>1{lane.points.remove(j);changed=true;}}
                        if response.dragged()||response.drag_stopped(){
                            if let (Some(j),Some(pointer))=(ui.data(|d|d.get_temp::<usize>(drag_id)),response.interact_pointer_pos()){
                                let beat=((pointer.x-r.left())/scale).clamp(0.,1024.) as f64;
                                let value=(lo+(hi-lo)*(r.bottom()-pointer.y)/r.height()).clamp(lo,hi);
                                if lane.move_point(j,beat,value){changed=true;}
                            }
                        }
                        if response.drag_stopped(){ui.data_mut(|d|d.remove::<usize>(drag_id));}
                        if response.double_clicked(){if let Some(p)=response.interact_pointer_pos(){
                            let beat=((p.x-r.left())/scale).clamp(0.,1024.) as f64;
                            let value=(lo+(hi-lo)*(r.bottom()-p.y)/r.height()).clamp(lo,hi);
                            let j=lane.points.partition_point(|p|p.beat<beat);
                            if j<lane.points.len()&&(lane.points[j].beat-beat).abs()<0.001{lane.points[j].value=value;changed=true;}
                            else if lane.points.len()<4096{lane.points.insert(j,fl_rust_audio::automation::Point{beat,value});changed=true;}
                        }}
                    });
                }
            });
            if changed&&lanes.iter().all(fl_rust_audio::automation::Lane::valid)&&self.send(Command::Automation(lanes.clone())){self.automation=lanes;}
        }

        ui.collapsing("Automation clips",|ui|{
            if ui.button("Edit automation").clicked(){self.automation_open=true;}
            let mut lanes=self.automation.clone();
            let mut changed=false;
            for (i,l) in lanes.iter_mut().enumerate(){
                ui.push_id(i,|ui|{
                    let first=l.points.first().map_or(0.,|p|p.beat);
                    let end=l.points.last().map_or(first,|p|p.beat);
                    let mut start=first;
                    ui.horizontal(|ui|{
                        ui.label(format!("{:?} {} ({} points)",l.target,l.bus+1,l.points.len()));
                        if ui.add(egui::DragValue::new(&mut start).range(0.0..=(1024.0-(end-first)).max(0.)).speed(0.25).prefix("Start ")).changed(){
                            for p in &mut l.points{p.beat+=start-first;}changed=true;
                        }
                    });
                });
            }
            if changed&&lanes.iter().all(fl_rust_audio::automation::Lane::valid)&&self.send(Command::Automation(lanes.clone())){self.automation=lanes;}
        });
        egui::ScrollArea::both().show(ui, |ui| {
            let w = self.timeline_zoom;
            let h = 40.0;
            ui.allocate_space(egui::vec2(80.0 + 4096.0 * w, 18.0));
            let (r, response) = ui.allocate_exact_size(
                egui::vec2(80.0 + 4096.0 * w, 128.0 * h),
                egui::Sense::click_and_drag(),
            );
            let viewport = ui.clip_rect();
            let header_x = r.left().max(viewport.left());
            let ruler_y = (r.top() - 18.0).max(viewport.top());
            let body_clip =
                egui::Rect::from_min_max(egui::pos2(header_x + 80.0, ruler_y + 18.0), viewport.max);
            let painter = ui.painter().with_clip_rect(body_clip);
            let p = &painter;
            for t in 0..128 {
                let y = r.top() + t as f32 * h;
                if y + h < ui.clip_rect().top() || y > ui.clip_rect().bottom() {
                    continue;
                }

                for bar in ui::visible_bars(r.left() + 80.0, 16.0 * w, ui.clip_rect()) {
                    p.rect_filled(
                        egui::Rect::from_min_size(
                            egui::pos2(r.left() + 80.0 + bar as f32 * 16.0 * w, y),
                            egui::vec2(16.0 * w - 1.0, h - 1.0),
                        ),
                        0.0,
                        egui::Color32::from_rgb(
                            if bar % 2 == 0 { 34 } else { 39 },
                            if bar % 2 == 0 { 42 } else { 47 },
                            if bar % 2 == 0 { 45 } else { 50 },
                        ),
                    );
                }
            }
            for step in ui::visible_steps(r.left() + 80.0, w, ui.clip_rect()) {
                let x = r.left() + 80.0 + step as f32 * w;
                if x < ui.clip_rect().left() || x > ui.clip_rect().right() {
                    continue;
                }
                p.line_segment(
                    [egui::pos2(x, r.top()), egui::pos2(x, r.bottom())],
                    egui::Stroke::new(
                        if step % 16 == 0 { 1.5 } else { 0.5_f32 },
                        egui::Color32::from_gray(19),
                    ),
                );
            }
            for c in &self.clips {
                let len = if c.pattern == self.pattern_id {
                    self.steps
                } else {
                    self.bank[c.pattern].steps
                };
                let rect = egui::Rect::from_min_size(
                    egui::pos2(
                        r.left() + 80.0 + c.start as f32 * w,
                        r.top() + c.track as f32 * h,
                    ),
                    egui::vec2(len as f32 * w - 2.0, h - 3.0),
                );
                if !rect.intersects(ui.clip_rect()) {
                    continue;
                }
                p.rect_filled(rect, 2.0, egui::Color32::from_rgb(67, 100, 92));
                p.rect_filled(
                    egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), 14.0)),
                    2.0,
                    egui::Color32::from_rgb(89, 126, 113),
                );
                p.text(
                    rect.left_top() + egui::vec2(4.0, 8.0),
                    egui::Align2::LEFT_CENTER,
                    &self.pattern_names[c.pattern],
                    egui::FontId::proportional(12.0),
                    egui::Color32::WHITE,
                );
                for ch in 0..32 {
                    let live = c.pattern == self.pattern_id;
                    let notes = self.notes[ch].iter().filter(|_| live).chain(
                        self.bank[c.pattern].notes[ch]
                            .iter()
                            .flatten()
                            .filter(|_| !live),
                    );
                    for n in notes {
                        let x = rect.left() + n.step as f32 * w;
                        let y = rect.bottom() - 4.0 - (n.key % 24) as f32 * 0.7;
                        p.line_segment(
                            [
                                egui::pos2(x, y),
                                egui::pos2((x + n.length as f32 * w).min(rect.right()), y),
                            ],
                            egui::Stroke::new(1.0_f32, egui::Color32::LIGHT_GREEN),
                        );
                    }
                }
            }
            let consumed = self.audio_lane(ui, &response, r, body_clip, w, h);
            if self.song {
                let step = self.meter.step.load(Ordering::Relaxed);
                if step > 0 {
                    let x = r.left()
                        + 80.0
                        + f32::from_bits(self.meter.beat.load(Ordering::Relaxed)) * 4. * w;
                    p.line_segment(
                        [egui::pos2(x, r.top()), egui::pos2(x, r.bottom())],
                        egui::Stroke::new(2.0_f32, egui::Color32::GOLD),
                    );
                }
            }
            let overlay = ui.painter();
            for t in 0..128 {
                let y = r.top() + t as f32 * h;
                if y + h < ruler_y + 18.0 || y > viewport.bottom() {
                    continue;
                }
                let headers = overlay.with_clip_rect(egui::Rect::from_min_max(
                    egui::pos2(header_x, ruler_y + 18.0),
                    viewport.max,
                ));
                headers.rect_filled(
                    egui::Rect::from_min_size(egui::pos2(header_x, y), egui::vec2(79.0, h - 1.0)),
                    0.0,
                    egui::Color32::from_rgb(46, 54, 57),
                );
                headers.text(
                    egui::pos2(header_x + 4.0, y + 18.0),
                    egui::Align2::LEFT_CENTER,
                    format!("Track {}", t + 1),
                    egui::FontId::proportional(12.0),
                    egui::Color32::WHITE,
                );
            }
            overlay.rect_filled(
                egui::Rect::from_min_max(
                    egui::pos2(header_x, ruler_y),
                    egui::pos2(viewport.right(), ruler_y + 18.0),
                ),
                0.0,
                egui::Color32::from_rgb(48, 56, 59),
            );
            let ruler = overlay.with_clip_rect(egui::Rect::from_min_max(
                egui::pos2(header_x + 80.0, ruler_y),
                egui::pos2(viewport.right(), ruler_y + 18.0),
            ));
            for bar in ui::visible_bars(r.left() + 80.0, 16.0 * w, viewport) {
                let x = r.left() + 80.0 + bar as f32 * 16.0 * w;
                ruler.text(
                    egui::pos2(x, ruler_y + 9.0),
                    egui::Align2::LEFT_CENTER,
                    format!("{}", bar + 1),
                    egui::FontId::monospace(11.0),
                    egui::Color32::LIGHT_GRAY,
                );
            }
            for t in &self.tempo_map {
                let x = r.left() + 80.0 + t.step as f32 * w;
                if x >= header_x + 80.0 && x <= viewport.right() {
                    ruler.text(
                        egui::pos2(x, ruler_y),
                        egui::Align2::LEFT_TOP,
                        format!("{:.1} BPM", t.bpm),
                        egui::FontId::monospace(10.0),
                        egui::Color32::GOLD,
                    );
                }
            }
            overlay.text(
                egui::pos2(header_x + 4.0, ruler_y + 9.0),
                egui::Align2::LEFT_CENTER,
                "Tracks",
                egui::FontId::proportional(11.0),
                egui::Color32::LIGHT_GRAY,
            );
            if consumed {
                return;
            }
            if let Some(pos) = response.interact_pointer_pos() {
                if !body_clip.contains(pos) && self.clip_drag.is_none() {
                    return;
                }
                let locate = |pos: egui::Pos2| {
                    (
                        ((pos.x - r.left() - 80.0) / w).floor().clamp(0.0, 4095.0) as usize,
                        ((pos.y - r.top()) / h).floor().clamp(0.0, 127.0) as usize,
                    )
                };
                let (step, track) = locate(pos);
                let hit = |step: usize, track: usize| {
                    self.clips.iter().rposition(|c| {
                        c.track == track
                            && step >= c.start
                            && step
                                < c.start
                                    + if c.pattern == self.pattern_id {
                                        self.steps
                                    } else {
                                        self.bank[c.pattern].steps
                                    }
                    })
                };
                let mut clips = self.clips.clone();
                if pos.x >= r.left() + 80.0 && response.secondary_clicked() {
                    if let Some(i) = hit(step, track) {
                        clips.remove(i);
                        self.commit_clips(clips.clone());
                    }
                } else if pos.x >= r.left() + 80.0
                    && response.clicked()
                    && clips.len() < 128
                    && hit(step, track).is_none()
                {
                    clips.push(Clip {
                        pattern: self.pattern_id,
                        start: step / self.playlist_snap * self.playlist_snap,
                        track,
                    });
                    self.commit_clips(clips.clone());
                } else if response.drag_started() {
                    let origin = ui.input(|i| i.pointer.press_origin()).unwrap_or(pos);
                    let (s, t) = locate(origin);
                    if let Some(i) = hit(s, t) {
                        self.clip_drag = Some((i, clips[i], origin));
                    }
                }
                if response.dragged() {
                    if let Some((i, c, origin)) = self.clip_drag {
                        if i < clips.len() {
                            let snap = self.playlist_snap as i32;
                            let dx = ((pos - origin).x / w / snap as f32).round() as i32 * snap;
                            let dy = ((pos - origin).y / h).round() as i32;
                            clips[i].start =
                                (c.start as i32 + dx).clamp(0, 4095 - (4095 % snap)) as usize;
                            clips[i].track = (c.track as i32 + dy).clamp(0, 127) as usize;
                            if clips != self.clips {
                                self.commit_clips(clips);
                            }
                        }
                    }
                }
            }
            if response.drag_stopped() {
                if let Some((i, c, _)) = self.clip_drag.take() {
                    if self.clips.get(i).is_some_and(|x| *x != c) {
                        let mut old = self.clips.clone();
                        old[i] = c;
                        self.record_edit(Edit::Arrangement(old, self.clips.clone()));
                    }
                }
            }
        });
    }
}
