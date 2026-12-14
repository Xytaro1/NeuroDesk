use crate::cad::camera::{Camera3D, NavigationPreset, ProjectionMode, StandardView};
use crate::cad::document::{CadDocument, FeatureKind, SolidBody};
use crate::cad::drawing::SheetFormat;
use crate::cad::export::{export_dxf, export_obj, export_stl, load_ndesk, save_ndesk};
use crate::cad::mesh::{BodyShape, GeneratedMesh, MaterialPreset, Transform3D};
use crate::cad::sketch::{Sketch2D, SketchEntity, SketchPlane, SnapPoint2D};
use crate::render::gl_viewport::{
    GlCadRenderer, GpuLineVertex, GpuTriVertex, SectionPlaneConfig, ViewportScenePacket,
    VisualStyle,
};
use crate::ui::icons::{CadIcon, ribbon_tool_button};
use crate::ui::overlays_3d::{ViewCubeAction, draw_transform_gizmo, draw_view_cube};
use crate::ui::theme::{CadPalette, apply_cad_dark_grey_theme};
use crate::ui::viewport_2d::{
    Draft2DInteractionState, Draft2DTool, fit_sheet_to_rect, render_drawing_workspace,
};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, DragValue, FontId, Frame, Margin, Pos2, Rect, RichText,
    Sense, Stroke, Ui,
};
use eframe::egui_glow;
use glam::{Vec2, Vec3};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkspaceMode {
    Model3D,
    Sketch2D,
    Drawing2D,
}

impl WorkspaceMode {
    pub fn label_ru(self) -> &'static str {
        match self {
            Self::Model3D => "3D МОДЕЛЬ",
            Self::Sketch2D => "2D ЭСКИЗ",
            Self::Drawing2D => "2D ЧЕРТЁЖ (ЕСКД)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool3D {
    Select,
    Measure,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SketchTool {
    Select,
    Line,
    Rectangle,
    Circle,
    Polyline,
    Dimension,
}

impl SketchTool {
    pub fn label_ru(self) -> &'static str {
        match self {
            Self::Select => "Выбор",
            Self::Line => "Отрезок (L)",
            Self::Rectangle => "Прямоугольник (R)",
            Self::Circle => "Окружность (C)",
            Self::Polyline => "Полилиния (P)",
            Self::Dimension => "Размер (D)",
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct GizmoDragState {
    body_id: u64,
    axis: usize,
    start_body_pos: Vec3,
    start_axis_t: f32,
}

pub struct NeuroDeskApp {
    pub doc: CadDocument,
    pub current_file: Option<PathBuf>,
    pub workspace: WorkspaceMode,
    pub nav_preset: NavigationPreset,
    pub camera: Camera3D,
    pub visual_style: VisualStyle,
    pub section: SectionPlaneConfig,

    // Selection & interaction
    pub selected_body_id: Option<u64>,
    pub hovered_body_id: Option<u64>,
    pub active_sketch_id: Option<u64>,
    pub tool_3d: Tool3D,
    pub sketch_tool: SketchTool,
    pub snap_objects: bool,
    pub snap_grid: bool,

    // Sketch interactive state
    sketch_pending_pt: Option<Vec2>,
    sketch_polyline_pts: Vec<[f32; 2]>,
    sketch_dim_pair: Option<(Vec2, Vec2)>,
    last_snap: Option<SnapPoint2D>,
    new_extrude_depth: f32,
    new_extrude_symmetric: bool,
    show_new_sketch_popup: bool,

    // 3D Gizmo & Measure ruler
    gizmo_drag: Option<GizmoDragState>,
    measure_p1: Option<Vec3>,
    measure_p2: Option<Vec3>,
    cursor_world_3d: Vec3,

    // 2D GOST Drawing interaction
    draft_2d: Draft2DInteractionState,
    needs_sheet_fit: bool,

    // Command line & status feedback
    command_input: String,
    status_message: String,

    // Undo / Redo history
    undo_stack: Vec<CadDocument>,
    redo_stack: Vec<CadDocument>,

    // Frame timing & OpenGL renderer
    last_frame_instant: Instant,
    smoothed_fps: f32,
    gl_renderer: Option<Arc<Mutex<GlCadRenderer>>>,
}

impl NeuroDeskApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        apply_cad_dark_grey_theme(&cc.egui_ctx);

        let gl_renderer = cc.gl.as_ref().and_then(|gl| match GlCadRenderer::new(gl) {
            Ok(r) => Some(Arc::new(Mutex::new(r))),
            Err(err) => {
                eprintln!("NeuroDesk OpenGL init error: {err}");
                None
            }
        });

        let doc = CadDocument::demo_flange();
        let first_body = doc.bodies.first().map(|b| b.id);
        let first_sketch = doc.sketches.first().map(|s| s.id);

        Self {
            doc,
            current_file: None,
            workspace: WorkspaceMode::Model3D,
            nav_preset: NavigationPreset::Fusion360,
            camera: Camera3D::default(),
            visual_style: VisualStyle::ShadedWithEdges,
            section: SectionPlaneConfig::default(),
            selected_body_id: first_body,
            hovered_body_id: None,
            active_sketch_id: first_sketch,
            tool_3d: Tool3D::Select,
            sketch_tool: SketchTool::Line,
            snap_objects: true,
            snap_grid: true,
            sketch_pending_pt: None,
            sketch_polyline_pts: Vec::new(),
            sketch_dim_pair: None,
            last_snap: None,
            new_extrude_depth: 20.0,
            new_extrude_symmetric: false,
            show_new_sketch_popup: false,
            gizmo_drag: None,
            measure_p1: None,
            measure_p2: None,
            cursor_world_3d: Vec3::ZERO,
            draft_2d: Draft2DInteractionState::default(),
            needs_sheet_fit: true,
            command_input: String::new(),
            status_message: format!(
                "Готово • NeuroDesk CAD v{} (Rust + OpenGL 3.3)",
                env!("CARGO_PKG_VERSION")
            ),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            last_frame_instant: Instant::now(),
            smoothed_fps: 60.0,
            gl_renderer,
        }
    }

    fn push_undo(&mut self) {
        if self.undo_stack.len() >= 40 {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(self.doc.clone());
        self.redo_stack.clear();
    }

    fn undo(&mut self) {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(self.doc.clone());
            self.doc = prev;
            self.status_message = "Отменено последнее действие (Ctrl+Z)".to_string();
        }
    }

    fn redo(&mut self) {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(self.doc.clone());
            self.doc = next;
            self.status_message = "Повторено действие (Ctrl+Y)".to_string();
        }
    }

    fn spawn_primitive(&mut self, shape: BodyShape, base_name: &str) {
        self.push_undo();
        let idx = self.doc.bodies.len() + 1;
        let id = self.doc.alloc_id();
        let mat = MaterialPreset::Steel45;
        let body = SolidBody {
            id,
            name: format!("{base_name} {idx}"),
            visible: true,
            material: mat,
            color: mat.default_color(),
            shape,
            transform: Transform3D::default(),
        };
        self.doc.push_body(body);
        self.selected_body_id = Some(id);
        self.workspace = WorkspaceMode::Model3D;
        self.status_message = format!("Создано 3D тело: {base_name} {idx}");
    }

    fn start_new_sketch(&mut self, plane: SketchPlane, offset: f32) {
        self.push_undo();
        let idx = self.doc.sketches.len() + 1;
        let id = self.doc.alloc_id();
        let mut sk = Sketch2D::new(id, format!("Эскиз {idx} ({})", plane.short_label()), plane);
        sk.plane_offset = offset;
        self.doc.push_sketch(sk);
        self.active_sketch_id = Some(id);
        self.workspace = WorkspaceMode::Sketch2D;
        self.sketch_tool = SketchTool::Rectangle;
        self.clear_sketch_in_progress();
        self.camera.set_standard_view(plane.standard_view());
        self.status_message = format!(
            "Режим 2D Эскиза на плоскости {} (смещение {:.1} мм)",
            plane.name_ru(),
            offset
        );
    }

    fn extrude_sketch(&mut self, sketch_id: u64) {
        let Some(sk) = self.doc.sketches.iter().find(|s| s.id == sketch_id) else {
            self.status_message = "Выберите 2D эскиз с замкнутым контуром для выдавливания".to_string();
            return;
        };
        let loops = sk.extract_closed_loops(32);
        if loops.is_empty() {
            self.status_message =
                "В эскизе нет замкнутых контуров (нарисуйте прямоугольник, окружность или замкнутую полилинию)"
                    .to_string();
            return;
        }
        let sk_name = sk.name.clone();
        self.push_undo();
        let id = self.doc.alloc_id();
        let idx = self.doc.bodies.len() + 1;
        let mat = MaterialPreset::Steel45;
        self.doc.push_body(SolidBody {
            id,
            name: format!("Выдавливание {idx}"),
            visible: true,
            material: mat,
            color: mat.default_color(),
            shape: BodyShape::Extrude {
                sketch_id,
                depth: self.new_extrude_depth,
                symmetric: self.new_extrude_symmetric,
            },
            transform: Transform3D::default(),
        });
        self.selected_body_id = Some(id);
        self.workspace = WorkspaceMode::Model3D;
        self.camera.set_standard_view(StandardView::Isometric);
        self.status_message = format!(
            "Выдавлен контур «{}» на {:.1} мм",
            sk_name, self.new_extrude_depth
        );
    }

    fn clear_sketch_in_progress(&mut self) {
        self.sketch_pending_pt = None;
        self.sketch_polyline_pts.clear();
        self.sketch_dim_pair = None;
    }

    fn handle_file_open(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Проект NeuroDesk", &["ndesk", "json"])
            .pick_file()
        {
            match load_ndesk(&path) {
                Ok(doc) => {
                    self.push_undo();
                    self.doc = doc;
                    self.selected_body_id = self.doc.bodies.first().map(|b| b.id);
                    self.active_sketch_id = self.doc.sketches.first().map(|s| s.id);
                    self.current_file = Some(path.clone());
                    self.status_message = format!("Открыт проект: {}", path.display());
                }
                Err(e) => {
                    self.status_message = format!("Ошибка открытия файла: {e}");
                }
            }
        }
    }

    fn handle_file_save(&mut self) {
        let default_name = self.doc.title.clone();
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name(&default_name)
            .add_filter("Проект NeuroDesk (.ndesk)", &["ndesk"])
            .save_file()
        {
            if let Some(fname) = path.file_name().and_then(|s| s.to_str()) {
                self.doc.title = fname.to_string();
            }
            match save_ndesk(&self.doc, &path) {
                Ok(()) => {
                    self.current_file = Some(path.clone());
                    self.status_message = format!("Проект сохранён: {}", path.display());
                }
                Err(e) => self.status_message = format!("Ошибка сохранения: {e}"),
            }
        }
    }

    fn handle_export_stl(&mut self, meshes: &[(u64, GeneratedMesh)]) {
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name("model.stl")
            .add_filter("3D Модель STL", &["stl"])
            .save_file()
        {
            match export_stl(meshes, &path) {
                Ok(()) => self.status_message = format!("Экспортирован STL: {}", path.display()),
                Err(e) => self.status_message = format!("Ошибка экспорта STL: {e}"),
            }
        }
    }

    fn handle_export_obj(&mut self, meshes: &[(u64, GeneratedMesh)]) {
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name("model.obj")
            .add_filter("Wavefront OBJ", &["obj"])
            .save_file()
        {
            match export_obj(&self.doc, meshes, &path) {
                Ok(()) => self.status_message = format!("Экспортирован OBJ: {}", path.display()),
                Err(e) => self.status_message = format!("Ошибка экспорта OBJ: {e}"),
            }
        }
    }

    fn handle_export_dxf(&mut self, meshes: &[(u64, GeneratedMesh)]) {
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name("drawing_gost.dxf")
            .add_filter("Чертёж AutoCAD DXF", &["dxf"])
            .save_file()
        {
            match export_dxf(&self.doc, meshes, &path) {
                Ok(()) => {
                    self.status_message =
                        format!("Чертёж ЕСКД экспортирован в AutoCAD DXF: {}", path.display())
                }
                Err(e) => self.status_message = format!("Ошибка экспорта DXF: {e}"),
            }
        }
    }

    fn execute_command_prompt(&mut self, active_meshes: &[(u64, GeneratedMesh)]) {
        let cmd = self.command_input.trim().to_uppercase();
        self.command_input.clear();
        if cmd.is_empty() {
            return;
        }
        match cmd.as_str() {
            "BOX" | "БЛОК" => self.spawn_primitive(
                BodyShape::Box {
                    width: 50.0,
                    depth: 40.0,
                    height: 30.0,
                    chamfer: 0.0,
                },
                "Блок",
            ),
            "CYL" | "CYLINDER" | "ЦИЛИНДР" => self.spawn_primitive(
                BodyShape::Cylinder {
                    radius: 22.0,
                    inner_radius: 0.0,
                    height: 45.0,
                    segments: 48,
                },
                "Цилиндр",
            ),
            "SPHERE" | "СФЕРА" => self.spawn_primitive(
                BodyShape::Sphere {
                    radius: 24.0,
                    segments: 40,
                },
                "Сфера",
            ),
            "CONE" | "КОНУС" => self.spawn_primitive(
                BodyShape::Cone {
                    bottom_radius: 25.0,
                    top_radius: 6.0,
                    height: 42.0,
                    segments: 48,
                },
                "Конус",
            ),
            "TORUS" | "ТОР" => self.spawn_primitive(
                BodyShape::Torus {
                    major_radius: 28.0,
                    minor_radius: 8.0,
                    segments: 48,
                },
                "Тор",
            ),
            "SKETCH" | "ЭСКИЗ" => self.start_new_sketch(SketchPlane::XY, 0.0),
            "LINE" | "L" | "ОТРЕЗОК" => {
                if self.workspace != WorkspaceMode::Sketch2D {
                    if self.active_sketch_id.is_none() {
                        self.start_new_sketch(SketchPlane::XY, 0.0);
                    } else {
                        self.workspace = WorkspaceMode::Sketch2D;
                    }
                }
                self.sketch_tool = SketchTool::Line;
                self.status_message = "Инструмент: Отрезок".to_string();
            }
            "CIRCLE" | "C" | "ОКРУЖНОСТЬ" => {
                if self.workspace != WorkspaceMode::Sketch2D {
                    if self.active_sketch_id.is_none() {
                        self.start_new_sketch(SketchPlane::XY, 0.0);
                    } else {
                        self.workspace = WorkspaceMode::Sketch2D;
                    }
                }
                self.sketch_tool = SketchTool::Circle;
                self.status_message = "Инструмент: Окружность".to_string();
            }
            "RECT" | "R" | "ПРЯМОУГОЛЬНИК" => {
                if self.workspace != WorkspaceMode::Sketch2D {
                    if self.active_sketch_id.is_none() {
                        self.start_new_sketch(SketchPlane::XY, 0.0);
                    } else {
                        self.workspace = WorkspaceMode::Sketch2D;
                    }
                }
                self.sketch_tool = SketchTool::Rectangle;
                self.status_message = "Инструмент: Прямоугольник".to_string();
            }
            "EXTRUDE" | "E" | "ВЫДАВИТЬ" => {
                if let Some(sid) = self.active_sketch_id.or_else(|| self.doc.sketches.last().map(|s| s.id)) {
                    self.extrude_sketch(sid);
                }
            }
            "DRAWING" | "ЧЕРТЕЖ" | "ЧЕРТЁЖ" => {
                self.workspace = WorkspaceMode::Drawing2D;
                self.needs_sheet_fit = true;
                self.status_message = "Открыт лист чертежа ГОСТ ЕСКД".to_string();
            }
            "3D" | "MODEL" | "МОДЕЛЬ" => {
                self.workspace = WorkspaceMode::Model3D;
            }
            "FIT" | "ZOOM" | "ВПИСАТЬ" => {
                let (mn, mx) = CadDocument::scene_bounds(active_meshes);
                self.camera.fit_bounds(mn, mx);
                self.needs_sheet_fit = true;
            }
            "ISO" | "HOME" | "ИЗОМЕТРИЯ" => self.camera.set_standard_view(StandardView::Isometric),
            "TOP" | "СВЕРХУ" => self.camera.set_standard_view(StandardView::Top),
            "FRONT" | "СПЕРЕДИ" => self.camera.set_standard_view(StandardView::Front),
            "RIGHT" | "СПРАВА" => self.camera.set_standard_view(StandardView::Right),
            "SECTION" | "СЕЧЕНИЕ" => {
                self.section.enabled = !self.section.enabled;
            }
            "UNDO" => self.undo(),
            "REDO" => self.redo(),
            "DXF" => self.handle_export_dxf(active_meshes),
            "STL" => self.handle_export_stl(active_meshes),
            "OBJ" => self.handle_export_obj(active_meshes),
            other => {
                self.status_message = format!(
                    "Неизвестная команда «{other}». Доступно: BOX, CYL, SPHERE, SKETCH, LINE, CIRCLE, RECT, EXTRUDE, DRAWING, FIT, ISO, DXF, STL"
                );
            }
        }
    }

    fn handle_keyboard_shortcuts(
        &mut self,
        ctx: &egui::Context,
        active_meshes: &[(u64, GeneratedMesh)],
    ) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        ctx.input(|i| {
            let cmd = i.modifiers.command || i.modifiers.ctrl;
            if cmd && i.key_pressed(egui::Key::Z) {
                if i.modifiers.shift {
                    self.redo();
                } else {
                    self.undo();
                }
            } else if cmd && i.key_pressed(egui::Key::Y) {
                self.redo();
            } else if cmd && i.key_pressed(egui::Key::S) {
                // Triggered outside closure if desired, keep shortcut hint
            }

            if i.key_pressed(egui::Key::Escape) {
                if !self.sketch_polyline_pts.is_empty() && self.sketch_polyline_pts.len() >= 2 {
                    if let Some(sid) = self.active_sketch_id {
                        let pts = std::mem::take(&mut self.sketch_polyline_pts);
                        if let Some(sk) = self.doc.sketches.iter_mut().find(|s| s.id == sid) {
                            sk.entities.push(SketchEntity::Polyline {
                                points: pts,
                                closed: false,
                            });
                        }
                    }
                }
                self.clear_sketch_in_progress();
                self.draft_2d.pending_start_mm = None;
                self.draft_2d.pending_dim_pair = None;
                self.tool_3d = Tool3D::Select;
                self.sketch_tool = SketchTool::Select;
                self.draft_2d.tool = Draft2DTool::Select;
                self.measure_p1 = None;
                self.measure_p2 = None;
            }

            if i.key_pressed(egui::Key::F) {
                if self.workspace == WorkspaceMode::Drawing2D {
                    self.needs_sheet_fit = true;
                } else {
                    let (mn, mx) = CadDocument::scene_bounds(active_meshes);
                    self.camera.fit_bounds(mn, mx);
                }
            }

            if (i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace))
                && self.workspace == WorkspaceMode::Model3D
                && let Some(bid) = self.selected_body_id.take()
            {
                self.push_undo();
                self.doc.delete_body(bid);
                self.status_message = "Выбранное 3D тело удалено".to_string();
            }

            if !cmd {
                if i.key_pressed(egui::Key::Num0) {
                    self.camera.set_standard_view(StandardView::Isometric);
                } else if i.key_pressed(egui::Key::Num1) {
                    self.camera.set_standard_view(StandardView::Front);
                } else if i.key_pressed(egui::Key::Num2) {
                    self.camera.set_standard_view(StandardView::Top);
                } else if i.key_pressed(egui::Key::Num3) {
                    self.camera.set_standard_view(StandardView::Right);
                } else if i.key_pressed(egui::Key::L) {
                    if self.workspace == WorkspaceMode::Drawing2D {
                        self.draft_2d.tool = Draft2DTool::Line;
                    } else if self.workspace == WorkspaceMode::Sketch2D {
                        self.sketch_tool = SketchTool::Line;
                    }
                } else if i.key_pressed(egui::Key::C) {
                    if self.workspace == WorkspaceMode::Drawing2D {
                        self.draft_2d.tool = Draft2DTool::Circle;
                    } else if self.workspace == WorkspaceMode::Sketch2D {
                        self.sketch_tool = SketchTool::Circle;
                    }
                } else if i.key_pressed(egui::Key::R) {
                    if self.workspace == WorkspaceMode::Drawing2D {
                        self.draft_2d.tool = Draft2DTool::Rectangle;
                    } else if self.workspace == WorkspaceMode::Sketch2D {
                        self.sketch_tool = SketchTool::Rectangle;
                    }
                } else if i.key_pressed(egui::Key::D) {
                    if self.workspace == WorkspaceMode::Drawing2D {
                        self.draft_2d.tool = Draft2DTool::LinearDim;
                    } else if self.workspace == WorkspaceMode::Sketch2D {
                        self.sketch_tool = SketchTool::Dimension;
                    }
                } else if i.key_pressed(egui::Key::E)
                    && let Some(sid) =
                        self.active_sketch_id.or_else(|| self.doc.sketches.last().map(|s| s.id))
                {
                    self.extrude_sketch(sid);
                }
            }
        });
    }

    fn build_scene_packet(
        &self,
        aspect: f32,
        active_meshes: &[(u64, GeneratedMesh)],
    ) -> ViewportScenePacket {
        let mut grid_lines = Vec::with_capacity(512);
        if self.doc.show_grid {
            let extent = 300_i32;
            let step = (self.doc.grid_step_mm.round() as i32).clamp(5, 100);
            let mut k = -extent;
            while k <= extent {
                let fk = k as f32;
                let skip_axis = self.doc.show_origin_axes && k == 0;
                let col = if k % 100 == 0 {
                    [0.42, 0.46, 0.53, 0.72]
                } else if k % 50 == 0 {
                    [0.33, 0.36, 0.42, 0.55]
                } else {
                    [0.26, 0.29, 0.34, 0.35]
                };

                if !skip_axis {
                    grid_lines.push(GpuLineVertex {
                        pos: [fk, -extent as f32, 0.0],
                        color: col,
                    });
                    grid_lines.push(GpuLineVertex {
                        pos: [fk, extent as f32, 0.0],
                        color: col,
                    });
                    grid_lines.push(GpuLineVertex {
                        pos: [-extent as f32, fk, 0.0],
                        color: col,
                    });
                    grid_lines.push(GpuLineVertex {
                        pos: [extent as f32, fk, 0.0],
                        color: col,
                    });
                }
                k += step;
            }
        }

        if self.doc.show_origin_axes {
            // +X / -X (Red)
            grid_lines.push(GpuLineVertex { pos: [-300.0, 0.0, 0.02], color: [0.55, 0.22, 0.22, 0.55] });
            grid_lines.push(GpuLineVertex { pos: [0.0, 0.0, 0.02], color: [0.55, 0.22, 0.22, 0.55] });
            grid_lines.push(GpuLineVertex { pos: [0.0, 0.0, 0.02], color: [0.92, 0.30, 0.30, 0.95] });
            grid_lines.push(GpuLineVertex { pos: [300.0, 0.0, 0.02], color: [0.92, 0.30, 0.30, 0.95] });
            // +Y / -Y (Green)
            grid_lines.push(GpuLineVertex { pos: [0.0, -300.0, 0.02], color: [0.22, 0.52, 0.26, 0.55] });
            grid_lines.push(GpuLineVertex { pos: [0.0, 0.0, 0.02], color: [0.22, 0.52, 0.26, 0.55] });
            grid_lines.push(GpuLineVertex { pos: [0.0, 0.0, 0.02], color: [0.34, 0.80, 0.39, 0.95] });
            grid_lines.push(GpuLineVertex { pos: [0.0, 300.0, 0.02], color: [0.34, 0.80, 0.39, 0.95] });
            // +Z (Blue)
            grid_lines.push(GpuLineVertex { pos: [0.0, 0.0, 0.0], color: [0.32, 0.60, 0.96, 0.95] });
            grid_lines.push(GpuLineVertex { pos: [0.0, 0.0, 180.0], color: [0.32, 0.60, 0.96, 0.95] });
        }

        // Translucent Origin Reference Planes (Fusion 360 / KOMPAS-3D origin planes)
        let mut plane_tris = Vec::new();
        let push_plane_quad =
            |tris: &mut Vec<GpuTriVertex>, lines: &mut Vec<GpuLineVertex>, plane: SketchPlane, offset: f32, half: f32, rgba: [f32; 4]| {
                let c0 = plane.to_world(Vec2::new(-half, -half), offset);
                let c1 = plane.to_world(Vec2::new(half, -half), offset);
                let c2 = plane.to_world(Vec2::new(half, half), offset);
                let c3 = plane.to_world(Vec2::new(-half, half), offset);
                let n = plane.normal().to_array();
                for p in [c0, c1, c2, c0, c2, c3] {
                    tris.push(GpuTriVertex {
                        pos: p.to_array(),
                        normal: n,
                        color: rgba,
                    });
                }
                let border_col = [rgba[0], rgba[1], rgba[2], (rgba[3] * 3.2).clamp(0.25, 0.85)];
                for [a, b] in [[c0, c1], [c1, c2], [c2, c3], [c3, c0]] {
                    lines.push(GpuLineVertex { pos: a.to_array(), color: border_col });
                    lines.push(GpuLineVertex { pos: b.to_array(), color: border_col });
                }
            };

        if self.doc.show_origin_planes {
            push_plane_quad(&mut plane_tris, &mut grid_lines, SketchPlane::XY, 0.05, 32.0, [0.88, 0.60, 0.25, 0.11]);
            push_plane_quad(&mut plane_tris, &mut grid_lines, SketchPlane::XZ, 0.0, 32.0, [0.35, 0.64, 0.92, 0.11]);
            push_plane_quad(&mut plane_tris, &mut grid_lines, SketchPlane::YZ, 0.0, 32.0, [0.38, 0.82, 0.48, 0.11]);
        }

        // Highlight active Sketch plane in 3D when in Sketch2D workspace
        if self.workspace == WorkspaceMode::Sketch2D
            && let Some(sid) = self.active_sketch_id
            && let Some(sk) = self.doc.sketches.iter().find(|s| s.id == sid)
        {
            push_plane_quad(
                &mut plane_tris,
                &mut grid_lines,
                sk.plane,
                sk.plane_offset,
                120.0,
                [0.24, 0.58, 0.94, 0.08],
            );
        }

        // Build Solid Triangles + Analytic B-Rep Edges
        let mut solid_tris = Vec::with_capacity(4096);
        let mut edge_lines = Vec::with_capacity(2048);
        let mut selected_lines = Vec::new();

        for (bid, mesh) in active_meshes {
            let Some(body) = self.doc.bodies.iter().find(|b| b.id == *bid) else {
                continue;
            };
            let is_sel = self.selected_body_id == Some(*bid);
            let is_hov = self.hovered_body_id == Some(*bid);

            let base_rgb = if is_sel {
                [
                    (body.color[0] * 0.78 + 0.18).min(1.0),
                    (body.color[1] * 0.82 + 0.15).min(1.0),
                    (body.color[2] * 0.88 + 0.16).min(1.0),
                ]
            } else if is_hov {
                [
                    (body.color[0] + 0.07).min(1.0),
                    (body.color[1] + 0.07).min(1.0),
                    (body.color[2] + 0.08).min(1.0),
                ]
            } else {
                body.color
            };
            let rgba = [base_rgb[0], base_rgb[1], base_rgb[2], 1.0];

            for tri in mesh.indices.chunks_exact(3) {
                for &vi in tri {
                    let v = mesh.vertices[vi as usize];
                    solid_tris.push(GpuTriVertex {
                        pos: v.pos,
                        normal: v.normal,
                        color: rgba,
                    });
                }
            }

            if is_sel {
                let sel_col = [0.98, 0.60, 0.18, 1.0];
                for e in &mesh.feature_edges {
                    selected_lines.push(GpuLineVertex { pos: e[0].to_array(), color: sel_col });
                    selected_lines.push(GpuLineVertex { pos: e[1].to_array(), color: sel_col });
                }
            } else {
                let edge_col = if self.visual_style == VisualStyle::Wireframe {
                    [0.80, 0.84, 0.90, 0.95]
                } else {
                    [0.10, 0.12, 0.15, 0.92]
                };
                for e in &mesh.feature_edges {
                    edge_lines.push(GpuLineVertex { pos: e[0].to_array(), color: edge_col });
                    edge_lines.push(GpuLineVertex { pos: e[1].to_array(), color: edge_col });
                }
            }
        }

        // Embed visible 2D Sketches directly into 3D space!
        for sk in &self.doc.sketches {
            if !sk.visible || !self.doc.is_sketch_active_in_timeline(sk.id) {
                continue;
            }
            let is_active_sk =
                self.workspace == WorkspaceMode::Sketch2D && self.active_sketch_id == Some(sk.id);
            let col = if is_active_sk {
                [0.32, 0.78, 1.0, 1.0]
            } else {
                [0.26, 0.62, 0.88, 0.78]
            };
            let w_off = sk.plane_offset + 0.06;
            let mut push_2d_seg = |a: Vec2, b: Vec2, c: [f32; 4]| {
                let wa = sk.plane.to_world(a, w_off);
                let wb = sk.plane.to_world(b, w_off);
                selected_lines.push(GpuLineVertex { pos: wa.to_array(), color: c });
                selected_lines.push(GpuLineVertex { pos: wb.to_array(), color: c });
            };

            for ent in &sk.entities {
                match ent {
                    SketchEntity::Line {
                        start,
                        end,
                        construction,
                    } => {
                        let lc = if *construction {
                            [0.92, 0.56, 0.22, 0.8]
                        } else {
                            col
                        };
                        push_2d_seg(Vec2::from_array(*start), Vec2::from_array(*end), lc);
                    }
                    SketchEntity::Rectangle { min, max } => {
                        let mn = Vec2::from_array(*min);
                        let mx = Vec2::from_array(*max);
                        let p0 = mn;
                        let p1 = Vec2::new(mx.x, mn.y);
                        let p2 = mx;
                        let p3 = Vec2::new(mn.x, mx.y);
                        for [a, b] in [[p0, p1], [p1, p2], [p2, p3], [p3, p0]] {
                            push_2d_seg(a, b, col);
                        }
                    }
                    SketchEntity::Circle { center, radius } => {
                        let c = Vec2::from_array(*center);
                        let segs = 48;
                        for i in 0..segs {
                            let a0 = (i as f32 / segs as f32) * std::f32::consts::TAU;
                            let a1 = ((i + 1) as f32 / segs as f32) * std::f32::consts::TAU;
                            push_2d_seg(
                                c + Vec2::new(a0.cos(), a0.sin()) * (*radius),
                                c + Vec2::new(a1.cos(), a1.sin()) * (*radius),
                                col,
                            );
                        }
                    }
                    SketchEntity::Arc {
                        center,
                        radius,
                        start_angle,
                        end_angle,
                    } => {
                        let c = Vec2::from_array(*center);
                        let segs = 32;
                        for i in 0..segs {
                            let t0 = i as f32 / segs as f32;
                            let t1 = (i + 1) as f32 / segs as f32;
                            let a0 = start_angle + (end_angle - start_angle) * t0;
                            let a1 = start_angle + (end_angle - start_angle) * t1;
                            push_2d_seg(
                                c + Vec2::new(a0.cos(), a0.sin()) * (*radius),
                                c + Vec2::new(a1.cos(), a1.sin()) * (*radius),
                                col,
                            );
                        }
                    }
                    SketchEntity::Polyline { points, closed } => {
                        for win in points.windows(2) {
                            push_2d_seg(
                                Vec2::from_array(win[0]),
                                Vec2::from_array(win[1]),
                                col,
                            );
                        }
                        if *closed && points.len() >= 3 {
                            push_2d_seg(
                                Vec2::from_array(*points.last().unwrap()),
                                Vec2::from_array(points[0]),
                                col,
                            );
                        }
                    }
                    SketchEntity::Dimension { .. } => {}
                }
            }
        }

        ViewportScenePacket {
            view_proj: self.camera.view_proj(aspect),
            eye_pos: self.camera.eye(),
            visual_style: self.visual_style,
            section: self.section,
            solid_tris: Arc::new(solid_tris),
            plane_tris: Arc::new(plane_tris),
            grid_lines: Arc::new(grid_lines),
            edge_lines: Arc::new(edge_lines),
            selected_lines: Arc::new(selected_lines),
        }
    }

    fn render_top_header(&mut self, root_ui: &mut Ui) {
        egui::Panel::top("nd_top_header")
            .exact_size(36.0)
            .frame(
                Frame::NONE
                    .fill(CadPalette::HEADER_BG)
                    .inner_margin(Margin::symmetric(10, 4))
                    .stroke(Stroke::new(1.0, CadPalette::BORDER)),
            )
            .show(root_ui, |ui| {
                ui.horizontal_centered(|ui| {
                    // Brand badge
                    Frame::NONE
                        .fill(CadPalette::ACCENT_BLUE_DIM)
                        .corner_radius(CornerRadius::same(3))
                        .inner_margin(Margin::symmetric(8, 3))
                        .stroke(Stroke::new(1.0, CadPalette::ACCENT_BLUE))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new("◈ NEURODESK")
                                    .strong()
                                    .size(12.0)
                                    .color(Color32::WHITE),
                            );
                        });

                    ui.separator();

                    // Workspace switcher pills (Fusion 360 + KOMPAS-3D hybrid workspaces)
                    for ws in [
                        WorkspaceMode::Model3D,
                        WorkspaceMode::Sketch2D,
                        WorkspaceMode::Drawing2D,
                    ] {
                        let active = self.workspace == ws;
                        let btn = egui::Button::new(
                            RichText::new(ws.label_ru())
                                .strong()
                                .size(11.5)
                                .color(if active {
                                    Color32::WHITE
                                } else {
                                    CadPalette::TEXT_PRIMARY
                                }),
                        )
                        .fill(if active {
                            CadPalette::ACCENT_BLUE
                        } else {
                            CadPalette::BTN_IDLE
                        });
                        if ui.add(btn).clicked() {
                            if ws == WorkspaceMode::Sketch2D && self.active_sketch_id.is_none() {
                                if let Some(first) = self.doc.sketches.first().map(|s| s.id) {
                                    self.active_sketch_id = Some(first);
                                    self.workspace = ws;
                                } else {
                                    self.start_new_sketch(SketchPlane::XY, 0.0);
                                }
                            } else {
                                self.workspace = ws;
                                if ws == WorkspaceMode::Drawing2D {
                                    self.needs_sheet_fit = true;
                                }
                            }
                        }
                    }

                    ui.separator();

                    // Quick Access File Actions
                    if ui
                        .button("📄 Новый")
                        .on_hover_text("Создать пустой проект")
                        .clicked()
                    {
                        self.push_undo();
                        self.doc = CadDocument::empty_new("Новая_деталь.ndesk");
                        self.selected_body_id = None;
                        self.active_sketch_id = None;
                        self.workspace = WorkspaceMode::Model3D;
                        self.status_message = "Создан новый пустой документ".to_string();
                    }
                    if ui
                        .button("⚙ Демо")
                        .on_hover_text("Загрузить демонстрационную сборку фланца")
                        .clicked()
                    {
                        self.push_undo();
                        self.doc = CadDocument::demo_flange();
                        self.selected_body_id = self.doc.bodies.first().map(|b| b.id);
                        self.active_sketch_id = self.doc.sketches.first().map(|s| s.id);
                        self.camera = Camera3D::default();
                        self.status_message = "Загружена демо-деталь: Фланец приводного вала".to_string();
                    }
                    if ui.button("📂 Открыть").clicked() {
                        self.handle_file_open();
                    }
                    if ui.button("💾 Сохранить").clicked() {
                        self.handle_file_save();
                    }

                    ui.separator();

                    if ui
                        .add_enabled(!self.undo_stack.is_empty(), egui::Button::new("↶"))
                        .on_hover_text("Отменить (Ctrl+Z)")
                        .clicked()
                    {
                        self.undo();
                    }
                    if ui
                        .add_enabled(!self.redo_stack.is_empty(), egui::Button::new("↷"))
                        .on_hover_text("Повторить (Ctrl+Y)")
                        .clicked()
                    {
                        self.redo();
                    }

                    ui.label(
                        RichText::new(format!("  {}", self.doc.title))
                            .size(12.0)
                            .color(CadPalette::TEXT_MUTED),
                    );

                    // Right-aligned mouse navigation preset selector
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                                .monospace()
                                .size(11.0)
                                .color(CadPalette::TEXT_MUTED),
                        );
                        ui.separator();
                        egui::ComboBox::from_id_salt("nav_preset_combo")
                            .selected_text(format!("Управление: {}", self.nav_preset.label()))
                            .show_ui(ui, |ui| {
                                for p in [
                                    NavigationPreset::Fusion360,
                                    NavigationPreset::Kompas3D,
                                    NavigationPreset::AutoCAD,
                                ] {
                                    ui.selectable_value(&mut self.nav_preset, p, p.label());
                                }
                            });
                    });
                });
            });
    }

    fn render_ribbon_toolbar(
        &mut self,
        root_ui: &mut Ui,
        active_meshes: &[(u64, GeneratedMesh)],
    ) {
        let ctx = root_ui.ctx().clone();
        egui::Panel::top("nd_ribbon_bar")
            .exact_size(76.0)
            .frame(
                Frame::NONE
                    .fill(CadPalette::RIBBON_BG)
                    .inner_margin(Margin::symmetric(10, 5))
                    .stroke(Stroke::new(1.0, CadPalette::BORDER)),
            )
            .show(root_ui, |ui| {
                ui.horizontal(|ui| {
                    match self.workspace {
                        WorkspaceMode::Model3D => {
                            ribbon_group(ui, "ЭСКИЗ И КОНТУР", |ui| {
                                if ribbon_tool_button(
                                    ui,
                                    CadIcon::Select,
                                    "Выбор",
                                    self.tool_3d == Tool3D::Select,
                                    "Выделение и перемещение 3D тел (Esc)",
                                )
                                .clicked()
                                {
                                    self.tool_3d = Tool3D::Select;
                                }
                                if ribbon_tool_button(
                                    ui,
                                    CadIcon::NewSketch,
                                    "Эскиз 2D",
                                    self.show_new_sketch_popup,
                                    "Создать новый 2D эскиз на базовой плоскости XY / XZ / YZ",
                                )
                                .clicked()
                                {
                                    self.show_new_sketch_popup = !self.show_new_sketch_popup;
                                }
                                if ribbon_tool_button(
                                    ui,
                                    CadIcon::Extrude3D,
                                    "Выдавить",
                                    false,
                                    "Выдавить активный 2D эскиз в твёрдое 3D тело (E)",
                                )
                                .clicked()
                                    && let Some(sid) = self
                                        .active_sketch_id
                                        .or_else(|| self.doc.sketches.last().map(|s| s.id))
                                {
                                    self.extrude_sketch(sid);
                                }
                            });

                            ui.separator();

                            ribbon_group(ui, "ТВЕРДОТЕЛЬНОЕ 3D СОЗДАНИЕ", |ui| {
                                if ribbon_tool_button(
                                    ui,
                                    CadIcon::Box3D,
                                    "Блок",
                                    false,
                                    "Создать параллелепипед / плиту (BOX)",
                                )
                                .clicked()
                                {
                                    self.spawn_primitive(
                                        BodyShape::Box {
                                            width: 60.0,
                                            depth: 45.0,
                                            height: 25.0,
                                            chamfer: 0.0,
                                        },
                                        "Блок",
                                    );
                                }
                                if ribbon_tool_button(
                                    ui,
                                    CadIcon::Cylinder3D,
                                    "Цилиндр",
                                    false,
                                    "Создать цилиндр или полую втулку (CYL)",
                                )
                                .clicked()
                                {
                                    self.spawn_primitive(
                                        BodyShape::Cylinder {
                                            radius: 22.0,
                                            inner_radius: 0.0,
                                            height: 45.0,
                                            segments: 48,
                                        },
                                        "Цилиндр",
                                    );
                                }
                                if ribbon_tool_button(
                                    ui,
                                    CadIcon::Sphere3D,
                                    "Сфера",
                                    false,
                                    "Создать сферу (SPHERE)",
                                )
                                .clicked()
                                {
                                    self.spawn_primitive(
                                        BodyShape::Sphere {
                                            radius: 24.0,
                                            segments: 40,
                                        },
                                        "Сфера",
                                    );
                                }
                                if ribbon_tool_button(
                                    ui,
                                    CadIcon::Cone3D,
                                    "Конус",
                                    false,
                                    "Создать конус / усечённый конус (CONE)",
                                )
                                .clicked()
                                {
                                    self.spawn_primitive(
                                        BodyShape::Cone {
                                            bottom_radius: 24.0,
                                            top_radius: 8.0,
                                            height: 40.0,
                                            segments: 48,
                                        },
                                        "Конус",
                                    );
                                }
                                if ribbon_tool_button(
                                    ui,
                                    CadIcon::Torus3D,
                                    "Тор",
                                    false,
                                    "Создать кольцо / тор (TORUS)",
                                )
                                .clicked()
                                {
                                    self.spawn_primitive(
                                        BodyShape::Torus {
                                            major_radius: 28.0,
                                            minor_radius: 7.0,
                                            segments: 48,
                                        },
                                        "Тор",
                                    );
                                }
                            });

                            ui.separator();

                            ribbon_group(ui, "ИНСПЕКТОР И ВИД", |ui| {
                                if ribbon_tool_button(
                                    ui,
                                    CadIcon::Measure,
                                    "Рулетка",
                                    self.tool_3d == Tool3D::Measure,
                                    "Измерить точное 3D расстояние между двумя точками",
                                )
                                .clicked()
                                {
                                    self.tool_3d = if self.tool_3d == Tool3D::Measure {
                                        Tool3D::Select
                                    } else {
                                        self.measure_p1 = None;
                                        self.measure_p2 = None;
                                        Tool3D::Measure
                                    };
                                }
                                if ribbon_tool_button(
                                    ui,
                                    CadIcon::SectionCut,
                                    "Сечение",
                                    self.section.enabled,
                                    "Включить/выключить плоскость разреза 3D модели",
                                )
                                .clicked()
                                {
                                    self.section.enabled = !self.section.enabled;
                                }
                                if ribbon_tool_button(
                                    ui,
                                    CadIcon::FitView,
                                    "Вписать",
                                    false,
                                    "Показать всю модель на экране (F / 2×СКМ)",
                                )
                                .clicked()
                                {
                                    let (mn, mx) = CadDocument::scene_bounds(active_meshes);
                                    self.camera.fit_bounds(mn, mx);
                                }
                            });

                            ui.separator();

                            ribbon_group(ui, "ЧЕРТЁЖ И ЭКСПОРТ", |ui| {
                                if ribbon_tool_button(
                                    ui,
                                    CadIcon::DrawingSheet,
                                    "Чертёж ГОСТ",
                                    false,
                                    "Перейти к ассоциативному 2D чертежу по ГОСТ ЕСКД",
                                )
                                .clicked()
                                {
                                    self.workspace = WorkspaceMode::Drawing2D;
                                    self.needs_sheet_fit = true;
                                }
                                if ribbon_tool_button(
                                    ui,
                                    CadIcon::ExportStl,
                                    "Экспорт STL",
                                    false,
                                    "Экспортировать 3D модель в STL для 3D-печати / ЧПУ",
                                )
                                .clicked()
                                {
                                    self.handle_export_stl(active_meshes);
                                }
                                if ribbon_tool_button(
                                    ui,
                                    CadIcon::ExportDxf,
                                    "Экспорт DXF",
                                    false,
                                    "Экспортировать 2D чертёж в формат AutoCAD (.dxf)",
                                )
                                .clicked()
                                {
                                    self.handle_export_dxf(active_meshes);
                                }
                            });
                        }

                        WorkspaceMode::Sketch2D => {
                            ribbon_group(ui, "ГЕОМЕТРИЯ 2D ЭСКИЗА", |ui| {
                                for (icon, label, tool, tip) in [
                                    (CadIcon::Select, "Выбор", SketchTool::Select, "Выбор (Esc)"),
                                    (
                                        CadIcon::Line2D,
                                        "Отрезок",
                                        SketchTool::Line,
                                        "Нарисовать отрезок по 2 точкам (L)",
                                    ),
                                    (
                                        CadIcon::Rect2D,
                                        "Прямоуг.",
                                        SketchTool::Rectangle,
                                        "Нарисовать прямоугольник по 2 углам (R)",
                                    ),
                                    (
                                        CadIcon::Circle2D,
                                        "Окружн.",
                                        SketchTool::Circle,
                                        "Нарисовать окружность по центру и радиусу (C)",
                                    ),
                                    (
                                        CadIcon::Polyline2D,
                                        "Контур",
                                        SketchTool::Polyline,
                                        "Многосегментная полилиния; клик в первую точку замыкает контур",
                                    ),
                                    (
                                        CadIcon::Dimension,
                                        "Размер",
                                        SketchTool::Dimension,
                                        "Проставить размер на эскизе (D)",
                                    ),
                                ] {
                                    if ribbon_tool_button(
                                        ui,
                                        icon,
                                        label,
                                        self.sketch_tool == tool,
                                        tip,
                                    )
                                    .clicked()
                                    {
                                        self.sketch_tool = tool;
                                        self.clear_sketch_in_progress();
                                        self.status_message =
                                            format!("Эскиз: {}", tool.label_ru());
                                    }
                                }
                            });

                            ui.separator();

                            ribbon_group(ui, "ПРИВЯЗКИ И ВИД", |ui| {
                                ui.vertical(|ui| {
                                    ui.checkbox(&mut self.snap_objects, "Узлы / Центры");
                                    ui.checkbox(&mut self.snap_grid, "Шаг сетки");
                                });
                                if ribbon_tool_button(
                                    ui,
                                    CadIcon::FitView,
                                    "Нормаль",
                                    false,
                                    "Повернуть камеру перпендикулярно плоскости эскиза",
                                )
                                .clicked()
                                    && let Some(sid) = self.active_sketch_id
                                    && let Some(sk) = self.doc.sketches.iter().find(|s| s.id == sid)
                                {
                                    self.camera.set_standard_view(sk.plane.standard_view());
                                }
                            });

                            ui.separator();

                            ribbon_group(ui, "ОПЕРАЦИИ 3D", |ui| {
                                if ribbon_tool_button(
                                    ui,
                                    CadIcon::Extrude3D,
                                    "Выдавить",
                                    false,
                                    "Выдавить замкнутый контур эскиза в 3D тело (E)",
                                )
                                .clicked()
                                    && let Some(sid) = self.active_sketch_id
                                {
                                    self.extrude_sketch(sid);
                                }

                                let finish_btn = egui::Button::new(
                                    RichText::new("✓ Принять эскиз")
                                        .strong()
                                        .size(12.5)
                                        .color(Color32::WHITE),
                                )
                                .fill(CadPalette::ACCENT_GREEN)
                                .min_size(egui::vec2(124.0, 48.0));
                                if ui.add(finish_btn).clicked() {
                                    self.clear_sketch_in_progress();
                                    self.workspace = WorkspaceMode::Model3D;
                                    self.camera.set_standard_view(StandardView::Isometric);
                                    self.status_message = "Эскиз завершён".to_string();
                                }
                            });
                        }

                        WorkspaceMode::Drawing2D => {
                            ribbon_group(ui, "ЧЕРЧЕНИЕ ГОСТ ЕСКД", |ui| {
                                for (icon, lbl, tool, tip) in [
                                    (CadIcon::Select, "Выбор", Draft2DTool::Select, "Навигация (Esc)"),
                                    (
                                        CadIcon::Line2D,
                                        "Отрезок",
                                        Draft2DTool::Line,
                                        "Сплошная основная линия ГОСТ (L)",
                                    ),
                                    (
                                        CadIcon::Polyline2D,
                                        "Осевая",
                                        Draft2DTool::Centerline,
                                        "Штрихпунктирная осевая линия ГОСТ",
                                    ),
                                    (
                                        CadIcon::Circle2D,
                                        "Окружн.",
                                        Draft2DTool::Circle,
                                        "Окружность (C)",
                                    ),
                                    (
                                        CadIcon::Rect2D,
                                        "Прямоуг.",
                                        Draft2DTool::Rectangle,
                                        "Прямоугольник (R)",
                                    ),
                                    (
                                        CadIcon::Dimension,
                                        "Размер",
                                        Draft2DTool::LinearDim,
                                        "Линейный размер ГОСТ со стрелками (D)",
                                    ),
                                    (
                                        CadIcon::NoteText,
                                        "Текст",
                                        Draft2DTool::Note,
                                        "Разместить текстовую надпись / тех. требования",
                                    ),
                                ] {
                                    if ribbon_tool_button(
                                        ui,
                                        icon,
                                        lbl,
                                        self.draft_2d.tool == tool,
                                        tip,
                                    )
                                    .clicked()
                                    {
                                        self.draft_2d.tool = tool;
                                        self.draft_2d.pending_start_mm = None;
                                        self.draft_2d.pending_dim_pair = None;
                                        self.status_message =
                                            format!("Чертёж ЕСКД: {}", tool.label_ru());
                                    }
                                }
                            });

                            ui.separator();

                            ribbon_group(ui, "ЛИСТ И ПРОЕКЦИИ 3D", |ui| {
                                ui.vertical(|ui| {
                                    ui.horizontal(|ui| {
                                        egui::ComboBox::from_id_salt("sheet_fmt_cb")
                                            .width(135.0)
                                            .selected_text(self.doc.drawing.format.name_ru())
                                            .show_ui(ui, |ui| {
                                                for fmt in SheetFormat::ALL {
                                                    if ui
                                                        .selectable_value(
                                                            &mut self.doc.drawing.format,
                                                            fmt,
                                                            fmt.name_ru(),
                                                        )
                                                        .changed()
                                                    {
                                                        self.needs_sheet_fit = true;
                                                    }
                                                }
                                            });
                                        egui::ComboBox::from_id_salt("sheet_scale_cb")
                                            .width(72.0)
                                            .selected_text(format!(
                                                "М {}",
                                                self.doc.drawing.title_block.scale_label
                                            ))
                                            .show_ui(ui, |ui| {
                                                for (sc, lbl) in [
                                                    (0.5_f32, "1:2"),
                                                    (1.0, "1:1"),
                                                    (2.0, "2:1"),
                                                ] {
                                                    if ui
                                                        .selectable_label(
                                                            (self.doc.drawing.scale - sc).abs()
                                                                < 0.01,
                                                            lbl,
                                                        )
                                                        .clicked()
                                                    {
                                                        self.doc.drawing.scale = sc;
                                                        self.doc.drawing.title_block.scale_label =
                                                            lbl.to_string();
                                                    }
                                                }
                                            });
                                    });
                                    ui.horizontal(|ui| {
                                        ui.checkbox(
                                            &mut self.doc.drawing.show_auto_projections,
                                            "Виды 3D",
                                        );
                                        ui.checkbox(
                                            &mut self.doc.drawing.show_auto_dimensions,
                                            "Габариты",
                                        );
                                        let theme_lbl = if self.doc.drawing.dark_paper {
                                            "Лист: Тёмный"
                                        } else {
                                            "Лист: Белый ГОСТ"
                                        };
                                        if ui.button(theme_lbl).clicked() {
                                            self.doc.drawing.dark_paper =
                                                !self.doc.drawing.dark_paper;
                                        }
                                    });
                                });
                            });

                            ui.separator();

                            ribbon_group(ui, "ЭКСПОРТ ЧЕРТЕЖА", |ui| {
                                if ribbon_tool_button(
                                    ui,
                                    CadIcon::FitView,
                                    "Весь лист",
                                    false,
                                    "Вписать чертёжный лист в окно (F / 2×СКМ)",
                                )
                                .clicked()
                                {
                                    self.needs_sheet_fit = true;
                                }
                                if ribbon_tool_button(
                                    ui,
                                    CadIcon::ExportDxf,
                                    "В AutoCAD",
                                    false,
                                    "Сохранить чертёж со штампом и проекциями в формат .DXF",
                                )
                                .clicked()
                                {
                                    self.handle_export_dxf(active_meshes);
                                }
                            });
                        }
                    }
                });
            });

        // Optional Plane Picker popup when "Эскиз 2D" is clicked
        if self.show_new_sketch_popup {
            let mut open = true;
            let mut chosen_plane = None;
            egui::Window::new("Выбор плоскости нового 2D эскиза")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::LEFT_TOP, egui::vec2(270.0, 118.0))
                .show(&ctx, |ui| {
                    ui.label("Выберите базовую координатную плоскость:");
                    ui.add_space(4.0);
                    for p in SketchPlane::ALL {
                        if ui
                            .add_sized([250.0, 28.0], egui::Button::new(p.name_ru()))
                            .clicked()
                        {
                            chosen_plane = Some(p);
                        }
                    }
                });
            if let Some(p) = chosen_plane {
                self.show_new_sketch_popup = false;
                self.start_new_sketch(p, 0.0);
            } else {
                self.show_new_sketch_popup = open;
            }
        }
    }

    fn render_left_browser(
        &mut self,
        root_ui: &mut Ui,
        active_meshes: &[(u64, GeneratedMesh)],
    ) {
        let total_mass = self.doc.total_mass_grams(active_meshes);

        egui::Panel::left("nd_left_browser")
            .default_size(246.0)
            .size_range(200.0..=340.0)
            .frame(
                Frame::NONE
                    .fill(CadPalette::PANEL_BG)
                    .inner_margin(Margin::same(8))
                    .stroke(Stroke::new(1.0, CadPalette::BORDER)),
            )
            .show(root_ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("БРАУЗЕР ПРОЕКТА")
                            .strong()
                            .size(11.5)
                            .color(CadPalette::TEXT_MUTED),
                    );
                });
                ui.separator();

                egui::ScrollArea::vertical().show(ui, |ui| {
                    // 1. Document Settings
                    egui::CollapsingHeader::new(RichText::new("📁 Параметры документа").strong())
                        .default_open(true)
                        .show(ui, |ui| {
                            ui.label("Единицы измерения: мм (ГОСТ)");
                            let mass_txt = if total_mass >= 1000.0 {
                                format!("Масса сборки: {:.3} кг", total_mass / 1000.0)
                            } else {
                                format!("Масса сборки: {:.1} г", total_mass)
                            };
                            ui.label(RichText::new(mass_txt).color(CadPalette::ACCENT_BLUE));
                        });

                    ui.add_space(4.0);

                    // 2. Named Views
                    egui::CollapsingHeader::new(RichText::new("🧭 Именованные виды").strong())
                        .default_open(false)
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                for v in [
                                    StandardView::Isometric,
                                    StandardView::Front,
                                    StandardView::Top,
                                    StandardView::Right,
                                ] {
                                    if ui.small_button(v.ru_name()).clicked() {
                                        self.camera.set_standard_view(v);
                                    }
                                }
                            });
                        });

                    ui.add_space(4.0);

                    // 3. Origin (Начало координат)
                    egui::CollapsingHeader::new(RichText::new("⌖ Начало координат").strong())
                        .default_open(true)
                        .show(ui, |ui| {
                            ui.checkbox(&mut self.doc.show_origin_planes, "Базовые плоскости");
                            ui.checkbox(&mut self.doc.show_origin_axes, "Оси X / Y / Z");
                            ui.checkbox(&mut self.doc.show_grid, "Рабочая сетка (мм)");
                            ui.horizontal(|ui| {
                                ui.label("Эскиз на:");
                                for p in SketchPlane::ALL {
                                    if ui
                                        .small_button(p.short_label())
                                        .on_hover_text(format!("Новый эскиз на {}", p.name_ru()))
                                        .clicked()
                                    {
                                        self.start_new_sketch(p, 0.0);
                                    }
                                }
                            });
                        });

                    ui.add_space(4.0);

                    // 4. Solid Bodies (Тела)
                    let bodies_header = format!("🧊 Тела ({})", self.doc.bodies.len());
                    egui::CollapsingHeader::new(RichText::new(bodies_header).strong())
                        .default_open(true)
                        .show(ui, |ui| {
                            let mut to_delete = None;
                            for i in 0..self.doc.bodies.len() {
                                let bid = self.doc.bodies[i].id;
                                let active_in_tl = self.doc.is_body_active_in_timeline(bid);
                                let is_sel = self.selected_body_id == Some(bid);

                                ui.horizontal(|ui| {
                                    let eye = if self.doc.bodies[i].visible { "👁" } else { "○" };
                                    if ui
                                        .small_button(eye)
                                        .on_hover_text("Видимость тела")
                                        .clicked()
                                    {
                                        self.doc.bodies[i].visible = !self.doc.bodies[i].visible;
                                    }

                                    let mut lbl = RichText::new(&self.doc.bodies[i].name);
                                    if !active_in_tl {
                                        lbl = lbl.strikethrough().color(CadPalette::TEXT_MUTED);
                                    } else if is_sel {
                                        lbl = lbl.strong().color(Color32::WHITE);
                                    }

                                    if ui.selectable_label(is_sel, lbl).clicked() {
                                        self.selected_body_id = Some(bid);
                                        self.workspace = WorkspaceMode::Model3D;
                                    }

                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui
                                                .small_button("✕")
                                                .on_hover_text("Удалить тело")
                                                .clicked()
                                            {
                                                to_delete = Some(bid);
                                            }
                                        },
                                    );
                                });
                            }
                            if let Some(bid) = to_delete {
                                self.push_undo();
                                self.doc.delete_body(bid);
                                if self.selected_body_id == Some(bid) {
                                    self.selected_body_id = None;
                                }
                            }
                        });

                    ui.add_space(4.0);

                    // 5. 2D Sketches (Эскизы)
                    let sk_header = format!("📐 Эскизы ({})", self.doc.sketches.len());
                    egui::CollapsingHeader::new(RichText::new(sk_header).strong())
                        .default_open(true)
                        .show(ui, |ui| {
                            let mut extrude_req = None;
                            let mut edit_req = None;
                            let mut del_sk_req = None;
                            for i in 0..self.doc.sketches.len() {
                                let sid = self.doc.sketches[i].id;
                                let is_sel = self.active_sketch_id == Some(sid);
                                ui.horizontal(|ui| {
                                    let eye = if self.doc.sketches[i].visible {
                                        "👁"
                                    } else {
                                        "○"
                                    };
                                    if ui.small_button(eye).clicked() {
                                        self.doc.sketches[i].visible =
                                            !self.doc.sketches[i].visible;
                                    }
                                    if ui
                                        .selectable_label(is_sel, &self.doc.sketches[i].name)
                                        .clicked()
                                    {
                                        self.active_sketch_id = Some(sid);
                                    }
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui
                                                .small_button("✕")
                                                .on_hover_text("Удалить эскиз")
                                                .clicked()
                                            {
                                                del_sk_req = Some(sid);
                                            }
                                            if ui
                                                .small_button("⬆")
                                                .on_hover_text("Выдавить эскиз в 3D")
                                                .clicked()
                                            {
                                                extrude_req = Some(sid);
                                            }
                                            if ui
                                                .small_button("✎")
                                                .on_hover_text("Редактировать 2D эскиз")
                                                .clicked()
                                            {
                                                edit_req = Some((sid, self.doc.sketches[i].plane));
                                            }
                                        },
                                    );
                                });
                            }
                            if let Some(sid) = del_sk_req {
                                self.push_undo();
                                self.doc.delete_sketch(sid);
                                if self.active_sketch_id == Some(sid) {
                                    self.active_sketch_id =
                                        self.doc.sketches.first().map(|s| s.id);
                                }
                            }
                            if let Some((sid, plane)) = edit_req {
                                self.active_sketch_id = Some(sid);
                                self.workspace = WorkspaceMode::Sketch2D;
                                self.camera.set_standard_view(plane.standard_view());
                            }
                            if let Some(sid) = extrude_req {
                                self.active_sketch_id = Some(sid);
                                self.extrude_sketch(sid);
                            }
                        });

                    ui.add_space(4.0);

                    // 6. GOST Drawing Sheet
                    egui::CollapsingHeader::new(RichText::new("📋 Листы чертежа (ЕСКД)").strong())
                        .default_open(true)
                        .show(ui, |ui| {
                            let active = self.workspace == WorkspaceMode::Drawing2D;
                            let lbl = format!(
                                "Лист 1 — {}",
                                self.doc.drawing.title_block.designation
                            );
                            if ui.selectable_label(active, lbl).clicked() {
                                self.workspace = WorkspaceMode::Drawing2D;
                                self.needs_sheet_fit = true;
                            }
                        });
                });
            });
    }

    fn render_right_inspector(
        &mut self,
        root_ui: &mut Ui,
        active_meshes: &[(u64, GeneratedMesh)],
    ) {
        egui::Panel::right("nd_right_inspector")
            .default_size(278.0)
            .size_range(230.0..=370.0)
            .frame(
                Frame::NONE
                    .fill(CadPalette::PANEL_BG)
                    .inner_margin(Margin::same(9))
                    .stroke(Stroke::new(1.0, CadPalette::BORDER)),
            )
            .show(root_ui, |ui| {
                ui.label(
                    RichText::new("ИНСПЕКТОР СВОЙСТВ")
                        .strong()
                        .size(11.5)
                        .color(CadPalette::TEXT_MUTED),
                );
                ui.separator();

                egui::ScrollArea::vertical().show(ui, |ui| {
                    match self.workspace {
                        WorkspaceMode::Drawing2D => {
                            self.render_drawing_inspector(ui, active_meshes);
                        }
                        WorkspaceMode::Sketch2D => {
                            self.render_sketch_inspector(ui);
                        }
                        WorkspaceMode::Model3D => {
                            self.render_body_inspector(ui, active_meshes);
                        }
                    }

                    if self.section.enabled {
                        ui.add_space(10.0);
                        ui.separator();
                        ui.label(
                            RichText::new("ПЛОСКОСТЬ СЕЧЕНИЯ 3D")
                                .strong()
                                .color(CadPalette::ACCENT_ORANGE),
                        );
                        ui.horizontal(|ui| {
                            ui.label("Ось разреза:");
                            ui.selectable_value(&mut self.section.axis, 0, "X");
                            ui.selectable_value(&mut self.section.axis, 1, "Y");
                            ui.selectable_value(&mut self.section.axis, 2, "Z");
                        });
                        ui.add(
                            egui::Slider::new(&mut self.section.offset_mm, -120.0..=120.0)
                                .text("Смещение (мм)"),
                        );
                    }
                });
            });
    }

    fn render_body_inspector(
        &mut self,
        ui: &mut Ui,
        active_meshes: &[(u64, GeneratedMesh)],
    ) {
        let Some(sel_id) = self.selected_body_id else {
            ui.label(
                RichText::new(
                    "Тело не выбрано.\n\nКликните ЛКМ по детали в 3D-окне или выберите объект в Браузере проекта слева.",
                )
                .color(CadPalette::TEXT_MUTED),
            );
            return;
        };

        let Some(body_idx) = self.doc.bodies.iter().position(|b| b.id == sel_id) else {
            return;
        };

        let mut duplicate_clicked = false;
        let mut delete_clicked = false;

        {
            let body = &mut self.doc.bodies[body_idx];
            ui.label(
                RichText::new(format!("Тип: {}", body.shape.kind_ru()))
                    .size(11.5)
                    .color(CadPalette::ACCENT_BLUE),
            );
            ui.horizontal(|ui| {
                ui.label("Имя:");
                ui.text_edit_singleline(&mut body.name);
            });

            ui.horizontal(|ui| {
                ui.label("Материал:");
                egui::ComboBox::from_id_salt("body_mat_cb")
                    .selected_text(body.material.name_ru())
                    .show_ui(ui, |ui| {
                        for m in MaterialPreset::ALL {
                            if ui
                                .selectable_value(&mut body.material, m, m.name_ru())
                                .changed()
                            {
                                body.color = m.default_color();
                            }
                        }
                    });
            });

            ui.horizontal(|ui| {
                ui.label("Цвет грани:");
                ui.color_edit_button_rgb(&mut body.color);
            });

            ui.add_space(6.0);
            Frame::NONE
                .fill(CadPalette::GROUP_BG)
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::same(8))
                .stroke(Stroke::new(1.0, CadPalette::BORDER))
                .show(ui, |ui| {
                    ui.label(RichText::new("Геометрические размеры (мм)").strong());
                    egui::Grid::new("shape_params_grid")
                        .num_columns(2)
                        .spacing([10.0, 5.0])
                        .show(ui, |ui| match &mut body.shape {
                            BodyShape::Box {
                                width,
                                depth,
                                height,
                                chamfer,
                            } => {
                                ui.label("Ширина X:");
                                ui.add(DragValue::new(width).range(1.0..=2000.0).speed(0.5).suffix(" мм"));
                                ui.end_row();
                                ui.label("Глубина Y:");
                                ui.add(DragValue::new(depth).range(1.0..=2000.0).speed(0.5).suffix(" мм"));
                                ui.end_row();
                                ui.label("Высота Z:");
                                ui.add(DragValue::new(height).range(1.0..=2000.0).speed(0.5).suffix(" мм"));
                                ui.end_row();
                                ui.label("Фаска углов:");
                                ui.add(DragValue::new(chamfer).range(0.0..=500.0).speed(0.25).suffix(" мм"));
                                ui.end_row();
                            }
                            BodyShape::Cylinder {
                                radius,
                                inner_radius,
                                height,
                                segments,
                            } => {
                                ui.label("Наружн. радиус R:");
                                ui.add(DragValue::new(radius).range(1.0..=1000.0).speed(0.5).suffix(" мм"));
                                ui.end_row();
                                ui.label("Внутр. отв. r:");
                                ui.add(DragValue::new(inner_radius).range(0.0..=999.0).speed(0.5).suffix(" мм"));
                                ui.end_row();
                                ui.label("Высота H:");
                                ui.add(DragValue::new(height).range(1.0..=2000.0).speed(0.5).suffix(" мм"));
                                ui.end_row();
                                ui.label("Точность граней:");
                                ui.add(DragValue::new(segments).range(12..=128));
                                ui.end_row();
                            }
                            BodyShape::Sphere { radius, segments } => {
                                ui.label("Радиус R:");
                                ui.add(DragValue::new(radius).range(1.0..=1000.0).speed(0.5).suffix(" мм"));
                                ui.end_row();
                                ui.label("Сегменты:");
                                ui.add(DragValue::new(segments).range(12..=96));
                                ui.end_row();
                            }
                            BodyShape::Cone {
                                bottom_radius,
                                top_radius,
                                height,
                                segments,
                            } => {
                                ui.label("Нижний R1:");
                                ui.add(DragValue::new(bottom_radius).range(0.5..=1000.0).speed(0.5).suffix(" мм"));
                                ui.end_row();
                                ui.label("Верхний R2:");
                                ui.add(DragValue::new(top_radius).range(0.0..=1000.0).speed(0.5).suffix(" мм"));
                                ui.end_row();
                                ui.label("Высота H:");
                                ui.add(DragValue::new(height).range(1.0..=2000.0).speed(0.5).suffix(" мм"));
                                ui.end_row();
                                ui.label("Сегменты:");
                                ui.add(DragValue::new(segments).range(12..=128));
                                ui.end_row();
                            }
                            BodyShape::Torus {
                                major_radius,
                                minor_radius,
                                segments,
                            } => {
                                ui.label("Большой R:");
                                ui.add(DragValue::new(major_radius).range(2.0..=1000.0).speed(0.5).suffix(" мм"));
                                ui.end_row();
                                ui.label("Сечение r:");
                                ui.add(DragValue::new(minor_radius).range(0.5..=500.0).speed(0.25).suffix(" мм"));
                                ui.end_row();
                                ui.label("Сегменты:");
                                ui.add(DragValue::new(segments).range(12..=96));
                                ui.end_row();
                            }
                            BodyShape::Extrude {
                                depth, symmetric, ..
                            } => {
                                ui.label("Дистанция:");
                                ui.add(DragValue::new(depth).range(-2000.0..=2000.0).speed(0.5).suffix(" мм"));
                                ui.end_row();
                                ui.label("Направление:");
                                ui.checkbox(symmetric, "Симметрично");
                                ui.end_row();
                            }
                        });
                });

            ui.add_space(6.0);
            Frame::NONE
                .fill(CadPalette::GROUP_BG)
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::same(8))
                .stroke(Stroke::new(1.0, CadPalette::BORDER))
                .show(ui, |ui| {
                    ui.label(RichText::new("Положение и ориентация").strong());
                    ui.horizontal(|ui| {
                        ui.colored_label(CadPalette::AXIS_X, "X:");
                        ui.add(DragValue::new(&mut body.transform.position[0]).speed(0.5));
                        ui.colored_label(CadPalette::AXIS_Y, "Y:");
                        ui.add(DragValue::new(&mut body.transform.position[1]).speed(0.5));
                        ui.colored_label(CadPalette::AXIS_Z, "Z:");
                        ui.add(DragValue::new(&mut body.transform.position[2]).speed(0.5));
                    });
                    ui.horizontal(|ui| {
                        ui.label("Поворот°:");
                        ui.add(DragValue::new(&mut body.transform.rotation_deg[0]).speed(1.0).suffix("°"));
                        ui.add(DragValue::new(&mut body.transform.rotation_deg[1]).speed(1.0).suffix("°"));
                        ui.add(DragValue::new(&mut body.transform.rotation_deg[2]).speed(1.0).suffix("°"));
                    });
                });

            // Physical MЦХ properties (Area, Volume, Mass)
            if let Some((_, mesh)) = active_meshes.iter().find(|(id, _)| *id == sel_id) {
                let vol_cm3 = mesh.volume_mm3 / 1000.0;
                let mass_g = vol_cm3 * body.material.density_g_cm3();
                let span = mesh.aabb_max - mesh.aabb_min;
                ui.add_space(6.0);
                Frame::NONE
                    .fill(CadPalette::GROUP_BG)
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::same(8))
                    .stroke(Stroke::new(1.0, CadPalette::BORDER))
                    .show(ui, |ui| {
                        ui.label(RichText::new("Физические свойства (МЦХ)").strong());
                        ui.label(format!(
                            "Габариты: {:.1} × {:.1} × {:.1} мм",
                            span.x, span.y, span.z
                        ));
                        ui.label(format!("Площадь: {:.1} см²", mesh.area_mm2 / 100.0));
                        ui.label(format!("Объём: {:.2} см³", vol_cm3));
                        ui.label(format!(
                            "Плотность: {:.2} г/см³",
                            body.material.density_g_cm3()
                        ));
                        ui.label(
                            RichText::new(format!("Расчётная масса: {:.1} г", mass_g))
                                .strong()
                                .color(CadPalette::ACCENT_BLUE),
                        );
                    });
            }

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("⧉ Дублировать").clicked() {
                    duplicate_clicked = true;
                }
                if ui.button("🗑 Удалить").clicked() {
                    delete_clicked = true;
                }
            });
        }

        if duplicate_clicked {
            self.push_undo();
            let mut copy = self.doc.bodies[body_idx].clone();
            copy.id = self.doc.alloc_id();
            copy.name = format!("{} (копия)", copy.name);
            copy.transform.position[0] += 25.0;
            let new_id = self.doc.push_body(copy);
            self.selected_body_id = Some(new_id);
        } else if delete_clicked {
            self.push_undo();
            self.doc.delete_body(sel_id);
            self.selected_body_id = None;
        }
    }

    fn render_sketch_inspector(&mut self, ui: &mut Ui) {
        let Some(sid) = self.active_sketch_id else {
            ui.label("Нет активного 2D эскиза.");
            if ui.button("+ Создать эскиз на XY").clicked() {
                self.start_new_sketch(SketchPlane::XY, 0.0);
            }
            return;
        };

        let mut extrude_now = false;
        if let Some(sk) = self.doc.sketches.iter_mut().find(|s| s.id == sid) {
            ui.label(
                RichText::new(format!("Активный эскиз • {}", sk.plane.name_ru()))
                    .color(CadPalette::ACCENT_BLUE),
            );
            ui.horizontal(|ui| {
                ui.label("Имя:");
                ui.text_edit_singleline(&mut sk.name);
            });
            ui.horizontal(|ui| {
                ui.label("Плоскость:");
                for p in SketchPlane::ALL {
                    ui.selectable_value(&mut sk.plane, p, p.short_label());
                }
            });
            ui.horizontal(|ui| {
                ui.label("Смещение плоскости:");
                ui.add(
                    DragValue::new(&mut sk.plane_offset)
                        .speed(0.5)
                        .suffix(" мм"),
                );
            });

            let closed_count = sk.extract_closed_loops(24).len();
            ui.add_space(6.0);
            Frame::NONE
                .fill(CadPalette::GROUP_BG)
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::same(8))
                .stroke(Stroke::new(1.0, CadPalette::BORDER))
                .show(ui, |ui| {
                    ui.label(RichText::new("Выдавливание контура (Extrude)").strong());
                    ui.label(format!("Замкнутых профилей: {closed_count}"));
                    ui.horizontal(|ui| {
                        ui.label("Глубина:");
                        ui.add(
                            DragValue::new(&mut self.new_extrude_depth)
                                .range(-1000.0..=1000.0)
                                .speed(0.5)
                                .suffix(" мм"),
                        );
                    });
                    ui.checkbox(&mut self.new_extrude_symmetric, "Симметрично от плоскости");
                    if ui
                        .add_enabled(
                            closed_count > 0,
                            egui::Button::new("⬆ Создать 3D Выдавливание")
                                .fill(CadPalette::ACCENT_BLUE),
                        )
                        .clicked()
                    {
                        extrude_now = true;
                    }
                });

            ui.add_space(6.0);
            ui.label(format!("Примитивов в эскизе: {}", sk.entities.len()));
            if !sk.entities.is_empty() && ui.button("Очистить примитивы эскиза").clicked() {
                sk.entities.clear();
            }
        }

        if extrude_now {
            self.extrude_sketch(sid);
        }
    }

    fn render_drawing_inspector(
        &mut self,
        ui: &mut Ui,
        active_meshes: &[(u64, GeneratedMesh)],
    ) {
        ui.label(
            RichText::new("Штамп ГОСТ 2.104-2006 (Форма 1)")
                .strong()
                .color(CadPalette::ACCENT_BLUE),
        );
        let tb = &mut self.doc.drawing.title_block;
        egui::Grid::new("gost_tb_grid")
            .num_columns(2)
            .spacing([8.0, 5.0])
            .show(ui, |ui| {
                ui.label("Обозначение:");
                ui.text_edit_singleline(&mut tb.designation);
                ui.end_row();
                ui.label("Наименование:");
                ui.text_edit_singleline(&mut tb.part_title);
                ui.end_row();
                ui.label("Материал:");
                ui.text_edit_singleline(&mut tb.material);
                ui.end_row();
                ui.label("Организация:");
                ui.text_edit_singleline(&mut tb.organization);
                ui.end_row();
                ui.label("Разработал:");
                ui.text_edit_singleline(&mut tb.author);
                ui.end_row();
                ui.label("Проверил:");
                ui.text_edit_singleline(&mut tb.checker);
                ui.end_row();
                ui.label("Литера:");
                ui.text_edit_singleline(&mut tb.litera);
                ui.end_row();
            });

        ui.add_space(6.0);
        ui.checkbox(&mut self.doc.drawing.show_isometric_view, "Вид Изометрии 3D");

        if self.draft_2d.tool == Draft2DTool::Note {
            ui.separator();
            ui.label("Текст для размещения на листе:");
            ui.text_edit_multiline(&mut self.draft_2d.note_buffer);
        }

        ui.add_space(6.0);
        ui.label(format!(
            "Ручных элементов на чертеже: {}",
            self.doc.drawing.entities.len()
        ));
        if !self.doc.drawing.entities.is_empty()
            && ui.button("Удалить последний элемент 2D").clicked()
        {
            self.push_undo();
            self.doc.drawing.entities.pop();
        }

        ui.add_space(8.0);
        if ui
            .add_sized(
                [ui.available_width(), 30.0],
                egui::Button::new("📐 Экспортировать чертёж в .DXF").fill(CadPalette::ACCENT_BLUE),
            )
            .clicked()
        {
            self.handle_export_dxf(active_meshes);
        }
    }

    fn render_bottom_bars(
        &mut self,
        root_ui: &mut Ui,
        active_meshes: &[(u64, GeneratedMesh)],
    ) {
        // Bottom Status + AutoCAD Command Line + Fusion 360 Parametric Timeline
        egui::Panel::bottom("nd_bottom_status")
            .exact_size(62.0)
            .frame(
                Frame::NONE
                    .fill(CadPalette::HEADER_BG)
                    .inner_margin(Margin::symmetric(10, 4))
                    .stroke(Stroke::new(1.0, CadPalette::BORDER)),
            )
            .show(root_ui, |ui| {
                // Row 1: Parametric History Timeline (Fusion 360 style)
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("ИСТОРИЯ:")
                            .strong()
                            .size(10.5)
                            .color(CadPalette::TEXT_MUTED),
                    );
                    if ui
                        .small_button("|◄")
                        .on_hover_text("В начало истории построения")
                        .clicked()
                    {
                        self.doc.timeline_cursor = 0;
                    }
                    if ui
                        .small_button("◄")
                        .on_hover_text("Откатить на 1 операцию назад")
                        .clicked()
                    {
                        self.doc.timeline_cursor = self.doc.timeline_cursor.saturating_sub(1);
                    }

                    egui::ScrollArea::horizontal()
                        .max_width((ui.available_width() - 140.0).max(120.0))
                        .show(ui, |ui| {
                            for (idx, feat) in self.doc.timeline.iter().enumerate() {
                                let active = idx < self.doc.timeline_cursor;
                                let icon = match feat.kind {
                                    FeatureKind::Sketch => "📐",
                                    FeatureKind::SolidBody => "🧊",
                                };
                                let chip_txt = format!("{icon} {}", feat.label);
                                let resp = ui.selectable_label(
                                    active,
                                    RichText::new(chip_txt).size(11.0).color(if active {
                                        CadPalette::TEXT_PRIMARY
                                    } else {
                                        CadPalette::TEXT_MUTED
                                    }),
                                );
                                if resp.clicked() {
                                    self.doc.timeline_cursor = idx + 1;
                                    match feat.kind {
                                        FeatureKind::SolidBody => {
                                            self.selected_body_id = Some(feat.target_id);
                                        }
                                        FeatureKind::Sketch => {
                                            self.active_sketch_id = Some(feat.target_id);
                                        }
                                    }
                                }
                            }
                        });

                    if ui
                        .small_button("►")
                        .on_hover_text("Шаг вперёд по истории")
                        .clicked()
                    {
                        self.doc.timeline_cursor =
                            (self.doc.timeline_cursor + 1).min(self.doc.timeline.len());
                    }
                    if ui
                        .small_button("►|")
                        .on_hover_text("В конец истории построения")
                        .clicked()
                    {
                        self.doc.timeline_cursor = self.doc.timeline.len();
                    }
                    ui.label(
                        RichText::new(format!(
                            "{}/{}",
                            self.doc.timeline_cursor,
                            self.doc.timeline.len()
                        ))
                        .monospace()
                        .size(11.0)
                        .color(CadPalette::ACCENT_ORANGE),
                    );
                });

                ui.add_space(2.0);

                // Row 2: AutoCAD Command Line + Coordinates + Navigation Hint + FPS
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Команда:")
                            .monospace()
                            .size(11.5)
                            .color(CadPalette::ACCENT_BLUE),
                    );
                    let cmd_edit = egui::TextEdit::singleline(&mut self.command_input)
                        .desired_width(175.0)
                        .hint_text("BOX, CYL, SKETCH, DXF...");
                    let cmd_resp = ui.add(cmd_edit);
                    if cmd_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        self.execute_command_prompt(active_meshes);
                    }

                    ui.separator();

                    let coord_txt = if self.workspace == WorkspaceMode::Drawing2D {
                        format!(
                            "Лист X: {:6.1}  Y: {:6.1} мм",
                            self.draft_2d.cursor_sheet_mm.x, self.draft_2d.cursor_sheet_mm.y
                        )
                    } else {
                        format!(
                            "X: {:6.1}  Y: {:6.1}  Z: {:6.1} мм",
                            self.cursor_world_3d.x, self.cursor_world_3d.y, self.cursor_world_3d.z
                        )
                    };
                    ui.label(
                        RichText::new(coord_txt)
                            .monospace()
                            .size(11.0)
                            .color(CadPalette::TEXT_PRIMARY),
                    );

                    ui.separator();
                    ui.label(
                        RichText::new(&self.status_message)
                            .size(11.0)
                            .color(CadPalette::TEXT_MUTED),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{:.0} FPS", self.smoothed_fps))
                                .monospace()
                                .size(11.0)
                                .color(CadPalette::ACCENT_GREEN),
                        );
                    });
                });
            });
    }

    fn render_3d_or_sketch_viewport(
        &mut self,
        ui: &mut Ui,
        active_meshes: &[(u64, GeneratedMesh)],
    ) {
        let viewport_rect = ui.available_rect_before_wrap();
        let vp_min = Vec2::new(viewport_rect.min.x, viewport_rect.min.y);
        let vp_size = Vec2::new(viewport_rect.width().max(1.0), viewport_rect.height().max(1.0));
        let aspect = vp_size.x / vp_size.y;

        // 1. Hardware OpenGL 3.3 PaintCallback
        let packet = self.build_scene_packet(aspect, active_meshes);
        if let Some(renderer) = self.gl_renderer.clone() {
            let cb = egui_glow::CallbackFn::new(move |_info, painter| {
                if let Ok(r) = renderer.lock() {
                    r.paint(painter.gl(), &packet);
                }
            });
            ui.painter().add(egui::PaintCallback {
                rect: viewport_rect,
                callback: Arc::new(cb),
            });
        } else {
            ui.painter()
                .rect_filled(viewport_rect, 0.0, Color32::from_rgb(30, 33, 39));
        }

        // 2. Allocate main viewport interaction response (underneath floating HUD widgets)
        let vp_resp = ui.allocate_rect(viewport_rect, Sense::click_and_drag());

        // 3. Draw ViewCube (top-right) & Floating Bottom HUD Bar BEFORE checking raw LMB clicks
        let vc_action = draw_view_cube(ui, viewport_rect, &self.camera);
        let mut hud_consumed = false;
        match vc_action {
            ViewCubeAction::None => {}
            ViewCubeAction::SelectView(v) => {
                self.camera.set_standard_view(v);
                hud_consumed = true;
            }
            ViewCubeAction::OrbitDelta(d) => {
                self.camera.orbit(d);
                hud_consumed = true;
            }
            ViewCubeAction::ToggleProjection => {
                self.camera.projection = match self.camera.projection {
                    ProjectionMode::Perspective => ProjectionMode::Orthographic,
                    ProjectionMode::Orthographic => ProjectionMode::Perspective,
                };
                hud_consumed = true;
            }
        }

        // Floating Bottom-Center Fusion 360 Display/Navigation Pill
        let pill_w = 480.0_f32.min(viewport_rect.width() - 24.0);
        let pill_rect = Rect::from_center_size(
            Pos2::new(viewport_rect.center().x, viewport_rect.max.y - 24.0),
            egui::vec2(pill_w, 30.0),
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(pill_rect), |ui| {
            Frame::NONE
                .fill(Color32::from_rgba_unmultiplied(32, 35, 42, 228))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::symmetric(10, 4))
                .stroke(Stroke::new(1.0, CadPalette::BORDER))
                .show(ui, |ui| {
                    ui.horizontal_centered(|ui| {
                        egui::ComboBox::from_id_salt("vis_style_hud")
                            .width(155.0)
                            .selected_text(self.visual_style.name_ru())
                            .show_ui(ui, |ui| {
                                for vs in VisualStyle::ALL {
                                    ui.selectable_value(&mut self.visual_style, vs, vs.name_ru());
                                }
                            });
                        ui.separator();
                        if ui.small_button("⛶ Вписать").clicked() {
                            let (mn, mx) = CadDocument::scene_bounds(active_meshes);
                            self.camera.fit_bounds(mn, mx);
                        }
                        if ui.small_button("⌂ Изометрия").clicked() {
                            self.camera.set_standard_view(StandardView::Isometric);
                        }
                        ui.toggle_value(&mut self.doc.show_grid, "▦ Сетка");
                        ui.toggle_value(&mut self.section.enabled, "✂ Сечение");
                    });
                });
        });
        if ui
            .ctx()
            .pointer_hover_pos()
            .is_some_and(|p| pill_rect.contains(p))
        {
            hud_consumed = true;
        }

        // Top-left Viewport Mode & Mouse Controls Banner
        let hint_painter = ui.painter_at(viewport_rect);
        hint_painter.text(
            Pos2::new(viewport_rect.min.x + 12.0, viewport_rect.min.y + 10.0),
            Align2::LEFT_TOP,
            format!(
                "[{}]  {}",
                self.nav_preset.label(),
                self.nav_preset.hint_3d()
            ),
            FontId::proportional(11.0),
            Color32::from_rgba_unmultiplied(195, 202, 214, 185),
        );

        // 4. Camera Navigation (Orbit / Pan / Zoom / Fit) matching Fusion 360, KOMPAS-3D, AutoCAD + Mac Trackpad
        let modifiers = ui.input(|i| i.modifiers);
        let mmb_drag = vp_resp.dragged_by(egui::PointerButton::Middle);
        let rmb_drag = vp_resp.dragged_by(egui::PointerButton::Secondary);
        let alt_lmb_drag = modifiers.alt && vp_resp.dragged_by(egui::PointerButton::Primary);

        if !hud_consumed {
            let drag_d = vp_resp.drag_delta();
            let d_vec = Vec2::new(drag_d.x, drag_d.y);

            match self.nav_preset {
                NavigationPreset::Fusion360 | NavigationPreset::AutoCAD => {
                    // Fusion 360 / AutoCAD: MMB = Pan, Shift+MMB (or RMB / Alt+LMB) = Orbit
                    if (mmb_drag && modifiers.shift)
                        || (rmb_drag && !modifiers.shift)
                        || alt_lmb_drag
                    {
                        self.camera.orbit(d_vec);
                    } else if mmb_drag || (rmb_drag && modifiers.shift) {
                        self.camera.pan(d_vec, vp_size.y);
                    }
                }
                NavigationPreset::Kompas3D => {
                    // KOMPAS-3D: MMB (or RMB / Alt+LMB) = Orbit in 3D (Pan in 2D sketch!), Shift+MMB = Pan
                    if self.workspace == WorkspaceMode::Sketch2D && mmb_drag && !modifiers.shift {
                        self.camera.pan(d_vec, vp_size.y);
                    } else if (mmb_drag && modifiers.shift) || (rmb_drag && modifiers.shift) {
                        self.camera.pan(d_vec, vp_size.y);
                    } else if mmb_drag || rmb_drag || alt_lmb_drag {
                        self.camera.orbit(d_vec);
                    }
                }
            }

            if vp_resp.double_clicked_by(egui::PointerButton::Middle) {
                let (mn, mx) = CadDocument::scene_bounds(active_meshes);
                self.camera.fit_bounds(mn, mx);
            }

            if vp_resp.hovered() {
                let scroll = ui.input(|i| {
                    let smooth = i.smooth_scroll_delta.y;
                    let pinch = (i.zoom_delta() - 1.0) * 350.0;
                    smooth + pinch
                });
                if scroll.abs() > 0.1 {
                    let cursor_ndc = vp_resp.hover_pos().map(|cp| {
                        Vec2::new(
                            ((cp.x - vp_min.x) / vp_size.x) * 2.0 - 1.0,
                            1.0 - ((cp.y - vp_min.y) / vp_size.y) * 2.0,
                        )
                    });
                    self.camera.zoom(scroll, cursor_ndc, aspect);
                }
            }
        }

        // 5. Compute 3D Cursor Ray & World Coordinates
        let pointer_pos = vp_resp.hover_pos();
        let current_ray = pointer_pos.map(|cp| {
            self.camera
                .screen_ray(Vec2::new(cp.x, cp.y), vp_min, vp_size)
        });

        if let Some(ray) = current_ray {
            if self.workspace == WorkspaceMode::Sketch2D
                && let Some(sid) = self.active_sketch_id
                && let Some(sk) = self.doc.sketches.iter().find(|s| s.id == sid)
            {
                let p_origin = sk.plane.to_world(Vec2::ZERO, sk.plane_offset);
                if let Some(hit) = ray.intersect_plane(p_origin, sk.plane.normal()) {
                    self.cursor_world_3d = hit;
                }
            } else if let Some(hit) = ray.intersect_plane(Vec3::ZERO, Vec3::Z) {
                self.cursor_world_3d = hit;
            }
        }

        // 6. Mode-specific Viewport Overlays & Picking (3D Model vs 2D Sketch)
        let overlay_painter = ui.painter_at(viewport_rect);

        // Draw X / Y / Z World Axis Labels near origin tips
        if self.doc.show_origin_axes {
            for (pt, lbl, col) in [
                (Vec3::new(95.0, 0.0, 0.0), "X", CadPalette::AXIS_X),
                (Vec3::new(0.0, 95.0, 0.0), "Y", CadPalette::AXIS_Y),
                (Vec3::new(0.0, 0.0, 95.0), "Z", CadPalette::AXIS_Z),
            ] {
                if let Some(sp) = self.camera.project_point(pt, vp_min, vp_size) {
                    overlay_painter.text(
                        Pos2::new(sp.x, sp.y),
                        Align2::CENTER_CENTER,
                        lbl,
                        FontId::monospace(11.5),
                        col,
                    );
                }
            }
        }

        if self.workspace == WorkspaceMode::Model3D {
            self.interact_3d_model_mode(
                ui,
                &vp_resp,
                &overlay_painter,
                vp_min,
                vp_size,
                pointer_pos,
                current_ray,
                active_meshes,
                hud_consumed || modifiers.alt,
            );
        } else if self.workspace == WorkspaceMode::Sketch2D {
            self.interact_2d_sketch_mode(
                ui,
                &vp_resp,
                &overlay_painter,
                vp_min,
                vp_size,
                current_ray,
                hud_consumed || modifiers.alt,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn interact_3d_model_mode(
        &mut self,
        ui: &Ui,
        vp_resp: &egui::Response,
        painter: &egui::Painter,
        vp_min: Vec2,
        vp_size: Vec2,
        pointer_pos: Option<Pos2>,
        current_ray: Option<crate::cad::camera::Ray3D>,
        active_meshes: &[(u64, GeneratedMesh)],
        blocked: bool,
    ) {
        // Selected Body 3D Transform Gizmo
        let mut hovered_gizmo_axis = None;
        if let Some(sel_id) = self.selected_body_id
            && let Some(body) = self.doc.bodies.iter().find(|b| b.id == sel_id)
        {
            let origin = if let Some((_, m)) = active_meshes.iter().find(|(id, _)| *id == sel_id) {
                (m.aabb_min + m.aabb_max) * 0.5
            } else {
                Vec3::from_array(body.transform.position)
            };
            hovered_gizmo_axis = draw_transform_gizmo(
                painter,
                &self.camera,
                vp_min,
                vp_size,
                origin,
                pointer_pos,
                self.gizmo_drag.map(|g| g.axis),
            );

            // Begin gizmo axis drag
            if !blocked
                && self.gizmo_drag.is_none()
                && let Some(axis) = hovered_gizmo_axis
                && vp_resp.drag_started_by(egui::PointerButton::Primary)
                && let Some(ray) = current_ray
            {
                let start_pos = Vec3::from_array(body.transform.position);
                let axis_dir = axis_unit_vec(axis);
                let t0 = closest_ray_axis_param(&ray, origin, axis_dir, self.camera.forward());
                self.push_undo();
                self.gizmo_drag = Some(GizmoDragState {
                    body_id: sel_id,
                    axis,
                    start_body_pos: start_pos,
                    start_axis_t: t0,
                });
            }
        }

        // Update active gizmo axis drag
        if let Some(drag) = self.gizmo_drag {
            if ui.input(|i| i.pointer.primary_down()) {
                if let Some(ray) = current_ray
                    && let Some(body) = self.doc.bodies.iter_mut().find(|b| b.id == drag.body_id)
                {
                    let axis_dir = axis_unit_vec(drag.axis);
                    let origin = if let Some((_, m)) =
                        active_meshes.iter().find(|(id, _)| *id == drag.body_id)
                    {
                        let half_offset =
                            (m.aabb_min + m.aabb_max) * 0.5 - Vec3::from_array(body.transform.position);
                        drag.start_body_pos + half_offset
                    } else {
                        drag.start_body_pos
                    };
                    let t_now =
                        closest_ray_axis_param(&ray, origin, axis_dir, self.camera.forward());
                    let mut delta = t_now - drag.start_axis_t;
                    if ui.input(|i| i.modifiers.shift || i.modifiers.ctrl) {
                        delta = (delta / 5.0).round() * 5.0;
                    } else {
                        delta = (delta * 2.0).round() * 0.5;
                    }
                    let new_p = drag.start_body_pos + axis_dir * delta;
                    body.transform.position = new_p.to_array();
                    self.status_message = format!(
                        "Перемещение по оси {}: {:+.1} мм -> ({:.1}, {:.1}, {:.1})",
                        ["X", "Y", "Z"][drag.axis],
                        delta,
                        new_p.x,
                        new_p.y,
                        new_p.z
                    );
                }
            } else {
                self.gizmo_drag = None;
            }
            return;
        }

        // Raycast hover against 3D bodies
        self.hovered_body_id = None;
        let mut closest_hit: Option<(u64, f32, Vec3)> = None;
        if !blocked && let Some(ray) = current_ray {
            for (bid, mesh) in active_meshes {
                if let Some(t) = mesh.ray_intersect(&ray)
                    && closest_hit.is_none_or(|(_, bt, _)| t < bt)
                {
                    closest_hit = Some((*bid, t, ray.origin + ray.dir * t));
                }
            }
        }
        if let Some((bid, _, _)) = closest_hit {
            self.hovered_body_id = Some(bid);
        }

        // Handle 3D Measure Ruler tool OR 3D Body selection click
        if !blocked
            && hovered_gizmo_axis.is_none()
            && vp_resp.clicked_by(egui::PointerButton::Primary)
        {
            match self.tool_3d {
                Tool3D::Select => {
                    self.selected_body_id = closest_hit.map(|(id, _, _)| id);
                }
                Tool3D::Measure => {
                    let pt = closest_hit
                        .map(|(_, _, hp)| hp)
                        .unwrap_or(self.cursor_world_3d);
                    if self.measure_p1.is_none() || self.measure_p2.is_some() {
                        self.measure_p1 = Some(pt);
                        self.measure_p2 = None;
                        self.status_message = "Рулетка: выберите вторую точку...".to_string();
                    } else {
                        self.measure_p2 = Some(pt);
                        let p1 = self.measure_p1.unwrap();
                        let dist = p1.distance(pt);
                        self.status_message =
                            format!("Измерено расстояние: L = {dist:.2} мм");
                    }
                }
            }
        }

        // Render 3D Measure Overlay
        if let Some(p1) = self.measure_p1 {
            let p2 = self.measure_p2.unwrap_or(
                closest_hit
                    .map(|(_, _, hp)| hp)
                    .unwrap_or(self.cursor_world_3d),
            );
            if let (Some(s1), Some(s2)) = (
                self.camera.project_point(p1, vp_min, vp_size),
                self.camera.project_point(p2, vp_min, vp_size),
            ) {
                let sp1 = Pos2::new(s1.x, s1.y);
                let sp2 = Pos2::new(s2.x, s2.y);
                painter.line_segment([sp1, sp2], Stroke::new(2.0, CadPalette::ACCENT_ORANGE));
                painter.circle_filled(sp1, 4.0, CadPalette::ACCENT_ORANGE);
                painter.circle_filled(sp2, 4.0, CadPalette::ACCENT_ORANGE);
                let d = p2 - p1;
                let mid = Pos2::new((sp1.x + sp2.x) * 0.5, (sp1.y + sp2.y) * 0.5 - 14.0);
                let badge = format!(
                    "L = {:.2} мм (ΔX {:.1}, ΔY {:.1}, ΔZ {:.1})",
                    d.length(),
                    d.x.abs(),
                    d.y.abs(),
                    d.z.abs()
                );
                let galley = painter.layout_no_wrap(
                    badge,
                    FontId::monospace(11.0),
                    Color32::WHITE,
                );
                let bg_r = Rect::from_center_size(mid, galley.size() + egui::vec2(12.0, 6.0));
                painter.rect(
                    bg_r,
                    CornerRadius::same(4),
                    Color32::from_rgba_unmultiplied(24, 27, 32, 235),
                    Stroke::new(1.0, CadPalette::ACCENT_ORANGE),
                    egui::StrokeKind::Inside,
                );
                painter.galley(
                    Pos2::new(bg_r.min.x + 6.0, bg_r.min.y + 3.0),
                    galley,
                    Color32::WHITE,
                );
            }
        }
    }

    fn interact_2d_sketch_mode(
        &mut self,
        ui: &Ui,
        vp_resp: &egui::Response,
        painter: &egui::Painter,
        vp_min: Vec2,
        vp_size: Vec2,
        current_ray: Option<crate::cad::camera::Ray3D>,
        blocked: bool,
    ) {
        let Some(sid) = self.active_sketch_id else {
            return;
        };
        let Some(sk_idx) = self.doc.sketches.iter().position(|s| s.id == sid) else {
            return;
        };

        let plane = self.doc.sketches[sk_idx].plane;
        let offset = self.doc.sketches[sk_idx].plane_offset;

        // Draw existing sketch dimensions as 2D projected callouts
        for ent in &self.doc.sketches[sk_idx].entities {
            if let SketchEntity::Dimension { p1, p2, offset: doff } = ent {
                let a = Vec2::from_array(*p1);
                let b = Vec2::from_array(*p2);
                draw_3d_sketch_dimension(
                    painter,
                    &self.camera,
                    vp_min,
                    vp_size,
                    plane,
                    offset,
                    a,
                    b,
                    *doff,
                );
            }
        }

        // Intersect ray with sketch plane and compute snapped 2D point
        let mut snapped_uv: Option<SnapPoint2D> = None;
        if let Some(ray) = current_ray
            && let Some(hit3) = ray.intersect_plane(plane.to_world(Vec2::ZERO, offset), plane.normal())
        {
            let raw_uv = plane.world_to_uv(hit3);
            let snap_tol = (self.camera.distance * 0.022).clamp(1.5, 10.0);
            let mut sn = self.doc.sketches[sk_idx].snap_point(
                raw_uv,
                snap_tol,
                self.doc.grid_step_mm * 0.5,
                self.snap_objects,
                self.snap_grid,
            );

            // Shift = Ortho constraint
            if ui.input(|i| i.modifiers.shift)
                && let Some(st) = self
                    .sketch_pending_pt
                    .or_else(|| self.sketch_polyline_pts.last().map(|p| Vec2::from_array(*p)))
            {
                let dv = sn.pos - st;
                if dv.x.abs() >= dv.y.abs() {
                    sn.pos.y = st.y;
                } else {
                    sn.pos.x = st.x;
                }
            }
            snapped_uv = Some(sn);
            self.last_snap = Some(sn);
        }

        let Some(snap) = snapped_uv else {
            return;
        };
        let cur = snap.pos;
        let cur_w = plane.to_world(cur, offset);

        // Draw precision CAD snap marker & snap type label
        if !blocked
            && self.sketch_tool != SketchTool::Select
            && let Some(sp) = self.camera.project_point(cur_w, vp_min, vp_size)
        {
            let cp = Pos2::new(sp.x, sp.y);
            painter.rect_stroke(
                Rect::from_center_size(cp, egui::vec2(8.0, 8.0)),
                CornerRadius::ZERO,
                Stroke::new(1.5, CadPalette::ACCENT_ORANGE),
                egui::StrokeKind::Outside,
            );
            if snap.kind != crate::cad::sketch::SnapKind::Grid {
                painter.text(
                    Pos2::new(cp.x + 10.0, cp.y - 10.0),
                    Align2::LEFT_BOTTOM,
                    snap.kind.label_ru(),
                    FontId::proportional(10.5),
                    CadPalette::ACCENT_ORANGE,
                );
            }
        }

        // Draw rubber-band live preview + live dimension readout!
        let proj_uv = |uv: Vec2| -> Option<Pos2> {
            self.camera
                .project_point(plane.to_world(uv, offset), vp_min, vp_size)
                .map(|v| Pos2::new(v.x, v.y))
        };
        let preview_stroke = Stroke::new(1.8, CadPalette::ACCENT_ORANGE);

        if let Some(st) = self.sketch_pending_pt {
            match self.sketch_tool {
                SketchTool::Line | SketchTool::Dimension => {
                    if let (Some(a), Some(b)) = (proj_uv(st), proj_uv(cur)) {
                        painter.line_segment([a, b], preview_stroke);
                        let len = st.distance(cur);
                        let ang = (cur.y - st.y).atan2(cur.x - st.x).to_degrees();
                        draw_hud_tag(
                            painter,
                            Pos2::new((a.x + b.x) * 0.5, (a.y + b.y) * 0.5 - 14.0),
                            format!("L = {len:.1} мм  ∠ {ang:.1}°"),
                        );
                    }
                }
                SketchTool::Rectangle => {
                    let p0 = st;
                    let p1 = Vec2::new(cur.x, st.y);
                    let p2 = cur;
                    let p3 = Vec2::new(st.x, cur.y);
                    for [u0, u1] in [[p0, p1], [p1, p2], [p2, p3], [p3, p0]] {
                        if let (Some(a), Some(b)) = (proj_uv(u0), proj_uv(u1)) {
                            painter.line_segment([a, b], preview_stroke);
                        }
                    }
                    if let Some(c_sp) = proj_uv(cur) {
                        draw_hud_tag(
                            painter,
                            Pos2::new(c_sp.x + 14.0, c_sp.y + 16.0),
                            format!(
                                "{:.1} × {:.1} мм",
                                (cur.x - st.x).abs(),
                                (cur.y - st.y).abs()
                            ),
                        );
                    }
                }
                SketchTool::Circle => {
                    let r = st.distance(cur);
                    let segs = 48;
                    for i in 0..segs {
                        let a0 = (i as f32 / segs as f32) * std::f32::consts::TAU;
                        let a1 = ((i + 1) as f32 / segs as f32) * std::f32::consts::TAU;
                        let u0 = st + Vec2::new(a0.cos(), a0.sin()) * r;
                        let u1 = st + Vec2::new(a1.cos(), a1.sin()) * r;
                        if let (Some(pa), Some(pb)) = (proj_uv(u0), proj_uv(u1)) {
                            painter.line_segment([pa, pb], preview_stroke);
                        }
                    }
                    if let Some(c_sp) = proj_uv(cur) {
                        draw_hud_tag(
                            painter,
                            Pos2::new(c_sp.x + 14.0, c_sp.y + 14.0),
                            format!("R = {r:.1} мм (Ø {:.1})", r * 2.0),
                        );
                    }
                }
                _ => {}
            }
        } else if !self.sketch_polyline_pts.is_empty() {
            for w in self.sketch_polyline_pts.windows(2) {
                if let (Some(a), Some(b)) = (
                    proj_uv(Vec2::from_array(w[0])),
                    proj_uv(Vec2::from_array(w[1])),
                ) {
                    painter.line_segment([a, b], preview_stroke);
                }
            }
            if let Some(last) = self.sketch_polyline_pts.last()
                && let (Some(a), Some(b)) = (proj_uv(Vec2::from_array(*last)), proj_uv(cur))
            {
                painter.line_segment([a, b], preview_stroke);
            }
        } else if let Some((p1, p2)) = self.sketch_dim_pair {
            let dir = (p2 - p1).normalize_or_zero();
            let n = Vec2::new(-dir.y, dir.x);
            let doff = (cur - p1).dot(n);
            draw_3d_sketch_dimension(
                painter,
                &self.camera,
                vp_min,
                vp_size,
                plane,
                offset,
                p1,
                p2,
                doff,
            );
        }

        // Click to commit 2D Sketch Geometry
        if !blocked && vp_resp.clicked_by(egui::PointerButton::Primary) {
            match self.sketch_tool {
                SketchTool::Select => {}
                SketchTool::Line => {
                    if let Some(st) = self.sketch_pending_pt.take() {
                        if st.distance(cur) > 0.2 {
                            self.push_undo();
                            self.doc.sketches[sk_idx].entities.push(SketchEntity::Line {
                                start: st.to_array(),
                                end: cur.to_array(),
                                construction: false,
                            });
                            // Continuous chain line drawing (press Esc or RMB to stop chain)
                            self.sketch_pending_pt = Some(cur);
                        }
                    } else {
                        self.sketch_pending_pt = Some(cur);
                    }
                }
                SketchTool::Rectangle => {
                    if let Some(st) = self.sketch_pending_pt.take() {
                        let mn = st.min(cur);
                        let mx = st.max(cur);
                        if (mx.x - mn.x) > 0.2 && (mx.y - mn.y) > 0.2 {
                            self.push_undo();
                            self.doc.sketches[sk_idx]
                                .entities
                                .push(SketchEntity::Rectangle {
                                    min: mn.to_array(),
                                    max: mx.to_array(),
                                });
                        }
                    } else {
                        self.sketch_pending_pt = Some(cur);
                    }
                }
                SketchTool::Circle => {
                    if let Some(st) = self.sketch_pending_pt.take() {
                        let r = st.distance(cur);
                        if r > 0.2 {
                            self.push_undo();
                            self.doc.sketches[sk_idx]
                                .entities
                                .push(SketchEntity::Circle {
                                    center: st.to_array(),
                                    radius: r,
                                });
                        }
                    } else {
                        self.sketch_pending_pt = Some(cur);
                    }
                }
                SketchTool::Polyline => {
                    if self.sketch_polyline_pts.len() >= 3 {
                        let first = Vec2::from_array(self.sketch_polyline_pts[0]);
                        if first.distance(cur) <= (self.camera.distance * 0.025).clamp(2.0, 8.0) {
                            let pts = std::mem::take(&mut self.sketch_polyline_pts);
                            self.push_undo();
                            self.doc.sketches[sk_idx]
                                .entities
                                .push(SketchEntity::Polyline {
                                    points: pts,
                                    closed: true,
                                });
                            self.status_message =
                                "Замкнутый контур создан! Нажмите «Выдавить» (E) для создания 3D тела."
                                    .to_string();
                            return;
                        }
                    }
                    self.sketch_polyline_pts.push(cur.to_array());
                }
                SketchTool::Dimension => {
                    if let Some((p1, p2)) = self.sketch_dim_pair.take() {
                        let dir = (p2 - p1).normalize_or_zero();
                        let n = Vec2::new(-dir.y, dir.x);
                        let doff = (cur - p1).dot(n);
                        self.push_undo();
                        self.doc.sketches[sk_idx]
                            .entities
                            .push(SketchEntity::Dimension {
                                p1: p1.to_array(),
                                p2: p2.to_array(),
                                offset: doff,
                            });
                    } else if let Some(st) = self.sketch_pending_pt.take() {
                        if st.distance(cur) > 0.2 {
                            self.sketch_dim_pair = Some((st, cur));
                        }
                    } else {
                        self.sketch_pending_pt = Some(cur);
                    }
                }
            }
        }

        if !blocked && vp_resp.clicked_by(egui::PointerButton::Secondary) {
            if self.sketch_polyline_pts.len() >= 2 {
                let pts = std::mem::take(&mut self.sketch_polyline_pts);
                self.push_undo();
                self.doc.sketches[sk_idx]
                    .entities
                    .push(SketchEntity::Polyline {
                        points: pts,
                        closed: false,
                    });
            }
            self.clear_sketch_in_progress();
        }
    }
}

impl eframe::App for NeuroDeskApp {
    fn ui(&mut self, root_ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = root_ui.ctx().clone();
        let now = Instant::now();
        let dt = now
            .duration_since(self.last_frame_instant)
            .as_secs_f32()
            .clamp(0.0005, 0.1);
        self.last_frame_instant = now;
        let inst_fps = 1.0 / dt;
        self.smoothed_fps = self.smoothed_fps * 0.92 + inst_fps * 0.08;

        if self.camera.step_animation(dt) {
            ctx.request_repaint();
        }

        let active_meshes = self.doc.build_active_meshes();
        self.handle_keyboard_shortcuts(&ctx, &active_meshes);

        self.render_top_header(root_ui);
        self.render_ribbon_toolbar(root_ui, &active_meshes);
        self.render_bottom_bars(root_ui, &active_meshes);
        self.render_left_browser(root_ui, &active_meshes);
        self.render_right_inspector(root_ui, &active_meshes);

        // Central 3D / 2D Sketch / 2D GOST Drawing Canvas
        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(Color32::from_rgb(28, 31, 36)))
            .show(root_ui, |ui| match self.workspace {
                WorkspaceMode::Model3D | WorkspaceMode::Sketch2D => {
                    self.render_3d_or_sketch_viewport(ui, &active_meshes);
                }
                WorkspaceMode::Drawing2D => {
                    if self.needs_sheet_fit {
                        let rect = ui.available_rect_before_wrap();
                        if rect.width() > 60.0 && rect.height() > 60.0 {
                            fit_sheet_to_rect(&mut self.doc.drawing, rect);
                            self.needs_sheet_fit = false;
                        }
                    }
                    let total_mass = self.doc.total_mass_grams(&active_meshes);
                    let before = self.doc.drawing.entities.len();
                    let changed = render_drawing_workspace(
                        ui,
                        &mut self.doc.drawing,
                        &active_meshes,
                        total_mass,
                        &mut self.draft_2d,
                    );
                    if changed && self.doc.drawing.entities.len() > before {
                        self.status_message = "Добавлен элемент на чертёж ЕСКД".to_string();
                    }
                }
            });
    }
}

fn ribbon_group(ui: &mut Ui, subtitle: &str, add_contents: impl FnOnce(&mut Ui)) {
    ui.vertical(|ui| {
        ui.horizontal(|ui| {
            add_contents(ui);
        });
        ui.label(
            RichText::new(subtitle)
                .size(9.5)
                .color(CadPalette::TEXT_MUTED),
        );
    });
}

fn axis_unit_vec(axis: usize) -> Vec3 {
    match axis {
        0 => Vec3::X,
        1 => Vec3::Y,
        _ => Vec3::Z,
    }
}

/// Computes scalar parameter `t` along 3D line `axis_origin + t * axis_dir` closest to `ray`.
fn closest_ray_axis_param(
    ray: &crate::cad::camera::Ray3D,
    axis_origin: Vec3,
    axis_dir: Vec3,
    cam_forward: Vec3,
) -> f32 {
    // Intersect ray with plane containing axis_origin & axis_dir, facing camera
    let side = axis_dir.cross(cam_forward);
    let mut plane_n = axis_dir.cross(side).normalize_or_zero();
    if plane_n.length_squared() < 1e-4 {
        plane_n = cam_forward;
    }
    if let Some(hit) = ray.intersect_plane(axis_origin, plane_n) {
        (hit - axis_origin).dot(axis_dir)
    } else {
        0.0
    }
}

fn draw_hud_tag(painter: &egui::Painter, center: Pos2, text: String) {
    let galley = painter.layout_no_wrap(text, FontId::monospace(10.8), Color32::WHITE);
    let rect = Rect::from_center_size(center, galley.size() + egui::vec2(10.0, 5.0));
    painter.rect(
        rect,
        CornerRadius::same(3),
        Color32::from_rgba_unmultiplied(24, 27, 32, 232),
        Stroke::new(1.0, CadPalette::ACCENT_BLUE),
        egui::StrokeKind::Inside,
    );
    painter.galley(
        Pos2::new(rect.min.x + 5.0, rect.min.y + 2.5),
        galley,
        Color32::WHITE,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_3d_sketch_dimension(
    painter: &egui::Painter,
    camera: &Camera3D,
    vp_min: Vec2,
    vp_size: Vec2,
    plane: SketchPlane,
    plane_offset: f32,
    p1: Vec2,
    p2: Vec2,
    dim_offset: f32,
) {
    let d = p2 - p1;
    let len = d.length();
    if len < 0.2 {
        return;
    }
    let dir = d / len;
    let n = Vec2::new(-dir.y, dir.x);
    let da = p1 + n * dim_offset;
    let db = p2 + n * dim_offset;

    let proj = |uv: Vec2| -> Option<Pos2> {
        camera
            .project_point(plane.to_world(uv, plane_offset), vp_min, vp_size)
            .map(|v| Pos2::new(v.x, v.y))
    };

    if let (Some(sp1), Some(sp2), Some(sda), Some(sdb)) =
        (proj(p1), proj(p2), proj(da), proj(db))
    {
        let col = Color32::from_rgb(108, 194, 255);
        let st = Stroke::new(1.2, col);
        painter.line_segment([sp1, sda], st);
        painter.line_segment([sp2, sdb], st);
        painter.line_segment([sda, sdb], Stroke::new(1.5, col));
        let mid = Pos2::new((sda.x + sdb.x) * 0.5, (sda.y + sdb.y) * 0.5);
        draw_hud_tag(painter, mid, format!("{len:.1} мм"));
    }
}
