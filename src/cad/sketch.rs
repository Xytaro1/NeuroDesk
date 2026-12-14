use crate::cad::camera::StandardView;
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SketchPlane {
    XY,
    XZ,
    YZ,
}

impl SketchPlane {
    pub const ALL: [SketchPlane; 3] = [Self::XY, Self::XZ, Self::YZ];

    pub fn name_ru(self) -> &'static str {
        match self {
            Self::XY => "XY (Горизонтальная / Сверху)",
            Self::XZ => "XZ (Фронтальная / Спереди)",
            Self::YZ => "YZ (Профильная / Справа)",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::XY => "XY",
            Self::XZ => "XZ",
            Self::YZ => "YZ",
        }
    }

    pub fn normal(self) -> Vec3 {
        match self {
            Self::XY => Vec3::Z,
            Self::XZ => Vec3::NEG_Y,
            Self::YZ => Vec3::X,
        }
    }

    pub fn standard_view(self) -> StandardView {
        match self {
            Self::XY => StandardView::Top,
            Self::XZ => StandardView::Front,
            Self::YZ => StandardView::Right,
        }
    }

    /// Convert 2D sketch coordinates `(u, v)` + normal offset `w` into 3D Z-up world coordinates.
    pub fn to_world(self, uv: Vec2, w: f32) -> Vec3 {
        match self {
            Self::XY => Vec3::new(uv.x, uv.y, w),
            Self::XZ => Vec3::new(uv.x, -w, uv.y),
            Self::YZ => Vec3::new(w, uv.x, uv.y),
        }
    }

    /// Convert a 2D direction vector on the sketch plane into 3D world space.
    pub fn dir_to_world(self, d: Vec2) -> Vec3 {
        match self {
            Self::XY => Vec3::new(d.x, d.y, 0.0),
            Self::XZ => Vec3::new(d.x, 0.0, d.y),
            Self::YZ => Vec3::new(0.0, d.x, d.y),
        }
    }

    /// Project a 3D world point onto 2D `(u, v)` coordinates of this plane.
    pub fn world_to_uv(self, p: Vec3) -> Vec2 {
        match self {
            Self::XY => Vec2::new(p.x, p.y),
            Self::XZ => Vec2::new(p.x, p.z),
            Self::YZ => Vec2::new(p.y, p.z),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SketchEntity {
    Line {
        start: [f32; 2],
        end: [f32; 2],
        construction: bool,
    },
    Rectangle {
        min: [f32; 2],
        max: [f32; 2],
    },
    Circle {
        center: [f32; 2],
        radius: f32,
    },
    Arc {
        center: [f32; 2],
        radius: f32,
        start_angle: f32,
        end_angle: f32,
    },
    Polyline {
        points: Vec<[f32; 2]>,
        closed: bool,
    },
    Dimension {
        p1: [f32; 2],
        p2: [f32; 2],
        offset: f32,
    },
}

pub struct ClosedLoop2D {
    pub points: Vec<Vec2>,
    pub sharp_vertices: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapKind {
    Origin,
    Endpoint,
    Midpoint,
    Center,
    Grid,
}

impl SnapKind {
    pub fn label_ru(self) -> &'static str {
        match self {
            Self::Origin => "Начало координат (0,0)",
            Self::Endpoint => "Конечная точка",
            Self::Midpoint => "Середина",
            Self::Center => "Центр",
            Self::Grid => "Сетка",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SnapPoint2D {
    pub pos: Vec2,
    pub kind: SnapKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Sketch2D {
    pub id: u64,
    pub name: String,
    pub plane: SketchPlane,
    pub plane_offset: f32,
    pub visible: bool,
    pub entities: Vec<SketchEntity>,
}

impl Sketch2D {
    pub fn new(id: u64, name: impl Into<String>, plane: SketchPlane) -> Self {
        Self {
            id,
            name: name.into(),
            plane,
            plane_offset: 0.0,
            visible: true,
            entities: Vec::new(),
        }
    }

    /// Snap a 2D sketch cursor point to origin, endpoints, centers, midpoints, or grid.
    pub fn snap_point(
        &self,
        raw: Vec2,
        snap_tolerance_mm: f32,
        grid_step_mm: f32,
        enable_object_snap: bool,
        enable_grid_snap: bool,
    ) -> SnapPoint2D {
        if enable_object_snap {
            let mut candidates: Vec<SnapPoint2D> = vec![SnapPoint2D {
                pos: Vec2::ZERO,
                kind: SnapKind::Origin,
            }];

            for ent in &self.entities {
                match ent {
                    SketchEntity::Line { start, end, .. } => {
                        let a = Vec2::from_array(*start);
                        let b = Vec2::from_array(*end);
                        candidates.push(SnapPoint2D { pos: a, kind: SnapKind::Endpoint });
                        candidates.push(SnapPoint2D { pos: b, kind: SnapKind::Endpoint });
                        candidates.push(SnapPoint2D {
                            pos: (a + b) * 0.5,
                            kind: SnapKind::Midpoint,
                        });
                    }
                    SketchEntity::Rectangle { min, max } => {
                        let mn = Vec2::from_array(*min);
                        let mx = Vec2::from_array(*max);
                        let c0 = mn;
                        let c1 = Vec2::new(mx.x, mn.y);
                        let c2 = mx;
                        let c3 = Vec2::new(mn.x, mx.y);
                        for c in [c0, c1, c2, c3] {
                            candidates.push(SnapPoint2D { pos: c, kind: SnapKind::Endpoint });
                        }
                        candidates.push(SnapPoint2D {
                            pos: (mn + mx) * 0.5,
                            kind: SnapKind::Center,
                        });
                    }
                    SketchEntity::Circle { center, radius } => {
                        let c = Vec2::from_array(*center);
                        candidates.push(SnapPoint2D { pos: c, kind: SnapKind::Center });
                        for dir in [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y] {
                            candidates.push(SnapPoint2D {
                                pos: c + dir * (*radius),
                                kind: SnapKind::Endpoint,
                            });
                        }
                    }
                    SketchEntity::Arc { center, .. } => {
                        candidates.push(SnapPoint2D {
                            pos: Vec2::from_array(*center),
                            kind: SnapKind::Center,
                        });
                    }
                    SketchEntity::Polyline { points, .. } => {
                        for p in points {
                            candidates.push(SnapPoint2D {
                                pos: Vec2::from_array(*p),
                                kind: SnapKind::Endpoint,
                            });
                        }
                    }
                    SketchEntity::Dimension { .. } => {}
                }
            }

            let mut best: Option<(f32, SnapPoint2D)> = None;
            for cand in candidates {
                let d = cand.pos.distance(raw);
                if d <= snap_tolerance_mm && best.is_none_or(|(bd, _)| d < bd) {
                    best = Some((d, cand));
                }
            }
            if let Some((_, snapped)) = best {
                return snapped;
            }
        }

        if enable_grid_snap && grid_step_mm > 0.01 {
            let gx = (raw.x / grid_step_mm).round() * grid_step_mm;
            let gy = (raw.y / grid_step_mm).round() * grid_step_mm;
            return SnapPoint2D {
                pos: Vec2::new(gx, gy),
                kind: SnapKind::Grid,
            };
        }

        SnapPoint2D {
            pos: raw,
            kind: SnapKind::Grid,
        }
    }

    /// Extract closed 2D profiles ready for 3D solid extrusion (`Extrude`).
    /// Includes explicit Rectangles, Circles, Closed Polylines, AND chained Line loops!
    pub fn extract_closed_loops(&self, circle_segments: usize) -> Vec<ClosedLoop2D> {
        let mut loops = Vec::new();
        let mut loose_segments: Vec<[Vec2; 2]> = Vec::new();

        for ent in &self.entities {
            match ent {
                SketchEntity::Rectangle { min, max } => {
                    let mn = Vec2::from_array(*min);
                    let mx = Vec2::from_array(*max);
                    if (mx.x - mn.x).abs() > 0.2 && (mx.y - mn.y).abs() > 0.2 {
                        loops.push(ClosedLoop2D {
                            points: vec![
                                Vec2::new(mn.x, mn.y),
                                Vec2::new(mx.x, mn.y),
                                Vec2::new(mx.x, mx.y),
                                Vec2::new(mn.x, mx.y),
                            ],
                            sharp_vertices: true,
                        });
                    }
                }
                SketchEntity::Circle { center, radius } => {
                    if *radius > 0.2 {
                        let c = Vec2::from_array(*center);
                        let segs = circle_segments.max(16);
                        let pts = (0..segs)
                            .map(|i| {
                                let a = (i as f32 / segs as f32) * TAU;
                                c + Vec2::new(a.cos(), a.sin()) * (*radius)
                            })
                            .collect();
                        loops.push(ClosedLoop2D {
                            points: pts,
                            sharp_vertices: false,
                        });
                    }
                }
                SketchEntity::Polyline { points, closed } if *closed && points.len() >= 3 => {
                    loops.push(ClosedLoop2D {
                        points: points.iter().map(|p| Vec2::from_array(*p)).collect(),
                        sharp_vertices: true,
                    });
                }
                SketchEntity::Line {
                    start,
                    end,
                    construction: false,
                } => {
                    let a = Vec2::from_array(*start);
                    let b = Vec2::from_array(*end);
                    if a.distance(b) > 0.1 {
                        loose_segments.push([a, b]);
                    }
                }
                _ => {}
            }
        }

        // Chain connected Line entities into closed polygon loops
        let eps = 0.5_f32;
        while let Some(first) = loose_segments.pop() {
            let mut chain = vec![first[0], first[1]];
            let mut progressed = true;
            while progressed {
                progressed = false;
                let tail = *chain.last().unwrap();
                if chain.len() >= 3 && tail.distance(chain[0]) <= eps {
                    chain.pop();
                    loops.push(ClosedLoop2D {
                        points: chain.clone(),
                        sharp_vertices: true,
                    });
                    break;
                }
                for idx in 0..loose_segments.len() {
                    let seg = loose_segments[idx];
                    if seg[0].distance(tail) <= eps {
                        chain.push(seg[1]);
                        loose_segments.swap_remove(idx);
                        progressed = true;
                        break;
                    } else if seg[1].distance(tail) <= eps {
                        chain.push(seg[0]);
                        loose_segments.swap_remove(idx);
                        progressed = true;
                        break;
                    }
                }
            }
        }

        loops
    }
}
