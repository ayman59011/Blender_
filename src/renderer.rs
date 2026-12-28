#![cfg(target_os = "android")]

use crate::engine::{Engine, LightPreset};
use crate::gl::raw::*;
use crate::math::{Mat4, Vec3};
use crate::mesh::{Mesh, Vertex};
use crate::scene::{AxisConstraint, ShadingMode, ToolMode};
use std::collections::HashMap;
use std::ffi::{c_void, CString};
use std::mem::size_of;
use std::ptr;

struct GpuMesh {
    vao: GLuint,
    vbo: GLuint,
    ebo: GLuint,
    wire_vao: GLuint,
    wire_ebo: GLuint,
    index_count: GLsizei,
    wire_count: GLsizei,
    revision: u64,
}

impl GpuMesh {
    fn destroy(&self) {
        unsafe {
            glDeleteVertexArrays(1, &self.vao);
            glDeleteVertexArrays(1, &self.wire_vao);
            glDeleteBuffers(1, &self.vbo);
            glDeleteBuffers(1, &self.ebo);
            glDeleteBuffers(1, &self.wire_ebo);
        }
    }
}

struct MeshProgram {
    id: GLuint,
    u_mvp: GLint,
    u_model: GLint,
    u_normal_mat: GLint,
    u_eye: GLint,
    u_base_color: GLint,
    u_metallic: GLint,
    u_roughness: GLint,
    u_alpha: GLint,
    u_mode: GLint,
    u_light_dir: GLint,
    u_light_color: GLint,
    u_fill_color: GLint,
    u_selected: GLint,
}

struct LineProgram {
    id: GLuint,
    u_mvp: GLint,
    u_alpha: GLint,
}

struct OutlineProgram {
    id: GLuint,
    u_mvp: GLint,
    u_thickness: GLint,
    u_color: GLint,
}

struct BgProgram {
    id: GLuint,
    u_top: GLint,
    u_bottom: GLint,
}

pub struct Renderer {
    mesh_prog: MeshProgram,
    line_prog: LineProgram,
    outline_prog: OutlineProgram,
    bg_prog: BgProgram,

    bg_vao: GLuint,
    grid_vao: GLuint,
    grid_vbo: GLuint,
    grid_count: GLsizei,

    gizmo_vao: GLuint,
    gizmo_vbo: GLuint,
    gizmo_count: GLsizei,
    last_gizmo_highlight: Option<i32>,

    triad_vao: GLuint,
    triad_vbo: GLuint,
    triad_count: GLsizei,

    gpu_meshes: HashMap<u32, GpuMesh>,
}

fn compile_shader(kind: GLenum, src: &str) -> Result<GLuint, String> {
    unsafe {
        let s = glCreateShader(kind);
        let c_src = CString::new(src).unwrap();
        let ptr = c_src.as_ptr();
        glShaderSource(s, 1, &ptr, ptr::null());
        glCompileShader(s);
        let mut ok: GLint = 0;
        glGetShaderiv(s, GL_COMPILE_STATUS, &mut ok);
        if ok == 0 {
            let mut buf = [0u8; 1024];
            let mut len: GLsizei = 0;
            glGetShaderInfoLog(s, buf.len() as GLsizei, &mut len, buf.as_mut_ptr() as *mut _);
            let msg = String::from_utf8_lossy(&buf[..len.max(0) as usize]).into_owned();
            glDeleteShader(s);
            return Err(msg);
        }
        Ok(s)
    }
}

fn link_program(vs: &str, fs: &str) -> Result<GLuint, String> {
    let v = compile_shader(GL_VERTEX_SHADER, vs)?;
    let f = compile_shader(GL_FRAGMENT_SHADER, fs)?;
    unsafe {
        let p = glCreateProgram();
        glAttachShader(p, v);
        glAttachShader(p, f);
        glLinkProgram(p);
        glDeleteShader(v);
        glDeleteShader(f);
        let mut ok: GLint = 0;
        glGetProgramiv(p, GL_LINK_STATUS, &mut ok);
        if ok == 0 {
            let mut buf = [0u8; 1024];
            let mut len: GLsizei = 0;
            glGetProgramInfoLog(p, buf.len() as GLsizei, &mut len, buf.as_mut_ptr() as *mut _);
            let msg = String::from_utf8_lossy(&buf[..len.max(0) as usize]).into_owned();
            glDeleteProgram(p);
            return Err(msg);
        }
        Ok(p)
    }
}

fn uniform_loc(prog: GLuint, name: &str) -> GLint {
    let c = CString::new(name).unwrap();
    unsafe { glGetUniformLocation(prog, c.as_ptr()) }
}

const BG_VS: &str = r#"#version 300 es
precision mediump float;
out vec2 vUv;
void main() {
    vec2 pos = vec2((gl_VertexID == 1) ? 3.0 : -1.0, (gl_VertexID == 2) ? 3.0 : -1.0);
    vUv = pos * 0.5 + 0.5;
    gl_Position = vec4(pos, 0.9999, 1.0);
}
"#;

const BG_FS: &str = r#"#version 300 es
precision mediump float;
in vec2 vUv;
uniform vec3 uTop;
uniform vec3 uBottom;
out vec4 fragColor;
void main() {
    float vig = length(vUv - vec2(0.5, 0.52)) * 0.9;
    vec3 col = mix(uBottom, uTop, clamp(vUv.y, 0.0, 1.0));
    col *= (1.0 - vig * 0.22);
    fragColor = vec4(col, 1.0);
}
"#;

const MESH_VS: &str = r#"#version 300 es
precision highp float;
layout(location = 0) in vec3 aPos;
layout(location = 1) in vec3 aNormal;
layout(location = 2) in vec2 aUv;

uniform mat4 uMvp;
uniform mat4 uModel;
uniform mat3 uNormalMat;

out vec3 vWorldPos;
out vec3 vNormal;

void main() {
    vec4 wp = uModel * vec4(aPos, 1.0);
    vWorldPos = wp.xyz;
    vNormal = normalize(uNormalMat * aNormal);
    gl_Position = uMvp * vec4(aPos, 1.0);
}
"#;

const MESH_FS: &str = r#"#version 300 es
precision highp float;
in vec3 vWorldPos;
in vec3 vNormal;

uniform vec3 uEye;
uniform vec3 uBaseColor;
uniform float uMetallic;
uniform float uRoughness;
uniform float uAlpha;
uniform int uMode; // 0 = Solid studio, 1 = Material PBR-lite, 2 = X-Ray
uniform vec3 uLightDir;
uniform vec3 uLightColor;
uniform vec3 uFillColor;
uniform int uSelected;

out vec4 fragColor;

void main() {
    vec3 N = normalize(vNormal);
    if (!gl_FrontFacing) N = -N;
    vec3 V = normalize(uEye - vWorldPos);
    vec3 L = normalize(uLightDir);
    vec3 L2 = normalize(vec3(-0.7, 0.35, -0.55));
    vec3 H = normalize(L + V);

    float ndl = max(dot(N, L), 0.0);
    float ndl2 = max(dot(N, L2), 0.0);
    float ndv = max(dot(N, V), 0.0);
    float rim = pow(1.0 - ndv, 3.0);

    vec3 hemi = mix(vec3(0.14, 0.14, 0.16), vec3(0.32, 0.34, 0.38), N.y * 0.5 + 0.5);

    vec3 color;
    if (uMode == 0) {
        // Blender Solid Studio MatCap-style shading
        float wrap = max((dot(N, L) + 0.35) / 1.35, 0.0);
        float spec = pow(max(dot(N, H), 0.0), 28.0) * 0.25;
        vec3 base = mix(uBaseColor, vec3(0.80, 0.80, 0.82), 0.35);
        color = base * (hemi * 0.9 + uLightColor * wrap * 0.82 + uFillColor * ndl2 * 0.32)
              + vec3(spec)
              + rim * vec3(0.14, 0.15, 0.18);
    } else if (uMode == 1) {
        // PBR-lite Material shading
        float r = clamp(uRoughness, 0.08, 1.0);
        float shininess = mix(128.0, 6.0, r * r);
        vec3 f0 = mix(vec3(0.04), uBaseColor, uMetallic);
        vec3 fresnel = f0 + (1.0 - f0) * pow(1.0 - max(dot(H, V), 0.0), 5.0);
        vec3 diffuse = uBaseColor * (1.0 - uMetallic * 0.85);
        float specPow = pow(max(dot(N, H), 0.0), shininess) * mix(1.0, 0.12, r);
        vec3 spec2 = pow(max(dot(N, normalize(L2 + V)), 0.0), shininess * 0.6) * f0 * 0.35;
        color = diffuse * (hemi * 0.75 + uLightColor * ndl * 1.05 + uFillColor * ndl2 * 0.4)
              + fresnel * specPow * uLightColor * 1.2
              + spec2
              + rim * mix(vec3(0.08), uBaseColor, uMetallic) * 0.35;
    } else {
        // X-Ray translucent shading
        float f = pow(1.0 - ndv, 1.5);
        color = uBaseColor * (0.45 + 0.55 * ndl) + vec3(0.22, 0.28, 0.38) * f;
    }

    if (uSelected == 1 && uMode != 2) {
        color += vec3(0.06, 0.025, 0.0) * rim;
    }

    // Subtle gamma lift for linear-ish look
    color = pow(clamp(color, 0.0, 1.0), vec3(1.0 / 1.08));
    fragColor = vec4(color, uAlpha);
}
"#;

const OUTLINE_VS: &str = r#"#version 300 es
precision highp float;
layout(location = 0) in vec3 aPos;
layout(location = 3) in vec3 aOutlineNormal;
uniform mat4 uMvp;
uniform float uThickness;
void main() {
    vec3 n = length(aOutlineNormal) > 1e-5 ? normalize(aOutlineNormal) : vec3(0.0, 1.0, 0.0);
    vec3 expanded = aPos + n * uThickness;
    gl_Position = uMvp * vec4(expanded, 1.0);
}
"#;

const OUTLINE_FS: &str = r#"#version 300 es
precision mediump float;
uniform vec4 uColor;
out vec4 fragColor;
void main() {
    fragColor = uColor;
}
"#;

const LINE_VS: &str = r#"#version 300 es
precision highp float;
layout(location = 0) in vec3 aPos;
layout(location = 1) in vec4 aColor;
uniform mat4 uMvp;
out vec4 vColor;
void main() {
    vColor = aColor;
    gl_Position = uMvp * vec4(aPos, 1.0);
}
"#;

const LINE_FS: &str = r#"#version 300 es
precision mediump float;
in vec4 vColor;
uniform float uAlpha;
out vec4 fragColor;
void main() {
    fragColor = vec4(vColor.rgb, vColor.a * uAlpha);
}
"#;

fn push_line(buf: &mut Vec<f32>, a: Vec3, b: Vec3, color: [f32; 4]) {
    buf.extend_from_slice(&[a.x, a.y, a.z, color[0], color[1], color[2], color[3]]);
    buf.extend_from_slice(&[b.x, b.y, b.z, color[0], color[1], color[2], color[3]]);
}

fn build_grid_data() -> Vec<f32> {
    let mut data = Vec::new();
    let half = 16i32;
    let minor = [0.32, 0.32, 0.34, 0.45];
    let major = [0.42, 0.42, 0.45, 0.65];
    for i in -half..=half {
        let f = i as f32;
        if i == 0 {
            // X axis (red) and Z axis (blue) matching Blender floor axes
            push_line(&mut data, Vec3::new(-half as f32, 0.0, 0.0), Vec3::new(half as f32, 0.0, 0.0), [0.85, 0.25, 0.25, 0.85]);
            push_line(&mut data, Vec3::new(0.0, 0.0, -half as f32), Vec3::new(0.0, 0.0, half as f32), [0.28, 0.50, 0.90, 0.85]);
        } else {
            let c = if i % 4 == 0 { major } else { minor };
            let fade = 1.0 - (f.abs() / (half as f32 + 2.0)).powi(2);
            let cf = [c[0], c[1], c[2], c[3] * fade];
            push_line(&mut data, Vec3::new(f, 0.0, -half as f32), Vec3::new(f, 0.0, half as f32), cf);
            push_line(&mut data, Vec3::new(-half as f32, 0.0, f), Vec3::new(half as f32, 0.0, f), cf);
        }
    }
    data
}

fn build_gizmo_data(highlight: Option<AxisConstraint>) -> Vec<f32> {
    let mut data = Vec::new();
    let axes = [
        (AxisConstraint::X, Vec3::X, Vec3::Y, [0.95, 0.24, 0.26, 1.0]),
        (AxisConstraint::Y, Vec3::Y, Vec3::Z, [0.36, 0.88, 0.28, 1.0]),
        (AxisConstraint::Z, Vec3::Z, Vec3::X, [0.25, 0.54, 1.00, 1.0]),
    ];
    for (axis, dir, perp, base_col) in axes {
        let col = if highlight == Some(axis) {
            [1.0, 0.92, 0.30, 1.0]
        } else {
            base_col
        };
        let tip = dir;
        let head = dir * 0.82;
        let side = dir.cross(perp) * 0.065;
        let perp2 = perp * 0.065;

        push_line(&mut data, Vec3::ZERO, tip, col);
        // Thickening cross lines so arrows are crisp on high-DPI mobile screens
        push_line(&mut data, perp * 0.008, head + perp * 0.008, col);
        push_line(&mut data, -perp * 0.008, head - perp * 0.008, col);
        push_line(&mut data, side * 0.12, head + side * 0.12, col);
        push_line(&mut data, -side * 0.12, head - side * 0.12, col);

        // Arrowhead pyramid wireframe
        let c1 = head + perp2;
        let c2 = head - perp2;
        let c3 = head + side;
        let c4 = head - side;
        push_line(&mut data, tip, c1, col);
        push_line(&mut data, tip, c2, col);
        push_line(&mut data, tip, c3, col);
        push_line(&mut data, tip, c4, col);
        push_line(&mut data, c1, c3, col);
        push_line(&mut data, c3, c2, col);
        push_line(&mut data, c2, c4, col);
        push_line(&mut data, c4, c1, col);
    }
    data
}

fn create_line_vao(data: &[f32]) -> (GLuint, GLuint, GLsizei) {
    unsafe {
        let mut vao = 0;
        let mut vbo = 0;
        glGenVertexArrays(1, &mut vao);
        glGenBuffers(1, &mut vbo);
        glBindVertexArray(vao);
        glBindBuffer(GL_ARRAY_BUFFER, vbo);
        glBufferData(
            GL_ARRAY_BUFFER,
            (data.len() * size_of::<f32>()) as GLsizeiptr,
            data.as_ptr() as *const c_void,
            GL_DYNAMIC_DRAW,
        );
        let stride = (7 * size_of::<f32>()) as GLsizei;
        glEnableVertexAttribArray(0);
        glVertexAttribPointer(0, 3, GL_FLOAT, GL_FALSE, stride, ptr::null());
        glEnableVertexAttribArray(1);
        glVertexAttribPointer(
            1,
            4,
            GL_FLOAT,
            GL_FALSE,
            stride,
            (3 * size_of::<f32>()) as *const c_void,
        );
        glBindVertexArray(0);
        (vao, vbo, (data.len() / 7) as GLsizei)
    }
}

impl Renderer {
    pub fn new() -> Result<Self, String> {
        let mesh_id = link_program(MESH_VS, MESH_FS)?;
        let line_id = link_program(LINE_VS, LINE_FS)?;
        let outline_id = link_program(OUTLINE_VS, OUTLINE_FS)?;
        let bg_id = link_program(BG_VS, BG_FS)?;

        let mesh_prog = MeshProgram {
            id: mesh_id,
            u_mvp: uniform_loc(mesh_id, "uMvp"),
            u_model: uniform_loc(mesh_id, "uModel"),
            u_normal_mat: uniform_loc(mesh_id, "uNormalMat"),
            u_eye: uniform_loc(mesh_id, "uEye"),
            u_base_color: uniform_loc(mesh_id, "uBaseColor"),
            u_metallic: uniform_loc(mesh_id, "uMetallic"),
            u_roughness: uniform_loc(mesh_id, "uRoughness"),
            u_alpha: uniform_loc(mesh_id, "uAlpha"),
            u_mode: uniform_loc(mesh_id, "uMode"),
            u_light_dir: uniform_loc(mesh_id, "uLightDir"),
            u_light_color: uniform_loc(mesh_id, "uLightColor"),
            u_fill_color: uniform_loc(mesh_id, "uFillColor"),
            u_selected: uniform_loc(mesh_id, "uSelected"),
        };

        let line_prog = LineProgram {
            id: line_id,
            u_mvp: uniform_loc(line_id, "uMvp"),
            u_alpha: uniform_loc(line_id, "uAlpha"),
        };

        let outline_prog = OutlineProgram {
            id: outline_id,
            u_mvp: uniform_loc(outline_id, "uMvp"),
            u_thickness: uniform_loc(outline_id, "uThickness"),
            u_color: uniform_loc(outline_id, "uColor"),
        };

        let bg_prog = BgProgram {
            id: bg_id,
            u_top: uniform_loc(bg_id, "uTop"),
            u_bottom: uniform_loc(bg_id, "uBottom"),
        };

        let mut bg_vao = 0;
        unsafe { glGenVertexArrays(1, &mut bg_vao) };

        let grid_data = build_grid_data();
        let (grid_vao, grid_vbo, grid_count) = create_line_vao(&grid_data);

        let gizmo_data = build_gizmo_data(None);
        let (gizmo_vao, gizmo_vbo, gizmo_count) = create_line_vao(&gizmo_data);

        let mut triad_data = Vec::new();
        push_line(&mut triad_data, Vec3::ZERO, Vec3::X, [0.95, 0.28, 0.30, 1.0]);
        push_line(&mut triad_data, Vec3::ZERO, Vec3::Y, [0.38, 0.88, 0.32, 1.0]);
        push_line(&mut triad_data, Vec3::ZERO, Vec3::Z, [0.30, 0.56, 1.00, 1.0]);
        let (triad_vao, triad_vbo, triad_count) = create_line_vao(&triad_data);

        unsafe {
            glEnable(GL_DEPTH_TEST);
            glDepthFunc(GL_LEQUAL);
            glEnable(GL_BLEND);
            glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);
        }

        log_info("OpenGL ES 3.0 Renderer initialized successfully");

        Ok(Self {
            mesh_prog,
            line_prog,
            outline_prog,
            bg_prog,
            bg_vao,
            grid_vao,
            grid_vbo,
            grid_count,
            gizmo_vao,
            gizmo_vbo,
            gizmo_count,
            last_gizmo_highlight: Some(-1),
            triad_vao,
            triad_vbo,
            triad_count,
            gpu_meshes: HashMap::new(),
        })
    }

    pub fn invalidate_meshes(&mut self) {
        self.gpu_meshes.clear();
    }

    fn upload_mesh(mesh: &Mesh) -> GpuMesh {
        unsafe {
            let mut vao = 0;
            let mut vbo = 0;
            let mut ebo = 0;
            let mut wire_vao = 0;
            let mut wire_ebo = 0;

            glGenVertexArrays(1, &mut vao);
            glGenBuffers(1, &mut vbo);
            glGenBuffers(1, &mut ebo);

            glBindVertexArray(vao);
            glBindBuffer(GL_ARRAY_BUFFER, vbo);
            glBufferData(
                GL_ARRAY_BUFFER,
                (mesh.vertices.len() * size_of::<Vertex>()) as GLsizeiptr,
                mesh.vertices.as_ptr() as *const c_void,
                GL_STATIC_DRAW,
            );
            glBindBuffer(GL_ELEMENT_ARRAY_BUFFER, ebo);
            glBufferData(
                GL_ELEMENT_ARRAY_BUFFER,
                (mesh.indices.len() * size_of::<u32>()) as GLsizeiptr,
                mesh.indices.as_ptr() as *const c_void,
                GL_STATIC_DRAW,
            );
            let stride = size_of::<Vertex>() as GLsizei;
            glEnableVertexAttribArray(0);
            glVertexAttribPointer(0, 3, GL_FLOAT, GL_FALSE, stride, ptr::null());
            glEnableVertexAttribArray(1);
            glVertexAttribPointer(1, 3, GL_FLOAT, GL_FALSE, stride, (3 * size_of::<f32>()) as *const c_void);
            glEnableVertexAttribArray(2);
            glVertexAttribPointer(2, 2, GL_FLOAT, GL_FALSE, stride, (6 * size_of::<f32>()) as *const c_void);
            glEnableVertexAttribArray(3);
            glVertexAttribPointer(3, 3, GL_FLOAT, GL_FALSE, stride, (8 * size_of::<f32>()) as *const c_void);
            glBindVertexArray(0);

            // Wireframe VAO sharing vertex buffer, with edge index buffer
            glGenVertexArrays(1, &mut wire_vao);
            glGenBuffers(1, &mut wire_ebo);
            glBindVertexArray(wire_vao);
            glBindBuffer(GL_ARRAY_BUFFER, vbo);
            glBindBuffer(GL_ELEMENT_ARRAY_BUFFER, wire_ebo);
            glBufferData(
                GL_ELEMENT_ARRAY_BUFFER,
                (mesh.wire_indices.len() * size_of::<u32>()) as GLsizeiptr,
                mesh.wire_indices.as_ptr() as *const c_void,
                GL_STATIC_DRAW,
            );
            glEnableVertexAttribArray(0);
            glVertexAttribPointer(0, 3, GL_FLOAT, GL_FALSE, stride, ptr::null());
            glBindVertexArray(0);

            GpuMesh {
                vao,
                vbo,
                ebo,
                wire_vao,
                wire_ebo,
                index_count: mesh.indices.len() as GLsizei,
                wire_count: mesh.wire_indices.len() as GLsizei,
                revision: mesh.revision,
            }
        }
    }

    fn sync_gpu_meshes(&mut self, engine: &Engine) {
        let alive: std::collections::HashSet<u32> =
            engine.scene.objects.iter().map(|o| o.id).collect();
        self.gpu_meshes.retain(|id, gpu| {
            if alive.contains(id) {
                true
            } else {
                gpu.destroy();
                false
            }
        });
        for obj in &engine.scene.objects {
            let needs_upload = self
                .gpu_meshes
                .get(&obj.id)
                .is_none_or(|g| g.revision != obj.mesh.revision);
            if needs_upload {
                if let Some(old) = self.gpu_meshes.remove(&obj.id) {
                    old.destroy();
                }
                let gpu = Self::upload_mesh(&obj.mesh);
                self.gpu_meshes.insert(obj.id, gpu);
            }
        }
    }

    pub fn draw(&mut self, engine: &Engine) {
        self.sync_gpu_meshes(engine);

        let w = engine.camera.width.max(1.0) as GLsizei;
        let h = engine.camera.height.max(1.0) as GLsizei;
        let vp = engine.camera.view_proj();
        let eye = engine.camera.eye();

        let (light_dir, light_col, fill_col, bg_top, bg_bot) = match engine.light_preset {
            LightPreset::Studio => (
                Vec3::new(0.55, 0.82, 0.65).normalized(),
                [1.0, 0.99, 0.96],
                [0.55, 0.66, 0.85],
                [0.24, 0.25, 0.27],
                [0.16, 0.17, 0.18],
            ),
            LightPreset::Warm => (
                Vec3::new(0.70, 0.55, 0.50).normalized(),
                [1.0, 0.84, 0.65],
                [0.45, 0.55, 0.85],
                [0.27, 0.23, 0.22],
                [0.17, 0.14, 0.14],
            ),
            LightPreset::Cool => (
                Vec3::new(-0.45, 0.78, 0.60).normalized(),
                [0.82, 0.92, 1.0],
                [0.42, 0.55, 0.72],
                [0.18, 0.22, 0.27],
                [0.12, 0.14, 0.18],
            ),
        };

        unsafe {
            glViewport(0, 0, w, h);
            glClearColor(bg_bot[0], bg_bot[1], bg_bot[2], 1.0);
            glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);

            // 1. Background gradient quad
            glDisable(GL_DEPTH_TEST);
            glDepthMask(GL_FALSE);
            glUseProgram(self.bg_prog.id);
            glUniform3f(self.bg_prog.u_top, bg_top[0], bg_top[1], bg_top[2]);
            glUniform3f(self.bg_prog.u_bottom, bg_bot[0], bg_bot[1], bg_bot[2]);
            glBindVertexArray(self.bg_vao);
            glDrawArrays(GL_TRIANGLES, 0, 3);
            glBindVertexArray(0);
            glDepthMask(GL_TRUE);
            glEnable(GL_DEPTH_TEST);

            // 2. Floor grid
            if engine.show_grid {
                glUseProgram(self.line_prog.id);
                glUniformMatrix4fv(self.line_prog.u_mvp, 1, GL_FALSE, vp.m.as_ptr());
                glUniform1f(self.line_prog.u_alpha, 1.0);
                glLineWidth(1.5);
                glBindVertexArray(self.grid_vao);
                glDrawArrays(GL_LINES, 0, self.grid_count);
                glBindVertexArray(0);
            }

            // 3. Scene meshes
            let sel_id = engine.scene.selected_id;

            // 3a. Selection silhouette outline (Blender orange #FF8C1A)
            if engine.shading != ShadingMode::Wireframe {
                if let Some(sid) = sel_id {
                    if let (Some(obj), Some(gpu)) = (engine.scene.find(sid), self.gpu_meshes.get(&sid)) {
                        if obj.visible {
                            let model = obj.transform.to_mat4();
                            let mvp = vp * model;
                            glEnable(GL_CULL_FACE);
                            glCullFace(GL_FRONT);
                            glUseProgram(self.outline_prog.id);
                            glUniformMatrix4fv(self.outline_prog.u_mvp, 1, GL_FALSE, mvp.m.as_ptr());
                            let avg_scale = ((obj.transform.scale.x.abs()
                                + obj.transform.scale.y.abs()
                                + obj.transform.scale.z.abs())
                                / 3.0)
                                .max(0.1);
                            let thick = (engine.camera.distance * 0.0055 / avg_scale).clamp(0.012, 0.08);
                            glUniform1f(self.outline_prog.u_thickness, thick);
                            glUniform4f(self.outline_prog.u_color, 1.0, 0.55, 0.10, 0.95);
                            glBindVertexArray(gpu.vao);
                            glDrawElements(GL_TRIANGLES, gpu.index_count, GL_UNSIGNED_INT, ptr::null());
                            glBindVertexArray(0);
                            glDisable(GL_CULL_FACE);
                        }
                    }
                }
            }

            // 3b. Solid / Material / X-Ray fill pass
            if engine.shading != ShadingMode::Wireframe {
                let is_xray = engine.shading == ShadingMode::XRay;
                if is_xray {
                    glDepthMask(GL_FALSE);
                } else {
                    glEnable(GL_POLYGON_OFFSET_FILL);
                    glPolygonOffset(1.0, 1.0);
                }

                glUseProgram(self.mesh_prog.id);
                glUniform3f(self.mesh_prog.u_eye, eye.x, eye.y, eye.z);
                glUniform3f(self.mesh_prog.u_light_dir, light_dir.x, light_dir.y, light_dir.z);
                glUniform3f(self.mesh_prog.u_light_color, light_col[0], light_col[1], light_col[2]);
                glUniform3f(self.mesh_prog.u_fill_color, fill_col[0], fill_col[1], fill_col[2]);

                let shader_mode = match engine.shading {
                    ShadingMode::Solid => 0,
                    ShadingMode::Material => 1,
                    ShadingMode::XRay => 2,
                    ShadingMode::Wireframe => 0,
                };
                glUniform1i(self.mesh_prog.u_mode, shader_mode);
                glUniform1f(self.mesh_prog.u_alpha, if is_xray { 0.42 } else { 1.0 });

                for obj in &engine.scene.objects {
                    if !obj.visible {
                        continue;
                    }
                    let Some(gpu) = self.gpu_meshes.get(&obj.id) else {
                        continue;
                    };
                    let model = obj.transform.to_mat4();
                    let mvp = vp * model;
                    let nmat = model.normal_mat3();
                    glUniformMatrix4fv(self.mesh_prog.u_mvp, 1, GL_FALSE, mvp.m.as_ptr());
                    glUniformMatrix4fv(self.mesh_prog.u_model, 1, GL_FALSE, model.m.as_ptr());
                    glUniformMatrix3fv(self.mesh_prog.u_normal_mat, 1, GL_FALSE, nmat.as_ptr());
                    glUniform3f(
                        self.mesh_prog.u_base_color,
                        obj.material.base_color[0],
                        obj.material.base_color[1],
                        obj.material.base_color[2],
                    );
                    glUniform1f(self.mesh_prog.u_metallic, obj.material.metallic);
                    glUniform1f(self.mesh_prog.u_roughness, obj.material.roughness);
                    glUniform1i(self.mesh_prog.u_selected, if Some(obj.id) == sel_id { 1 } else { 0 });

                    glBindVertexArray(gpu.vao);
                    glDrawElements(GL_TRIANGLES, gpu.index_count, GL_UNSIGNED_INT, ptr::null());
                    glBindVertexArray(0);
                }

                if is_xray {
                    glDepthMask(GL_TRUE);
                } else {
                    glDisable(GL_POLYGON_OFFSET_FILL);
                }
            }

            // 3c. Wireframe overlay (for Wireframe & X-Ray modes)
            if engine.shading == ShadingMode::Wireframe || engine.shading == ShadingMode::XRay {
                glUseProgram(self.outline_prog.id);
                glUniform1f(self.outline_prog.u_thickness, 0.0);
                glLineWidth(1.5);
                for obj in &engine.scene.objects {
                    if !obj.visible {
                        continue;
                    }
                    let Some(gpu) = self.gpu_meshes.get(&obj.id) else {
                        continue;
                    };
                    let model = obj.transform.to_mat4();
                    let mvp = vp * model;
                    glUniformMatrix4fv(self.outline_prog.u_mvp, 1, GL_FALSE, mvp.m.as_ptr());
                    if Some(obj.id) == sel_id {
                        glUniform4f(self.outline_prog.u_color, 1.0, 0.56, 0.12, 0.96);
                    } else {
                        glUniform4f(self.outline_prog.u_color, 0.72, 0.76, 0.82, 0.65);
                    }
                    glBindVertexArray(gpu.wire_vao);
                    glDrawElements(GL_LINES, gpu.wire_count, GL_UNSIGNED_INT, ptr::null());
                    glBindVertexArray(0);
                }
            }

            // 4. 3D Transform Gizmo (rendered over selected object without depth occlusion)
            if engine.tool != ToolMode::Select {
                if let Some(obj) = engine.scene.selected() {
                    let highlight = engine.active_drag_axis().or_else(|| {
                        if engine.axis != AxisConstraint::All {
                            Some(engine.axis)
                        } else {
                            None
                        }
                    });
                    let h_key = highlight.map(|a| a as i32);
                    if self.last_gizmo_highlight != h_key {
                        let gdata = build_gizmo_data(highlight);
                        glBindBuffer(GL_ARRAY_BUFFER, self.gizmo_vbo);
                        glBufferData(
                            GL_ARRAY_BUFFER,
                            (gdata.len() * size_of::<f32>()) as GLsizeiptr,
                            gdata.as_ptr() as *const c_void,
                            GL_DYNAMIC_DRAW,
                        );
                        self.gizmo_count = (gdata.len() / 7) as GLsizei;
                        self.last_gizmo_highlight = h_key;
                    }

                    let len = engine.gizmo_length();
                    let gmodel =
                        Mat4::from_translation(obj.transform.position) * Mat4::from_scale(Vec3::new(len, len, len));
                    let gmvp = vp * gmodel;

                    glDisable(GL_DEPTH_TEST);
                    glUseProgram(self.line_prog.id);
                    glUniformMatrix4fv(self.line_prog.u_mvp, 1, GL_FALSE, gmvp.m.as_ptr());
                    glUniform1f(self.line_prog.u_alpha, 0.95);
                    glLineWidth(3.5);
                    glBindVertexArray(self.gizmo_vao);
                    glDrawArrays(GL_LINES, 0, self.gizmo_count);
                    glBindVertexArray(0);
                    glEnable(GL_DEPTH_TEST);
                }
            }

            // 5. Corner Axis Orientation Triad
            let triad_size = ((w.min(h) as f32) * 0.14).clamp(90.0, 180.0) as GLsizei;
            let pad = 28 as GLsizei;
            glViewport(w - triad_size - pad, h - triad_size - (pad * 4), triad_size, triad_size);
            let mut view_rot = engine.camera.view_matrix();
            view_rot.m[12] = 0.0;
            view_rot.m[13] = 0.0;
            view_rot.m[14] = 0.0;
            let triad_proj = Mat4::ortho(-1.35, 1.35, -1.35, 1.35, -4.0, 4.0);
            let tmvp = triad_proj * view_rot;

            glDisable(GL_DEPTH_TEST);
            glUseProgram(self.line_prog.id);
            glUniformMatrix4fv(self.line_prog.u_mvp, 1, GL_FALSE, tmvp.m.as_ptr());
            glUniform1f(self.line_prog.u_alpha, 0.92);
            glLineWidth(3.0);
            glBindVertexArray(self.triad_vao);
            glDrawArrays(GL_LINES, 0, self.triad_count);
            glBindVertexArray(0);
            glEnable(GL_DEPTH_TEST);

            // Restore full viewport
            glViewport(0, 0, w, h);
        }
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        for gpu in self.gpu_meshes.values() {
            gpu.destroy();
        }
        unsafe {
            glDeleteProgram(self.mesh_prog.id);
            glDeleteProgram(self.line_prog.id);
            glDeleteProgram(self.outline_prog.id);
            glDeleteProgram(self.bg_prog.id);
            glDeleteVertexArrays(1, &self.bg_vao);
            glDeleteVertexArrays(1, &self.grid_vao);
            glDeleteVertexArrays(1, &self.gizmo_vao);
            glDeleteVertexArrays(1, &self.triad_vao);
            glDeleteBuffers(1, &self.grid_vbo);
            glDeleteBuffers(1, &self.gizmo_vbo);
            glDeleteBuffers(1, &self.triad_vbo);
        }
    }
}
