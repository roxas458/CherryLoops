use super::*;

pub(super) fn mixer_fader(ui: &mut egui::Ui, db: &mut f32, height: f32) -> (bool, bool) {
    let (r, response) =
        ui.allocate_exact_size(egui::vec2(24.0, height), egui::Sense::click_and_drag());
    let old = *db;
    if response.double_clicked() {
        *db = 0.0;
    } else if (response.clicked() || response.dragged())
        && let Some(pos) = response.interact_pointer_pos()
    {
        *db =
            (-60.0 + 66.0 * ((r.bottom() - pos.y) / r.height()).clamp(0.0, 1.0)).clamp(-60.0, 6.0);
    }
    let p = ui.painter();
    p.rect_filled(r, 3.0, egui::Color32::from_gray(25));
    p.line_segment(
        [r.center_top(), r.center_bottom()],
        egui::Stroke::new(3.0_f32, egui::Color32::from_gray(12)),
    );
    let y = r.bottom() - ((*db + 60.0) / 66.0).clamp(0.0, 1.0) * r.height();
    let cap = egui::Rect::from_center_size(egui::pos2(r.center().x, y), egui::vec2(22.0, 12.0));
    p.rect_filled(cap, 2.0, egui::Color32::from_gray(145));
    p.line_segment(
        [cap.left_center(), cap.right_center()],
        egui::Stroke::new(1.0_f32, egui::Color32::WHITE),
    );
    let merge = response.dragged() && !response.drag_started();
    response.on_hover_text(format!("{:.1} dB · double click to reset", *db));
    (old != *db, merge)
}

pub(super) fn step_pad(
    ui: &mut egui::Ui,
    active: bool,
    playing: bool,
    color: egui::Color32,
    compact: bool,
) -> egui::Response {
    let (r, response) = ui.allocate_exact_size(
        egui::vec2(
            if compact { 13.0 } else { 20.0 },
            if compact { 18.0 } else { 23.0 },
        ),
        egui::Sense::click(),
    );
    if ui.is_rect_visible(r) {
        let p = ui.painter();
        p.rect_filled(r, 3.0, color);
        p.rect_filled(
            egui::Rect::from_min_size(
                r.min + egui::vec2(2.0, 2.0),
                egui::vec2(r.width() - 4.0, 3.0),
            ),
            1.0,
            if active || playing {
                egui::Color32::GOLD
            } else {
                egui::Color32::from_gray(100)
            },
        );
        if response.hovered() {
            p.rect_stroke(
                r,
                3.0,
                egui::Stroke::new(1.0_f32, egui::Color32::LIGHT_GRAY),
                egui::StrokeKind::Inside,
            );
        }
    }
    response
}
