use crate::cad::camera::Ray3D;
use crate::cad::sketch::{Sketch2D, SketchPlane};
use glam::{Mat3, Mat4, Quat, Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;

#[derive(Debug, Clone, Copy)]
pub struct Vertex3D {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
}

#[derive(Debug, Clone, Default)]
pub struct GeneratedMesh {
    pub vertices: Vec<Vertex3D>,
    pub indices: Vec<u32>,
    /// Pairs of 3D points representing sharp analytic B-Rep feature edges (no triangulation clutter).
    pub feature_edges: Vec<[Vec3; 2]>,
    pub aabb_min: Vec3,
    pub aabb_max: Vec3,
    /// Surface area in mm^2
    pub area_mm2: f64,
    /// Signed solid volume in mm^3
    pub volume_mm3: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum BodyShape {
    Box {
        width: f32,
        depth: f32,
        height: f32,
        chamfer: f32,
    },
    Cylinder {
        radius: f32,
        inner_radius: f32,
        height: f32,
        segments: u32,
    },
    Sphere {
        radius: f32,
        segments: u32,
    },
    Cone {
        bottom_radius: f32,
        top_radius: f32,
        height: f32,
        segments: u32,
    },
    Torus {
        major_radius: f32,
        minor_radius: f32,
        segments: u32,
    },
    Extrude {
        sketch_id: u64,
        depth: f32,
        symmetric: bool,
    },
}

impl BodyShape {
    pub fn kind_ru(&self) -> &'static str {
        match self {
            Self::Box { .. } => "Параллелепипед",
            Self::Cylinder { inner_radius, .. } => {
                if *inner_radius > 0.01 {
                    "Втулка / Труба"
                } else {
                    "Цилиндр"
                }
            }
            Self::Sphere { .. } => "Сфера",
            Self::Cone { .. } => "Конус",
            Self::Torus { .. } => "Тор",
            Self::Extrude { .. } => "Выдавливание",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MaterialPreset {
    Steel45,
    AluminumD16T,
    TitaniumVT6,
    BrassL63,
    CopperM1,
    AbsPlastic,
}

impl MaterialPreset {
    pub const ALL: [MaterialPreset; 6] = [
        Self::Steel45,
        Self::AluminumD16T,
        Self::TitaniumVT6,
        Self::BrassL63,
        Self::CopperM1,
        Self::AbsPlastic,
    ];

    pub fn name_ru(self) -> &'static str {
        match self {
            Self::Steel45 => "Сталь 45 ГОСТ 1050",
            Self::AluminumD16T => "Алюминий Д16Т",
            Self::TitaniumVT6 => "Титан ВТ6",
            Self::BrassL63 => "Латунь Л63",
            Self::CopperM1 => "Медь М1",
            Self::AbsPlastic => "АБС-Пластик",
        }
    }

    /// Density in g/cm^3
    pub fn density_g_cm3(self) -> f64 {
        match self {
            Self::Steel45 => 7.85,
            Self::AluminumD16T => 2.78,
            Self::TitaniumVT6 => 4.43,
            Self::BrassL63 => 8.44,
            Self::CopperM1 => 8.94,
            Self::AbsPlastic => 1.05,
        }
    }

    pub fn default_color(self) -> [f32; 3] {
        match self {
            Self::Steel45 => [0.64, 0.67, 0.72],
            Self::AluminumD16T => [0.78, 0.81, 0.85],
            Self::TitaniumVT6 => [0.56, 0.58, 0.61],
            Self::BrassL63 => [0.83, 0.71, 0.42],
            Self::CopperM1 => [0.82, 0.53, 0.41],
            Self::AbsPlastic => [0.32, 0.56, 0.78],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Transform3D {
    pub position: [f32; 3],
    pub rotation_deg: [f32; 3],
    pub scale: [f32; 3],
}

impl Default for Transform3D {
    fn default() -> Self {
        Self {
            position: [0.0, 0.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
        }
    }
}

impl Transform3D {
    pub fn matrix(&self) -> Mat4 {
        let pos = Vec3::from_array(self.position);
        let rot = Quat::from_euler(
            glam::EulerRot::ZYX,
            self.rotation_deg[2].to_radians(),
            self.rotation_deg[1].to_radians(),
            self.rotation_deg[0].to_radians(),
        );
        let scale = Vec3::from_array(self.scale);
        Mat4::from_scale_rotation_translation(scale, rot, pos)
    }
}

impl GeneratedMesh {
    fn push_quad(&mut self, p0: Vec3, p1: Vec3, p2: Vec3, p3: Vec3, normal: Vec3) {
        let base = self.vertices.len() as u32;
        let n = normal.to_array();
        self.vertices.push(Vertex3D {
            pos: p0.to_array(),
            normal: n,
        });
        self.vertices.push(Vertex3D {
            pos: p1.to_array(),
            normal: n,
        });
        self.vertices.push(Vertex3D {
            pos: p2.to_array(),
            normal: n,
        });
        self.vertices.push(Vertex3D {
            pos: p3.to_array(),
            normal: n,
        });
        self.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    fn push_tri(&mut self, p0: Vec3, p1: Vec3, p2: Vec3, normal: Vec3) {
        let base = self.vertices.len() as u32;
        let n = normal.to_array();
        self.vertices.push(Vertex3D {
            pos: p0.to_array(),
            normal: n,
        });
        self.vertices.push(Vertex3D {
            pos: p1.to_array(),
            normal: n,
        });
        self.vertices.push(Vertex3D {
            pos: p2.to_array(),
            normal: n,
        });
        self.indices.extend_from_slice(&[base, base + 1, base + 2]);
    }

    fn finalize_with_transform(&mut self, transform: &Transform3D) {
        let mat = transform.matrix();
        let normal_mat = Mat3::from_mat4(mat).inverse().transpose();

        let mut min_v = Vec3::splat(f32::INFINITY);
        let mut max_v = Vec3::splat(f32::NEG_INFINITY);

        for v in &mut self.vertices {
            let wp = mat.transform_point3(Vec3::from_array(v.pos));
            let wn = (normal_mat * Vec3::from_array(v.normal)).normalize_or_zero();
            v.pos = wp.to_array();
            v.normal = wn.to_array();
            min_v = min_v.min(wp);
            max_v = max_v.max(wp);
        }

        for edge in &mut self.feature_edges {
            edge[0] = mat.transform_point3(edge[0]);
            edge[1] = mat.transform_point3(edge[1]);
        }

        if self.vertices.is_empty() {
            min_v = Vec3::ZERO;
            max_v = Vec3::ZERO;
        }
        self.aabb_min = min_v;
        self.aabb_max = max_v;

        // Compute exact triangulated area and signed volume
        let mut area = 0.0_f64;
        let mut vol6 = 0.0_f64;
        for tri in self.indices.chunks_exact(3) {
            let a = Vec3::from_array(self.vertices[tri[0] as usize].pos);
            let b = Vec3::from_array(self.vertices[tri[1] as usize].pos);
            let c = Vec3::from_array(self.vertices[tri[2] as usize].pos);
            let cross = (b - a).cross(c - a);
            area += 0.5 * (cross.length() as f64);
            vol6 += (a.dot(b.cross(c))) as f64;
        }
        self.area_mm2 = area;
        self.volume_mm3 = (vol6 / 6.0).abs();
    }

    /// Möller–Trumbore ray-triangle intersection returning closest hit distance `t`.
    pub fn ray_intersect(&self, ray: &Ray3D) -> Option<f32> {
        // Fast AABB slab check first
        let inv_d = Vec3::new(
            1.0 / if ray.dir.x.abs() < 1e-7 { 1e-7 } else { ray.dir.x },
            1.0 / if ray.dir.y.abs() < 1e-7 { 1e-7 } else { ray.dir.y },
            1.0 / if ray.dir.z.abs() < 1e-7 { 1e-7 } else { ray.dir.z },
        );
        let t1 = (self.aabb_min - ray.origin) * inv_d;
        let t2 = (self.aabb_max - ray.origin) * inv_d;
        let tmin = t1.min(t2).max_element();
        let tmax = t1.max(t2).min_element();
        if tmax < 0.0 || tmin > tmax {
            return None;
        }

        let mut best_t: Option<f32> = None;
        for tri in self.indices.chunks_exact(3) {
            let v0 = Vec3::from_array(self.vertices[tri[0] as usize].pos);
            let v1 = Vec3::from_array(self.vertices[tri[1] as usize].pos);
            let v2 = Vec3::from_array(self.vertices[tri[2] as usize].pos);

            let e1 = v1 - v0;
            let e2 = v2 - v0;
            let h = ray.dir.cross(e2);
            let a = e1.dot(h);
            if a.abs() < 1e-6 {
                continue;
            }
            let f = 1.0 / a;
            let s = ray.origin - v0;
            let u = f * s.dot(h);
            if !(0.0..=1.0).contains(&u) {
                continue;
            }
            let q = s.cross(e1);
            let v = f * ray.dir.dot(q);
            if v < 0.0 || u + v > 1.0 {
                continue;
            }
            let t = f * e2.dot(q);
            if t > 1e-3 && best_t.is_none_or(|bt| t < bt) {
                best_t = Some(t);
            }
        }
        best_t
    }
}

pub fn build_body_mesh(
    shape: &BodyShape,
    transform: &Transform3D,
    sketches: &[Sketch2D],
) -> GeneratedMesh {
    let mut mesh = match shape {
        BodyShape::Box {
            width,
            depth,
            height,
            chamfer,
        } => build_box(*width, *depth, *height, *chamfer),
        BodyShape::Cylinder {
            radius,
            inner_radius,
            height,
            segments,
        } => build_cylinder(*radius, *inner_radius, *height, (*segments).clamp(12, 128)),
        BodyShape::Sphere { radius, segments } => build_sphere(*radius, (*segments).clamp(12, 96)),
        BodyShape::Cone {
            bottom_radius,
            top_radius,
            height,
            segments,
        } => build_cone(
            *bottom_radius,
            *top_radius,
            *height,
            (*segments).clamp(12, 128),
        ),
        BodyShape::Torus {
            major_radius,
            minor_radius,
            segments,
        } => build_torus(*major_radius, *minor_radius, (*segments).clamp(12, 96)),
        BodyShape::Extrude {
            sketch_id,
            depth,
            symmetric,
        } => {
            if let Some(sk) = sketches.iter().find(|s| s.id == *sketch_id) {
                build_extrude(sk, *depth, *symmetric)
            } else {
                GeneratedMesh::default()
            }
        }
    };
    mesh.finalize_with_transform(transform);
    mesh
}

/// Box centered on XY at Z in `[0, height]` (CAD base-plane convention: rests on Z=0).
fn build_box(width: f32, depth: f32, height: f32, chamfer: f32) -> GeneratedMesh {
    let mut m = GeneratedMesh::default();
    let hx = (width * 0.5).max(0.5);
    let hy = (depth * 0.5).max(0.5);
    let hz = height.max(0.5);
    let c = chamfer.clamp(0.0, hx.min(hy) * 0.45);

    if c <= 0.01 {
        let b0 = Vec3::new(-hx, -hy, 0.0);
        let b1 = Vec3::new(hx, -hy, 0.0);
        let b2 = Vec3::new(hx, hy, 0.0);
        let b3 = Vec3::new(-hx, hy, 0.0);
        let t0 = Vec3::new(-hx, -hy, hz);
        let t1 = Vec3::new(hx, -hy, hz);
        let t2 = Vec3::new(hx, hy, hz);
        let t3 = Vec3::new(-hx, hy, hz);

        m.push_quad(t0, t1, t2, t3, Vec3::Z);
        m.push_quad(b3, b2, b1, b0, Vec3::NEG_Z);
        m.push_quad(b0, b1, t1, t0, Vec3::NEG_Y);
        m.push_quad(b1, b2, t2, t1, Vec3::X);
        m.push_quad(b2, b3, t3, t2, Vec3::Y);
        m.push_quad(b3, b0, t0, t3, Vec3::NEG_X);

        m.feature_edges.extend_from_slice(&[
            [b0, b1],
            [b1, b2],
            [b2, b3],
            [b3, b0],
            [t0, t1],
            [t1, t2],
            [t2, t3],
            [t3, t0],
            [b0, t0],
            [b1, t1],
            [b2, t2],
            [b3, t3],
        ]);
    } else {
        // Vertical corner-chamfered 8-sided prism (authentic mechanical chamfered plate!)
        let ring = [
            Vec2::new(-hx + c, -hy),
            Vec2::new(hx - c, -hy),
            Vec2::new(hx, -hy + c),
            Vec2::new(hx, hy - c),
            Vec2::new(hx - c, hy),
            Vec2::new(-hx + c, hy),
            Vec2::new(-hx, hy - c),
            Vec2::new(-hx, -hy + c),
        ];
        extrude_closed_2d_polygon(&mut m, &ring, 0.0, hz, SketchPlane::XY, 0.0, true);
    }
    m
}

fn build_cylinder(radius: f32, inner_radius: f32, height: f32, segs: u32) -> GeneratedMesh {
    let mut m = GeneratedMesh::default();
    let r_out = radius.max(0.5);
    let r_in = inner_radius.clamp(0.0, r_out - 0.2);
    let hz = height.max(0.5);

    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * TAU;
        let (c0, s0) = (a0.cos(), a0.sin());
        let (c1, s1) = (a1.cos(), a1.sin());

        let ob0 = Vec3::new(r_out * c0, r_out * s0, 0.0);
        let ob1 = Vec3::new(r_out * c1, r_out * s1, 0.0);
        let ot0 = Vec3::new(r_out * c0, r_out * s0, hz);
        let ot1 = Vec3::new(r_out * c1, r_out * s1, hz);

        // Smooth outer cylindrical wall
        let n0 = Vec3::new(c0, s0, 0.0);
        let n1 = Vec3::new(c1, s1, 0.0);
        let base = m.vertices.len() as u32;
        m.vertices.push(Vertex3D { pos: ob0.to_array(), normal: n0.to_array() });
        m.vertices.push(Vertex3D { pos: ob1.to_array(), normal: n1.to_array() });
        m.vertices.push(Vertex3D { pos: ot1.to_array(), normal: n1.to_array() });
        m.vertices.push(Vertex3D { pos: ot0.to_array(), normal: n0.to_array() });
        m.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);

        // B-Rep top & bottom circular edges
        m.feature_edges.push([ob0, ob1]);
        m.feature_edges.push([ot0, ot1]);

        if r_in > 0.05 {
            let ib0 = Vec3::new(r_in * c0, r_in * s0, 0.0);
            let ib1 = Vec3::new(r_in * c1, r_in * s1, 0.0);
            let it0 = Vec3::new(r_in * c0, r_in * s0, hz);
            let it1 = Vec3::new(r_in * c1, r_in * s1, hz);

            // Smooth inner bore wall (normals inward)
            let in0 = (-n0).to_array();
            let in1 = (-n1).to_array();
            let ibase = m.vertices.len() as u32;
            m.vertices.push(Vertex3D { pos: ib1.to_array(), normal: in1 });
            m.vertices.push(Vertex3D { pos: ib0.to_array(), normal: in0 });
            m.vertices.push(Vertex3D { pos: it0.to_array(), normal: in0 });
            m.vertices.push(Vertex3D { pos: it1.to_array(), normal: in1 });
            m.indices.extend_from_slice(&[ibase, ibase + 1, ibase + 2, ibase, ibase + 2, ibase + 3]);

            // Annular top & bottom caps
            m.push_quad(it0, ot0, ot1, it1, Vec3::Z);
            m.push_quad(ob0, ib0, ib1, ob1, Vec3::NEG_Z);

            m.feature_edges.push([ib0, ib1]);
            m.feature_edges.push([it0, it1]);
        } else {
            m.push_tri(Vec3::new(0.0, 0.0, hz), ot0, ot1, Vec3::Z);
            m.push_tri(Vec3::ZERO, ob1, ob0, Vec3::NEG_Z);
        }
    }
    m
}

fn build_cone(bottom_r: f32, top_r: f32, height: f32, segs: u32) -> GeneratedMesh {
    let mut m = GeneratedMesh::default();
    let rb = bottom_r.max(0.1);
    let rt = top_r.max(0.0);
    let hz = height.max(0.5);
    let slope_z = (rb - rt) / hz;

    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * TAU;
        let (c0, s0) = (a0.cos(), a0.sin());
        let (c1, s1) = (a1.cos(), a1.sin());

        let b0 = Vec3::new(rb * c0, rb * s0, 0.0);
        let b1 = Vec3::new(rb * c1, rb * s1, 0.0);
        let t0 = Vec3::new(rt * c0, rt * s0, hz);
        let t1 = Vec3::new(rt * c1, rt * s1, hz);

        let n0 = Vec3::new(c0, s0, slope_z).normalize_or_zero().to_array();
        let n1 = Vec3::new(c1, s1, slope_z).normalize_or_zero().to_array();

        let base = m.vertices.len() as u32;
        m.vertices.push(Vertex3D { pos: b0.to_array(), normal: n0 });
        m.vertices.push(Vertex3D { pos: b1.to_array(), normal: n1 });
        m.vertices.push(Vertex3D { pos: t1.to_array(), normal: n1 });
        m.vertices.push(Vertex3D { pos: t0.to_array(), normal: n0 });
        m.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);

        m.push_tri(Vec3::ZERO, b1, b0, Vec3::NEG_Z);
        m.feature_edges.push([b0, b1]);
        if rt > 0.05 {
            m.push_tri(Vec3::new(0.0, 0.0, hz), t0, t1, Vec3::Z);
            m.feature_edges.push([t0, t1]);
        }
    }
    m
}

fn build_sphere(radius: f32, segs: u32) -> GeneratedMesh {
    let mut m = GeneratedMesh::default();
    let r = radius.max(0.5);
    let rings = (segs / 2).max(8);
    let center = Vec3::new(0.0, 0.0, r);

    for lat in 0..rings {
        let v0 = (lat as f32 / rings as f32) * std::f32::consts::PI;
        let v1 = ((lat + 1) as f32 / rings as f32) * std::f32::consts::PI;
        for lon in 0..segs {
            let u0 = (lon as f32 / segs as f32) * TAU;
            let u1 = ((lon + 1) as f32 / segs as f32) * TAU;

            let n00 = Vec3::new(v0.sin() * u0.cos(), v0.sin() * u0.sin(), v0.cos());
            let n10 = Vec3::new(v0.sin() * u1.cos(), v0.sin() * u1.sin(), v0.cos());
            let n11 = Vec3::new(v1.sin() * u1.cos(), v1.sin() * u1.sin(), v1.cos());
            let n01 = Vec3::new(v1.sin() * u0.cos(), v1.sin() * u0.sin(), v1.cos());

            let base = m.vertices.len() as u32;
            m.vertices.push(Vertex3D { pos: (center + n00 * r).to_array(), normal: n00.to_array() });
            m.vertices.push(Vertex3D { pos: (center + n01 * r).to_array(), normal: n01.to_array() });
            m.vertices.push(Vertex3D { pos: (center + n11 * r).to_array(), normal: n11.to_array() });
            m.vertices.push(Vertex3D { pos: (center + n10 * r).to_array(), normal: n10.to_array() });
            m.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }

    // Equator + 2 meridian CAD seam curves (just like Fusion 360 / KOMPAS-3D B-Rep sphere!)
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * TAU;
        m.feature_edges.push([
            center + Vec3::new(r * a0.cos(), r * a0.sin(), 0.0),
            center + Vec3::new(r * a1.cos(), r * a1.sin(), 0.0),
        ]);
        m.feature_edges.push([
            center + Vec3::new(r * a0.cos(), 0.0, r * a0.sin()),
            center + Vec3::new(r * a1.cos(), 0.0, r * a1.sin()),
        ]);
    }
    m
}

fn build_torus(major_r: f32, minor_r: f32, segs: u32) -> GeneratedMesh {
    let mut m = GeneratedMesh::default();
    let r_maj = major_r.max(1.0);
    let r_min = minor_r.clamp(0.2, r_maj * 0.95);
    let tube_segs = (segs * 2 / 3).max(12);
    let z_lift = r_min;

    for i in 0..segs {
        let u0 = (i as f32 / segs as f32) * TAU;
        let u1 = ((i + 1) as f32 / segs as f32) * TAU;
        for j in 0..tube_segs {
            let v0 = (j as f32 / tube_segs as f32) * TAU;
            let v1 = ((j + 1) as f32 / tube_segs as f32) * TAU;

            let eval = |u: f32, v: f32| -> (Vec3, Vec3) {
                let cu = u.cos();
                let su = u.sin();
                let cv = v.cos();
                let sv = v.sin();
                let n = Vec3::new(cu * cv, su * cv, sv);
                let p = Vec3::new(
                    (r_maj + r_min * cv) * cu,
                    (r_maj + r_min * cv) * su,
                    z_lift + r_min * sv,
                );
                (p, n)
            };

            let (p00, n00) = eval(u0, v0);
            let (p10, n10) = eval(u1, v0);
            let (p11, n11) = eval(u1, v1);
            let (p01, n01) = eval(u0, v1);

            let base = m.vertices.len() as u32;
            m.vertices.push(Vertex3D { pos: p00.to_array(), normal: n00.to_array() });
            m.vertices.push(Vertex3D { pos: p10.to_array(), normal: n10.to_array() });
            m.vertices.push(Vertex3D { pos: p11.to_array(), normal: n11.to_array() });
            m.vertices.push(Vertex3D { pos: p01.to_array(), normal: n01.to_array() });
            m.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }

        // Outer & inner equator B-Rep seam rings
        let p_out0 = Vec3::new((r_maj + r_min) * u0.cos(), (r_maj + r_min) * u0.sin(), z_lift);
        let p_out1 = Vec3::new((r_maj + r_min) * u1.cos(), (r_maj + r_min) * u1.sin(), z_lift);
        m.feature_edges.push([p_out0, p_out1]);
    }
    m
}

fn build_extrude(sketch: &Sketch2D, depth: f32, symmetric: bool) -> GeneratedMesh {
    let mut m = GeneratedMesh::default();
    let d = if depth.abs() < 0.2 { 10.0 } else { depth };
    let (z0, z1) = if symmetric {
        (-d.abs() * 0.5, d.abs() * 0.5)
    } else if d >= 0.0 {
        (0.0, d)
    } else {
        (d, 0.0)
    };

    for loop_info in sketch.extract_closed_loops(48) {
        extrude_closed_2d_polygon(
            &mut m,
            &loop_info.points,
            z0,
            z1,
            sketch.plane,
            sketch.plane_offset,
            loop_info.sharp_vertices,
        );
    }
    m
}

fn extrude_closed_2d_polygon(
    m: &mut GeneratedMesh,
    raw_pts: &[Vec2],
    z0: f32,
    z1: f32,
    plane: SketchPlane,
    plane_offset: f32,
    sharp_corners: bool,
) {
    if raw_pts.len() < 3 {
        return;
    }

    // Ensure counter-clockwise 2D winding
    let mut pts: Vec<Vec2> = raw_pts.to_vec();
    let signed_area: f32 = (0..pts.len())
        .map(|i| {
            let a = pts[i];
            let b = pts[(i + 1) % pts.len()];
            a.x * b.y - b.x * a.y
        })
        .sum();
    if signed_area < 0.0 {
        pts.reverse();
    }

    let n_normal = plane.normal();
    let to_3d = |p: Vec2, w: f32| -> Vec3 { plane.to_world(p, plane_offset + w) };

    let n = pts.len();
    // Precompute smoothed vertex outward 2D normals for smooth curves (circles)
    let mut v_normals = vec![Vec2::ZERO; n];
    if !sharp_corners {
        for i in 0..n {
            let prev = pts[(i + n - 1) % n];
            let curr = pts[i];
            let next = pts[(i + 1) % n];
            let e0 = (curr - prev).normalize_or_zero();
            let e1 = (next - curr).normalize_or_zero();
            let n0 = Vec2::new(e0.y, -e0.x);
            let n1 = Vec2::new(e1.y, -e1.x);
            v_normals[i] = (n0 + n1).normalize_or_zero();
        }
    }

    // Side walls + B-Rep perimeter edges
    for i in 0..n {
        let j = (i + 1) % n;
        let p0 = pts[i];
        let p1 = pts[j];
        let b0 = to_3d(p0, z0);
        let b1 = to_3d(p1, z0);
        let t1 = to_3d(p1, z1);
        let t0 = to_3d(p0, z1);

        if sharp_corners {
            let edge_2d = (p1 - p0).normalize_or_zero();
            let out_2d = Vec2::new(edge_2d.y, -edge_2d.x);
            let out_3d = plane.dir_to_world(out_2d);
            m.push_quad(b0, b1, t1, t0, out_3d);
            m.feature_edges.push([b0, t0]);
        } else {
            let wn0 = plane.dir_to_world(v_normals[i]).to_array();
            let wn1 = plane.dir_to_world(v_normals[j]).to_array();
            let base = m.vertices.len() as u32;
            m.vertices.push(Vertex3D { pos: b0.to_array(), normal: wn0 });
            m.vertices.push(Vertex3D { pos: b1.to_array(), normal: wn1 });
            m.vertices.push(Vertex3D { pos: t1.to_array(), normal: wn1 });
            m.vertices.push(Vertex3D { pos: t0.to_array(), normal: wn0 });
            m.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }

        m.feature_edges.push([b0, b1]);
        m.feature_edges.push([t0, t1]);
    }

    // Ear-clipping 2D triangulation for arbitrary convex/concave polygons
    let tris = ear_clip_triangulate(&pts);
    for [i0, i1, i2] in tris {
        m.push_tri(
            to_3d(pts[i0], z1),
            to_3d(pts[i1], z1),
            to_3d(pts[i2], z1),
            n_normal,
        );
        m.push_tri(
            to_3d(pts[i0], z0),
            to_3d(pts[i2], z0),
            to_3d(pts[i1], z0),
            -n_normal,
        );
    }
}

fn ear_clip_triangulate(pts: &[Vec2]) -> Vec<[usize; 3]> {
    let mut indices: Vec<usize> = (0..pts.len()).collect();
    let mut tris = Vec::with_capacity(pts.len().saturating_sub(2));
    let mut guard = 0;

    while indices.len() > 3 && guard < pts.len() * pts.len() + 16 {
        guard += 1;
        let len = indices.len();
        let mut ear_found = false;

        for idx in 0..len {
            let ia = indices[(idx + len - 1) % len];
            let ib = indices[idx];
            let ic = indices[(idx + 1) % len];
            let a = pts[ia];
            let b = pts[ib];
            let c = pts[ic];

            let cross = (b - a).perp_dot(c - b);
            if cross <= 1e-6 {
                continue;
            }

            let any_inside = indices.iter().any(|&ip| {
                ip != ia && ip != ib && ip != ic && point_in_tri_2d(pts[ip], a, b, c)
            });
            if !any_inside {
                tris.push([ia, ib, ic]);
                indices.remove(idx);
                ear_found = true;
                break;
            }
        }
        if !ear_found {
            break;
        }
    }
    if indices.len() == 3 {
        tris.push([indices[0], indices[1], indices[2]]);
    }
    tris
}

fn point_in_tri_2d(p: Vec2, a: Vec2, b: Vec2, c: Vec2) -> bool {
    let d1 = (b - a).perp_dot(p - a);
    let d2 = (c - b).perp_dot(p - b);
    let d3 = (a - c).perp_dot(p - c);
    d1 >= -1e-5 && d2 >= -1e-5 && d3 >= -1e-5
}
