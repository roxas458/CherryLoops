use eframe::egui;

pub(crate) fn apply_theme(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style.visuals = egui::Visuals::dark();
    style.visuals.panel_fill = egui::Color32::from_rgb(30, 36, 39);
    style.visuals.window_fill = egui::Color32::from_rgb(43, 50, 53);
    style.visuals.widgets.inactive.bg_fill = egui::Color32::from_rgb(48, 56, 59);
    style.visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(67, 78, 81);
    style.visuals.selection.bg_fill = egui::Color32::from_rgb(174, 110, 49);
    style.visuals.extreme_bg_color = egui::Color32::from_rgb(15, 22, 24);
    style.visuals.widgets.active.bg_fill = egui::Color32::from_rgb(174, 110, 49);
    style.spacing.item_spacing = egui::vec2(3.0, 3.0);
    style.spacing.button_padding = egui::vec2(5.0, 2.0);
    ctx.set_style(style);
}

pub(crate) fn toolbar_icon(
    ui: &mut egui::Ui,
    kind: usize,
    active: bool,
    tip: &str,
) -> egui::Response {
    let (r, response) = ui.allocate_exact_size(egui::vec2(29.0, 29.0), egui::Sense::click());
    let p = ui.painter();
    let color = egui::Color32::from_gray(220);
    let s = egui::Stroke::new(1.5_f32, color);
    p.rect_filled(
        r,
        3.0,
        if active {
            egui::Color32::from_rgb(174, 110, 49)
        } else if response.hovered() {
            egui::Color32::from_gray(75)
        } else {
            egui::Color32::from_gray(48)
        },
    );
    let q = |x: f32, y: f32| r.min + egui::vec2(x, y);
    match kind {
        0 => {
            p.add(egui::Shape::convex_polygon(
                vec![q(10.0, 7.0), q(10.0, 22.0), q(22.0, 14.5)],
                color,
                egui::Stroke::NONE,
            ));
        }
        1 => {
            p.rect_filled(
                egui::Rect::from_min_max(q(9.0, 9.0), q(20.0, 20.0)),
                1.0,
                color,
            );
        }
        2 | 3 => {
            for i in 0..3 {
                let y = 8.0 + i as f32 * 6.0;
                p.line_segment([q(6.0, y), q(23.0, y)], s);
                if kind == 3 {
                    p.rect_filled(
                        egui::Rect::from_min_size(
                            q(8.0 + i as f32 * 5.0, y - 2.0),
                            egui::vec2(4.0, 4.0),
                        ),
                        0.0,
                        color,
                    );
                }
            }
        }
        4 => {
            for i in 0..4 {
                let x = 6.0 + i as f32 * 5.0;
                p.line_segment([q(x, 6.0), q(x, 23.0)], s);
            }
            p.line_segment([q(6.0, 23.0), q(21.0, 23.0)], s);
        }
        5 => {
            for i in 0..3 {
                let x = 8.0 + i as f32 * 6.0;
                let y = 9.0 + i as f32 * 4.0;
                p.line_segment([q(x, 5.0), q(x, 24.0)], s);
                p.rect_filled(
                    egui::Rect::from_center_size(q(x, y), egui::vec2(5.0, 4.0)),
                    1.0,
                    color,
                );
            }
        }
        _ => {
            p.add(egui::Shape::line(
                (0..21)
                    .map(|i| q(4.0 + i as f32, 14.0 + (i as f32 * 0.65).sin() * 7.0))
                    .collect(),
                s,
            ));
        }
    }
    response.on_hover_text(tip)
}

fn visible_range(
    origin: f32,
    width: f32,
    clip: egui::Rect,
    max: usize,
) -> std::ops::RangeInclusive<usize> {
    let first = ((clip.left() - origin) / width)
        .floor()
        .clamp(0.0, max as f32) as usize;
    let last = ((clip.right() - origin) / width)
        .ceil()
        .clamp(0.0, max as f32) as usize;
    first..=last
}
pub(crate) fn visible_bars(
    origin: f32,
    width: f32,
    clip: egui::Rect,
) -> std::ops::RangeInclusive<usize> {
    visible_range(origin, width, clip, 255)
}
pub(crate) fn visible_steps(
    origin: f32,
    width: f32,
    clip: egui::Rect,
) -> std::ops::RangeInclusive<usize> {
    visible_range(origin, width, clip, 4096)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scroll_culls_grid() {
        let clip = egui::Rect::from_min_max(egui::pos2(100.0, 0.0), egui::pos2(200.0, 100.0));
        assert_eq!(visible_steps(0.0, 10.0, clip), 10..=20);
        assert_eq!(visible_bars(0.0, 10.0, clip), 10..=20);
    }
}
