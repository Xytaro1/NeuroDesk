use crate::cad::camera::{Camera3D, ProjectionMode, StandardView};
use crate::ui::theme::CadPalette;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Sense, Stroke, Ui,
};
use glam::{Vec2, Vec3};

pub enum ViewCubeAction {
    None,
    SelectView(StandardView),
    OrbitDelta(Vec2),
    ToggleProjection,
}

/// Interactive 3D ViewCube (top-right of 3D viewport) modeled after Autodesk Fusion 360 / AutoCAD.
pub fn draw_view_cube(ui: &mut Ui, viewport_rect: Rect, camera: &Camera3D) -> ViewCubeAction {
    let mut action = ViewCubeAction::None;

    let cube_box_size = 112.0;
    let margin = 14.0;
    let cube_rect = Rect::from_min_size(
        Pos2::new(
            viewport_rect.max.x - cube_box_size - margin,
            viewport_rect.min.y + margin + 20.0,
        ),
        egui::vec2(cube_box_size, cube_box_size),
    );

    // Home button (⌂) top-left of ViewCube + Projection mode pill below ViewCube
    let home_rect = Rect::from_min_size(
        Pos2::new(cube_rect.min.x - 2.0, viewport_rect.min.y + margin - 2.0),
        egui::vec2(26.0, 22.0),
    );
    let home_resp = ui.allocate_rect(home_rect, Sense::click());
    if home_resp.clicked() {
        action = ViewCubeAction::SelectView(StandardView::Isometric);
    }

    let proj_rect = Rect::from_min_size(
        Pos2::new(cube_rect.min.x + 6.0, cube_rect.max.y + 4.0),
        egui::vec2(cube_box_size - 12.0, 20.0),
    );
    let proj_resp = ui.allocate_rect(proj_rect, Sense::click());
    if proj_resp.clicked() {
        action = ViewCubeAction::ToggleProjection;
    }

    let cube_resp = ui.allocate_rect(cube_rect, Sense::click_and_drag());
    if cube_resp.dragged() {
        let d = cube_resp.drag_delta();
        action = ViewCubeAction::OrbitDelta(Vec2::new(d.x, d.y));
    }

    let painter = ui.painter_at(viewport_rect);

    // Draw Home button
    painter.rect(
        home_rect,
        CornerRadius::same(4),
        if home_resp.hovered() {
            CadPalette::BTN_HOVER
        } else {
            Color32::from_rgba_unmultiplied(37, 40, 46, 210)
        },
        Stroke::new(1.0, CadPalette::BORDER),
        egui::StrokeKind::Inside,
    );
    painter.text(
        home_rect.center(),
        Align2::CENTER_CENTER,
        "⌂",
        FontId::proportional(14.0),
        Color32::WHITE,
    );
    home_resp.on_hover_text("Домой — Изометрический вид");

    // Draw Projection toggle pill
    let proj_txt = match camera.projection {
        ProjectionMode::Perspective => "Перспектива ▾",
        ProjectionMode::Orthographic => "Ортогональная ▾",
    };
    painter.rect(
        proj_rect,
        CornerRadius::same(4),
        if proj_resp.hovered() {
            CadPalette::BTN_HOVER
        } else {
            Color32::from_rgba_unmultiplied(34, 37, 43, 210)
        },
        Stroke::new(1.0, CadPalette::BORDER),
        egui::StrokeKind::Inside,
    );
    painter.text(
        proj_rect.center(),
        Align2::CENTER_CENTER,
        proj_txt,
        FontId::proportional(10.0),
        CadPalette::TEXT_MUTED,
    );

    // Build rotated 3D ViewCube faces using camera basis
    let forward = camera.forward();
    let (right, up) = camera.right_and_up();
    let center_2d = cube_rect.center();
    let half = 27.5_f32;

    let project_local = |p: Vec3| -> (Pos2, f32) {
        let x = p.dot(right);
        let y = p.dot(up);
        let depth = p.dot(forward); // smaller (more negative) = closer to camera
        (Pos2::new(center_2d.x + x, center_2d.y - y), depth)
    };

    // Draw subtle compass ring underneath on Z=-half
    let compass_r = 46.0_f32;
    let ring_pts: Vec<Pos2> = (0..36)
        .map(|i| {
            let a = (i as f32 / 36.0) * std::f32::consts::TAU;
            let wp = Vec3::new(a.cos() * compass_r, a.sin() * compass_r, -half * 0.95);
            project_local(wp).0
        })
        .collect();
    painter.add(egui::Shape::closed_line(
        ring_pts,
        Stroke::new(1.2, Color32::from_rgba_unmultiplied(135, 145, 160, 110)),
    ));

    struct CubeFace {
        view: StandardView,
        label: &'static str,
        normal: Vec3,
        corners: [Vec3; 4],
        base_shade: u8,
    }

    let h = half;
    let faces = [
        CubeFace {
            view: StandardView::Top,
            label: "СВЕРХУ",
            normal: Vec3::Z,
            corners: [
                Vec3::new(-h, -h, h),
                Vec3::new(h, -h, h),
                Vec3::new(h, h, h),
                Vec3::new(-h, h, h),
            ],
            base_shade: 96,
        },
        CubeFace {
            view: StandardView::Bottom,
            label: "СНИЗУ",
            normal: Vec3::NEG_Z,
            corners: [
                Vec3::new(-h, h, -h),
                Vec3::new(h, h, -h),
                Vec3::new(h, -h, -h),
                Vec3::new(-h, -h, -h),
            ],
            base_shade: 56,
        },
        CubeFace {
            view: StandardView::Front,
            label: "СПЕРЕДИ",
            normal: Vec3::NEG_Y,
            corners: [
                Vec3::new(-h, -h, -h),
                Vec3::new(h, -h, -h),
                Vec3::new(h, -h, h),
                Vec3::new(-h, -h, h),
            ],
            base_shade: 82,
        },
        CubeFace {
            view: StandardView::Back,
            label: "СЗАДИ",
            normal: Vec3::Y,
            corners: [
                Vec3::new(h, h, -h),
                Vec3::new(-h, h, -h),
                Vec3::new(-h, h, h),
                Vec3::new(h, h, h),
            ],
            base_shade: 74,
        },
        CubeFace {
            view: StandardView::Right,
            label: "СПРАВА",
            normal: Vec3::X,
            corners: [
                Vec3::new(h, -h, -h),
                Vec3::new(h, h, -h),
                Vec3::new(h, h, h),
                Vec3::new(h, -h, h),
            ],
            base_shade: 70,
        },
        CubeFace {
            view: StandardView::Left,
            label: "СЛЕВА",
            normal: Vec3::NEG_X,
            corners: [
                Vec3::new(-h, h, -h),
                Vec3::new(-h, -h, -h),
                Vec3::new(-h, -h, h),
                Vec3::new(-h, h, h),
            ],
            base_shade: 66,
        },
    ];

    // Collect visible front-facing faces (normal facing toward eye, i.e., dot(normal, -forward) > 0)
    let eye_dir = -forward;
    let mut visible_faces: Vec<(&CubeFace, [Pos2; 4], f32)> = faces
        .iter()
        .filter_map(|f| {
            let facing = f.normal.dot(eye_dir);
            if facing <= 0.02 {
                return None;
            }
            let mut pts = [Pos2::ZERO; 4];
            let mut avg_d = 0.0;
            for (i, c3) in f.corners.iter().enumerate() {
                let (p2, d) = project_local(*c3);
                pts[i] = p2;
                avg_d += d;
            }
            Some((f, pts, avg_d * 0.25))
        })
        .collect();

    // Painter's sort: farthest first (largest depth along forward)
    visible_faces.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));

    let pointer_pos = ui.ctx().pointer_hover_pos();
    let mut hovered_view: Option<StandardView> = None;
    for (f, pts, _) in visible_faces.iter().rev() {
        if let Some(mp) = pointer_pos
            && point_in_quad(mp, pts)
        {
            hovered_view = Some(f.view);
            break;
        }
    }

    if cube_resp.clicked()
        && let Some(hv) = hovered_view
    {
        action = ViewCubeAction::SelectView(hv);
    }

    for (f, pts, _) in &visible_faces {
        let is_hov = hovered_view == Some(f.view);
        let fill = if is_hov {
            CadPalette::ACCENT_BLUE
        } else {
            let s = f.base_shade;
            Color32::from_rgba_unmultiplied(s, s + 5, s + 12, 232)
        };
        painter.add(egui::Shape::convex_polygon(
            pts.to_vec(),
            fill,
            Stroke::new(1.2, Color32::from_rgb(150, 158, 172)),
        ));

        let face_center = Pos2::new(
            (pts[0].x + pts[1].x + pts[2].x + pts[3].x) * 0.25,
            (pts[0].y + pts[1].y + pts[2].y + pts[3].y) * 0.25,
        );
        if f.normal.dot(eye_dir) > 0.34 {
            painter.text(
                face_center,
                Align2::CENTER_CENTER,
                f.label,
                FontId::proportional(8.8),
                Color32::WHITE,
            );
        }
    }

    // Mini RGB axis indicator on ViewCube corner (-h, -h, -h)
    let origin_corner = Vec3::new(-h, -h, -h);
    let p_o = project_local(origin_corner).0;
    let p_x = project_local(origin_corner + Vec3::X * 20.0).0;
    let p_y = project_local(origin_corner + Vec3::Y * 20.0).0;
    let p_z = project_local(origin_corner + Vec3::Z * 20.0).0;
    painter.line_segment([p_o, p_x], Stroke::new(2.0, CadPalette::AXIS_X));
    painter.line_segment([p_o, p_y], Stroke::new(2.0, CadPalette::AXIS_Y));
    painter.line_segment([p_o, p_z], Stroke::new(2.0, CadPalette::AXIS_Z));

    action
}

/// Draws a 3D XYZ translation triad gizmo at `origin_world` and returns hovered axis `0=X, 1=Y, 2=Z`.
pub fn draw_transform_gizmo(
    painter: &Painter,
    camera: &Camera3D,
    vp_min: Vec2,
    vp_size: Vec2,
    origin_world: Vec3,
    cursor_pos: Option<Pos2>,
    active_axis: Option<usize>,
) -> Option<usize> {
    let Some(o2) = camera.project_point(origin_world, vp_min, vp_size) else {
        return None;
    };
    let gizmo_world_len = (camera.distance * 0.16).clamp(15.0, 160.0);
    let axes = [
        (0_usize, Vec3::X, CadPalette::AXIS_X, "X"),
        (1_usize, Vec3::Y, CadPalette::AXIS_Y, "Y"),
        (2_usize, Vec3::Z, CadPalette::AXIS_Z, "Z"),
    ];

    let mut hovered = None;
    let o_pos = Pos2::new(o2.x, o2.y);

    for (idx, dir, col, lbl) in axes {
        let tip_world = origin_world + dir * gizmo_world_len;
        let Some(t2) = camera.project_point(tip_world, vp_min, vp_size) else {
            continue;
        };
        let t_pos = Pos2::new(t2.x, t2.y);

        let is_near = cursor_pos.is_some_and(|cp| dist_to_segment(cp, o_pos, t_pos) < 9.0);
        if is_near && active_axis.is_none() {
            hovered = Some(idx);
        }
        let highlighted = active_axis == Some(idx) || hovered == Some(idx);
        let draw_col = if highlighted {
            Color32::from_rgb(255, 220, 90)
        } else {
            col
        };
        let width = if highlighted { 3.4 } else { 2.4 };

        painter.line_segment([o_pos, t_pos], Stroke::new(width, draw_col));

        // Arrowhead
        let seg = t_pos - o_pos;
        let len = seg.length();
        if len > 8.0 {
            let u = seg / len;
            let n = egui::vec2(-u.y, u.x);
            let head = vec![
                t_pos,
                t_pos - u * 10.0 + n * 4.2,
                t_pos - u * 10.0 - n * 4.2,
            ];
            painter.add(egui::Shape::convex_polygon(head, draw_col, Stroke::NONE));
            painter.text(
                t_pos + u * 10.0,
                Align2::CENTER_CENTER,
                lbl,
                FontId::monospace(11.0),
                draw_col,
            );
        }
    }
    painter.circle_filled(o_pos, 4.0, Color32::WHITE);
    hovered
}

fn dist_to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let len2 = ab.length_sq();
    if len2 < 1e-4 {
        return p.distance(a);
    }
    let t = ((p - a).dot(ab) / len2).clamp(0.0, 1.0);
    let proj = a + ab * t;
    p.distance(proj)
}

fn point_in_quad(p: Pos2, q: &[Pos2; 4]) -> bool {
    // Check consistent sign of 2D cross products around convex quad (works for CW or CCW)
    let mut pos = 0;
    let mut neg = 0;
    for i in 0..4 {
        let a = q[i];
        let b = q[(i + 1) % 4];
        let cross = (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
        if cross > 0.0 {
            pos += 1;
        } else if cross < 0.0 {
            neg += 1;
        }
    }
    pos == 0 || neg == 0
}
