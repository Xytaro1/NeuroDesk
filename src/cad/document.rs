use crate::cad::drawing::{DrawingEntity2D, DrawingSheet};
use crate::cad::mesh::{BodyShape, GeneratedMesh, MaterialPreset, Transform3D, build_body_mesh};
use crate::cad::sketch::{Sketch2D, SketchEntity, SketchPlane};
use glam::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SolidBody {
    pub id: u64,
    pub name: String,
    pub visible: bool,
    pub material: MaterialPreset,
    pub color: [f32; 3],
    pub shape: BodyShape,
    pub transform: Transform3D,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FeatureKind {
    Sketch,
    SolidBody,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimelineFeature {
    pub id: u64,
    pub label: String,
    pub kind: FeatureKind,
    pub target_id: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CadDocument {
    pub title: String,
    pub next_id: u64,
    pub bodies: Vec<SolidBody>,
    pub sketches: Vec<Sketch2D>,
    pub drawing: DrawingSheet,
    pub timeline: Vec<TimelineFeature>,
    /// Number of active timeline steps (supports Fusion 360-style rollback bar!)
    pub timeline_cursor: usize,
    pub show_origin_planes: bool,
    pub show_origin_axes: bool,
    pub show_grid: bool,
    pub grid_step_mm: f32,
}

impl CadDocument {
    pub fn empty_new(title: impl Into<String>) -> Self {
        let mut drawing = DrawingSheet::default();
        drawing.title_block.part_title = "Новая деталь".to_string();
        Self {
            title: title.into(),
            next_id: 1,
            bodies: Vec::new(),
            sketches: Vec::new(),
            drawing,
            timeline: Vec::new(),
            timeline_cursor: 0,
            show_origin_planes: true,
            show_origin_axes: true,
            show_grid: true,
            grid_step_mm: 10.0,
        }
    }

    /// Creates a rich starter mechanical engineering assembly ("Фланец приводного вала НД.001.001")
    /// demonstrating 2D sketch -> 3D Extrude, Hollow Cylindrical Hub, Mounting Bosses, Timeline & GOST Drawing!
    pub fn demo_flange() -> Self {
        let mut doc = Self::empty_new("Фланец_корпуса.ndesk");

        // 1. Base 2D Sketch on XY plane (chamfered mounting plate contour + reference lines)
        let sk_id = doc.alloc_id();
        let mut base_sketch = Sketch2D::new(sk_id, "Эскиз 1 (Основание)", SketchPlane::XY);
        let hx = 55.0_f32;
        let hy = 40.0_f32;
        let ch = 10.0_f32;
        base_sketch.entities.push(SketchEntity::Polyline {
            points: vec![
                [-hx + ch, -hy],
                [hx - ch, -hy],
                [hx, -hy + ch],
                [hx, hy - ch],
                [hx - ch, hy],
                [-hx + ch, hy],
                [-hx, hy - ch],
                [-hx, -hy + ch],
            ],
            closed: true,
        });
        base_sketch.entities.push(SketchEntity::Dimension {
            p1: [-hx, -hy],
            p2: [hx, -hy],
            offset: -14.0,
        });
        base_sketch.visible = true;
        doc.push_sketch(base_sketch);

        // 2. Extrude Base Sketch into 12mm thick Steel Flange Base
        let base_id = doc.alloc_id();
        doc.push_body(SolidBody {
            id: base_id,
            name: "Плита основания".to_string(),
            visible: true,
            material: MaterialPreset::Steel45,
            color: [0.60, 0.64, 0.70],
            shape: BodyShape::Extrude {
                sketch_id: sk_id,
                depth: 12.0,
                symmetric: false,
            },
            transform: Transform3D::default(),
        });

        // 3. Central Hollow Cylindrical Hub (Втулка вала Ø52 / внутр. Ø26, высота 38 мм)
        let hub_id = doc.alloc_id();
        doc.push_body(SolidBody {
            id: hub_id,
            name: "Ступица центральная".to_string(),
            visible: true,
            material: MaterialPreset::Steel45,
            color: [0.69, 0.73, 0.78],
            shape: BodyShape::Cylinder {
                radius: 26.0,
                inner_radius: 13.0,
                height: 38.0,
                segments: 48,
            },
            transform: Transform3D {
                position: [0.0, 0.0, 12.0],
                ..Default::default()
            },
        });

        // 4. Upper Brass Bushing Collar (Кольцо упорное Латунь Л63)
        let collar_id = doc.alloc_id();
        doc.push_body(SolidBody {
            id: collar_id,
            name: "Вкладыш бронзовый".to_string(),
            visible: true,
            material: MaterialPreset::BrassL63,
            color: MaterialPreset::BrassL63.default_color(),
            shape: BodyShape::Cylinder {
                radius: 17.0,
                inner_radius: 13.0,
                height: 6.0,
                segments: 48,
            },
            transform: Transform3D {
                position: [0.0, 0.0, 50.0],
                ..Default::default()
            },
        });

        // 5. Four Corner Mounting Bosses
        for (idx, (bx, by)) in [(-38.0, -24.0), (38.0, -24.0), (38.0, 24.0), (-38.0, 24.0)]
            .into_iter()
            .enumerate()
        {
            let boss_id = doc.alloc_id();
            doc.push_body(SolidBody {
                id: boss_id,
                name: format!("Бобышка крепёжная #{}", idx + 1),
                visible: true,
                material: MaterialPreset::AluminumD16T,
                color: [0.76, 0.79, 0.84],
                shape: BodyShape::Cylinder {
                    radius: 7.0,
                    inner_radius: 3.2,
                    height: 6.0,
                    segments: 32,
                },
                transform: Transform3D {
                    position: [bx, by, 12.0],
                    ..Default::default()
                },
            });
        }

        // Pre-populate technical note on GOST A3 drawing sheet
        doc.drawing.entities.push(DrawingEntity2D::Note {
            pos: [248.0, 88.0],
            text: "1. Неуказанные предельные отклонения H14, h14, ±IT14/2.\n2. Острые кромки притупить фаской 0.5×45°.\n3. Покрытие: Хим.Окс.прм.".to_string(),
        });

        doc
    }

    pub fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn push_sketch(&mut self, sk: Sketch2D) -> u64 {
        let id = sk.id;
        let feat = TimelineFeature {
            id: self.alloc_id(),
            label: sk.name.clone(),
            kind: FeatureKind::Sketch,
            target_id: id,
        };
        self.sketches.push(sk);
        self.truncate_timeline_to_cursor();
        self.timeline.push(feat);
        self.timeline_cursor = self.timeline.len();
        id
    }

    pub fn push_body(&mut self, body: SolidBody) -> u64 {
        let id = body.id;
        let feat = TimelineFeature {
            id: self.alloc_id(),
            label: body.name.clone(),
            kind: FeatureKind::SolidBody,
            target_id: id,
        };
        self.bodies.push(body);
        self.truncate_timeline_to_cursor();
        self.timeline.push(feat);
        self.timeline_cursor = self.timeline.len();
        id
    }

    fn truncate_timeline_to_cursor(&mut self) {
        if self.timeline_cursor < self.timeline.len() {
            let removed: Vec<TimelineFeature> = self.timeline.drain(self.timeline_cursor..).collect();
            for feat in removed {
                match feat.kind {
                    FeatureKind::SolidBody => self.bodies.retain(|b| b.id != feat.target_id),
                    FeatureKind::Sketch => self.sketches.retain(|s| s.id != feat.target_id),
                }
            }
        }
    }

    pub fn is_body_active_in_timeline(&self, body_id: u64) -> bool {
        let active_slice = &self.timeline[..self.timeline_cursor.min(self.timeline.len())];
        // If timeline doesn't mention it (e.g. imported), show it; otherwise require it within cursor
        let in_full = self
            .timeline
            .iter()
            .any(|f| f.kind == FeatureKind::SolidBody && f.target_id == body_id);
        if !in_full {
            return true;
        }
        active_slice
            .iter()
            .any(|f| f.kind == FeatureKind::SolidBody && f.target_id == body_id)
    }

    pub fn is_sketch_active_in_timeline(&self, sketch_id: u64) -> bool {
        let active_slice = &self.timeline[..self.timeline_cursor.min(self.timeline.len())];
        let in_full = self
            .timeline
            .iter()
            .any(|f| f.kind == FeatureKind::Sketch && f.target_id == sketch_id);
        if !in_full {
            return true;
        }
        active_slice
            .iter()
            .any(|f| f.kind == FeatureKind::Sketch && f.target_id == sketch_id)
    }

    pub fn delete_body(&mut self, body_id: u64) {
        self.bodies.retain(|b| b.id != body_id);
        self.timeline
            .retain(|f| !(f.kind == FeatureKind::SolidBody && f.target_id == body_id));
        self.timeline_cursor = self.timeline_cursor.min(self.timeline.len());
    }

    pub fn delete_sketch(&mut self, sketch_id: u64) {
        self.sketches.retain(|s| s.id != sketch_id);
        self.timeline
            .retain(|f| !(f.kind == FeatureKind::Sketch && f.target_id == sketch_id));
        self.timeline_cursor = self.timeline_cursor.min(self.timeline.len());
    }

    /// Build meshes for all visible & timeline-active bodies, returning `(body_id, GeneratedMesh)`.
    pub fn build_active_meshes(&self) -> Vec<(u64, GeneratedMesh)> {
        self.bodies
            .iter()
            .filter(|b| b.visible && self.is_body_active_in_timeline(b.id))
            .map(|b| (b.id, build_body_mesh(&b.shape, &b.transform, &self.sketches)))
            .collect()
    }

    /// Compute total assembly mass in grams across active visible bodies.
    pub fn total_mass_grams(&self, active_meshes: &[(u64, GeneratedMesh)]) -> f64 {
        let mut total_g = 0.0;
        for (bid, mesh) in active_meshes {
            if let Some(body) = self.bodies.iter().find(|b| b.id == *bid) {
                let vol_cm3 = mesh.volume_mm3 / 1000.0;
                total_g += vol_cm3 * body.material.density_g_cm3();
            }
        }
        total_g
    }

    pub fn scene_bounds(active_meshes: &[(u64, GeneratedMesh)]) -> (Vec3, Vec3) {
        let mut mn = Vec3::splat(f32::INFINITY);
        let mut mx = Vec3::splat(f32::NEG_INFINITY);
        for (_, m) in active_meshes {
            if !m.vertices.is_empty() {
                mn = mn.min(m.aabb_min);
                mx = mx.max(m.aabb_max);
            }
        }
        if !mn.is_finite() {
            (Vec3::new(-50.0, -50.0, 0.0), Vec3::new(50.0, 50.0, 40.0))
        } else {
            (mn, mx)
        }
    }
}
