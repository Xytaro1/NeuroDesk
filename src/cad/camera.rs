use glam::{Mat4, Vec2, Vec3, Vec4};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NavigationPreset {
    Fusion360,
    Kompas3D,
    AutoCAD,
}

impl NavigationPreset {
    pub fn label(self) -> &'static str {
        match self {
            Self::Fusion360 => "Fusion 360",
            Self::Kompas3D => "КОМПАС-3D",
            Self::AutoCAD => "AutoCAD",
        }
    }

    pub fn hint_3d(self) -> &'static str {
        match self {
            Self::Fusion360 => {
                "СКМ: Панорама | Shift+СКМ / ПКМ / Alt+ЛКМ: Орбита | Колесо: Зум | 2×СКМ / F: Вписать"
            }
            Self::Kompas3D => {
                "СКМ / ПКМ: Вращение (Орбита) | Shift+СКМ: Сдвиг (Панорама) | Колесо: Зум | 2×СКМ / F: Вписать"
            }
            Self::AutoCAD => {
                "СКМ: Панорама | Shift+СКМ / ПКМ: 3D Орбита | Колесо: Зум к курсору | 2×СКМ / F: Показать всё"
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProjectionMode {
    Perspective,
    Orthographic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StandardView {
    Isometric,
    Front,
    Back,
    Right,
    Left,
    Top,
    Bottom,
}

impl StandardView {
    pub fn angles(self) -> (f32, f32) {
        use std::f32::consts::{FRAC_PI_2, PI};
        match self {
            // Z-up CAD convention:
            // yaw = -45 deg, pitch = 32 deg gives classic SE isometric view (+X right-back, -Y front, +Z up)
            Self::Isometric => (-std::f32::consts::FRAC_PI_4, 0.56),
            Self::Front => (-FRAC_PI_2, 0.0), // Looking from -Y toward +Y (XZ plane)
            Self::Back => (FRAC_PI_2, 0.0),   // Looking from +Y toward -Y
            Self::Right => (0.0, 0.0),        // Looking from +X toward -X (YZ plane)
            Self::Left => (PI, 0.0),          // Looking from -X toward +X
            Self::Top => (-FRAC_PI_2, 1.553), // Looking from +Z down (XY plane, X right, Y up)
            Self::Bottom => (-FRAC_PI_2, -1.553),
        }
    }

    pub fn ru_name(self) -> &'static str {
        match self {
            Self::Isometric => "Изометрия",
            Self::Front => "Спереди (XZ)",
            Self::Back => "Сзади",
            Self::Right => "Справа (YZ)",
            Self::Left => "Слева",
            Self::Top => "Сверху (XY)",
            Self::Bottom => "Снизу",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Ray3D {
    pub origin: Vec3,
    pub dir: Vec3,
}

impl Ray3D {
    /// Intersect ray with plane defined by `plane_origin` and unit `plane_normal`.
    pub fn intersect_plane(&self, plane_origin: Vec3, plane_normal: Vec3) -> Option<Vec3> {
        let denom = self.dir.dot(plane_normal);
        if denom.abs() < 1e-6 {
            return None;
        }
        let t = (plane_origin - self.origin).dot(plane_normal) / denom;
        if t >= 0.0 {
            Some(self.origin + self.dir * t)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Camera3D {
    pub target: [f32; 3],
    pub distance: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub fov_deg: f32,
    pub projection: ProjectionMode,

    #[serde(skip)]
    anim_target: Option<([f32; 3], f32, f32, f32)>,
}

impl Default for Camera3D {
    fn default() -> Self {
        let (yaw, pitch) = StandardView::Isometric.angles();
        Self {
            target: [0.0, 0.0, 18.0],
            distance: 220.0,
            yaw,
            pitch,
            fov_deg: 42.0,
            projection: ProjectionMode::Perspective,
            anim_target: None,
        }
    }
}

impl Camera3D {
    pub fn target_vec(&self) -> Vec3 {
        Vec3::from_array(self.target)
    }

    /// Camera eye position in Z-up CAD world space.
    pub fn eye(&self) -> Vec3 {
        let cp = self.pitch.cos();
        let sp = self.pitch.sin();
        let cy = self.yaw.cos();
        let sy = self.yaw.sin();
        let offset = Vec3::new(cp * cy, cp * sy, sp) * self.distance;
        self.target_vec() + offset
    }

    pub fn forward(&self) -> Vec3 {
        (self.target_vec() - self.eye()).normalize_or_zero()
    }

    pub fn right_and_up(&self) -> (Vec3, Vec3) {
        // Analytic tangent vectors on the Z-up sphere so poles (+Z / -Z) never gimbal-flip!
        let cy = self.yaw.cos();
        let sy = self.yaw.sin();
        let cp = self.pitch.cos();
        let sp = self.pitch.sin();
        // View forward = (-cp*cy, -cp*sy, -sp)
        // Right = d(offset)/d(yaw) normalized: (-sy, cy, 0) -> wait:
        // cross(forward, +Z) = (-cp*sy, cp*cy, 0) -> normalized = (-sy, cy, 0)... wait:
        // At Front view (yaw = -pi/2, cy=0, sy=-1): forward = (0, 1, 0).
        // Right should be +X = (1, 0, 0)! Let's check: (-sy, cy, 0) = (1, 0, 0)! Exact!
        let right = Vec3::new(-sy, cy, 0.0).normalize_or_zero();
        // Up = cross(right, forward):
        // forward = (-cp*cy, -cp*sy, -sp)
        // right x forward = (cy*(-sp) - 0, 0 - (-sy)*(-sp), (-sy)*(-cp*sy) - cy*(-cp*cy))
        //                 = (-sp*cy, -sp*sy, cp*(sy^2 + cy^2)) = (-sp*cy, -sp*sy, cp)
        let up = Vec3::new(-sp * cy, -sp * sy, cp).normalize_or_zero();
        (right, up)
    }

    pub fn view_matrix(&self) -> Mat4 {
        let eye = self.eye();
        let (_, up) = self.right_and_up();
        mat4_look_at_rh(eye, self.target_vec(), up)
    }

    pub fn proj_matrix(&self, aspect: f32) -> Mat4 {
        let aspect = aspect.max(0.1);
        match self.projection {
            ProjectionMode::Perspective => {
                let near = (self.distance * 0.005).clamp(0.1, 10.0);
                let far = (self.distance * 40.0).max(5000.0);
                mat4_perspective_rh_gl(self.fov_deg.to_radians(), aspect, near, far)
            }
            ProjectionMode::Orthographic => {
                let half_h = self.distance * (self.fov_deg.to_radians() * 0.5).tan();
                let half_w = half_h * aspect;
                let depth = (self.distance * 25.0).max(5000.0);
                mat4_orthographic_rh_gl(-half_w, half_w, -half_h, half_h, -depth, depth)
            }
        }
    }

    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        self.proj_matrix(aspect) * self.view_matrix()
    }

    pub fn orbit(&mut self, delta_px: Vec2) {
        self.anim_target = None;
        let sensitivity = 0.0075;
        self.yaw -= delta_px.x * sensitivity;
        self.pitch = (self.pitch + delta_px.y * sensitivity).clamp(-1.558, 1.558);
    }

    pub fn pan(&mut self, delta_px: Vec2, viewport_height: f32) {
        self.anim_target = None;
        let (right, up) = self.right_and_up();
        let world_per_px = 2.0
            * self.distance
            * (self.fov_deg.to_radians() * 0.5).tan()
            / viewport_height.max(1.0);
        let shift = (-right * delta_px.x + up * delta_px.y) * world_per_px;
        let new_t = self.target_vec() + shift;
        self.target = new_t.to_array();
    }

    /// Zoom toward the 3D point under cursor (authentic Fusion 360 / AutoCAD / KOMPAS-3D zoom-to-cursor).
    pub fn zoom(&mut self, scroll_delta: f32, cursor_ndc: Option<Vec2>, aspect: f32) {
        self.anim_target = None;
        let factor = (-scroll_delta * 0.0018).exp().clamp(0.5, 2.0);
        let old_dist = self.distance;
        let new_dist = (old_dist * factor).clamp(5.0, 15_000.0);

        if let Some(ndc) = cursor_ndc {
            let half_h_old = old_dist * (self.fov_deg.to_radians() * 0.5).tan();
            let half_h_new = new_dist * (self.fov_deg.to_radians() * 0.5).tan();
            let dh = half_h_old - half_h_new;
            let (right, up) = self.right_and_up();
            let shift = right * (ndc.x * dh * aspect) + up * (ndc.y * dh);
            let t = self.target_vec() + shift;
            self.target = t.to_array();
        }
        self.distance = new_dist;
    }

    pub fn set_standard_view(&mut self, view: StandardView) {
        let (yaw, pitch) = view.angles();
        self.anim_target = Some((self.target, self.distance, yaw, pitch));
    }

    pub fn fit_bounds(&mut self, min: Vec3, max: Vec3) {
        let center = (min + max) * 0.5;
        let extent = (max - min).length().max(40.0);
        let dist = (extent * 1.45).clamp(40.0, 10_000.0);
        self.anim_target = Some((center.to_array(), dist, self.yaw, self.pitch));
    }

    /// Steps smooth camera interpolation; returns `true` if animation is active (request repaint).
    pub fn step_animation(&mut self, dt: f32) -> bool {
        let Some((goal_t, goal_d, goal_yaw, goal_pitch)) = self.anim_target else {
            return false;
        };
        let t = (dt * 14.0).clamp(0.05, 1.0);
        let cur_t = self.target_vec();
        let gt = Vec3::from_array(goal_t);
        let next_t = cur_t.lerp(gt, t);
        self.target = next_t.to_array();
        self.distance += (goal_d - self.distance) * t;

        // Shortest angular wrap for yaw
        let mut dyaw = goal_yaw - self.yaw;
        while dyaw > std::f32::consts::PI {
            dyaw -= std::f32::consts::TAU;
        }
        while dyaw < -std::f32::consts::PI {
            dyaw += std::f32::consts::TAU;
        }
        self.yaw += dyaw * t;
        self.pitch += (goal_pitch - self.pitch) * t;

        let done = next_t.distance(gt) < 0.05
            && (goal_d - self.distance).abs() < 0.1
            && dyaw.abs() < 0.003
            && (goal_pitch - self.pitch).abs() < 0.003;
        if done {
            self.target = goal_t;
            self.distance = goal_d;
            self.yaw = goal_yaw;
            self.pitch = goal_pitch;
            self.anim_target = None;
        }
        !done
    }

    /// Project a 3D world point to 2D viewport screen coordinates (`(x, y)` in egui logical points).
    pub fn project_point(
        &self,
        world: Vec3,
        viewport_min: Vec2,
        viewport_size: Vec2,
    ) -> Option<Vec2> {
        let aspect = viewport_size.x / viewport_size.y.max(1.0);
        let clip = self.view_proj(aspect) * Vec4::new(world.x, world.y, world.z, 1.0);
        if clip.w <= 1e-4 {
            return None;
        }
        let ndc = clip.truncate() / clip.w;
        if ndc.z < -1.0 || ndc.z > 1.0 {
            return None;
        }
        let sx = viewport_min.x + (ndc.x * 0.5 + 0.5) * viewport_size.x;
        let sy = viewport_min.y + (-ndc.y * 0.5 + 0.5) * viewport_size.y;
        Some(Vec2::new(sx, sy))
    }

    /// Generate a 3D world-space ray from cursor position inside the viewport.
    pub fn screen_ray(
        &self,
        cursor_pos: Vec2,
        viewport_min: Vec2,
        viewport_size: Vec2,
    ) -> Ray3D {
        let ndc_x = ((cursor_pos.x - viewport_min.x) / viewport_size.x.max(1.0)) * 2.0 - 1.0;
        let ndc_y = 1.0 - ((cursor_pos.y - viewport_min.y) / viewport_size.y.max(1.0)) * 2.0;
        let aspect = viewport_size.x / viewport_size.y.max(1.0);
        let inv_vp = self.view_proj(aspect).inverse();

        let near_h = inv_vp * Vec4::new(ndc_x, ndc_y, -1.0, 1.0);
        let far_h = inv_vp * Vec4::new(ndc_x, ndc_y, 1.0, 1.0);
        let near_w = near_h.truncate() / near_h.w.max(1e-6);
        let far_w = far_h.truncate() / far_h.w.max(1e-6);
        let dir = (far_w - near_w).normalize_or_zero();

        Ray3D {
            origin: near_w,
            dir,
        }
    }
}

/// Right-handed OpenGL Look-At view matrix.
fn mat4_look_at_rh(eye: Vec3, center: Vec3, up: Vec3) -> Mat4 {
    let f = (center - eye).normalize_or_zero();
    let s = f.cross(up).normalize_or_zero();
    let u = s.cross(f);
    Mat4::from_cols(
        Vec4::new(s.x, u.x, -f.x, 0.0),
        Vec4::new(s.y, u.y, -f.y, 0.0),
        Vec4::new(s.z, u.z, -f.z, 0.0),
        Vec4::new(-s.dot(eye), -u.dot(eye), f.dot(eye), 1.0),
    )
}

/// Right-handed OpenGL Perspective matrix (`NDC z` in `[-1, 1]`).
fn mat4_perspective_rh_gl(fov_y_radians: f32, aspect_ratio: f32, z_near: f32, z_far: f32) -> Mat4 {
    let f = 1.0 / (0.5 * fov_y_radians).tan();
    let nf = 1.0 / (z_near - z_far);
    Mat4::from_cols(
        Vec4::new(f / aspect_ratio, 0.0, 0.0, 0.0),
        Vec4::new(0.0, f, 0.0, 0.0),
        Vec4::new(0.0, 0.0, (z_far + z_near) * nf, -1.0),
        Vec4::new(0.0, 0.0, (2.0 * z_far * z_near) * nf, 0.0),
    )
}

/// Right-handed OpenGL Orthographic matrix (`NDC z` in `[-1, 1]`).
fn mat4_orthographic_rh_gl(
    left: f32,
    right: f32,
    bottom: f32,
    top: f32,
    near: f32,
    far: f32,
) -> Mat4 {
    let rml = right - left;
    let tmb = top - bottom;
    let fmn = far - near;
    Mat4::from_cols(
        Vec4::new(2.0 / rml, 0.0, 0.0, 0.0),
        Vec4::new(0.0, 2.0 / tmb, 0.0, 0.0),
        Vec4::new(0.0, 0.0, -2.0 / fmn, 0.0),
        Vec4::new(
            -(right + left) / rml,
            -(top + bottom) / tmb,
            -(far + near) / fmn,
            1.0,
        ),
    )
}
