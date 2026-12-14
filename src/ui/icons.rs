use crate::ui::theme::CadPalette;
use eframe::egui::{self, Color32, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CadIcon {
    Select,
    NewSketch,
    Box3D,
    Cylinder3D,
    Sphere3D,
    Cone3D,
    Torus3D,
    Extrude3D,
    Line2D,
    Rect2D,
    Circle2D,
    Polyline2D,
    Dimension,
    NoteText,
    SectionCut,
    Measure,
    FitView,
    DrawingSheet,
    ExportDxf,
    ExportStl,
}

/// Draws a Fusion 360 / KOMPAS-3D Ribbon large command tile (custom crisp vector CAD icon + label underneath).
pub fn ribbon_tool_button(
    ui: &mut Ui,
    icon: CadIcon,
    label: &str,
    active: bool,
    tooltip: &str,
) -> Response {
    let desired = Vec2::new(66.0, 52.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let bg = if active {
            CadPalette::ACCENT_BLUE_DIM
        } else if resp.hovered() {
            CadPalette::BTN_HOVER
        } else {
            Color32::TRANSPARENT
        };
        let border = if active {
            Stroke::new(1.2, CadPalette::ACCENT_BLUE)
        } else if resp.hovered() {
            Stroke::new(1.0, CadPalette::BORDER)
        } else {
            Stroke::NONE
        };

        painter.rect(
            rect,
            egui::CornerRadius::same(4),
            bg,
            border,
            egui::StrokeKind::Inside,
        );

        let icon_rect = Rect::from_center_size(
            Pos2::new(rect.center().x, rect.min.y + 18.0),
            Vec2::splat(22.0),
        );
        draw_cad_icon(painter, icon_rect, icon, active || resp.hovered());

        painter.text(
            Pos2::new(rect.center().x, rect.max.y - 10.0),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(10.5),
            if active {
                Color32::WHITE
            } else {
                CadPalette::TEXT_PRIMARY
            },
        );
    }

    resp.on_hover_text(tooltip)
}

pub fn draw_cad_icon(painter: &egui::Painter, r: Rect, icon: CadIcon, bright: bool) {
    let stroke_main = Stroke::new(
        1.5,
        if bright {
            Color32::from_rgb(235, 240, 248)
        } else {
            Color32::from_rgb(192, 199, 210)
        },
    );
    let accent_blue = Color32::from_rgb(78, 166, 250);
    let accent_orange = CadPalette::ACCENT_ORANGE;
    let fill_soft = Color32::from_rgba_unmultiplied(78, 166, 250, 52);
    let c = r.center();

    match icon {
        CadIcon::Select => {
            let pts = vec![
                Pos2::new(c.x - 5.0, c.y - 8.0),
                Pos2::new(c.x - 5.0, c.y + 6.0),
                Pos2::new(c.x - 1.0, c.y + 2.5),
                Pos2::new(c.x + 2.5, c.y + 8.5),
                Pos2::new(c.x + 4.8, c.y + 7.2),
                Pos2::new(c.x + 1.5, c.y + 1.5),
                Pos2::new(c.x + 6.0, c.y + 1.5),
            ];
            painter.add(egui::Shape::convex_polygon(pts, fill_soft, stroke_main));
        }
        CadIcon::NewSketch => {
            let sq = Rect::from_center_size(Pos2::new(c.x - 1.0, c.y + 1.0), Vec2::splat(14.0));
            painter.rect(
                sq,
                egui::CornerRadius::ZERO,
                fill_soft,
                Stroke::new(1.4, CadPalette::ACCENT_GREEN),
                egui::StrokeKind::Inside,
            );
            // "+" badge top-right
            let pc = Pos2::new(c.x + 7.0, c.y - 7.0);
            painter.line_segment([Pos2::new(pc.x - 3.5, pc.y), Pos2::new(pc.x + 3.5, pc.y)], Stroke::new(1.6, accent_orange));
            painter.line_segment([Pos2::new(pc.x, pc.y - 3.5), Pos2::new(pc.x, pc.y + 3.5)], Stroke::new(1.6, accent_orange));
        }
        CadIcon::Box3D => {
            // Isometric 3D cube
            let top = vec![
                Pos2::new(c.x, c.y - 9.0),
                Pos2::new(c.x + 8.5, c.y - 4.5),
                Pos2::new(c.x, c.y),
                Pos2::new(c.x - 8.5, c.y - 4.5),
            ];
            let left = vec![
                Pos2::new(c.x - 8.5, c.y - 4.5),
                Pos2::new(c.x, c.y),
                Pos2::new(c.x, c.y + 9.0),
                Pos2::new(c.x - 8.5, c.y + 4.5),
            ];
            let right = vec![
                Pos2::new(c.x, c.y),
                Pos2::new(c.x + 8.5, c.y - 4.5),
                Pos2::new(c.x + 8.5, c.y + 4.5),
                Pos2::new(c.x, c.y + 9.0),
            ];
            painter.add(egui::Shape::convex_polygon(top, Color32::from_rgba_unmultiplied(130, 185, 245, 95), stroke_main));
            painter.add(egui::Shape::convex_polygon(left, Color32::from_rgba_unmultiplied(90, 130, 180, 95), stroke_main));
            painter.add(egui::Shape::convex_polygon(right, Color32::from_rgba_unmultiplied(60, 95, 140, 95), stroke_main));
        }
        CadIcon::Cylinder3D => {
            let body = Rect::from_min_max(Pos2::new(c.x - 7.0, c.y - 5.0), Pos2::new(c.x + 7.0, c.y + 6.0));
            painter.rect_filled(body, 0.0, fill_soft);
            painter.circle(Pos2::new(c.x, c.y - 5.0), 7.0, Color32::TRANSPARENT, Stroke::NONE);
            // Top & bottom ellipse approximations
            draw_ellipse(painter, Pos2::new(c.x, c.y - 5.0), Vec2::new(7.0, 3.0), stroke_main, Some(Color32::from_rgba_unmultiplied(120, 180, 245, 90)));
            draw_ellipse(painter, Pos2::new(c.x, c.y + 6.0), Vec2::new(7.0, 3.0), stroke_main, None);
            painter.line_segment([Pos2::new(c.x - 7.0, c.y - 5.0), Pos2::new(c.x - 7.0, c.y + 6.0)], stroke_main);
            painter.line_segment([Pos2::new(c.x + 7.0, c.y - 5.0), Pos2::new(c.x + 7.0, c.y + 6.0)], stroke_main);
        }
        CadIcon::Sphere3D => {
            painter.circle(c, 8.5, fill_soft, stroke_main);
            draw_ellipse(painter, c, Vec2::new(8.5, 3.2), Stroke::new(1.0, accent_blue), None);
        }
        CadIcon::Cone3D => {
            let apex = Pos2::new(c.x, c.y - 8.5);
            let bl = Pos2::new(c.x - 7.5, c.y + 6.0);
            let br = Pos2::new(c.x + 7.5, c.y + 6.0);
            painter.add(egui::Shape::convex_polygon(vec![apex, br, bl], fill_soft, Stroke::NONE));
            draw_ellipse(painter, Pos2::new(c.x, c.y + 6.0), Vec2::new(7.5, 2.8), stroke_main, None);
            painter.line_segment([apex, bl], stroke_main);
            painter.line_segment([apex, br], stroke_main);
        }
        CadIcon::Torus3D => {
            draw_ellipse(painter, c, Vec2::new(9.0, 5.5), stroke_main, Some(fill_soft));
            draw_ellipse(painter, c, Vec2::new(4.0, 2.2), stroke_main, Some(CadPalette::RIBBON_BG));
        }
        CadIcon::Extrude3D => {
            // Base orange profile + extruded blue prism + upward arrow
            let base = vec![
                Pos2::new(c.x - 7.5, c.y + 5.5),
                Pos2::new(c.x + 1.5, c.y + 8.5),
                Pos2::new(c.x + 7.5, c.y + 4.5),
                Pos2::new(c.x - 1.5, c.y + 1.5),
            ];
            painter.add(egui::Shape::convex_polygon(base, Color32::from_rgba_unmultiplied(240, 140, 42, 85), Stroke::new(1.3, accent_orange)));
            painter.line_segment([Pos2::new(c.x, c.y + 3.0), Pos2::new(c.x, c.y - 8.0)], Stroke::new(2.0, accent_blue));
            painter.line_segment([Pos2::new(c.x, c.y - 8.0), Pos2::new(c.x - 3.5, c.y - 4.0)], Stroke::new(1.8, accent_blue));
            painter.line_segment([Pos2::new(c.x, c.y - 8.0), Pos2::new(c.x + 3.5, c.y - 4.0)], Stroke::new(1.8, accent_blue));
        }
        CadIcon::Line2D => {
            let a = Pos2::new(c.x - 7.0, c.y + 6.5);
            let b = Pos2::new(c.x + 7.0, c.y - 6.5);
            painter.line_segment([a, b], Stroke::new(1.8, accent_blue));
            painter.circle_filled(a, 2.4, accent_orange);
            painter.circle_filled(b, 2.4, accent_orange);
        }
        CadIcon::Rect2D => {
            let rr = Rect::from_min_max(Pos2::new(c.x - 7.5, c.y - 5.5), Pos2::new(c.x + 7.5, c.y + 5.5));
            painter.rect(rr, egui::CornerRadius::ZERO, fill_soft, Stroke::new(1.6, accent_blue), egui::StrokeKind::Inside);
            painter.circle_filled(rr.min, 2.2, accent_orange);
            painter.circle_filled(rr.max, 2.2, accent_orange);
        }
        CadIcon::Circle2D => {
            painter.circle(c, 7.5, fill_soft, Stroke::new(1.6, accent_blue));
            painter.circle_filled(c, 2.0, accent_orange);
        }
        CadIcon::Polyline2D => {
            let pts = [
                Pos2::new(c.x - 8.0, c.y + 6.0),
                Pos2::new(c.x - 2.5, c.y - 6.0),
                Pos2::new(c.x + 3.5, c.y + 3.0),
                Pos2::new(c.x + 8.0, c.y - 5.5),
            ];
            for w in pts.windows(2) {
                painter.line_segment([w[0], w[1]], Stroke::new(1.6, accent_blue));
            }
            for p in pts {
                painter.circle_filled(p, 2.0, accent_orange);
            }
        }
        CadIcon::Dimension => {
            let y = c.y - 2.0;
            painter.line_segment([Pos2::new(c.x - 8.0, y + 8.0), Pos2::new(c.x - 8.0, y - 4.0)], stroke_main);
            painter.line_segment([Pos2::new(c.x + 8.0, y + 8.0), Pos2::new(c.x + 8.0, y - 4.0)], stroke_main);
            painter.line_segment([Pos2::new(c.x - 7.5, y), Pos2::new(c.x + 7.5, y)], Stroke::new(1.6, accent_orange));
            painter.line_segment([Pos2::new(c.x - 7.5, y), Pos2::new(c.x - 4.5, y - 2.2)], Stroke::new(1.5, accent_orange));
            painter.line_segment([Pos2::new(c.x - 7.5, y), Pos2::new(c.x - 4.5, y + 2.2)], Stroke::new(1.5, accent_orange));
            painter.line_segment([Pos2::new(c.x + 7.5, y), Pos2::new(c.x + 4.5, y - 2.2)], Stroke::new(1.5, accent_orange));
            painter.line_segment([Pos2::new(c.x + 7.5, y), Pos2::new(c.x + 4.5, y + 2.2)], Stroke::new(1.5, accent_orange));
        }
        CadIcon::NoteText => {
            painter.text(c, egui::Align2::CENTER_CENTER, "Аа", egui::FontId::proportional(14.0), accent_blue);
        }
        CadIcon::SectionCut => {
            let rr = Rect::from_center_size(c, Vec2::new(13.0, 12.0));
            painter.rect_stroke(rr, egui::CornerRadius::ZERO, stroke_main, egui::StrokeKind::Inside);
            painter.line_segment([Pos2::new(c.x, c.y - 9.0), Pos2::new(c.x, c.y + 9.0)], Stroke::new(1.8, accent_orange));
        }
        CadIcon::Measure => {
            let rr = Rect::from_center_size(c, Vec2::new(16.0, 7.0));
            painter.rect(rr, egui::CornerRadius::same(1), fill_soft, stroke_main, egui::StrokeKind::Inside);
            for dx in [-5.0, -1.5, 2.0, 5.5] {
                painter.line_segment([Pos2::new(c.x + dx, rr.min.y), Pos2::new(c.x + dx, rr.min.y + 3.5)], stroke_main);
            }
        }
        CadIcon::FitView => {
            let s = 7.5;
            for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let corner = Pos2::new(c.x + sx * s, c.y + sy * s);
                painter.line_segment([corner, Pos2::new(corner.x - sx * 4.0, corner.y)], stroke_main);
                painter.line_segment([corner, Pos2::new(corner.x, corner.y - sy * 4.0)], stroke_main);
            }
            painter.circle_filled(c, 2.2, accent_blue);
        }
        CadIcon::DrawingSheet => {
            let sheet = Rect::from_center_size(c, Vec2::new(16.0, 13.0));
            painter.rect(sheet, egui::CornerRadius::same(1), fill_soft, stroke_main, egui::StrokeKind::Inside);
            let stamp = Rect::from_min_max(Pos2::new(sheet.max.x - 7.5, sheet.max.y - 4.5), sheet.max);
            painter.rect_stroke(stamp, egui::CornerRadius::ZERO, Stroke::new(1.2, accent_orange), egui::StrokeKind::Inside);
        }
        CadIcon::ExportDxf | CadIcon::ExportStl => {
            let txt = if icon == CadIcon::ExportDxf { "DXF" } else { "STL" };
            let box_r = Rect::from_center_size(c, Vec2::new(22.0, 14.0));
            painter.rect(box_r, egui::CornerRadius::same(2), fill_soft, Stroke::new(1.2, accent_blue), egui::StrokeKind::Inside);
            painter.text(c, egui::Align2::CENTER_CENTER, txt, egui::FontId::monospace(8.5), Color32::WHITE);
        }
    }
}

fn draw_ellipse(
    painter: &egui::Painter,
    center: Pos2,
    radii: Vec2,
    stroke: Stroke,
    fill: Option<Color32>,
) {
    let n = 24;
    let pts: Vec<Pos2> = (0..n)
        .map(|i| {
            let a = (i as f32 / n as f32) * std::f32::consts::TAU;
            Pos2::new(center.x + radii.x * a.cos(), center.y + radii.y * a.sin())
        })
        .collect();
    if let Some(f) = fill {
        painter.add(egui::Shape::convex_polygon(pts.clone(), f, Stroke::NONE));
    }
    painter.add(egui::Shape::closed_line(pts, stroke));
}
