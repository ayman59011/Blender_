#![cfg(target_os = "android")]

use crate::bmesh::SelectElement;
use crate::camera::UpAxis;
use crate::engine::{Engine, GizmoHandle, LightPreset};
use crate::gl::raw::*;
use crate::math::{Mat4, Vec3, PI};
use crate::mesh::{Mesh, Vertex};
use crate::scene::{InteractionMode, ShadingMode, ToolMode};
use std::collections::{HashMap, HashSet};
use std::ffi::{c_void, CString};
use std::mem::size_of;
use std::ptr;
use std::sync::Arc;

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
    u_view_rot: GLint,
    u_use_tex: GLint,
    u_base_tex: GLint,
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
    last_grid_up_axis: Option<UpAxis>,

    gizmo_vao: GLuint,
    gizmo_vbo: GLuint,
    gizmo_count: GLsizei,
    last_gizmo_key: Option<(i32, i32)>,

    trackball_vao: GLuint,
    trackball_vbo: GLuint,
    trackball_count: GLsizei,

    glyph_vao: GLuint,
    glyph_vbo: GLuint,

    cursor_vao: GLuint,
    cursor_vbo: GLuint,
    cursor_count: GLsizei,

    overlay_vao: GLuint,
    overlay_vbo: GLuint,
    overlay_count: GLsizei,
    last_overlay_versions: (u64, u64),

    edit_line_vao: GLuint,
    edit_line_vbo: GLuint,
    edit_line_count: GLsizei,
    edit_face_vao: GLuint,
    edit_face_vbo: GLuint,
    edit_face_count: GLsizei,
    last_edit_key: (u64, u64, i32, u32, bool),

    triad_vao: GLuint,
    triad_vbo: GLuint,
    triad_count: GLsizei,

    checker_tex: GLuint,
    gpu_textures: HashMap<u32, (u64, GLuint)>,
    vcol_vbos: HashMap<u32, (u64, GLuint)>,

    /// Keyed by `Arc::as_ptr(&obj.mesh) as usize` so instanced objects share one GPU VBO/VAO!
    gpu_meshes: HashMap<usize, GpuMesh>,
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
layout(location = 4) in vec3 aVColor;

uniform mat4 uMvp;
uniform mat4 uModel;
uniform mat3 uNormalMat;

out vec3 vWorldPos;
out vec3 vNormal;
out vec2 vUv;
out vec3 vColor;

void main() {
    vec4 wp = uModel * vec4(aPos, 1.0);
    vWorldPos = wp.xyz;
    vNormal = normalize(uNormalMat * aNormal);
    vUv = aUv;
    vColor = aVColor;
    gl_Position = uMvp * vec4(aPos, 1.0);
}
"#;

const MESH_FS: &str = r#"#version 300 es
precision highp float;
in vec3 vWorldPos;
in vec3 vNormal;
in vec2 vUv;
in vec3 vColor;

uniform vec3 uEye;
uniform vec3 uBaseColor;
uniform float uMetallic;
uniform float uRoughness;
uniform float uAlpha;
uniform int uMode; // 0 = Solid studio, 1 = Material PBR-lite, 2 = X-Ray, 3 = MatCapClay, 4 = MatCapChrome
uniform vec3 uLightDir;
uniform vec3 uLightColor;
uniform vec3 uFillColor;
uniform int uSelected;
uniform mat3 uViewRot;
uniform int uUseTex;
uniform sampler2D uBaseTex;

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

    vec3 albedo = uBaseColor * vColor;
    if (uUseTex == 1) {
        vec3 texCol = texture(uBaseTex, vUv).rgb;
        albedo = texCol * vColor;
    }

    vec3 hemi = mix(vec3(0.14, 0.14, 0.16), vec3(0.32, 0.34, 0.38), N.y * 0.5 + 0.5);

    vec3 color;
    if (uMode == 0) {
        float wrap = max((dot(N, L) + 0.35) / 1.35, 0.0);
        float spec = pow(max(dot(N, H), 0.0), 28.0) * 0.25;
        vec3 base = (uUseTex == 1) ? albedo : mix(albedo, vec3(0.80, 0.80, 0.82), 0.25);
        color = base * (hemi * 0.9 + uLightColor * wrap * 0.82 + uFillColor * ndl2 * 0.32)
              + vec3(spec)
              + rim * vec3(0.14, 0.15, 0.18);
    } else if (uMode == 1) {
        float r = clamp(uRoughness, 0.08, 1.0);
        float shininess = mix(128.0, 6.0, r * r);
        vec3 f0 = mix(vec3(0.04), albedo, uMetallic);
        vec3 fresnel = f0 + (1.0 - f0) * pow(1.0 - max(dot(H, V), 0.0), 5.0);
        vec3 diffuse = albedo * (1.0 - uMetallic * 0.85);
        float specPow = pow(max(dot(N, H), 0.0), shininess) * mix(1.0, 0.12, r);
        vec3 spec2 = pow(max(dot(N, normalize(L2 + V)), 0.0), shininess * 0.6) * f0 * 0.35;
        color = diffuse * (hemi * 0.75 + uLightColor * ndl * 1.05 + uFillColor * ndl2 * 0.4)
              + fresnel * specPow * uLightColor * 1.2
              + spec2
              + rim * mix(vec3(0.08), albedo, uMetallic) * 0.35;
    } else if (uMode == 3) {
        // MatCap Terracotta Sculpting Clay (analytical view-space normal)
        vec3 vn = normalize(uViewRot * N);
        vec2 mc = vn.xy * 0.5 + 0.5;
        float dome = clamp(dot(vn, normalize(vec3(-0.32, 0.48, 0.82))), 0.0, 1.0);
        float back = clamp(dot(vn, normalize(vec3(0.55, -0.35, 0.55))), 0.0, 1.0);
        float spec = pow(clamp(dot(vn, normalize(vec3(-0.22, 0.45, 0.86))), 0.0, 1.0), 18.0);
        vec3 clayDark = vec3(0.28, 0.11, 0.08);
        vec3 clayMid = vec3(0.68, 0.31, 0.22);
        vec3 clayLit = vec3(0.95, 0.68, 0.56);
        color = mix(clayDark, clayMid, smoothstep(0.0, 0.75, dome))
              + clayLit * pow(dome, 2.2) * 0.38
              + vec3(0.22, 0.15, 0.14) * back * 0.5
              + vec3(1.0, 0.90, 0.82) * spec * 0.22
              + vec3(0.25, 0.18, 0.16) * (1.0 - smoothstep(0.0, 0.85, length(mc - 0.5) * 2.0)) * 0.12;
    } else if (uMode == 4) {
        // MatCap Reflective Silver / Chrome (surface curvature inspection)
        vec3 vn = normalize(uViewRot * N);
        float band = sin(vn.y * 5.2 + vn.x * 1.4) * 0.5 + 0.5;
        float fres = pow(1.0 - max(vn.z, 0.0), 2.4);
        float key = pow(clamp(dot(vn, normalize(vec3(-0.35, 0.60, 0.72))), 0.0, 1.0), 42.0);
        float key2 = pow(clamp(dot(vn, normalize(vec3(0.60, 0.15, 0.78))), 0.0, 1.0), 16.0);
        vec3 sky = mix(vec3(0.16, 0.18, 0.22), vec3(0.84, 0.88, 0.95), smoothstep(-0.3, 0.65, vn.y));
        color = mix(sky, vec3(0.98, 0.99, 1.0), band * 0.22)
              + vec3(1.0) * (key * 0.95 + key2 * 0.45)
              + vec3(0.65, 0.76, 0.92) * fres * 0.42;
    } else {
        float f = pow(1.0 - ndv, 1.5);
        color = uBaseColor * (0.45 + 0.55 * ndl) + vec3(0.22, 0.28, 0.38) * f;
    }

    if (uSelected == 1 && uMode != 2) {
        color += vec3(0.06, 0.025, 0.0) * rim;
    }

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

fn push_circle(buf: &mut Vec<f32>, center: Vec3, u: Vec3, v: Vec3, radius: f32, segs: usize, color: [f32; 4]) {
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * 2.0 * PI;
        let a1 = ((i + 1) as f32 / segs as f32) * 2.0 * PI;
        let (s0, c0) = a0.sin_cos();
        let (s1, c1) = a1.sin_cos();
        let p0 = center + (u * c0 + v * s0) * radius;
        let p1 = center + (u * c1 + v * s1) * radius;
        push_line(buf, p0, p1, color);
    }
}

fn push_wire_cube(buf: &mut Vec<f32>, c: Vec3, half: f32, color: [f32; 4]) {
    let corners = [
        c + Vec3::new(-half, -half, -half),
        c + Vec3::new(half, -half, -half),
        c + Vec3::new(half, half, -half),
        c + Vec3::new(-half, half, -half),
        c + Vec3::new(-half, -half, half),
        c + Vec3::new(half, -half, half),
        c + Vec3::new(half, half, half),
        c + Vec3::new(-half, half, half),
    ];
    let edges = [
        (0, 1), (1, 2), (2, 3), (3, 0),
        (4, 5), (5, 6), (6, 7), (7, 4),
        (0, 4), (1, 5), (2, 6), (3, 7),
    ];
    for (a, b) in edges {
        push_line(buf, corners[a], corners[b], color);
    }
}

fn push_diamond(buf: &mut Vec<f32>, c: Vec3, r: f32, color: [f32; 4]) {
    let px = c + Vec3::new(r, 0.0, 0.0);
    let nx = c - Vec3::new(r, 0.0, 0.0);
    let py = c + Vec3::new(0.0, r, 0.0);
    let ny = c - Vec3::new(0.0, r, 0.0);
    let pz = c + Vec3::new(0.0, 0.0, r);
    let nz = c - Vec3::new(0.0, 0.0, r);
    for (a, b) in [
        (px, py), (py, nx), (nx, ny), (ny, px),
        (pz, px), (pz, py), (pz, nx), (pz, ny),
        (nz, px), (nz, py), (nz, nx), (nz, ny),
    ] {
        push_line(buf, a, b, color);
    }
}

fn build_grid_data(up_axis: UpAxis) -> Vec<f32> {
    let mut data = Vec::new();
    let half = 16i32;
    let minor = [0.32, 0.32, 0.34, 0.45];
    let major = [0.42, 0.42, 0.45, 0.65];
    for i in -half..=half {
        let f = i as f32;
        if i == 0 {
            match up_axis {
                UpAxis::YUp => {
                    push_line(&mut data, Vec3::new(-half as f32, 0.0, 0.0), Vec3::new(half as f32, 0.0, 0.0), [0.85, 0.25, 0.25, 0.85]);
                    push_line(&mut data, Vec3::new(0.0, 0.0, -half as f32), Vec3::new(0.0, 0.0, half as f32), [0.28, 0.50, 0.90, 0.85]);
                }
                UpAxis::ZUp => {
                    push_line(&mut data, Vec3::new(-half as f32, 0.0, 0.0), Vec3::new(half as f32, 0.0, 0.0), [0.85, 0.25, 0.25, 0.85]);
                    push_line(&mut data, Vec3::new(0.0, -half as f32, 0.0), Vec3::new(0.0, half as f32, 0.0), [0.34, 0.84, 0.28, 0.85]);
                }
            }
        } else {
            let c = if i % 4 == 0 { major } else { minor };
            let fade = 1.0 - (f.abs() / (half as f32 + 2.0)).powi(2);
            let cf = [c[0], c[1], c[2], c[3] * fade];
            match up_axis {
                UpAxis::YUp => {
                    push_line(&mut data, Vec3::new(f, 0.0, -half as f32), Vec3::new(f, 0.0, half as f32), cf);
                    push_line(&mut data, Vec3::new(-half as f32, 0.0, f), Vec3::new(half as f32, 0.0, f), cf);
                }
                UpAxis::ZUp => {
                    push_line(&mut data, Vec3::new(f, -half as f32, 0.0), Vec3::new(f, half as f32, 0.0), cf);
                    push_line(&mut data, Vec3::new(-half as f32, f, 0.0), Vec3::new(half as f32, f, 0.0), cf);
                }
            }
        }
    }
    data
}

fn build_gizmo_data(tool: ToolMode, highlight: GizmoHandle) -> Vec<f32> {
    let mut data = Vec::new();
    let yellow = [1.0, 0.92, 0.30, 1.0];
    let col_x = [0.95, 0.24, 0.26, 1.0];
    let col_y = [0.36, 0.88, 0.28, 1.0];
    let col_z = [0.25, 0.54, 1.00, 1.0];

    match tool {
        ToolMode::Rotate => {
            push_circle(&mut data, Vec3::ZERO, Vec3::Y, Vec3::Z, 1.0, 48, if highlight == GizmoHandle::AxisX { yellow } else { col_x });
            push_circle(&mut data, Vec3::ZERO, Vec3::X, Vec3::Z, 1.0, 48, if highlight == GizmoHandle::AxisY { yellow } else { col_y });
            push_circle(&mut data, Vec3::ZERO, Vec3::X, Vec3::Y, 1.0, 48, if highlight == GizmoHandle::AxisZ { yellow } else { col_z });
            push_line(&mut data, Vec3::new(-0.08, 0.0, 0.0), Vec3::new(0.08, 0.0, 0.0), [0.92, 0.92, 0.94, 0.8]);
            push_line(&mut data, Vec3::new(0.0, -0.08, 0.0), Vec3::new(0.0, 0.08, 0.0), [0.92, 0.92, 0.94, 0.8]);
            push_line(&mut data, Vec3::new(0.0, 0.0, -0.08), Vec3::new(0.0, 0.0, 0.08), [0.92, 0.92, 0.94, 0.8]);
        }
        ToolMode::Scale => {
            let axes = [
                (GizmoHandle::AxisX, Vec3::X, col_x),
                (GizmoHandle::AxisY, Vec3::Y, col_y),
                (GizmoHandle::AxisZ, Vec3::Z, col_z),
            ];
            for (h, dir, base_col) in axes {
                let col = if highlight == h { yellow } else { base_col };
                push_line(&mut data, Vec3::ZERO, dir * 0.90, col);
                push_wire_cube(&mut data, dir * 0.95, 0.075, col);
            }
            let ccol = if highlight == GizmoHandle::FreeCenter { yellow } else { [0.95, 0.95, 0.97, 0.95] };
            push_diamond(&mut data, Vec3::ZERO, 0.14, ccol);
        }
        _ => {
            // Move arrows + XY/XZ/YZ plane squares + center free handle
            let axes = [
                (GizmoHandle::AxisX, Vec3::X, Vec3::Y, col_x),
                (GizmoHandle::AxisY, Vec3::Y, Vec3::Z, col_y),
                (GizmoHandle::AxisZ, Vec3::Z, Vec3::X, col_z),
            ];
            for (h, dir, perp, base_col) in axes {
                let col = if highlight == h { yellow } else { base_col };
                let tip = dir;
                let head = dir * 0.82;
                let side = dir.cross(perp) * 0.065;
                let perp2 = perp * 0.065;
                push_line(&mut data, Vec3::ZERO, tip, col);
                push_line(&mut data, perp * 0.008, head + perp * 0.008, col);
                push_line(&mut data, -perp * 0.008, head - perp * 0.008, col);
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
            // Plane squares (0.22..0.44)
            let p_lo = 0.22;
            let p_hi = 0.44;
            let planes = [
                (GizmoHandle::PlaneXY, Vec3::X, Vec3::Y, [0.25, 0.54, 1.0, 0.9]),
                (GizmoHandle::PlaneXZ, Vec3::X, Vec3::Z, [0.36, 0.88, 0.28, 0.9]),
                (GizmoHandle::PlaneYZ, Vec3::Y, Vec3::Z, [0.95, 0.24, 0.26, 0.9]),
            ];
            for (ph, u, v, bc) in planes {
                let col = if highlight == ph { yellow } else { bc };
                let a = u * p_lo + v * p_lo;
                let b = u * p_hi + v * p_lo;
                let c = u * p_hi + v * p_hi;
                let d = u * p_lo + v * p_hi;
                push_line(&mut data, a, b, col);
                push_line(&mut data, b, c, col);
                push_line(&mut data, c, d, col);
                push_line(&mut data, d, a, col);
                push_line(&mut data, a, c, [col[0], col[1], col[2], 0.45]);
            }
            let ccol = if highlight == GizmoHandle::FreeCenter { yellow } else { [0.95, 0.95, 0.97, 0.95] };
            push_diamond(&mut data, Vec3::ZERO, 0.11, ccol);
        }
    }
    data
}

fn build_cursor_data() -> Vec<f32> {
    let mut data = Vec::new();
    let red = [0.98, 0.26, 0.28, 0.95];
    let white = [0.96, 0.96, 0.98, 0.95];
    // Alternating ring segments
    let segs = 24usize;
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * 2.0 * PI;
        let a1 = ((i + 1) as f32 / segs as f32) * 2.0 * PI;
        let p0 = Vec3::new(a0.cos(), a0.sin(), 0.0) * 0.72;
        let p1 = Vec3::new(a1.cos(), a1.sin(), 0.0) * 0.72;
        let c = if (i / 3) % 2 == 0 { red } else { white };
        push_line(&mut data, p0, p1, c);
    }
    // Crosshair lines (slightly wider than ring)
    push_line(&mut data, Vec3::new(-1.15, 0.0, 0.0), Vec3::new(-0.4, 0.0, 0.0), white);
    push_line(&mut data, Vec3::new(0.4, 0.0, 0.0), Vec3::new(1.15, 0.0, 0.0), white);
    push_line(&mut data, Vec3::new(0.0, -1.15, 0.0), Vec3::new(0.0, -0.4, 0.0), white);
    push_line(&mut data, Vec3::new(0.0, 0.4, 0.0), Vec3::new(0.0, 1.15, 0.0), white);
    data
}

fn build_glyph_data() -> Vec<f32> {
    // 3D position-only vertices (stride 3 floats) packed as:
    // X: start=0 count=4 | Y: start=4 count=6 | Z: start=10 count=6
    vec![
        // 'X'
        -0.42, -0.5, 0.0,  0.42,  0.5, 0.0,
        -0.42,  0.5, 0.0,  0.42, -0.5, 0.0,
        // 'Y'
        -0.42,  0.5, 0.0,  0.0,   0.0, 0.0,
         0.42,  0.5, 0.0,  0.0,   0.0, 0.0,
         0.0,   0.0, 0.0,  0.0,  -0.5, 0.0,
        // 'Z'
        -0.42,  0.5, 0.0,  0.42,  0.5, 0.0,
         0.42,  0.5, 0.0, -0.42, -0.5, 0.0,
        -0.42, -0.5, 0.0,  0.42, -0.5, 0.0,
    ]
}

fn build_overlay_data(engine: &Engine) -> Vec<f32> {
    let mut data = Vec::new();

    // 1. Dashed parent -> child relationship lines
    let rel_col = [0.68, 0.72, 0.78, 0.55];
    for obj in &engine.scene.objects {
        if let Some(pid) = obj.parent_id {
            if let Some(pobj) = engine.scene.find(pid) {
                if engine.scene.is_object_effectively_visible(obj)
                    && engine.scene.is_object_effectively_visible(pobj)
                {
                    let cw = engine.scene.world_matrix(obj.id);
                    let pw = engine.scene.world_matrix(pid);
                    let a = Vec3::new(pw.m[12], pw.m[13], pw.m[14]);
                    let b = Vec3::new(cw.m[12], cw.m[13], cw.m[14]);
                    let steps = 10usize;
                    for i in (0..steps).step_by(2) {
                        let t0 = i as f32 / steps as f32;
                        let t1 = (i + 1) as f32 / steps as f32;
                        push_line(&mut data, a.lerp(b, t0), a.lerp(b, t1), rel_col);
                    }
                }
            }
        }
    }

    // 2. Measure tool ruler lines, endpoint ticks, and 3-point angle arc
    let pts = &engine.measure_points;
    let cyan = [0.18, 0.92, 0.98, 1.0];
    let yellow = [1.0, 0.88, 0.24, 1.0];
    for p in pts {
        let s = 0.14;
        push_line(&mut data, *p - Vec3::X * s, *p + Vec3::X * s, cyan);
        push_line(&mut data, *p - Vec3::Y * s, *p + Vec3::Y * s, cyan);
        push_line(&mut data, *p - Vec3::Z * s, *p + Vec3::Z * s, cyan);
    }
    if pts.len() >= 2 {
        push_line(&mut data, pts[0], pts[1], cyan);
    }
    if pts.len() >= 3 {
        push_line(&mut data, pts[1], pts[2], cyan);
        let ba = pts[0] - pts[1];
        let bc = pts[2] - pts[1];
        if ba.length() > 1e-4 && bc.length() > 1e-4 {
            let u = ba.normalized();
            let v_raw = bc.normalized();
            let radius = ba.length().min(bc.length()) * 0.35;
            let segs = 16usize;
            for i in 0..segs {
                let t0 = i as f32 / segs as f32;
                let t1 = (i + 1) as f32 / segs as f32;
                let d0 = u.lerp(v_raw, t0).normalized_or(u);
                let d1 = u.lerp(v_raw, t1).normalized_or(u);
                push_line(&mut data, pts[1] + d0 * radius, pts[1] + d1 * radius, yellow);
            }
        }
    }

    data
}

fn push_tri_colored(buf: &mut Vec<f32>, a: Vec3, b: Vec3, c: Vec3, color: [f32; 4]) {
    buf.extend_from_slice(&[a.x, a.y, a.z, color[0], color[1], color[2], color[3]]);
    buf.extend_from_slice(&[b.x, b.y, b.z, color[0], color[1], color[2], color[3]]);
    buf.extend_from_slice(&[c.x, c.y, c.z, color[0], color[1], color[2], color[3]]);
}

fn build_edit_overlay_data(engine: &Engine) -> (Vec<f32>, Vec<f32>) {
    let mut lines = Vec::new();
    let mut faces = Vec::new();
    let Some(ref bm) = engine.edit_bmesh else {
        return (lines, faces);
    };

    let col_edge = [0.09, 0.11, 0.15, 0.88];
    let col_sel_edge = [1.0, 0.58, 0.12, 1.0];
    let col_active_edge = [1.0, 0.92, 0.30, 1.0];
    let col_sel_face = [1.0, 0.55, 0.12, 0.36];
    let col_active_face = [1.0, 0.72, 0.24, 0.48];
    let col_vert = [0.12, 0.14, 0.18, 0.92];
    let col_sel_vert = [1.0, 0.62, 0.12, 1.0];

    let mut sel_face_edges: HashSet<(u32, u32)> = HashSet::new();
    for &fi in &engine.edit_sel_faces {
        if let Some(f) = bm.faces.get(fi) {
            for i in 0..f.verts.len() {
                sel_face_edges.insert(crate::bmesh::edge_key(
                    f.verts[i],
                    f.verts[(i + 1) % f.verts.len()],
                ));
            }
            let fc = if engine.edit_active_face == Some(fi) {
                col_active_face
            } else {
                col_sel_face
            };
            for [a, b, c] in bm.triangulate_face_indices(&f.verts) {
                if let (Some(va), Some(vb), Some(vc)) = (
                    bm.verts.get(a as usize),
                    bm.verts.get(b as usize),
                    bm.verts.get(c as usize),
                ) {
                    push_tri_colored(&mut faces, va.pos, vb.pos, vc.pos, fc);
                }
            }
        }
    }

    let active_seams = engine
        .edit_object_id
        .and_then(|id| engine.scene.find(id))
        .map(|o| &o.uv_seams);
    let col_seam = [0.98, 0.16, 0.22, 1.0];

    // True polygon wireframe edges (no quad triangulation diagonals!)
    for ek in bm.edge_list() {
        let (Some(va), Some(vb)) = (bm.verts.get(ek.0 as usize), bm.verts.get(ek.1 as usize)) else {
            continue;
        };
        let is_seam = active_seams.is_some_and(|s| s.contains(&ek));
        let col = if engine.edit_element == SelectElement::Edge && engine.edit_active_edge == Some(ek) {
            col_active_edge
        } else if (engine.edit_element == SelectElement::Edge && engine.edit_sel_edges.contains(&ek))
            || (engine.edit_element == SelectElement::Face && sel_face_edges.contains(&ek))
            || (engine.edit_element == SelectElement::Vertex
                && engine.edit_sel_verts.contains(&ek.0)
                && engine.edit_sel_verts.contains(&ek.1))
        {
            col_sel_edge
        } else if is_seam {
            col_seam
        } else {
            col_edge
        };
        push_line(&mut lines, va.pos, vb.pos, col);
    }

    // Vertex diamonds (all vertices in Vertex mode, selected vertices in Edge/Face mode)
    let mut max_r = 0.0f32;
    for v in &bm.verts {
        max_r = max_r.max(v.pos.length());
    }
    let marker_r = (max_r * 0.022).clamp(0.018, 0.065);
    if engine.edit_element == SelectElement::Vertex {
        for (i, v) in bm.verts.iter().enumerate() {
            let vi = i as u32;
            let selected = engine.edit_sel_verts.contains(&vi);
            push_diamond(
                &mut lines,
                v.pos,
                if selected { marker_r * 1.35 } else { marker_r * 0.85 },
                if selected { col_sel_vert } else { col_vert },
            );
        }
    }

    (lines, faces)
}

fn create_line_vao(data: &[f32]) -> (GLuint, GLuint, GLsizei) {
    unsafe {
        let mut vao = 0;
        let mut vbo = 0;
        glGenVertexArrays(1, &mut vao);
        glGenBuffers(1, &mut vbo);
        glBindVertexArray(vao);
        glBindBuffer(GL_ARRAY_BUFFER, vbo);
        if !data.is_empty() {
            glBufferData(
                GL_ARRAY_BUFFER,
                (data.len() * size_of::<f32>()) as GLsizeiptr,
                data.as_ptr() as *const c_void,
                GL_DYNAMIC_DRAW,
            );
        }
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

fn create_pos3_vao(data: &[f32]) -> (GLuint, GLuint, GLsizei) {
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
            GL_STATIC_DRAW,
        );
        glEnableVertexAttribArray(0);
        glVertexAttribPointer(0, 3, GL_FLOAT, GL_FALSE, (3 * size_of::<f32>()) as GLsizei, ptr::null());
        glBindVertexArray(0);
        (vao, vbo, (data.len() / 3) as GLsizei)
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
            u_view_rot: uniform_loc(mesh_id, "uViewRot"),
            u_use_tex: uniform_loc(mesh_id, "uUseTex"),
            u_base_tex: uniform_loc(mesh_id, "uBaseTex"),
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

        let grid_data = build_grid_data(UpAxis::YUp);
        let (grid_vao, grid_vbo, grid_count) = create_line_vao(&grid_data);

        let gizmo_data = build_gizmo_data(ToolMode::Move, GizmoHandle::None);
        let (gizmo_vao, gizmo_vbo, gizmo_count) = create_line_vao(&gizmo_data);

        let mut track_verts = Vec::new();
        for i in 0..48 {
            let a0 = (i as f32 / 48.0) * 2.0 * PI;
            let a1 = ((i + 1) as f32 / 48.0) * 2.0 * PI;
            track_verts.extend_from_slice(&[a0.cos(), a0.sin(), 0.0, a1.cos(), a1.sin(), 0.0]);
        }
        let (trackball_vao, trackball_vbo, trackball_count) = create_pos3_vao(&track_verts);

        let glyph_data = build_glyph_data();
        let (glyph_vao, glyph_vbo, _) = create_pos3_vao(&glyph_data);

        let cursor_data = build_cursor_data();
        let (cursor_vao, cursor_vbo, cursor_count) = create_line_vao(&cursor_data);

        let (overlay_vao, overlay_vbo, overlay_count) = create_line_vao(&[]);
        let (edit_line_vao, edit_line_vbo, edit_line_count) = create_line_vao(&[]);
        let (edit_face_vao, edit_face_vbo, edit_face_count) = create_line_vao(&[]);

        let mut triad_data = Vec::new();
        push_line(&mut triad_data, Vec3::ZERO, Vec3::X, [0.95, 0.28, 0.30, 1.0]);
        push_line(&mut triad_data, Vec3::ZERO, Vec3::Y, [0.38, 0.88, 0.32, 1.0]);
        push_line(&mut triad_data, Vec3::ZERO, Vec3::Z, [0.30, 0.56, 1.00, 1.0]);
        let (triad_vao, triad_vbo, triad_count) = create_line_vao(&triad_data);

        let checker_rgba = crate::uv::make_checker_rgba(256);
        let checker_tex = Self::upload_rgba_texture(0, 256, 256, &checker_rgba);

        unsafe {
            glEnable(GL_DEPTH_TEST);
            glDepthFunc(GL_LEQUAL);
            glEnable(GL_BLEND);
            glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);
        }

        log_info("OpenGL ES 3.0 Renderer v0.9.0 initialized successfully");

        Ok(Self {
            mesh_prog,
            line_prog,
            outline_prog,
            bg_prog,
            bg_vao,
            grid_vao,
            grid_vbo,
            grid_count,
            last_grid_up_axis: Some(UpAxis::YUp),
            gizmo_vao,
            gizmo_vbo,
            gizmo_count,
            last_gizmo_key: Some((ToolMode::Move as i32, GizmoHandle::None as i32)),
            trackball_vao,
            trackball_vbo,
            trackball_count,
            glyph_vao,
            glyph_vbo,
            cursor_vao,
            cursor_vbo,
            cursor_count,
            overlay_vao,
            overlay_vbo,
            overlay_count,
            last_overlay_versions: (0, 0),
            edit_line_vao,
            edit_line_vbo,
            edit_line_count,
            edit_face_vao,
            edit_face_vbo,
            edit_face_count,
            last_edit_key: (0, 0, -1, 0, false),
            triad_vao,
            triad_vbo,
            triad_count,
            checker_tex,
            gpu_textures: HashMap::new(),
            vcol_vbos: HashMap::new(),
            gpu_meshes: HashMap::new(),
        })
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

    fn upload_rgba_texture(existing: GLuint, width: u32, height: u32, pixels: &[u8]) -> GLuint {
        unsafe {
            let mut tex = existing;
            if tex == 0 {
                glGenTextures(1, &mut tex);
            }
            glBindTexture(GL_TEXTURE_2D, tex);
            glPixelStorei(GL_UNPACK_ALIGNMENT, 1);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR as GLint);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR as GLint);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_REPEAT as GLint);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_REPEAT as GLint);
            glTexImage2D(
                GL_TEXTURE_2D,
                0,
                GL_RGBA as GLint,
                width as GLsizei,
                height as GLsizei,
                0,
                GL_RGBA,
                GL_UNSIGNED_BYTE,
                pixels.as_ptr() as *const c_void,
            );
            glBindTexture(GL_TEXTURE_2D, 0);
            tex
        }
    }

    fn sync_gpu_meshes(&mut self, engine: &Engine) {
        let alive: HashSet<usize> = engine
            .scene
            .objects
            .iter()
            .map(|o| Arc::as_ptr(&o.mesh) as usize)
            .collect();
        let alive_ids: HashSet<u32> = engine.scene.objects.iter().map(|o| o.id).collect();
        self.gpu_meshes.retain(|key, gpu| {
            if alive.contains(key) {
                true
            } else {
                gpu.destroy();
                false
            }
        });
        self.gpu_textures.retain(|id, &mut (_, tex)| {
            if alive_ids.contains(id) {
                true
            } else {
                unsafe { glDeleteTextures(1, &tex) };
                false
            }
        });
        self.vcol_vbos.retain(|id, &mut (_, vbo)| {
            if alive_ids.contains(id) {
                true
            } else {
                unsafe { glDeleteBuffers(1, &vbo) };
                false
            }
        });
        for obj in &engine.scene.objects {
            let key = Arc::as_ptr(&obj.mesh) as usize;
            let needs_upload = self
                .gpu_meshes
                .get(&key)
                .is_none_or(|g| g.revision != obj.mesh.revision);
            if needs_upload {
                if let Some(old) = self.gpu_meshes.remove(&key) {
                    old.destroy();
                }
                let gpu = Self::upload_mesh(&obj.mesh);
                self.gpu_meshes.insert(key, gpu);
            }
            if let Some(ref tex) = obj.paint_tex {
                let need_tex = self
                    .gpu_textures
                    .get(&obj.id)
                    .is_none_or(|&(rev, _)| rev != tex.revision);
                if need_tex {
                    let prev = self.gpu_textures.get(&obj.id).map(|&(_, id)| id).unwrap_or(0);
                    let id = Self::upload_rgba_texture(prev, tex.width, tex.height, &tex.pixels);
                    self.gpu_textures.insert(obj.id, (tex.revision, id));
                }
            }
            if !obj.vertex_colors.is_empty() && obj.vertex_colors.len() == obj.mesh.vertices.len() {
                let need_vc = self
                    .vcol_vbos
                    .get(&obj.id)
                    .is_none_or(|&(rev, _)| rev != obj.mesh.revision);
                if need_vc {
                    let vbo = self.vcol_vbos.get(&obj.id).map(|&(_, b)| b).unwrap_or_else(|| {
                        let mut b = 0;
                        unsafe { glGenBuffers(1, &mut b) };
                        b
                    });
                    unsafe {
                        glBindBuffer(GL_ARRAY_BUFFER, vbo);
                        glBufferData(
                            GL_ARRAY_BUFFER,
                            (obj.vertex_colors.len() * size_of::<[f32; 3]>()) as GLsizeiptr,
                            obj.vertex_colors.as_ptr() as *const c_void,
                            GL_DYNAMIC_DRAW,
                        );
                    }
                    self.vcol_vbos.insert(obj.id, (obj.mesh.revision, vbo));
                }
            }
        }
    }

    unsafe fn draw_axis_glyphs(
        &self,
        vp: Mat4,
        cam_right: Vec3,
        cam_up: Vec3,
        cam_fwd: Vec3,
        positions: [Vec3; 3],
        size: f32,
    ) {
        glUseProgram(self.outline_prog.id);
        glUniform1f(self.outline_prog.u_thickness, 0.0);
        glLineWidth(2.6);
        glBindVertexArray(self.glyph_vao);
        let specs = [
            (0usize, 0i32, 4i32, [0.98, 0.30, 0.32, 1.0]),
            (1usize, 4i32, 6i32, [0.38, 0.92, 0.32, 1.0]),
            (2usize, 10i32, 6i32, [0.30, 0.58, 1.00, 1.0]),
        ];
        for (i, start, count, col) in specs {
            let model = Mat4::from_basis(
                positions[i],
                cam_right * size,
                cam_up * size,
                -cam_fwd * size,
            );
            let mvp = vp * model;
            glUniformMatrix4fv(self.outline_prog.u_mvp, 1, GL_FALSE, mvp.m.as_ptr());
            glUniform4f(self.outline_prog.u_color, col[0], col[1], col[2], col[3]);
            glDrawArrays(GL_LINES, start, count);
        }
        glBindVertexArray(0);
    }

    pub fn draw(&mut self, engine: &Engine) {
        self.sync_gpu_meshes(engine);

        let w = engine.camera.width.max(1.0) as GLsizei;
        let h = engine.camera.height.max(1.0) as GLsizei;
        let vp = engine.camera.view_proj();
        let eye = engine.camera.eye();
        let cam_right = engine.camera.right();
        let cam_up = engine.camera.up();
        let cam_fwd = engine.camera.forward();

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

            // 2. Dynamic Y-Up / Z-Up floor grid (cached)
            if engine.show_grid {
                if self.last_grid_up_axis != Some(engine.camera.up_axis) {
                    let gdata = build_grid_data(engine.camera.up_axis);
                    glBindBuffer(GL_ARRAY_BUFFER, self.grid_vbo);
                    glBufferData(
                        GL_ARRAY_BUFFER,
                        (gdata.len() * size_of::<f32>()) as GLsizeiptr,
                        gdata.as_ptr() as *const c_void,
                        GL_DYNAMIC_DRAW,
                    );
                    self.grid_count = (gdata.len() / 7) as GLsizei;
                    self.last_grid_up_axis = Some(engine.camera.up_axis);
                }
                glUseProgram(self.line_prog.id);
                glUniformMatrix4fv(self.line_prog.u_mvp, 1, GL_FALSE, vp.m.as_ptr());
                glUniform1f(self.line_prog.u_alpha, 1.0);
                glLineWidth(1.5);
                glBindVertexArray(self.grid_vao);
                glDrawArrays(GL_LINES, 0, self.grid_count);
                glBindVertexArray(0);
            }

            let active_id = engine.scene.active_id;

            // 3a. Multi-selection silhouette outlines (active bright orange, secondary darker orange)
            if engine.shading != ShadingMode::Wireframe && !engine.scene.selected_ids.is_empty() {
                glEnable(GL_CULL_FACE);
                glCullFace(GL_FRONT);
                glUseProgram(self.outline_prog.id);
                for &sid in &engine.scene.selected_ids {
                    let Some(obj) = engine.scene.find(sid) else {
                        continue;
                    };
                    if !engine.scene.is_object_effectively_visible(obj) {
                        continue;
                    }
                    let key = Arc::as_ptr(&obj.mesh) as usize;
                    let Some(gpu) = self.gpu_meshes.get(&key) else {
                        continue;
                    };
                    let model = engine.scene.world_matrix(obj.id);
                    let mvp = vp * model;
                    let (_, _, ws) = model.decompose_trs();
                    let avg_scale = ((ws.x.abs() + ws.y.abs() + ws.z.abs()) / 3.0).max(0.1);
                    let thick = (engine.camera.distance * 0.0055 / avg_scale).clamp(0.012, 0.08);
                    glUniformMatrix4fv(self.outline_prog.u_mvp, 1, GL_FALSE, mvp.m.as_ptr());
                    glUniform1f(self.outline_prog.u_thickness, thick);
                    if Some(sid) == active_id {
                        glUniform4f(self.outline_prog.u_color, 1.0, 0.55, 0.10, 0.96);
                    } else {
                        glUniform4f(self.outline_prog.u_color, 0.86, 0.30, 0.06, 0.90);
                    }
                    glBindVertexArray(gpu.vao);
                    glDrawElements(GL_TRIANGLES, gpu.index_count, GL_UNSIGNED_INT, ptr::null());
                }
                glBindVertexArray(0);
                glDisable(GL_CULL_FACE);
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
                    ShadingMode::MatCapClay => 3,
                    ShadingMode::MatCapChrome => 4,
                    ShadingMode::Wireframe => 0,
                };
                glUniform1i(self.mesh_prog.u_mode, shader_mode);
                glUniform1f(self.mesh_prog.u_alpha, if is_xray { 0.42 } else { 1.0 });

                let vm = engine.camera.view_matrix();
                let view_rot3 = [
                    vm.m[0], vm.m[1], vm.m[2],
                    vm.m[4], vm.m[5], vm.m[6],
                    vm.m[8], vm.m[9], vm.m[10],
                ];
                glUniformMatrix3fv(self.mesh_prog.u_view_rot, 1, GL_FALSE, view_rot3.as_ptr());

                for obj in &engine.scene.objects {
                    if !engine.scene.is_object_effectively_visible(obj) {
                        continue;
                    }
                    let model = engine.scene.world_matrix(obj.id);
                    let wbounds = obj.mesh.world_bounds(model);
                    if !crate::bvh::frustum_intersects_aabb(vp, wbounds) {
                        continue;
                    }
                    let key = Arc::as_ptr(&obj.mesh) as usize;
                    let Some(gpu) = self.gpu_meshes.get(&key) else {
                        continue;
                    };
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
                    glUniform1i(self.mesh_prog.u_selected, if engine.scene.is_selected(obj.id) { 1 } else { 0 });

                    // Bind UV Checker (when toggled) or object's painted/baked texture
                    let tex_id = if engine.show_uv_checker {
                        self.checker_tex
                    } else if let Some(&(_, tid)) = self.gpu_textures.get(&obj.id) {
                        tid
                    } else {
                        0
                    };
                    if tex_id != 0 {
                        glActiveTexture(GL_TEXTURE0);
                        glBindTexture(GL_TEXTURE_2D, tex_id);
                        glUniform1i(self.mesh_prog.u_base_tex, 0);
                        glUniform1i(self.mesh_prog.u_use_tex, 1);
                    } else {
                        glUniform1i(self.mesh_prog.u_use_tex, 0);
                    }

                    glBindVertexArray(gpu.vao);
                    if let Some(&(_, vb)) = self.vcol_vbos.get(&obj.id) {
                        glBindBuffer(GL_ARRAY_BUFFER, vb);
                        glEnableVertexAttribArray(4);
                        glVertexAttribPointer(4, 3, GL_FLOAT, GL_FALSE, 0, ptr::null());
                    } else {
                        glDisableVertexAttribArray(4);
                        glVertexAttrib3f(4, 1.0, 1.0, 1.0);
                    }
                    glDrawElements(GL_TRIANGLES, gpu.index_count, GL_UNSIGNED_INT, ptr::null());
                }
                glBindVertexArray(0);

                if is_xray {
                    glDepthMask(GL_TRUE);
                } else {
                    glDisable(GL_POLYGON_OFFSET_FILL);
                }
            }

            // 3c. Wireframe overlay
            if engine.shading == ShadingMode::Wireframe || engine.shading == ShadingMode::XRay {
                glUseProgram(self.outline_prog.id);
                glUniform1f(self.outline_prog.u_thickness, 0.0);
                glLineWidth(1.5);
                for obj in &engine.scene.objects {
                    if !engine.scene.is_object_effectively_visible(obj) {
                        continue;
                    }
                    let key = Arc::as_ptr(&obj.mesh) as usize;
                    let Some(gpu) = self.gpu_meshes.get(&key) else {
                        continue;
                    };
                    let model = engine.scene.world_matrix(obj.id);
                    let mvp = vp * model;
                    glUniformMatrix4fv(self.outline_prog.u_mvp, 1, GL_FALSE, mvp.m.as_ptr());
                    if Some(obj.id) == active_id {
                        glUniform4f(self.outline_prog.u_color, 1.0, 0.58, 0.14, 0.96);
                    } else if engine.scene.is_selected(obj.id) {
                        glUniform4f(self.outline_prog.u_color, 0.88, 0.34, 0.08, 0.90);
                    } else {
                        glUniform4f(self.outline_prog.u_color, 0.72, 0.76, 0.82, 0.65);
                    }
                    glBindVertexArray(gpu.wire_vao);
                    glDrawElements(GL_LINES, gpu.wire_count, GL_UNSIGNED_INT, ptr::null());
                }
                glBindVertexArray(0);
            }

            // 3c-edit. Edit Mode BMesh overlay (selected faces, true polygon edges, vertex markers)
            if engine.mode == InteractionMode::Edit {
                if let Some(wm) = engine.edit_active_model_matrix() {
                    let ekey = (
                        engine.overlay_version,
                        engine.state_version,
                        engine.edit_element as i32,
                        engine.edit_object_id.unwrap_or(0),
                        engine.prop_edit_enabled,
                    );
                    if self.last_edit_key != ekey {
                        let (ldata, fdata) = build_edit_overlay_data(engine);
                        glBindBuffer(GL_ARRAY_BUFFER, self.edit_line_vbo);
                        if !ldata.is_empty() {
                            glBufferData(
                                GL_ARRAY_BUFFER,
                                (ldata.len() * size_of::<f32>()) as GLsizeiptr,
                                ldata.as_ptr() as *const c_void,
                                GL_DYNAMIC_DRAW,
                            );
                        }
                        self.edit_line_count = (ldata.len() / 7) as GLsizei;

                        glBindBuffer(GL_ARRAY_BUFFER, self.edit_face_vbo);
                        if !fdata.is_empty() {
                            glBufferData(
                                GL_ARRAY_BUFFER,
                                (fdata.len() * size_of::<f32>()) as GLsizeiptr,
                                fdata.as_ptr() as *const c_void,
                                GL_DYNAMIC_DRAW,
                            );
                        }
                        self.edit_face_count = (fdata.len() / 7) as GLsizei;
                        self.last_edit_key = ekey;
                    }

                    let emvp = vp * wm;
                    glUseProgram(self.line_prog.id);
                    glUniformMatrix4fv(self.line_prog.u_mvp, 1, GL_FALSE, emvp.m.as_ptr());

                    if self.edit_face_count > 0 {
                        glDepthMask(GL_FALSE);
                        glEnable(GL_POLYGON_OFFSET_FILL);
                        glPolygonOffset(-1.5, -1.5);
                        glUniform1f(self.line_prog.u_alpha, 1.0);
                        glBindVertexArray(self.edit_face_vao);
                        glDrawArrays(GL_TRIANGLES, 0, self.edit_face_count);
                        glDisable(GL_POLYGON_OFFSET_FILL);
                        glDepthMask(GL_TRUE);
                    }

                    if self.edit_line_count > 0 {
                        glUniform1f(self.line_prog.u_alpha, 1.0);
                        glLineWidth(2.4);
                        glBindVertexArray(self.edit_line_vao);
                        glDrawArrays(GL_LINES, 0, self.edit_line_count);
                        glBindVertexArray(0);
                    }

                    // Proportional editing radius billboard ring
                    if engine.prop_edit_enabled {
                        if let Some(pivot) = engine.edit_selection_world_center() {
                            let r = engine.prop_edit_radius;
                            let pmodel = Mat4::from_basis(pivot, cam_right * r, cam_up * r, -cam_fwd * r);
                            let pmvp = vp * pmodel;
                            glDisable(GL_DEPTH_TEST);
                            glUseProgram(self.outline_prog.id);
                            glUniformMatrix4fv(self.outline_prog.u_mvp, 1, GL_FALSE, pmvp.m.as_ptr());
                            glUniform1f(self.outline_prog.u_thickness, 0.0);
                            glUniform4f(self.outline_prog.u_color, 0.90, 0.95, 1.0, 0.72);
                            glLineWidth(2.0);
                            glBindVertexArray(self.trackball_vao);
                            glDrawArrays(GL_LINES, 0, self.trackball_count);
                            glBindVertexArray(0);
                            glEnable(GL_DEPTH_TEST);
                        }
                    }
                }
            }

            // 3d. Overlays: Parent relationship dashed lines + Measure ruler & angle arc
            let ov_key = (engine.overlay_version, engine.state_version);
            if self.last_overlay_versions != ov_key {
                let odata = build_overlay_data(engine);
                glBindBuffer(GL_ARRAY_BUFFER, self.overlay_vbo);
                if !odata.is_empty() {
                    glBufferData(
                        GL_ARRAY_BUFFER,
                        (odata.len() * size_of::<f32>()) as GLsizeiptr,
                        odata.as_ptr() as *const c_void,
                        GL_DYNAMIC_DRAW,
                    );
                }
                self.overlay_count = (odata.len() / 7) as GLsizei;
                self.last_overlay_versions = ov_key;
            }
            if self.overlay_count > 0 {
                glDisable(GL_DEPTH_TEST);
                glUseProgram(self.line_prog.id);
                glUniformMatrix4fv(self.line_prog.u_mvp, 1, GL_FALSE, vp.m.as_ptr());
                glUniform1f(self.line_prog.u_alpha, 0.95);
                glLineWidth(2.4);
                glBindVertexArray(self.overlay_vao);
                glDrawArrays(GL_LINES, 0, self.overlay_count);
                glBindVertexArray(0);
                glEnable(GL_DEPTH_TEST);
            }

            // 3e. 3D Cursor billboard
            let cursor_scale = ((eye - engine.cursor_pos).length() * 0.042).clamp(0.18, 2.5);
            let cmodel = Mat4::from_basis(
                engine.cursor_pos,
                cam_right * cursor_scale,
                cam_up * cursor_scale,
                -cam_fwd * cursor_scale,
            );
            let cmvp = vp * cmodel;
            glDisable(GL_DEPTH_TEST);
            glUseProgram(self.line_prog.id);
            glUniformMatrix4fv(self.line_prog.u_mvp, 1, GL_FALSE, cmvp.m.as_ptr());
            glUniform1f(self.line_prog.u_alpha, 0.95);
            glLineWidth(2.6);
            glBindVertexArray(self.cursor_vao);
            glDrawArrays(GL_LINES, 0, self.cursor_count);
            glBindVertexArray(0);
            glEnable(GL_DEPTH_TEST);

            // 3f. Sculpt Mode live brush ring at BVH hit point
            if engine.mode == InteractionMode::Sculpt {
                if let Some(hit) = engine.sculpt_session.hover_hit_world {
                    let r = engine.sculpt_cfg.radius;
                    let n = engine.sculpt_session.hover_normal_world.unwrap_or(-cam_fwd).normalized_or(-cam_fwd);
                    let ref_v = if n.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
                    let u = n.cross(ref_v).normalized_or(cam_right);
                    let v = n.cross(u).normalized_or(cam_up);
                    let smodel = Mat4::from_basis(hit + n * 0.004, u * r, v * r, n * r);
                    let smvp = vp * smodel;
                    glDisable(GL_DEPTH_TEST);
                    glUseProgram(self.outline_prog.id);
                    glUniformMatrix4fv(self.outline_prog.u_mvp, 1, GL_FALSE, smvp.m.as_ptr());
                    glUniform1f(self.outline_prog.u_thickness, 0.0);
                    if engine.sculpt_cfg.invert {
                        glUniform4f(self.outline_prog.u_color, 0.96, 0.28, 0.28, 0.92);
                    } else if engine.sculpt_cfg.brush == crate::sculpt::SculptBrush::Mask {
                        glUniform4f(self.outline_prog.u_color, 0.16, 0.18, 0.22, 0.92);
                    } else {
                        glUniform4f(self.outline_prog.u_color, 0.22, 0.92, 0.98, 0.92);
                    }
                    glLineWidth(2.6);
                    glBindVertexArray(self.trackball_vao);
                    glDrawArrays(GL_LINES, 0, self.trackball_count);
                    glBindVertexArray(0);
                    glEnable(GL_DEPTH_TEST);
                }
            }

            // 4. Specialized 3D Transform Gizmo (Move / Rotate / Scale) + X/Y/Z labels
            if engine.mode != InteractionMode::Sculpt
                && matches!(engine.tool, ToolMode::Move | ToolMode::Rotate | ToolMode::Scale)
            {
                if let Some(origin) = engine.active_world_pos() {
                    let highlight = engine.active_drag_handle();
                    let gkey = (engine.tool as i32, highlight as i32);
                    if self.last_gizmo_key != Some(gkey) {
                        let gdata = build_gizmo_data(engine.tool, highlight);
                        glBindBuffer(GL_ARRAY_BUFFER, self.gizmo_vbo);
                        glBufferData(
                            GL_ARRAY_BUFFER,
                            (gdata.len() * size_of::<f32>()) as GLsizeiptr,
                            gdata.as_ptr() as *const c_void,
                            GL_DYNAMIC_DRAW,
                        );
                        self.gizmo_count = (gdata.len() / 7) as GLsizei;
                        self.last_gizmo_key = Some(gkey);
                    }

                    let len = engine.gizmo_length();
                    let basis = engine.gizmo_basis();
                    let gmodel = Mat4::from_basis(
                        origin,
                        basis[0] * len,
                        basis[1] * len,
                        basis[2] * len,
                    );
                    let gmvp = vp * gmodel;

                    glDisable(GL_DEPTH_TEST);
                    glUseProgram(self.line_prog.id);
                    glUniformMatrix4fv(self.line_prog.u_mvp, 1, GL_FALSE, gmvp.m.as_ptr());
                    glUniform1f(self.line_prog.u_alpha, 0.96);
                    glLineWidth(3.2);
                    glBindVertexArray(self.gizmo_vao);
                    glDrawArrays(GL_LINES, 0, self.gizmo_count);
                    glBindVertexArray(0);

                    // Outer camera-facing trackball ring in Rotate mode
                    if engine.tool == ToolMode::Rotate {
                        let tr = len * 1.14;
                        let tmodel = Mat4::from_basis(origin, cam_right * tr, cam_up * tr, -cam_fwd * tr);
                        let tmvp = vp * tmodel;
                        glUseProgram(self.outline_prog.id);
                        glUniformMatrix4fv(self.outline_prog.u_mvp, 1, GL_FALSE, tmvp.m.as_ptr());
                        glUniform1f(self.outline_prog.u_thickness, 0.0);
                        if highlight == GizmoHandle::Trackball {
                            glUniform4f(self.outline_prog.u_color, 1.0, 0.92, 0.30, 0.95);
                        } else {
                            glUniform4f(self.outline_prog.u_color, 0.85, 0.87, 0.92, 0.62);
                        }
                        glLineWidth(2.4);
                        glBindVertexArray(self.trackball_vao);
                        glDrawArrays(GL_LINES, 0, self.trackball_count);
                        glBindVertexArray(0);
                    }

                    // Billboarded vector X/Y/Z labels at gizmo tips
                    let tip_off = len * if engine.tool == ToolMode::Rotate { 1.14 } else { 1.16 };
                    let label_pos = [
                        origin + basis[0] * tip_off,
                        origin + basis[1] * tip_off,
                        origin + basis[2] * tip_off,
                    ];
                    self.draw_axis_glyphs(vp, cam_right, cam_up, cam_fwd, label_pos, len * 0.14);
                    glEnable(GL_DEPTH_TEST);
                }
            }

            // 5. Corner Axis Orientation Triad + X/Y/Z labels
            let triad_size = ((w.min(h) as f32) * 0.14).clamp(96.0, 184.0) as GLsizei;
            let pad = 28 as GLsizei;
            glViewport(w - triad_size - pad, h - triad_size - (pad * 4), triad_size, triad_size);
            let mut view_rot = engine.camera.view_matrix();
            view_rot.m[12] = 0.0;
            view_rot.m[13] = 0.0;
            view_rot.m[14] = 0.0;
            let triad_proj = Mat4::ortho(-1.45, 1.45, -1.45, 1.45, -4.0, 4.0);
            let tmvp = triad_proj * view_rot;

            glDisable(GL_DEPTH_TEST);
            glUseProgram(self.line_prog.id);
            glUniformMatrix4fv(self.line_prog.u_mvp, 1, GL_FALSE, tmvp.m.as_ptr());
            glUniform1f(self.line_prog.u_alpha, 0.94);
            glLineWidth(3.0);
            glBindVertexArray(self.triad_vao);
            glDrawArrays(GL_LINES, 0, self.triad_count);
            glBindVertexArray(0);

            self.draw_axis_glyphs(
                tmvp,
                cam_right,
                cam_up,
                cam_fwd,
                [Vec3::X * 1.18, Vec3::Y * 1.18, Vec3::Z * 1.18],
                0.24,
            );
            glEnable(GL_DEPTH_TEST);

            glViewport(0, 0, w, h);
        }
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        for gpu in self.gpu_meshes.values() {
            gpu.destroy();
        }
        for &(_, tex) in self.gpu_textures.values() {
            unsafe { glDeleteTextures(1, &tex) };
        }
        for &(_, vbo) in self.vcol_vbos.values() {
            unsafe { glDeleteBuffers(1, &vbo) };
        }
        unsafe {
            if self.checker_tex != 0 {
                glDeleteTextures(1, &self.checker_tex);
            }
            glDeleteProgram(self.mesh_prog.id);
            glDeleteProgram(self.line_prog.id);
            glDeleteProgram(self.outline_prog.id);
            glDeleteProgram(self.bg_prog.id);
            glDeleteVertexArrays(1, &self.bg_vao);
            glDeleteVertexArrays(1, &self.grid_vao);
            glDeleteVertexArrays(1, &self.gizmo_vao);
            glDeleteVertexArrays(1, &self.trackball_vao);
            glDeleteVertexArrays(1, &self.glyph_vao);
            glDeleteVertexArrays(1, &self.cursor_vao);
            glDeleteVertexArrays(1, &self.overlay_vao);
            glDeleteVertexArrays(1, &self.edit_line_vao);
            glDeleteVertexArrays(1, &self.edit_face_vao);
            glDeleteVertexArrays(1, &self.triad_vao);
            glDeleteBuffers(1, &self.grid_vbo);
            glDeleteBuffers(1, &self.gizmo_vbo);
            glDeleteBuffers(1, &self.trackball_vbo);
            glDeleteBuffers(1, &self.glyph_vbo);
            glDeleteBuffers(1, &self.cursor_vbo);
            glDeleteBuffers(1, &self.overlay_vbo);
            glDeleteBuffers(1, &self.edit_line_vbo);
            glDeleteBuffers(1, &self.edit_face_vbo);
            glDeleteBuffers(1, &self.triad_vbo);
        }
    }
}
