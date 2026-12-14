use crate::cad::drawing::{DrawingEntity2D, DrawingSheet};
use crate::cad::mesh::GeneratedMesh;
use crate::ui::theme::CadPalette;
use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Stroke, Ui,
};
use glam::Vec2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Draft2DTool {
    Select,
    Line,
    Centerline,
    Circle,
    Rectangle,
    LinearDim,
    Note,
}

impl Draft2DTool {
    pub fn label_ru(self) -> &'static str {
        match self {
            Self::Select => "Выбор",
            Self::Line => "Отрезок (Основная)",
            Self::Centerline => "Осевая линия",
            Self::Circle => "Окружность",
            Self::Rectangle => "Прямоугольник",
            Self::LinearDim => "Линейный размер",
            Self::Note => "Тех. текст",
        }
    }
}

pub struct Draft2DInteractionState {
    pub tool: Draft2DTool,
    pub pending_start_mm: Option<Vec2>,
    pub pending_dim_pair: Option<(Vec2, Vec2)>,
    pub cursor_sheet_mm: Vec2,
    pub note_buffer: String,
}

impl Default for Draft2DInteractionState {
    fn default() -> Self {
        Self {
            tool: Draft2DTool::Select,
            pending_start_mm: None,
            pending_dim_pair: None,
            cursor_sheet_mm: Vec2::ZERO,
            note_buffer: "Техническое указание".to_string(),
        }
    }
}

/// Renders the interactive KOMPAS-3D / AutoCAD 2D GOST ESKD Technical Drawing Sheet!
/// Returns `true` if a drawing entity was added/mutated (for undo tracking).
pub fn render_drawing_workspace(
    ui: &mut Ui,
    sheet: &mut DrawingSheet,
    meshes: &[(u64, GeneratedMesh)],
    total_mass_g: f64,
    draft_state: &mut Draft2DInteractionState,
) -> bool {
    let mut mutated = false;
    let avail = ui.available_rect_before_wrap();
    let resp = ui.allocate_rect(avail, Sense::click_and_drag());
    let painter = ui.painter_at(avail);

    // Outer CAD dark grey workspace surround (#1C1F24)
    painter.rect_filled(avail, 0.0, Color32::from_rgb(28, 31, 36));

    let zoom = sheet.zoom_px_per_mm.clamp(0.35, 30.0);
    let vp_center = avail.center();

    // Sheet mm (0,0 = bottom-left, +X right, +Y up) <-> Screen Pos2
    let to_screen = |mm: Vec2, pan_v: Vec2, z: f32| -> Pos2 {
        Pos2::new(
            vp_center.x + (mm.x - pan_v.x) * z,
            vp_center.y - (mm.y - pan_v.y) * z,
        )
    };
    let to_sheet_mm = |sp: Pos2, pan_v: Vec2, z: f32| -> Vec2 {
        Vec2::new(
            pan_v.x + (sp.x - vp_center.x) / z,
            pan_v.y - (sp.y - vp_center.y) / z,
        )
    };

    // Pan with Middle Mouse Button OR Right Mouse Button drag (and Space+LMB)
    let space_down = ui.input(|i| i.key_down(egui::Key::Space));
    if resp.dragged_by(egui::PointerButton::Middle)
        || resp.dragged_by(egui::PointerButton::Secondary)
        || (space_down && resp.dragged_by(egui::PointerButton::Primary))
    {
        let delta = resp.drag_delta();
        sheet.pan_mm[0] -= delta.x / zoom;
        sheet.pan_mm[1] += delta.y / zoom;
    }

    // Double-click MMB or press F to Fit Sheet
    if resp.double_clicked_by(egui::PointerButton::Middle) {
        fit_sheet_to_rect(sheet, avail);
    }

    // Zoom toward cursor with scroll wheel
    if resp.hovered() {
        let scroll = ui.input(|i| {
            let smooth = i.smooth_scroll_delta.y;
            let pinch = (i.zoom_delta() - 1.0) * 320.0;
            smooth + pinch
        });
        if scroll.abs() > 0.1 {
            let old_z = sheet.zoom_px_per_mm;
            let factor = (scroll * 0.0022).exp().clamp(0.5, 2.0);
            let new_z = (old_z * factor).clamp(0.4, 28.0);
            if let Some(cp) = ui.ctx().pointer_hover_pos() {
                let before = to_sheet_mm(cp, Vec2::from_array(sheet.pan_mm), old_z);
                let after = to_sheet_mm(cp, Vec2::from_array(sheet.pan_mm), new_z);
                let diff = before - after;
                sheet.pan_mm[0] += diff.x;
                sheet.pan_mm[1] += diff.y;
            }
            sheet.zoom_px_per_mm = new_z;
        }
    }

    let zoom = sheet.zoom_px_per_mm;
    let pan = Vec2::from_array(sheet.pan_mm);

    // Compute associative 3D projections
    let mesh_refs: Vec<&GeneratedMesh> = meshes.iter().map(|(_, m)| m).collect();
    let views = sheet.build_associative_views(&mesh_refs);

    // Snap cursor in 2D sheet mm (5mm grid + projected view endpoints!)
    if let Some(cp) = resp.hover_pos() {
        let raw_mm = to_sheet_mm(cp, pan, zoom);
        let mut snapped = Vec2::new((raw_mm.x / 2.5).round() * 2.5, (raw_mm.y / 2.5).round() * 2.5);
        let tol_mm = 7.0 / zoom;
        let mut best_d = tol_mm;
        for v in &views {
            for seg in &v.segments {
                for pt in seg {
                    let d = pt.distance(raw_mm);
                    if d < best_d {
                        best_d = d;
                        snapped = *pt;
                    }
                }
            }
        }
        if ui.input(|i| i.modifiers.shift)
            && let Some(st) = draft_state.pending_start_mm
        {
            let dv = snapped - st;
            if dv.x.abs() >= dv.y.abs() {
                snapped.y = st.y;
            } else {
                snapped.x = st.x;
            }
        }
        draft_state.cursor_sheet_mm = snapped;
    }

    // Colors for Dark AutoCAD/Dark-Kompas Sheet vs Classic White GOST Sheet
    let (paper_bg, main_line, thin_line, center_col, dim_col, text_col, grid_dot) =
        if sheet.dark_paper {
            (
                Color32::from_rgb(23, 26, 31),
                Color32::from_rgb(232, 237, 245),
                Color32::from_rgb(154, 164, 180),
                Color32::from_rgb(235, 98, 88),
                Color32::from_rgb(92, 182, 255),
                Color32::from_rgb(225, 232, 242),
                Color32::from_rgba_unmultiplied(72, 80, 94, 80),
            )
        } else {
            (
                Color32::from_rgb(246, 247, 249),
                Color32::from_rgb(20, 24, 30),
                Color32::from_rgb(65, 72, 84),
                Color32::from_rgb(195, 42, 42),
                Color32::from_rgb(18, 78, 165),
                Color32::from_rgb(18, 22, 28),
                Color32::from_rgba_unmultiplied(180, 186, 198, 110),
            )
        };

    let sheet_sz = sheet.format.size_mm();
    let p_bl = to_screen(Vec2::ZERO, pan, zoom);
    let p_tr = to_screen(sheet_sz, pan, zoom);
    let sheet_rect = Rect::from_min_max(
        Pos2::new(p_bl.x, p_tr.y),
        Pos2::new(p_tr.x, p_bl.y),
    );

    // Drop shadow + Paper sheet
    painter.rect_filled(
        sheet_rect.translate(egui::vec2(5.0, 6.0)),
        2.0,
        Color32::from_rgba_unmultiplied(0, 0, 0, 115),
    );
    painter.rect(
        sheet_rect,
        egui::CornerRadius::ZERO,
        paper_bg,
        Stroke::new(1.0, thin_line),
        egui::StrokeKind::Outside,
    );

    // Subtle 10mm drafting grid inside sheet
    if zoom >= 1.1 {
        let mut gx = 20.0;
        while gx < sheet_sz.x - 5.0 {
            let x = to_screen(Vec2::new(gx, 0.0), pan, zoom).x;
            let y0 = to_screen(Vec2::new(0.0, sheet_sz.y - 5.0), pan, zoom).y;
            let y1 = to_screen(Vec2::new(0.0, 5.0), pan, zoom).y;
            painter.line_segment([Pos2::new(x, y0), Pos2::new(x, y1)], Stroke::new(0.5, grid_dot));
            gx += 20.0;
        }
        let mut gy = 25.0;
        while gy < sheet_sz.y - 5.0 {
            let y = to_screen(Vec2::new(0.0, gy), pan, zoom).y;
            let x0 = to_screen(Vec2::new(20.0, 0.0), pan, zoom).x;
            let x1 = to_screen(Vec2::new(sheet_sz.x - 5.0, 0.0), pan, zoom).x;
            painter.line_segment([Pos2::new(x0, y), Pos2::new(x1, y)], Stroke::new(0.5, grid_dot));
            gy += 20.0;
        }
    }

    // GOST 2.104-2006 Inner Frame (20mm left binding margin, 5mm top/right/bottom)
    let frame_min_mm = Vec2::new(20.0, 5.0);
    let frame_max_mm = Vec2::new(sheet_sz.x - 5.0, sheet_sz.y - 5.0);
    let frame_rect = Rect::from_min_max(
        to_screen(Vec2::new(frame_min_mm.x, frame_max_mm.y), pan, zoom),
        to_screen(Vec2::new(frame_max_mm.x, frame_min_mm.y), pan, zoom),
    );
    let thick_w = (0.75 * zoom).clamp(1.3, 2.8);
    let thin_w = (0.32 * zoom).clamp(0.8, 1.5);
    painter.rect_stroke(
        frame_rect,
        egui::CornerRadius::ZERO,
        Stroke::new(thick_w, main_line),
        egui::StrokeKind::Inside,
    );

    // Authentic GOST 2.104-2006 Form 1 Engineering Title Block (185x55 mm at bottom-right)
    draw_gost_title_block(
        &painter,
        sheet,
        total_mass_g,
        frame_max_mm.x,
        frame_min_mm.y,
        &|mm| to_screen(mm, pan, zoom),
        zoom,
        Stroke::new(thick_w, main_line),
        Stroke::new(thin_w, thin_line),
        text_col,
    );

    // Draw Associative 3D Projected Views + Dash-Dot Centerlines + Auto Overall Dimensions
    for (v_idx, view) in views.iter().enumerate() {
        // Centerlines (GOST dash-dot thin line)
        for cl in &view.centerlines {
            draw_dash_dot_line(
                &painter,
                to_screen(cl[0], pan, zoom),
                to_screen(cl[1], pan, zoom),
                Stroke::new(thin_w, center_col),
            );
        }
        // Main visible contour edges (GOST solid thick line)
        for seg in &view.segments {
            painter.line_segment(
                [to_screen(seg[0], pan, zoom), to_screen(seg[1], pan, zoom)],
                Stroke::new(thick_w * 0.92, main_line),
            );
        }
        // View title label above view
        if zoom >= 0.9 {
            let label_pos = to_screen(
                Vec2::new(view.center_on_sheet.x, view.max_2d.y + 11.0),
                pan,
                zoom,
            );
            painter.text(
                label_pos,
                Align2::CENTER_BOTTOM,
                view.title,
                FontId::proportional((4.2 * zoom).clamp(9.0, 15.0)),
                thin_line,
            );
        }

        // Auto overall GOST dimensions on Front & Top views
        if sheet.show_auto_dimensions && view.raw_span_mm.length() > 1.0 && v_idx < 2 {
            // Horizontal width dimension below view
            draw_gost_linear_dimension(
                &painter,
                Vec2::new(view.min_2d.x, view.min_2d.y),
                Vec2::new(view.max_2d.x, view.min_2d.y),
                -10.0,
                "",
                view.raw_span_mm.x,
                &|mm| to_screen(mm, pan, zoom),
                zoom,
                dim_col,
            );
            // Vertical height/depth dimension to the left of view
            draw_gost_linear_dimension(
                &painter,
                Vec2::new(view.min_2d.x, view.min_2d.y),
                Vec2::new(view.min_2d.x, view.max_2d.y),
                10.0,
                "",
                view.raw_span_mm.y,
                &|mm| to_screen(mm, pan, zoom),
                zoom,
                dim_col,
            );
        }
    }

    // Draw User 2D Drafting Entities
    for ent in &sheet.entities {
        match ent {
            DrawingEntity2D::Line {
                start,
                end,
                centerline,
            } => {
                let a = to_screen(Vec2::from_array(*start), pan, zoom);
                let b = to_screen(Vec2::from_array(*end), pan, zoom);
                if *centerline {
                    draw_dash_dot_line(&painter, a, b, Stroke::new(thin_w, center_col));
                } else {
                    painter.line_segment([a, b], Stroke::new(thick_w, main_line));
                }
            }
            DrawingEntity2D::Circle { center, radius } => {
                let c = to_screen(Vec2::from_array(*center), pan, zoom);
                painter.circle_stroke(c, *radius * zoom, Stroke::new(thick_w, main_line));
            }
            DrawingEntity2D::Rectangle { min, max } => {
                let mn = Vec2::from_array(*min);
                let mx = Vec2::from_array(*max);
                let r = Rect::from_min_max(
                    to_screen(Vec2::new(mn.x, mx.y), pan, zoom),
                    to_screen(Vec2::new(mx.x, mn.y), pan, zoom),
                );
                painter.rect_stroke(
                    r,
                    egui::CornerRadius::ZERO,
                    Stroke::new(thick_w, main_line),
                    egui::StrokeKind::Inside,
                );
            }
            DrawingEntity2D::LinearDimension {
                p1,
                p2,
                offset,
                prefix,
            } => {
                let a = Vec2::from_array(*p1);
                let b = Vec2::from_array(*p2);
                let val_mm = (a.distance(b)) / sheet.scale.max(0.01);
                draw_gost_linear_dimension(
                    &painter,
                    a,
                    b,
                    *offset,
                    prefix,
                    val_mm,
                    &|mm| to_screen(mm, pan, zoom),
                    zoom,
                    dim_col,
                );
            }
            DrawingEntity2D::Note { pos, text } => {
                let p = to_screen(Vec2::from_array(*pos), pan, zoom);
                painter.text(
                    p,
                    Align2::LEFT_TOP,
                    text,
                    FontId::proportional((3.5 * zoom).clamp(8.5, 14.5)),
                    text_col,
                );
            }
        }
    }

    // Handle Interactive 2D Drafting clicks & live preview on sheet
    let cur = draft_state.cursor_sheet_mm;
    let cur_sp = to_screen(cur, pan, zoom);
    if resp.hovered() && draft_state.tool != Draft2DTool::Select {
        // Precision CAD crosshair cursor marker
        painter.circle_stroke(cur_sp, 4.5, Stroke::new(1.3, CadPalette::ACCENT_ORANGE));
        painter.line_segment(
            [Pos2::new(cur_sp.x - 8.0, cur_sp.y), Pos2::new(cur_sp.x + 8.0, cur_sp.y)],
            Stroke::new(1.0, CadPalette::ACCENT_ORANGE),
        );
        painter.line_segment(
            [Pos2::new(cur_sp.x, cur_sp.y - 8.0), Pos2::new(cur_sp.x, cur_sp.y + 8.0)],
            Stroke::new(1.0, CadPalette::ACCENT_ORANGE),
        );
    }

    // Live rubber-band preview
    if let Some(st) = draft_state.pending_start_mm {
        let st_sp = to_screen(st, pan, zoom);
        let preview_stroke = Stroke::new(1.5, CadPalette::ACCENT_ORANGE);
        match draft_state.tool {
            Draft2DTool::Line | Draft2DTool::Centerline => {
                painter.line_segment([st_sp, cur_sp], preview_stroke);
            }
            Draft2DTool::Circle => {
                let r = st.distance(cur);
                painter.circle_stroke(st_sp, r * zoom, preview_stroke);
            }
            Draft2DTool::Rectangle => {
                let mn = st.min(cur);
                let mx = st.max(cur);
                let rr = Rect::from_min_max(
                    to_screen(Vec2::new(mn.x, mx.y), pan, zoom),
                    to_screen(Vec2::new(mx.x, mn.y), pan, zoom),
                );
                painter.rect_stroke(rr, egui::CornerRadius::ZERO, preview_stroke, egui::StrokeKind::Inside);
            }
            Draft2DTool::LinearDim => {
                painter.line_segment([st_sp, cur_sp], preview_stroke);
            }
            _ => {}
        }
    } else if let Some((p1, p2)) = draft_state.pending_dim_pair {
        let dir = (p2 - p1).normalize_or_zero();
        let n = Vec2::new(-dir.y, dir.x);
        let offset = (cur - p1).dot(n);
        let val_mm = p1.distance(p2) / sheet.scale.max(0.01);
        draw_gost_linear_dimension(
            &painter,
            p1,
            p2,
            offset,
            "",
            val_mm,
            &|mm| to_screen(mm, pan, zoom),
            zoom,
            CadPalette::ACCENT_ORANGE,
        );
    }

    if resp.clicked_by(egui::PointerButton::Primary) && !space_down {
        match draft_state.tool {
            Draft2DTool::Select => {}
            Draft2DTool::Line | Draft2DTool::Centerline => {
                if let Some(st) = draft_state.pending_start_mm.take() {
                    if st.distance(cur) > 0.2 {
                        sheet.entities.push(DrawingEntity2D::Line {
                            start: st.to_array(),
                            end: cur.to_array(),
                            centerline: draft_state.tool == Draft2DTool::Centerline,
                        });
                        mutated = true;
                    }
                } else {
                    draft_state.pending_start_mm = Some(cur);
                }
            }
            Draft2DTool::Circle => {
                if let Some(st) = draft_state.pending_start_mm.take() {
                    let r = st.distance(cur);
                    if r > 0.2 {
                        sheet.entities.push(DrawingEntity2D::Circle {
                            center: st.to_array(),
                            radius: r,
                        });
                        mutated = true;
                    }
                } else {
                    draft_state.pending_start_mm = Some(cur);
                }
            }
            Draft2DTool::Rectangle => {
                if let Some(st) = draft_state.pending_start_mm.take() {
                    let mn = st.min(cur);
                    let mx = st.max(cur);
                    if (mx.x - mn.x) > 0.2 && (mx.y - mn.y) > 0.2 {
                        sheet.entities.push(DrawingEntity2D::Rectangle {
                            min: mn.to_array(),
                            max: mx.to_array(),
                        });
                        mutated = true;
                    }
                } else {
                    draft_state.pending_start_mm = Some(cur);
                }
            }
            Draft2DTool::LinearDim => {
                if let Some((p1, p2)) = draft_state.pending_dim_pair.take() {
                    let dir = (p2 - p1).normalize_or_zero();
                    let n = Vec2::new(-dir.y, dir.x);
                    let offset = (cur - p1).dot(n);
                    sheet.entities.push(DrawingEntity2D::LinearDimension {
                        p1: p1.to_array(),
                        p2: p2.to_array(),
                        offset,
                        prefix: String::new(),
                    });
                    mutated = true;
                } else if let Some(st) = draft_state.pending_start_mm.take() {
                    if st.distance(cur) > 0.2 {
                        draft_state.pending_dim_pair = Some((st, cur));
                    }
                } else {
                    draft_state.pending_start_mm = Some(cur);
                }
            }
            Draft2DTool::Note => {
                sheet.entities.push(DrawingEntity2D::Note {
                    pos: cur.to_array(),
                    text: draft_state.note_buffer.clone(),
                });
                mutated = true;
            }
        }
    }

    if resp.clicked_by(egui::PointerButton::Secondary) {
        draft_state.pending_start_mm = None;
        draft_state.pending_dim_pair = None;
    }

    // Top-left subtle sheet info pill
    let info_rect = Rect::from_min_size(
        Pos2::new(avail.min.x + 12.0, avail.min.y + 10.0),
        egui::vec2(340.0, 24.0),
    );
    painter.rect(
        info_rect,
        egui::CornerRadius::same(4),
        Color32::from_rgba_unmultiplied(30, 33, 38, 220),
        Stroke::new(1.0, CadPalette::BORDER),
        egui::StrokeKind::Inside,
    );
    painter.text(
        info_rect.center(),
        Align2::CENTER_CENTER,
        format!(
            "Чертёж ГОСТ ЕСКД • {} • Масштаб {}",
            sheet.format.name_ru(),
            sheet.title_block.scale_label
        ),
        FontId::proportional(11.5),
        CadPalette::TEXT_PRIMARY,
    );

    mutated
}

pub fn fit_sheet_to_rect(sheet: &mut DrawingSheet, rect: Rect) {
    let sz = sheet.format.size_mm();
    sheet.pan_mm = [sz.x * 0.5, sz.y * 0.5];
    let zx = (rect.width() - 48.0).max(80.0) / sz.x;
    let zy = (rect.height() - 48.0).max(80.0) / sz.y;
    sheet.zoom_px_per_mm = zx.min(zy).clamp(0.4, 15.0);
}

#[allow(clippy::too_many_arguments)]
fn draw_gost_title_block(
    painter: &Painter,
    sheet: &DrawingSheet,
    total_mass_g: f64,
    right_x: f32,
    bottom_y: f32,
    to_screen: &dyn Fn(Vec2) -> Pos2,
    zoom: f32,
    thick: Stroke,
    thin: Stroke,
    text_col: Color32,
) {
    let w = 185.0_f32;
    let h = 55.0_f32;
    let x0 = (right_x - w).max(20.0);
    let y0 = bottom_y;
    let x_left_cols = x0 + 65.0; // 65mm left table block, 120mm right main block

    let stamp_rect = Rect::from_min_max(
        to_screen(Vec2::new(x0, y0 + h)),
        to_screen(Vec2::new(right_x, y0)),
    );
    painter.rect_stroke(stamp_rect, egui::CornerRadius::ZERO, thick, egui::StrokeKind::Inside);

    // Main vertical divider between 65mm sign-off block and 120mm designation/title block
    painter.line_segment(
        [
            to_screen(Vec2::new(x_left_cols, y0)),
            to_screen(Vec2::new(x_left_cols, y0 + h)),
        ],
        thick,
    );

    // Left 65mm rows (11 rows x 5mm per GOST 2.104 Form 1)
    for row in 1..11 {
        let yy = y0 + (row as f32) * 5.0;
        let st = if row == 7 { thick } else { thin };
        painter.line_segment(
            [
                to_screen(Vec2::new(x0, yy)),
                to_screen(Vec2::new(x_left_cols, yy)),
            ],
            st,
        );
    }
    // Left vertical sub-columns: 17mm | 23mm | 15mm | 10mm = 65mm
    for dx in [17.0_f32, 40.0, 55.0] {
        painter.line_segment(
            [
                to_screen(Vec2::new(x0 + dx, y0)),
                to_screen(Vec2::new(x0 + dx, y0 + h)),
            ],
            thin,
        );
    }

    // Right 120mm horizontal dividers:
    // Top 15mm (y0+40..y0+55): Обозначение (Designation)
    // Middle 25mm (y0+15..y0+40): Наименование (Part Title, left 70mm) + Лит/Масса/Масштаб (right 50mm)
    // Bottom 15mm (y0..y0+15): Материал (left 70mm) + Лист/Листов & Организация (right 50mm)
    painter.line_segment(
        [
            to_screen(Vec2::new(x_left_cols, y0 + 40.0)),
            to_screen(Vec2::new(right_x, y0 + 40.0)),
        ],
        thick,
    );
    painter.line_segment(
        [
            to_screen(Vec2::new(x_left_cols, y0 + 15.0)),
            to_screen(Vec2::new(right_x, y0 + 15.0)),
        ],
        thick,
    );

    let x_lit = right_x - 50.0;
    painter.line_segment(
        [
            to_screen(Vec2::new(x_lit, y0)),
            to_screen(Vec2::new(x_lit, y0 + 40.0)),
        ],
        thick,
    );
    // Sub-rows in right 50mm block (Лит 15 | Масса 17 | Масштаб 18)
    painter.line_segment(
        [
            to_screen(Vec2::new(x_lit, y0 + 35.0)),
            to_screen(Vec2::new(right_x, y0 + 35.0)),
        ],
        thin,
    );
    painter.line_segment(
        [
            to_screen(Vec2::new(x_lit, y0 + 20.0)),
            to_screen(Vec2::new(right_x, y0 + 20.0)),
        ],
        thick,
    );
    painter.line_segment(
        [
            to_screen(Vec2::new(x_lit + 20.0, y0 + 15.0)),
            to_screen(Vec2::new(x_lit + 20.0, y0 + 20.0)),
        ],
        thin,
    );
    for dx in [15.0_f32, 32.0] {
        painter.line_segment(
            [
                to_screen(Vec2::new(x_lit + dx, y0 + 20.0)),
                to_screen(Vec2::new(x_lit + dx, y0 + 40.0)),
            ],
            thin,
        );
    }

    if zoom < 0.85 {
        return;
    }

    let tb = &sheet.title_block;
    let f_small = FontId::proportional((2.4 * zoom).clamp(7.0, 11.5));
    let f_med = FontId::proportional((3.3 * zoom).clamp(8.5, 14.0));
    let f_big = FontId::proportional((4.4 * zoom).clamp(10.0, 18.0));

    // Populate GOST cells
    painter.text(
        to_screen(Vec2::new((x_left_cols + right_x) * 0.5, y0 + 47.5)),
        Align2::CENTER_CENTER,
        &tb.designation,
        f_big.clone(),
        text_col,
    );
    painter.text(
        to_screen(Vec2::new((x_left_cols + x_lit) * 0.5, y0 + 27.5)),
        Align2::CENTER_CENTER,
        &tb.part_title,
        f_big,
        text_col,
    );
    painter.text(
        to_screen(Vec2::new((x_left_cols + x_lit) * 0.5, y0 + 7.5)),
        Align2::CENTER_CENTER,
        &tb.material,
        f_med.clone(),
        text_col,
    );

    // Headers Лит / Масса / Масштаб
    painter.text(to_screen(Vec2::new(x_lit + 7.5, y0 + 37.5)), Align2::CENTER_CENTER, "Лит.", f_small.clone(), text_col);
    painter.text(to_screen(Vec2::new(x_lit + 23.5, y0 + 37.5)), Align2::CENTER_CENTER, "Масса", f_small.clone(), text_col);
    painter.text(to_screen(Vec2::new(x_lit + 41.0, y0 + 37.5)), Align2::CENTER_CENTER, "Масштаб", f_small.clone(), text_col);

    let mass_str = if total_mass_g >= 1000.0 {
        format!("{:.2} кг", total_mass_g / 1000.0)
    } else {
        format!("{:.0} г", total_mass_g)
    };
    painter.text(to_screen(Vec2::new(x_lit + 7.5, y0 + 27.5)), Align2::CENTER_CENTER, &tb.litera, f_med.clone(), text_col);
    painter.text(to_screen(Vec2::new(x_lit + 23.5, y0 + 27.5)), Align2::CENTER_CENTER, mass_str, f_small.clone(), text_col);
    painter.text(to_screen(Vec2::new(x_lit + 41.0, y0 + 27.5)), Align2::CENTER_CENTER, &tb.scale_label, f_med.clone(), text_col);

    painter.text(to_screen(Vec2::new(x_lit + 10.0, y0 + 17.5)), Align2::CENTER_CENTER, "Лист 1", f_small.clone(), text_col);
    painter.text(to_screen(Vec2::new(x_lit + 35.0, y0 + 17.5)), Align2::CENTER_CENTER, "Листов 1", f_small.clone(), text_col);
    painter.text(to_screen(Vec2::new(x_lit + 25.0, y0 + 7.5)), Align2::CENTER_CENTER, &tb.organization, f_med, text_col);

    // Left role rows
    painter.text(to_screen(Vec2::new(x0 + 1.5, y0 + 32.5)), Align2::LEFT_CENTER, "Разраб.", f_small.clone(), text_col);
    painter.text(to_screen(Vec2::new(x0 + 18.5, y0 + 32.5)), Align2::LEFT_CENTER, &tb.author, f_small.clone(), text_col);
    painter.text(to_screen(Vec2::new(x0 + 1.5, y0 + 27.5)), Align2::LEFT_CENTER, "Пров.", f_small.clone(), text_col);
    painter.text(to_screen(Vec2::new(x0 + 18.5, y0 + 27.5)), Align2::LEFT_CENTER, &tb.checker, f_small.clone(), text_col);
    painter.text(to_screen(Vec2::new(x0 + 1.5, y0 + 12.5)), Align2::LEFT_CENTER, "Н.контр.", f_small.clone(), text_col);
    painter.text(to_screen(Vec2::new(x0 + 1.5, y0 + 7.5)), Align2::LEFT_CENTER, "Утв.", f_small, text_col);
}

#[allow(clippy::too_many_arguments)]
fn draw_gost_linear_dimension(
    painter: &Painter,
    p1: Vec2,
    p2: Vec2,
    offset: f32,
    prefix: &str,
    value_mm: f32,
    to_screen: &dyn Fn(Vec2) -> Pos2,
    zoom: f32,
    col: Color32,
) {
    let d = p2 - p1;
    let len = d.length();
    if len < 0.5 {
        return;
    }
    let dir = d / len;
    let n = Vec2::new(-dir.y, dir.x);
    let sign = if offset >= 0.0 { 1.0 } else { -1.0 };
    let da = p1 + n * offset;
    let db = p2 + n * offset;
    let ext_a = da + n * (2.2 * sign);
    let ext_b = db + n * (2.2 * sign);

    let thin = Stroke::new((0.35 * zoom).clamp(0.9, 1.6), col);
    painter.line_segment([to_screen(p1), to_screen(ext_a)], thin);
    painter.line_segment([to_screen(p2), to_screen(ext_b)], thin);

    let sa = to_screen(da);
    let sb = to_screen(db);
    painter.line_segment([sa, sb], thin);

    // GOST 20° filled dimension arrowheads
    let s_vec = sb - sa;
    let s_len = s_vec.length();
    if s_len > 14.0 {
        let u = s_vec / s_len;
        let perp = egui::vec2(-u.y, u.x);
        let arr_len = (3.5 * zoom).clamp(6.0, 12.0);
        let arr_w = arr_len * 0.24;
        painter.add(egui::Shape::convex_polygon(
            vec![sa, sa + u * arr_len + perp * arr_w, sa + u * arr_len - perp * arr_w],
            col,
            Stroke::NONE,
        ));
        painter.add(egui::Shape::convex_polygon(
            vec![sb, sb - u * arr_len + perp * arr_w, sb - u * arr_len - perp * arr_w],
            col,
            Stroke::NONE,
        ));
    }

    let mid = (da + db) * 0.5 + n * (2.5 * sign);
    let label = if (value_mm - value_mm.round()).abs() < 0.05 {
        format!("{prefix}{:.0}", value_mm)
    } else {
        format!("{prefix}{:.1}", value_mm)
    };
    painter.text(
        to_screen(mid),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional((3.4 * zoom).clamp(8.5, 14.0)),
        col,
    );
}

fn draw_dash_dot_line(painter: &Painter, a: Pos2, b: Pos2, stroke: Stroke) {
    let d = b - a;
    let total = d.length();
    if total < 1.0 {
        return;
    }
    let dir = d / total;
    let dash = 11.0_f32;
    let gap = 3.5_f32;
    let dot = 2.0_f32;
    let mut t = 0.0_f32;
    while t < total {
        let t1 = (t + dash).min(total);
        painter.line_segment([a + dir * t, a + dir * t1], stroke);
        let td0 = t1 + gap;
        let td1 = (td0 + dot).min(total);
        if td0 < total {
            painter.line_segment([a + dir * td0, a + dir * td1], stroke);
        }
        t = td1 + gap;
    }
}
