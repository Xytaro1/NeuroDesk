use crate::cad::mesh::GeneratedMesh;
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SheetFormat {
    A4Vertical,
    A3Horizontal,
    A2Horizontal,
}

impl SheetFormat {
    pub const ALL: [SheetFormat; 3] = [Self::A4Vertical, Self::A3Horizontal, Self::A2Horizontal];

    /// Sheet width & height in millimeters per GOST 2.301-68.
    pub fn size_mm(self) -> Vec2 {
        match self {
            Self::A4Vertical => Vec2::new(210.0, 297.0),
            Self::A3Horizontal => Vec2::new(420.0, 297.0),
            Self::A2Horizontal => Vec2::new(594.0, 420.0),
        }
    }

    pub fn name_ru(self) -> &'static str {
        match self {
            Self::A4Vertical => "А4 (210×297 мм, книжный)",
            Self::A3Horizontal => "А3 (420×297 мм, альбомный)",
            Self::A2Horizontal => "А2 (594×420 мм, альбомный)",
        }
    }
}

/// GOST 2.104-2006 Form 1 Engineering Title Block ("Основная надпись" 185x55 mm).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GostTitleBlock {
    pub designation: String,   // Обозначение: НД.001.001
    pub part_title: String,    // Наименование детали
    pub material: String,      // Материал: Сталь 45 ГОСТ 1050-2013
    pub organization: String,  // Организация / КБ
    pub author: String,        // Разраб.
    pub checker: String,       // Пров.
    pub scale_label: String,   // Масштаб: 1:1
    pub litera: String,        // Литера: О
}

impl Default for GostTitleBlock {
    fn default() -> Self {
        Self {
            designation: "НД.001.001".to_string(),
            part_title: "Фланец приводного вала".to_string(),
            material: "Сталь 45 ГОСТ 1050-2013".to_string(),
            organization: "NeuroDesk CAD".to_string(),
            author: "Инженер".to_string(),
            checker: "Н.Контр.".to_string(),
            scale_label: "1:1".to_string(),
            litera: "О".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum DrawingEntity2D {
    Line {
        start: [f32; 2],
        end: [f32; 2],
        centerline: bool,
    },
    Circle {
        center: [f32; 2],
        radius: f32,
    },
    Rectangle {
        min: [f32; 2],
        max: [f32; 2],
    },
    LinearDimension {
        p1: [f32; 2],
        p2: [f32; 2],
        offset: f32,
        prefix: String,
    },
    Note {
        pos: [f32; 2],
        text: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DrawingSheet {
    pub format: SheetFormat,
    pub scale: f32,
    pub dark_paper: bool,
    pub show_auto_projections: bool,
    pub show_auto_dimensions: bool,
    pub show_isometric_view: bool,
    pub title_block: GostTitleBlock,
    pub entities: Vec<DrawingEntity2D>,
    /// 2D pan offset in sheet millimeters
    pub pan_mm: [f32; 2],
    /// Zoom in pixels per millimeter
    pub zoom_px_per_mm: f32,
}

impl Default for DrawingSheet {
    fn default() -> Self {
        Self {
            format: SheetFormat::A3Horizontal,
            scale: 1.0,
            dark_paper: true,
            show_auto_projections: true,
            show_auto_dimensions: true,
            show_isometric_view: true,
            title_block: GostTitleBlock::default(),
            entities: Vec::new(),
            pan_mm: [210.0, 148.5],
            zoom_px_per_mm: 2.35,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ProjectedView2D {
    pub title: &'static str,
    pub center_on_sheet: Vec2,
    pub segments: Vec<[Vec2; 2]>,
    pub centerlines: Vec<[Vec2; 2]>,
    pub min_2d: Vec2,
    pub max_2d: Vec2,
    pub raw_span_mm: Vec2,
}

impl DrawingSheet {
    /// Generates standard associative GOST 2.305-2008 views from active 3D meshes:
    /// 1) Главный вид (Спереди - XZ)
    /// 2) Вид сверху (Под главным видом - XY)
    /// 3) Вид слева (Справа от главного вида - YZ)
    /// 4) Изометрия (В правом верхнем поле чертежа)
    pub fn build_associative_views(&self, meshes: &[&GeneratedMesh]) -> Vec<ProjectedView2D> {
        if !self.show_auto_projections || meshes.is_empty() {
            return Vec::new();
        }

        let mut world_min = Vec3::splat(f32::INFINITY);
        let mut world_max = Vec3::splat(f32::NEG_INFINITY);
        let mut has_verts = false;
        for m in meshes {
            if !m.vertices.is_empty() {
                world_min = world_min.min(m.aabb_min);
                world_max = world_max.max(m.aabb_max);
                has_verts = true;
            }
        }
        if !has_verts {
            return Vec::new();
        }

        let model_center = (world_min + world_max) * 0.5;
        let sheet = self.format.size_mm();
        let sc = self.scale.clamp(0.1, 10.0);

        // Layout centers in sheet millimeter coordinates (origin (0,0) = bottom-left of sheet)
        let (front_c, top_c, left_c, iso_c) = match self.format {
            SheetFormat::A4Vertical => (
                Vec2::new(82.0, 215.0),
                Vec2::new(82.0, 125.0),
                Vec2::new(158.0, 215.0),
                Vec2::new(158.0, 125.0),
            ),
            _ => (
                Vec2::new(sheet.x * 0.28, sheet.y * 0.68),
                Vec2::new(sheet.x * 0.28, sheet.y * 0.28),
                Vec2::new(sheet.x * 0.62, sheet.y * 0.68),
                Vec2::new(sheet.x * 0.78, sheet.y * 0.66),
            ),
        };

        let project_view = |title: &'static str,
                            sheet_center: Vec2,
                            map_pt: &dyn Fn(Vec3) -> Vec2,
                            add_axes: bool|
         -> ProjectedView2D {
            let mut segs = Vec::with_capacity(256);
            let mut mn = Vec2::splat(f32::INFINITY);
            let mut mx = Vec2::splat(f32::NEG_INFINITY);

            for m in meshes {
                for edge in &m.feature_edges {
                    let p0 = map_pt(edge[0] - model_center);
                    let p1 = map_pt(edge[1] - model_center);
                    mn = mn.min(p0).min(p1);
                    mx = mx.max(p0).max(p1);
                    let s0 = sheet_center + p0 * sc;
                    let s1 = sheet_center + p1 * sc;
                    if s0.distance_squared(s1) > 1e-4 {
                        segs.push([s0, s1]);
                    }
                }
            }
            if !mn.is_finite() {
                mn = Vec2::ZERO;
                mx = Vec2::ZERO;
            }
            let raw_span = mx - mn;
            let s_min = sheet_center + mn * sc;
            let s_max = sheet_center + mx * sc;

            let mut centerlines = Vec::new();
            if add_axes && raw_span.length() > 1.0 {
                let pad = 6.0;
                let mid = (s_min + s_max) * 0.5;
                centerlines.push([
                    Vec2::new(s_min.x - pad, mid.y),
                    Vec2::new(s_max.x + pad, mid.y),
                ]);
                centerlines.push([
                    Vec2::new(mid.x, s_min.y - pad),
                    Vec2::new(mid.x, s_max.y + pad),
                ]);
            }

            ProjectedView2D {
                title,
                center_on_sheet: sheet_center,
                segments: segs,
                centerlines,
                min_2d: s_min,
                max_2d: s_max,
                raw_span_mm: raw_span,
            }
        };

        let mut views = vec![
            // GOST Front view: X horizontal, Z vertical
            project_view(
                "Главный вид",
                front_c,
                &|p: Vec3| Vec2::new(p.x, p.z),
                true,
            ),
            // GOST Top view (placed under Front view): X horizontal, -Y downwards -> +Y upwards on sheet
            project_view(
                "Вид сверху",
                top_c,
                &|p: Vec3| Vec2::new(p.x, p.y),
                true,
            ),
            // GOST Left view (placed to the right of Front view): looking from -X -> Y horizontal, Z vertical
            project_view(
                "Вид слева",
                left_c,
                &|p: Vec3| Vec2::new(p.y, p.z),
                true,
            ),
        ];

        if self.show_isometric_view {
            // Standard 30° GOST Isometric axonometry
            let cos30 = 30.0_f32.to_radians().cos();
            let sin30 = 0.5_f32;
            views.push(project_view(
                "Изометрия",
                iso_c,
                &move |p: Vec3| {
                    let ix = (p.x - p.y) * cos30;
                    let iy = p.z + (p.x + p.y) * sin30 * 0.65;
                    Vec2::new(ix, iy) * 0.78
                },
                false,
            ));
        }

        views
    }
}
