use eframe::glow::{self, HasContext};
use glam::{Mat4, Vec3};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VisualStyle {
    ShadedWithEdges,
    Shaded,
    Wireframe,
    XRay,
}

impl VisualStyle {
    pub const ALL: [VisualStyle; 4] = [
        Self::ShadedWithEdges,
        Self::Shaded,
        Self::Wireframe,
        Self::XRay,
    ];

    pub fn name_ru(self) -> &'static str {
        match self {
            Self::ShadedWithEdges => "Тонированный с рёбрами",
            Self::Shaded => "Тонированный",
            Self::Wireframe => "Каркас",
            Self::XRay => "Рентген",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SectionPlaneConfig {
    pub enabled: bool,
    /// 0 = X, 1 = Y, 2 = Z
    pub axis: usize,
    pub offset_mm: f32,
}

impl Default for SectionPlaneConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            axis: 1, // Cut along Y (classic front cutaway)
            offset_mm: 0.0,
        }
    }
}

impl SectionPlaneConfig {
    pub fn normal(&self) -> Vec3 {
        match self.axis {
            0 => Vec3::X,
            1 => Vec3::NEG_Y,
            _ => Vec3::Z,
        }
    }
}

/// Packed GPU triangle vertex: pos(3) + normal(3) + color_rgba(4) = 10 floats
#[repr(C)]
#[derive(Clone, Copy)]
pub struct GpuTriVertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 4],
}

/// Packed GPU line vertex: pos(3) + color_rgba(4) = 7 floats
#[repr(C)]
#[derive(Clone, Copy)]
pub struct GpuLineVertex {
    pub pos: [f32; 3],
    pub color: [f32; 4],
}

#[derive(Clone)]
pub struct ViewportScenePacket {
    pub view_proj: Mat4,
    pub eye_pos: Vec3,
    pub visual_style: VisualStyle,
    pub section: SectionPlaneConfig,
    pub solid_tris: Arc<Vec<GpuTriVertex>>,
    pub plane_tris: Arc<Vec<GpuTriVertex>>,
    pub grid_lines: Arc<Vec<GpuLineVertex>>,
    pub edge_lines: Arc<Vec<GpuLineVertex>>,
    pub selected_lines: Arc<Vec<GpuLineVertex>>,
}

pub struct GlCadRenderer {
    bg_prog: glow::Program,
    bg_vao: glow::VertexArray,

    solid_prog: glow::Program,
    solid_vao: glow::VertexArray,
    solid_vbo: glow::Buffer,

    line_prog: glow::Program,
    line_vao: glow::VertexArray,
    line_vbo: glow::Buffer,
}

impl GlCadRenderer {
    pub fn new(gl: &glow::Context) -> Result<Self, String> {
        unsafe {
            let bg_prog = compile_program(gl, BG_VERT_SRC, BG_FRAG_SRC)?;
            let bg_vao = gl
                .create_vertex_array()
                .map_err(|e| format!("create bg vao: {e}"))?;

            let solid_prog = compile_program(gl, SOLID_VERT_SRC, SOLID_FRAG_SRC)?;
            let solid_vao = gl
                .create_vertex_array()
                .map_err(|e| format!("create solid vao: {e}"))?;
            let solid_vbo = gl
                .create_buffer()
                .map_err(|e| format!("create solid vbo: {e}"))?;

            gl.bind_vertex_array(Some(solid_vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(solid_vbo));
            let stride = std::mem::size_of::<GpuTriVertex>() as i32;
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, stride, 0);
            gl.enable_vertex_attrib_array(1);
            gl.vertex_attrib_pointer_f32(1, 3, glow::FLOAT, false, stride, 12);
            gl.enable_vertex_attrib_array(2);
            gl.vertex_attrib_pointer_f32(2, 4, glow::FLOAT, false, stride, 24);

            let line_prog = compile_program(gl, LINE_VERT_SRC, LINE_FRAG_SRC)?;
            let line_vao = gl
                .create_vertex_array()
                .map_err(|e| format!("create line vao: {e}"))?;
            let line_vbo = gl
                .create_buffer()
                .map_err(|e| format!("create line vbo: {e}"))?;

            gl.bind_vertex_array(Some(line_vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(line_vbo));
            let lstride = std::mem::size_of::<GpuLineVertex>() as i32;
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, lstride, 0);
            gl.enable_vertex_attrib_array(1);
            gl.vertex_attrib_pointer_f32(1, 4, glow::FLOAT, false, lstride, 12);

            gl.bind_vertex_array(None);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);

            Ok(Self {
                bg_prog,
                bg_vao,
                solid_prog,
                solid_vao,
                solid_vbo,
                line_prog,
                line_vao,
                line_vbo,
            })
        }
    }

    pub fn paint(&self, gl: &glow::Context, packet: &ViewportScenePacket) {
        unsafe {
            // 1. Background vertical CAD slate-grey gradient + clear depth buffer
            gl.disable(glow::CULL_FACE);
            gl.enable(glow::DEPTH_TEST);
            gl.depth_mask(true);
            gl.clear_depth_f32(1.0);
            gl.clear(glow::DEPTH_BUFFER_BIT);

            gl.depth_mask(false);
            gl.disable(glow::DEPTH_TEST);
            gl.use_program(Some(self.bg_prog));
            gl.bind_vertex_array(Some(self.bg_vao));
            gl.draw_arrays(glow::TRIANGLES, 0, 3);

            // Enable standard alpha blending & depth test for 3D scene
            gl.enable(glow::BLEND);
            gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LEQUAL);
            gl.depth_mask(true);

            let vp_cols = packet.view_proj.to_cols_array();
            let clip_normal = packet.section.normal();
            let clip_enabled = if packet.section.enabled { 1 } else { 0 };

            // 2. Grid & coordinate axes lines
            if !packet.grid_lines.is_empty() {
                self.draw_lines(
                    gl,
                    &vp_cols,
                    packet.eye_pos,
                    &packet.grid_lines,
                    true,
                    false,
                    clip_normal,
                    packet.section.offset_mm,
                );
            }

            // 3. Solid shaded triangles (unless pure Wireframe)
            if packet.visual_style != VisualStyle::Wireframe && !packet.solid_tris.is_empty() {
                let xray = packet.visual_style == VisualStyle::XRay;
                if xray {
                    gl.depth_mask(false);
                } else {
                    gl.depth_mask(true);
                    gl.enable(glow::POLYGON_OFFSET_FILL);
                    gl.polygon_offset(1.1, 1.1);
                }

                gl.use_program(Some(self.solid_prog));
                gl.bind_vertex_array(Some(self.solid_vao));
                gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.solid_vbo));

                if let Some(loc) = gl.get_uniform_location(self.solid_prog, "u_view_proj") {
                    gl.uniform_matrix_4_f32_slice(Some(&loc), false, &vp_cols);
                }
                if let Some(loc) = gl.get_uniform_location(self.solid_prog, "u_eye_pos") {
                    gl.uniform_3_f32(
                        Some(&loc),
                        packet.eye_pos.x,
                        packet.eye_pos.y,
                        packet.eye_pos.z,
                    );
                }
                if let Some(loc) = gl.get_uniform_location(self.solid_prog, "u_alpha_mul") {
                    gl.uniform_1_f32(Some(&loc), if xray { 0.42 } else { 1.0 });
                }
                if let Some(loc) = gl.get_uniform_location(self.solid_prog, "u_unlit") {
                    gl.uniform_1_i32(Some(&loc), 0);
                }
                if let Some(loc) = gl.get_uniform_location(self.solid_prog, "u_clip_enabled") {
                    gl.uniform_1_i32(Some(&loc), clip_enabled);
                }
                if let Some(loc) = gl.get_uniform_location(self.solid_prog, "u_clip_normal") {
                    gl.uniform_3_f32(Some(&loc), clip_normal.x, clip_normal.y, clip_normal.z);
                }
                if let Some(loc) = gl.get_uniform_location(self.solid_prog, "u_clip_offset") {
                    gl.uniform_1_f32(Some(&loc), packet.section.offset_mm);
                }

                let bytes = slice_as_bytes(&packet.solid_tris);
                gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes, glow::STREAM_DRAW);
                gl.draw_arrays(glow::TRIANGLES, 0, packet.solid_tris.len() as i32);

                gl.disable(glow::POLYGON_OFFSET_FILL);
                gl.depth_mask(true);
            }

            // 4. Translucent Origin Construction Planes (XY, XZ, YZ)
            if !packet.plane_tris.is_empty() {
                gl.depth_mask(false);
                gl.use_program(Some(self.solid_prog));
                gl.bind_vertex_array(Some(self.solid_vao));
                gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.solid_vbo));
                if let Some(loc) = gl.get_uniform_location(self.solid_prog, "u_view_proj") {
                    gl.uniform_matrix_4_f32_slice(Some(&loc), false, &vp_cols);
                }
                if let Some(loc) = gl.get_uniform_location(self.solid_prog, "u_alpha_mul") {
                    gl.uniform_1_f32(Some(&loc), 1.0);
                }
                if let Some(loc) = gl.get_uniform_location(self.solid_prog, "u_unlit") {
                    gl.uniform_1_i32(Some(&loc), 1);
                }
                if let Some(loc) = gl.get_uniform_location(self.solid_prog, "u_clip_enabled") {
                    gl.uniform_1_i32(Some(&loc), 0);
                }
                let bytes = slice_as_bytes(&packet.plane_tris);
                gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes, glow::STREAM_DRAW);
                gl.draw_arrays(glow::TRIANGLES, 0, packet.plane_tris.len() as i32);
                gl.depth_mask(true);
            }

            // 5. Crisp B-Rep feature edges
            if packet.visual_style != VisualStyle::Shaded && !packet.edge_lines.is_empty() {
                self.draw_lines(
                    gl,
                    &vp_cols,
                    packet.eye_pos,
                    &packet.edge_lines,
                    false,
                    packet.section.enabled,
                    clip_normal,
                    packet.section.offset_mm,
                );
            }

            // 6. Highlighted selected edges (always drawn crisp on top of shaded surface)
            if !packet.selected_lines.is_empty() {
                self.draw_lines(
                    gl,
                    &vp_cols,
                    packet.eye_pos,
                    &packet.selected_lines,
                    false,
                    packet.section.enabled,
                    clip_normal,
                    packet.section.offset_mm,
                );
            }

            // Restore clean OpenGL state for egui
            gl.disable(glow::DEPTH_TEST);
            gl.disable(glow::POLYGON_OFFSET_FILL);
            gl.depth_mask(true);
            gl.bind_vertex_array(None);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
            gl.use_program(None);
        }
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn draw_lines(
        &self,
        gl: &glow::Context,
        vp_cols: &[f32; 16],
        eye_pos: Vec3,
        verts: &[GpuLineVertex],
        distance_fade: bool,
        clip_enabled: bool,
        clip_normal: Vec3,
        clip_offset: f32,
    ) {
        unsafe {
            gl.use_program(Some(self.line_prog));
            gl.bind_vertex_array(Some(self.line_vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.line_vbo));

            if let Some(loc) = gl.get_uniform_location(self.line_prog, "u_view_proj") {
                gl.uniform_matrix_4_f32_slice(Some(&loc), false, vp_cols);
            }
            if let Some(loc) = gl.get_uniform_location(self.line_prog, "u_eye_pos") {
                gl.uniform_3_f32(Some(&loc), eye_pos.x, eye_pos.y, eye_pos.z);
            }
            if let Some(loc) = gl.get_uniform_location(self.line_prog, "u_distance_fade") {
                gl.uniform_1_i32(Some(&loc), if distance_fade { 1 } else { 0 });
            }
            if let Some(loc) = gl.get_uniform_location(self.line_prog, "u_clip_enabled") {
                gl.uniform_1_i32(Some(&loc), if clip_enabled { 1 } else { 0 });
            }
            if let Some(loc) = gl.get_uniform_location(self.line_prog, "u_clip_normal") {
                gl.uniform_3_f32(Some(&loc), clip_normal.x, clip_normal.y, clip_normal.z);
            }
            if let Some(loc) = gl.get_uniform_location(self.line_prog, "u_clip_offset") {
                gl.uniform_1_f32(Some(&loc), clip_offset);
            }

            let bytes = slice_as_bytes(verts);
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes, glow::STREAM_DRAW);
            gl.draw_arrays(glow::LINES, 0, verts.len() as i32);
        }
    }
}

fn slice_as_bytes<T>(slice: &[T]) -> &[u8] {
    unsafe {
        std::slice::from_raw_parts(
            slice.as_ptr() as *const u8,
            std::mem::size_of_val(slice),
        )
    }
}

unsafe fn compile_program(
    gl: &glow::Context,
    vert_src: &str,
    frag_src: &str,
) -> Result<glow::Program, String> {
    unsafe {
        let program = gl.create_program().map_err(|e| e.to_string())?;
        let vs = compile_shader(gl, glow::VERTEX_SHADER, vert_src)?;
        let fs = compile_shader(gl, glow::FRAGMENT_SHADER, frag_src)?;
        gl.attach_shader(program, vs);
        gl.attach_shader(program, fs);
        gl.link_program(program);
        if !gl.get_program_link_status(program) {
            let log = gl.get_program_info_log(program);
            gl.delete_shader(vs);
            gl.delete_shader(fs);
            gl.delete_program(program);
            return Err(format!("GL link error: {log}"));
        }
        gl.detach_shader(program, vs);
        gl.detach_shader(program, fs);
        gl.delete_shader(vs);
        gl.delete_shader(fs);
        Ok(program)
    }
}

unsafe fn compile_shader(
    gl: &glow::Context,
    shader_type: u32,
    src: &str,
) -> Result<glow::Shader, String> {
    unsafe {
        let shader = gl.create_shader(shader_type).map_err(|e| e.to_string())?;
        gl.shader_source(shader, src);
        gl.compile_shader(shader);
        if !gl.get_shader_compile_status(shader) {
            let log = gl.get_shader_info_log(shader);
            gl.delete_shader(shader);
            return Err(format!("GL shader compile error: {log}"));
        }
        Ok(shader)
    }
}

const BG_VERT_SRC: &str = r#"#version 330 core
out vec2 v_uv;
void main() {
    vec2 pos = vec2((gl_VertexID == 1) ? 3.0 : -1.0, (gl_VertexID == 2) ? 3.0 : -1.0);
    v_uv = pos * 0.5 + 0.5;
    gl_Position = vec4(pos, 0.999, 1.0);
}
"#;

// Authentic Fusion 360 Dark Sky / KOMPAS-3D dark grey studio gradient (#31353C top -> #1C1F24 bottom)
const BG_FRAG_SRC: &str = r#"#version 330 core
in vec2 v_uv;
out vec4 frag_color;
void main() {
    vec3 bottom = vec3(0.112, 0.124, 0.143);
    vec3 top    = vec3(0.196, 0.214, 0.242);
    float t = clamp(v_uv.y, 0.0, 1.0);
    // Subtle radial studio vignette
    float vig = 1.0 - 0.14 * length(v_uv - vec2(0.5, 0.55));
    frag_color = vec4(mix(bottom, top, smoothstep(0.0, 1.0, t)) * vig, 1.0);
}
"#;

const SOLID_VERT_SRC: &str = r#"#version 330 core
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_normal;
layout(location = 2) in vec4 a_color;

uniform mat4 u_view_proj;

out vec3 v_world_pos;
out vec3 v_normal;
out vec4 v_color;

void main() {
    v_world_pos = a_pos;
    v_normal = a_normal;
    v_color = a_color;
    gl_Position = u_view_proj * vec4(a_pos, 1.0);
}
"#;

const SOLID_FRAG_SRC: &str = r#"#version 330 core
in vec3 v_world_pos;
in vec3 v_normal;
in vec4 v_color;

uniform vec3 u_eye_pos;
uniform float u_alpha_mul;
uniform int u_unlit;
uniform int u_clip_enabled;
uniform vec3 u_clip_normal;
uniform float u_clip_offset;

out vec4 frag_color;

void main() {
    if (u_clip_enabled != 0) {
        if (dot(v_world_pos, u_clip_normal) > u_clip_offset) {
            discard;
        }
    }

    if (u_unlit != 0) {
        frag_color = vec4(v_color.rgb, v_color.a * u_alpha_mul);
        return;
    }

    vec3 N = normalize(v_normal);
    bool cut_backface = !gl_FrontFacing && (u_clip_enabled != 0);
    if (!gl_FrontFacing) {
        N = -N;
    }

    vec3 V = normalize(u_eye_pos - v_world_pos);

    // 3-point CAD Studio Lighting (Fusion 360 "Photo Booth / Dark Sky" balanced metallic rig)
    vec3 L_key  = normalize(vec3(0.52, -0.62, 0.78));
    vec3 L_fill = normalize(vec3(-0.70, 0.35, 0.32));
    vec3 L_rim  = normalize(vec3(0.10, 0.85, -0.40));

    float diff_key  = max(dot(N, L_key), 0.0);
    float diff_fill = max(dot(N, L_fill), 0.0);
    float diff_rim  = max(dot(N, L_rim), 0.0);

    // Hemisphere ambient (sky grey-blue above +Z, warm charcoal bounce below -Z)
    float hemi = N.z * 0.5 + 0.5;
    vec3 ambient = mix(vec3(0.20, 0.21, 0.23), vec3(0.38, 0.40, 0.44), hemi);

    // Blinn-Phong metallic specular + subtle Fresnel rim
    vec3 H = normalize(L_key + V);
    float spec = pow(max(dot(N, H), 0.0), 42.0) * 0.32;
    float fresnel = pow(1.0 - max(dot(N, V), 0.0), 3.2) * 0.12;

    vec3 base = cut_backface ? vec3(0.86, 0.52, 0.22) : v_color.rgb;
    vec3 lit = base * (ambient + diff_key * 0.62 + diff_fill * 0.24 + diff_rim * 0.14)
             + vec3(0.95, 0.97, 1.0) * spec
             + vec3(0.55, 0.68, 0.82) * fresnel;

    frag_color = vec4(clamp(lit, 0.0, 1.0), v_color.a * u_alpha_mul);
}
"#;

const LINE_VERT_SRC: &str = r#"#version 330 core
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec4 a_color;

uniform mat4 u_view_proj;

out vec3 v_world_pos;
out vec4 v_color;

void main() {
    v_world_pos = a_pos;
    v_color = a_color;
    gl_Position = u_view_proj * vec4(a_pos, 1.0);
}
"#;

const LINE_FRAG_SRC: &str = r#"#version 330 core
in vec3 v_world_pos;
in vec4 v_color;

uniform vec3 u_eye_pos;
uniform int u_distance_fade;
uniform int u_clip_enabled;
uniform vec3 u_clip_normal;
uniform float u_clip_offset;

out vec4 frag_color;

void main() {
    if (u_clip_enabled != 0) {
        if (dot(v_world_pos, u_clip_normal) > u_clip_offset) {
            discard;
        }
    }

    float alpha = v_color.a;
    if (u_distance_fade != 0) {
        float dist_xy = length(v_world_pos.xy);
        float fade = 1.0 - smoothstep(180.0, 460.0, dist_xy);
        alpha *= fade;
    }
    frag_color = vec4(v_color.rgb, alpha);
}
"#;
