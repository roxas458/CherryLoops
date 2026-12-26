use super::*;
use egui::{Color32, Pos2, Rect, pos2, vec2};
use fl_rust_audio::{audio_clip::AudioClip, timeline::Timeline};
use std::path::PathBuf;
fn picker() -> rfd::FileDialog {
    rfd::FileDialog::new().add_filter("Audio", &["wav", "mp3", "ogg", "flac", "m4a", "aac", "mp4"])
}
fn trim(c: AudioClip, start: f64, end: f64, time: &Timeline) -> AudioClip {
    let length = end - start;
    let fade_in = c.fade_in.min(length);
    AudioClip {
        start,
        length,
        offset: (c.offset + time.time(start) - time.time(c.start)).max(0.),
        fade_in,
        fade_out: c.fade_out.min(length - fade_in),
        ..c
    }
}
impl Studio {
    pub(super) fn audio_controls(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr(self.russian, "+ Audio", "＋ Аудио")).clicked() {
                if let Some(paths) = picker().pick_files() {
                    for (i, path) in paths.into_iter().enumerate() {
                        self.import_audio(path, self.media.cursor, (self.media.track + i).min(127));
                    }
                }
            }
            if self.media.sources.values().any(|s| s.failed()) {
                ui.colored_label(
                    Color32::LIGHT_RED,
                    "Audio cache read failed — reopen project",
                );
            }
            if self.media.busy() {
                ui.spinner();
            }
            ui.weak(format!(
                "{} / 128 • beat {:.2}",
                self.media.items.len(),
                self.media.cursor
            ));
            let Some(i) = self.media.selected else {
                return;
            };
            let row = &self.media.items[i];
            let mut c = row.clip;
            let mut next = None;
            ui.label(row.path.file_name().unwrap_or_default().to_string_lossy())
                .on_hover_text(row.path.display().to_string());
            if !self.media.sources.contains_key(&row.path) && ui.button("Relink").clicked() {
                if let Some(path) = picker().pick_file() {
                    let mut v = self.media.items.clone();
                    for r in &mut v {
                        if r.path == row.path {
                            r.path = path.clone();
                        }
                    }
                    self.edit_regions(v);
                    return;
                }
            }
            let mut bus = c.bus + 1;
            ui.add(
                egui::DragValue::new(&mut bus)
                    .range(1..=32)
                    .prefix("Insert "),
            );
            c.bus = bus - 1;
            ui.add(
                egui::DragValue::new(&mut c.gain)
                    .speed(0.01)
                    .range(0.0..=2.)
                    .prefix("Gain "),
            );
            ui.add(
                egui::DragValue::new(&mut c.pan)
                    .speed(0.01)
                    .range(-1.0..=1.)
                    .prefix("Pan "),
            );
            ui.add(
                egui::DragValue::new(&mut c.fade_in)
                    .speed(0.01)
                    .range(0.0..=(c.length - c.fade_out).max(0.))
                    .prefix("In "),
            );
            ui.add(
                egui::DragValue::new(&mut c.fade_out)
                    .speed(0.01)
                    .range(0.0..=(c.length - c.fade_in).max(0.))
                    .prefix("Out "),
            );
            let partner=self.media.items.iter().enumerate().filter(|(j,_)|*j!=i)
                .filter_map(|(j,r)|c.crossfade(r.clip).map(|pair|(j,pair)))
                .min_by(|a,b|self.media.items[a.0].clip.start.total_cmp(&self.media.items[b.0].clip.start));
            if ui.add_enabled(partner.is_some(),egui::Button::new("Crossfade")).on_hover_text("Apply complementary fades to overlapping clips on this track").clicked(){
                if let Some((j,(a,b)))=partner{let mut v=self.media.items.clone();v[i].clip=a;v[j].clip=b;self.edit_regions(v);return;}
            }
            let room = self.media.items.len() < 128;
            if ui
                .add_enabled(
                    room && c.start + 2. * c.length <= 1024.,
                    egui::Button::new("Copy"),
                )
                .clicked()
            {
                let mut v = self.media.items.clone();
                let mut copy = row.clone();
                copy.clip.start += c.length;
                self.media.selected = Some(v.len());
                v.push(copy);
                next = Some(v);
            }
            let at = self.media.cursor;
            if ui
                .add_enabled(
                    room && at > c.start && at < c.start + c.length,
                    egui::Button::new("Split"),
                )
                .clicked()
            {
                let t = self.timeline();
                let mut v = self.media.items.clone();
                let mut right = row.clone();
                right.clip = trim(c, at, c.start + c.length, t);
                right.clip.fade_in = 0.;
                v[i].clip = trim(c, c.start, at, t);
                v[i].clip.fade_out = 0.;
                v.insert(i + 1, right);
                next = Some(v);
            }
            if ui.button("Delete").clicked() {
                let mut v = self.media.items.clone();
                v.remove(i);
                next = Some(v);
            }
            if let Some(v) = next {
                self.edit_regions(v);
            } else if row.clip != c {
                let mut v = self.media.items.clone();
                v[i].clip = c;
                self.edit_regions(v);
            }
        });
    }
    pub(super) fn audio_lane(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        r: Rect,
        view: Rect,
        w: f32,
        h: f32,
    ) -> bool {
        let x = r.left() + 80.;
        let scale = w * 4.;
        let grid = self.playlist_snap.max(1) as f64 / 4.;
        let beat = |pos: Pos2| {
            (((pos.x - x) / scale) as f64 / grid)
                .floor()
                .clamp(0., 1024. / grid - 1.)
                * grid
        };
        let track = |p: Pos2| ((p.y - r.top()) / h).floor().clamp(0., 127.) as usize;
        let rect = |c: AudioClip| {
            Rect::from_min_size(
                pos2(x + c.start as f32 * scale, r.top() + h * c.track as f32),
                vec2((scale * c.length as f32).max(2.), h - 3.),
            )
        };
        if let Some(pos) = ui
            .input(|i| i.pointer.latest_pos())
            .filter(|p| view.contains(*p) && r.contains(*p) && response.contains_pointer())
        {
            let mut files = ui.input(|i| {
                i.raw
                    .dropped_files
                    .iter()
                    .filter_map(|f| f.path.clone())
                    .collect::<Vec<_>>()
            });
            if let Some(path) = response.dnd_release_payload::<PathBuf>() {
                files.push((*path).clone());
            }
            if !files.is_empty() {
                for (i, path) in files.into_iter().enumerate() {
                    self.import_audio(path, beat(pos), (track(pos) + i).min(127));
                }
                return true;
            }
        }
        if self.media.items.is_empty() {
            if let Some(pos) = response
                .interact_pointer_pos()
                .filter(|p| view.contains(*p))
            {
                self.media.cursor = beat(pos);
                self.media.track = track(pos);
            }

            return false;
        }
        let time = self.timeline();
        for (i, row) in self.media.items.iter().enumerate() {
            let c = row.clip;
            let area = rect(c);
            if !view.intersects(area) {
                continue;
            }
            let visible = view.intersect(area);
            let p = ui.painter().with_clip_rect(visible);
            let source = self.media.sources.get(&row.path);
            let loading = self.media.loading(&row.path);
            let selected = self.media.selected == Some(i);
            p.rect_filled(
                area,
                2.,
                if source.is_none() && !loading {
                    Color32::DARK_RED
                } else if selected {
                    Color32::from_rgb(35, 104, 145)
                } else {
                    Color32::from_rgb(47, 64, 100)
                },
            );
            let name = row.path.file_name().unwrap_or_default().to_string_lossy();
            let state = if loading {
                "… "
            } else if source.is_none() {
                "Missing: "
            } else {
                ""
            };
            p.text(
                visible.left_top() + vec2(3., 1.),
                egui::Align2::LEFT_TOP,
                format!("{state}{name} → {}", c.bus + 1),
                egui::FontId::proportional(11.),
                Color32::WHITE,
            );
            if let Some(src) = source {
                let mid = area.top() + 24.;
                let zero = time.time(c.start);
                let dx = if self.low_performance { 3 } else { 1 };
                for px in (visible.left() as i32..visible.right().ceil() as i32).step_by(dx) {
                    let t = ((px as f32 - area.left()) / scale).max(0.) as f64;
                    let at = |b: f64| c.offset + (time.time(c.start + b) - zero);
                    let amp = src.peak(at(t), at(t + dx as f64 / scale as f64));
                    let fade = if t < c.fade_in {
                        t / c.fade_in
                    } else if c.length - t < c.fade_out && c.fade_out > 0. {
                        (c.length - t) / c.fade_out
                    } else {
                        1.
                    };
                    let a = 11. * (amp * c.gain * fade as f32).clamp(0., 1.);
                    p.vline(px as f32, mid - a..=mid + a, (1.0_f32, Color32::LIGHT_BLUE));
                }
            }
            if selected {
                let cx = x + self.media.cursor as f32 * scale;
                p.vline(cx, area.y_range(), (1.0_f32, Color32::YELLOW));
            }
        }
        if self.clip_drag.is_some() {
            return false;
        }
        if let Some(pos) = response
            .interact_pointer_pos()
            .filter(|p| view.contains(*p))
        {
            let origin = if response.drag_started() {
                ui.input(|i| i.pointer.press_origin()).unwrap_or(pos)
            } else {
                pos
            };
            if response.clicked() || response.secondary_clicked() || response.drag_started() {
                self.media.cursor = beat(origin);
                self.media.track = track(origin);
                let hit = self
                    .media
                    .items
                    .iter()
                    .rposition(|r| rect(r.clip).contains(origin));
                self.media.selected = hit;
                if let Some(i) = hit {
                    let c = self.media.items[i].clip;
                    let area = rect(c);
                    if response.secondary_clicked() {
                        let mut v = self.media.items.clone();
                        v.remove(i);
                        self.edit_regions(v);
                        return true;
                    }
                    if response.drag_started() {
                        let pad = (area.width() / 4.).min(6.);
                        let side = if origin.x < area.left() + pad {
                            -1
                        } else if origin.x > area.right() - pad {
                            1
                        } else {
                            0
                        };
                        self.media.drag = Some((i, c, origin, side));
                    } else {
                        return true;
                    }
                }
            }
        }
        if let Some((i, c, origin, side)) = self.media.drag {
            let time = self.timeline();
            if let Some(pos) = response.interact_pointer_pos() {
                let delta = (((pos.x - origin.x) / scale) as f64 / grid).round() * grid;
                let end = c.start + c.length;
                let min = grid.min(c.length);
                let new = match side {
                    -1 => trim(
                        c,
                        (c.start + delta)
                            .max(time.beat(time.time(c.start) - c.offset))
                            .min(end - min),
                        end,
                        time,
                    ),
                    1 => trim(
                        c,
                        c.start,
                        (end + delta).max(c.start + min).min(1024.),
                        time,
                    ),
                    _ => AudioClip {
                        start: (c.start + delta).clamp(0., 1024. - c.length),
                        track: track(pos),
                        ..c
                    },
                };
                if new.valid() {
                    self.media.items[i].clip = new;
                }
            }
            if response.drag_stopped() || !ui.input(|i| i.pointer.primary_down()) {
                self.media.drag = None;
                let v = self.media.items.clone();
                self.media.items[i].clip = c;
                self.edit_regions(v);
            }
            return true;
        }
        false
    }
}
#[test]
fn trim_across_tempo_marker() {
    let c = AudioClip {
        start: 0.,
        length: 4.,
        offset: 1.,
        track: 127,
        bus: 2,
        gain: 1.,
        pan: 0.,
        fade_in: 2.,
        fade_out: 2.,
    };
    let r = trim(c, 2., 4., &Timeline::new(120., [(4, 60.)]));
    assert!(r.valid());
    assert_eq!(r.offset, 2.5);
}
