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

use crate::lights_env::{EnvMode, LightKind, ToneMapMode};
use crate::pbr::ShaderGraph;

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
    u_alpha_mode: GLint,
    u_alpha_cutoff: GLint,
    u_emission: GLint,
    u_ao_strength: GLint,
    u_norm_strength: GLint,
    u_proc_kind: GLint,
    u_proc_scale: GLint,
    u_proc_c2: GLint,
    u_mode: GLint,
    u_light_dir: GLint,
    u_light_color: GLint,
    u_fill_color: GLint,
    u_sky_irr: GLint,
    u_gnd_irr: GLint,
    u_selected: GLint,
    u_view_rot: GLint,
    u_use_tex: GLint,
    u_base_tex: GLint,
    u_use_norm_tex: GLint,
    u_norm_tex: GLint,
    u_use_env_tex: GLint,
    u_env_tex: GLint,
    u_light_space: GLint,
    u_shadow_map: GLint,
    u_shadow_on: GLint,
    u_shadow_catcher: GLint,
    u_light_count: GLint,
    u_light_pos_type: GLint,
    u_light_dir_ang: GLint,
    u_light_col_int: GLint,
    u_skinned: GLint,
    u_bones: GLint,
    u_instanced: GLint,
}

impl MeshProgram {
    fn from_id(id: GLuint) -> Self {
        Self {
            id,
            u_mvp: uniform_loc(id, "uMvp"),
            u_model: uniform_loc(id, "uModel"),
            u_normal_mat: uniform_loc(id, "uNormalMat"),
            u_eye: uniform_loc(id, "uEye"),
            u_base_color: uniform_loc(id, "uBaseColor"),
            u_metallic: uniform_loc(id, "uMetallic"),
            u_roughness: uniform_loc(id, "uRoughness"),
            u_alpha: uniform_loc(id, "uAlpha"),
            u_alpha_mode: uniform_loc(id, "uAlphaMode"),
            u_alpha_cutoff: uniform_loc(id, "uAlphaCutoff"),
            u_emission: uniform_loc(id, "uEmission"),
            u_ao_strength: uniform_loc(id, "uAoStrength"),
            u_norm_strength: uniform_loc(id, "uNormStrength"),
            u_proc_kind: uniform_loc(id, "uProcKind"),
            u_proc_scale: uniform_loc(id, "uProcScale"),
            u_proc_c2: uniform_loc(id, "uProcC2"),
            u_mode: uniform_loc(id, "uMode"),
            u_light_dir: uniform_loc(id, "uLightDir"),
            u_light_color: uniform_loc(id, "uLightColor"),
            u_fill_color: uniform_loc(id, "uFillColor"),
            u_sky_irr: uniform_loc(id, "uSkyIrr"),
            u_gnd_irr: uniform_loc(id, "uGndIrr"),
            u_selected: uniform_loc(id, "uSelected"),
            u_view_rot: uniform_loc(id, "uViewRot"),
            u_use_tex: uniform_loc(id, "uUseTex"),
            u_base_tex: uniform_loc(id, "uBaseTex"),
            u_use_norm_tex: uniform_loc(id, "uUseNormTex"),
            u_norm_tex: uniform_loc(id, "uNormTex"),
            u_use_env_tex: uniform_loc(id, "uUseEnvTex"),
            u_env_tex: uniform_loc(id, "uEnvTex"),
            u_light_space: uniform_loc(id, "uLightSpace"),
            u_shadow_map: uniform_loc(id, "uShadowMap"),
            u_shadow_on: uniform_loc(id, "uShadowOn"),
            u_shadow_catcher: uniform_loc(id, "uShadowCatcher"),
            u_light_count: uniform_loc(id, "uLightCount"),
            u_light_pos_type: uniform_loc(id, "uLightPosType"),
            u_light_dir_ang: uniform_loc(id, "uLightDirAng"),
            u_light_col_int: uniform_loc(id, "uLightColInt"),
            u_skinned: uniform_loc(id, "uSkinned"),
            u_bones: uniform_loc(id, "uBones"),
            u_instanced: uniform_loc(id, "uInstanced"),
        }
    }
}

struct ShadowProgram {
    id: GLuint,
    u_mvp: GLint,
}

struct PostProgram {
    id: GLuint,
    u_color_tex: GLint,
    u_depth_tex: GLint,
    u_texel: GLint,
    u_tone_map: GLint,
    u_exposure: GLint,
    u_bloom_on: GLint,
    u_bloom_str: GLint,
    u_ssao_on: GLint,
    u_ssao_str: GLint,
    u_vig: GLint,
    u_fxaa_on: GLint,
    u_cb: GLint,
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
    u_env_mode: GLint,
    u_sun_dir: GLint,
    u_turbidity: GLint,
    u_exposure: GLint,
    u_cam_fwd: GLint,
    u_cam_right: GLint,
    u_cam_up: GLint,
    u_aspect_tan: GLint,
    u_env_tex: GLint,
    u_has_env: GLint,
}

pub struct Renderer {
    mesh_prog: MeshProgram,
    shader_cache: HashMap<u32, MeshProgram>,
    shadow_prog: ShadowProgram,
    post_prog: PostProgram,
    line_prog: LineProgram,
    outline_prog: OutlineProgram,
    bg_prog: BgProgram,

    bg_vao: GLuint,

    grid_vao: GLuint,
    grid_vbo: GLuint,
    grid_count: GLsizei,
    last_grid_up_axis: Option<(UpAxis, i32)>,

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

    light_gizmo_vao: GLuint,
    light_gizmo_vbo: GLuint,

    catcher_vao: GLuint,
    catcher_vbo: GLuint,

    // Shadow Map FBO
    shadow_fbo: GLuint,
    shadow_tex: GLuint,
    shadow_size: u32,

    // Offscreen Post-Process FBO
    pp_fbo: GLuint,
    pp_color_tex: GLuint,
    pp_depth_tex: GLuint,
    pp_w: GLsizei,
    pp_h: GLsizei,

    // HDRI Environment texture
    hdr_tex: GLuint,
    hdr_rev: u64,

    checker_tex: GLuint,
    gpu_textures: HashMap<u32, (u64, GLuint)>,
    pbr_textures: HashMap<u32, (u64, GLuint)>,
    norm_textures: HashMap<u32, (u64, GLuint)>,
    vcol_vbos: HashMap<u32, (u64, GLuint)>,
    skin_vbos: HashMap<u32, (u64, GLuint, GLuint)>,
    weight_vbos: HashMap<u32, (u64, GLuint)>,
    inst_vbos: HashMap<u32, (u64, GLuint, usize)>,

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
precision highp float;
in vec2 vUv;
uniform vec3 uTop;
uniform vec3 uBottom;
uniform int uEnvMode; // 0=Studio, 1=ProceduralSky, 2=HDRI, 3=Transparent
uniform vec3 uSunDir;
uniform float uTurbidity;
uniform float uExposure;
uniform vec3 uCamFwd;
uniform vec3 uCamRight;
uniform vec3 uCamUp;
uniform vec2 uAspectTan;
uniform sampler2D uEnvTex;
uniform int uHasEnv;
out vec4 fragColor;

void main() {
    vec2 ndc = vUv * 2.0 - 1.0;
    vec3 ray = normalize(uCamFwd + uCamRight * (ndc.x * uAspectTan.x) + uCamUp * (ndc.y * uAspectTan.y));
    vec3 col;
    if (uEnvMode == 1) {
        // Procedural Sky (Rayleigh + Mie horizon + sun disc)
        float h = clamp(ray.y, -0.2, 1.0);
        vec3 sun = normalize(uSunDir);
        float sunElev = clamp(sun.y, -0.1, 1.0);
        float sunset = 1.0 - smoothstep(0.05, 0.42, sunElev);
        vec3 zenithDay = vec3(0.14, 0.34, 0.72);
        vec3 zenithDusk = vec3(0.10, 0.14, 0.32);
        vec3 horizonDay = mix(vec3(0.62, 0.76, 0.90), vec3(0.95, 0.72, 0.50), clamp((uTurbidity - 1.5) * 0.2, 0.0, 1.0));
        vec3 horizonDusk = vec3(0.96, 0.44, 0.22);
        vec3 zenith = mix(zenithDay, zenithDusk, sunset);
        vec3 horizon = mix(horizonDay, horizonDusk, sunset);
        vec3 ground = mix(vec3(0.16, 0.15, 0.14), vec3(0.08, 0.07, 0.08), sunset);
        if (ray.y >= 0.0) {
            col = mix(horizon, zenith, pow(clamp(h, 0.0, 1.0), 0.52));
        } else {
            col = mix(horizon * 0.65, ground, clamp(-ray.y * 4.0, 0.0, 1.0));
        }
        float sd = max(dot(ray, sun), 0.0);
        col += vec3(1.0, 0.85, 0.62) * pow(sd, 12.0) * (0.28 + 0.35 * sunset);
        col += vec3(1.0, 0.96, 0.86) * smoothstep(0.9985, 0.9996, sd) * 3.5;
        col *= uExposure;
    } else if (uEnvMode == 2 && uHasEnv == 1) {
        float u = atan(ray.x, ray.z) / 6.2831853 + 0.5;
        float v = acos(clamp(ray.y, -1.0, 1.0)) / 3.14159265;
        col = texture(uEnvTex, vec2(u, v)).rgb * uExposure;
    } else if (uEnvMode == 3) {
        // Subtle checkerboard for transparent studio preview
        vec2 c = floor(gl_FragCoord.xy / 20.0);
        float chk = mod(c.x + c.y, 2.0);
        col = mix(vec3(0.16, 0.17, 0.19), vec3(0.23, 0.24, 0.26), chk);
    } else {
        float vig = length(vUv - vec2(0.5, 0.52)) * 0.9;
        col = mix(uBottom, uTop, clamp(vUv.y, 0.0, 1.0));
        col *= (1.0 - vig * 0.22);
    }
    fragColor = vec4(col, 1.0);
}
"#;

const SHADOW_VS: &str = r#"#version 300 es
precision highp float;
layout(location = 0) in vec3 aPos;
uniform mat4 uMvp;
void main() {
    gl_Position = uMvp * vec4(aPos, 1.0);
}
"#;

const SHADOW_FS: &str = r#"#version 300 es
precision mediump float;
void main() {}
"#;

const POST_VS: &str = r#"#version 300 es
precision mediump float;
out vec2 vUv;
void main() {
    vec2 pos = vec2((gl_VertexID == 1) ? 3.0 : -1.0, (gl_VertexID == 2) ? 3.0 : -1.0);
    vUv = pos * 0.5 + 0.5;
    gl_Position = vec4(pos, 0.0, 1.0);
}
"#;

const POST_FS: &str = r#"#version 300 es
precision highp float;
in vec2 vUv;
uniform sampler2D uColorTex;
uniform sampler2D uDepthTex;
uniform vec2 uTexel;
uniform int uToneMap; // 0=None, 1=ACES, 2=AgX-lite
uniform float uExposure;
uniform int uBloomOn;
uniform float uBloomStr;
uniform int uSsaoOn;
uniform float uSsaoStr;
uniform float uVig;
uniform int uFxaaOn;
uniform vec3 uCb;
out vec4 fragColor;

float luma(vec3 c) { return dot(c, vec3(0.299, 0.587, 0.114)); }

vec3 toneAces(vec3 x) {
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), 0.0, 1.0);
}

vec3 toneAgxLite(vec3 x) {
    x = max(x, 0.0);
    vec3 m = x / (x + 0.85);
    return clamp(pow(m, vec3(0.92)) * 1.06, 0.0, 1.0);
}

void main() {
    vec3 col = texture(uColorTex, vUv).rgb;

    // FXAA-lite edge smoothing
    if (uFxaaOn == 1) {
        vec3 cN = texture(uColorTex, vUv + vec2(0.0, uTexel.y)).rgb;
        vec3 cS = texture(uColorTex, vUv - vec2(0.0, uTexel.y)).rgb;
        vec3 cE = texture(uColorTex, vUv + vec2(uTexel.x, 0.0)).rgb;
        vec3 cW = texture(uColorTex, vUv - vec2(uTexel.x, 0.0)).rgb;
        float lM = luma(col);
        float lMin = min(lM, min(min(luma(cN), luma(cS)), min(luma(cE), luma(cW))));
        float lMax = max(lM, max(max(luma(cN), luma(cS)), max(luma(cE), luma(cW))));
        float range = lMax - lMin;
        if (range > max(0.045, lMax * 0.12)) {
            vec3 blur = (cN + cS + cE + cW) * 0.25;
            col = mix(col, blur, clamp(range * 1.6, 0.0, 0.65));
        }
    }

    // Light Depth-Edge SSAO approximation
    if (uSsaoOn == 1 && uSsaoStr > 0.01) {
        float d0 = texture(uDepthTex, vUv).r;
        if (d0 < 0.999) {
            float occ = 0.0;
            vec2 offs[4] = vec2[4](
                vec2(uTexel.x * 2.5, 0.0), vec2(-uTexel.x * 2.5, 0.0),
                vec2(0.0, uTexel.y * 2.5), vec2(0.0, -uTexel.y * 2.5)
            );
            for (int i = 0; i < 4; i++) {
                float d1 = texture(uDepthTex, vUv + offs[i]).r;
                float diff = d0 - d1;
                if (diff > 0.0005 && diff < 0.03) occ += diff * 40.0;
            }
            col *= (1.0 - clamp(occ * 0.22 * uSsaoStr, 0.0, 0.55));
        }
    }

    // Light Bloom (threshold + 8-tap glow)
    if (uBloomOn == 1 && uBloomStr > 0.01) {
        vec3 glow = vec3(0.0);
        vec2 bo[8] = vec2[8](
            vec2(2.0, 0.0), vec2(-2.0, 0.0), vec2(0.0, 2.0), vec2(0.0, -2.0),
            vec2(4.0, 4.0), vec2(-4.0, 4.0), vec2(4.0, -4.0), vec2(-4.0, -4.0)
        );
        for (int i = 0; i < 8; i++) {
            vec3 s = texture(uColorTex, vUv + bo[i] * uTexel).rgb;
            float br = max(luma(s) - 0.72, 0.0);
            glow += s * br;
        }
        col += (glow / 8.0) * uBloomStr * 1.6;
    }

    // Exposure & Color Balance
    col *= uExposure;
    col *= uCb;

    // Tone Mapping
    if (uToneMap == 1) {
        col = toneAces(col);
    } else if (uToneMap == 2) {
        col = toneAgxLite(col);
    } else {
        col = clamp(col, 0.0, 1.0);
    }

    // Vignette
    if (uVig > 0.001) {
        float dist = length(vUv - vec2(0.5)) * 1.414;
        col *= 1.0 - smoothstep(0.45, 1.15, dist) * uVig;
    }

    fragColor = vec4(col, 1.0);
}
"#;

const MESH_VS: &str = r#"#version 300 es
precision highp float;
layout(location = 0) in vec3 aPos;
layout(location = 1) in vec3 aNormal;
layout(location = 2) in vec2 aUv;
layout(location = 4) in vec3 aVColor;
layout(location = 5) in vec4 aBoneIdx;
layout(location = 6) in vec4 aBoneW;
layout(location = 7) in vec4 aInstXform;
layout(location = 8) in float aInstScale;

uniform mat4 uMvp;
uniform mat4 uModel;
uniform mat3 uNormalMat;
uniform mat4 uLightSpace;
uniform int uSkinned;
uniform mat4 uBones[48];
uniform int uInstanced;

out vec3 vWorldPos;
out vec3 vNormal;
out vec2 vUv;
out vec3 vColor;
out vec4 vShadowCoord;

void main() {
    vec3 pos = aPos;
    vec3 nrm = aNormal;
    if (uSkinned != 0) {
        float wsum = aBoneW.x + aBoneW.y + aBoneW.z + aBoneW.w;
        mat4 skinM = mat4(1.0);
        if (wsum > 0.0001) {
            skinM = uBones[int(aBoneIdx.x + 0.5)] * aBoneW.x
                  + uBones[int(aBoneIdx.y + 0.5)] * aBoneW.y
                  + uBones[int(aBoneIdx.z + 0.5)] * aBoneW.z
                  + uBones[int(aBoneIdx.w + 0.5)] * aBoneW.w;
            if (wsum < 0.999) {
                skinM += mat4(1.0) * (1.0 - wsum);
            }
        }
        pos = (skinM * vec4(aPos, 1.0)).xyz;
        nrm = mat3(skinM) * aNormal;
    }
    if (uInstanced != 0) {
        float c = cos(aInstXform.w);
        float s = sin(aInstXform.w);
        float sc = aInstScale;
        vec3 p_sc = pos * sc;
        pos = vec3(p_sc.x * c + p_sc.z * s, p_sc.y, -p_sc.x * s + p_sc.z * c) + aInstXform.xyz;
        nrm = vec3(nrm.x * c + nrm.z * s, nrm.y, -nrm.x * s + nrm.z * c);
    }
    vec4 wp = uModel * vec4(pos, 1.0);
    vWorldPos = wp.xyz;
    vNormal = normalize(uNormalMat * nrm);
    vUv = aUv;
    vColor = aVColor;
    vShadowCoord = uLightSpace * wp;
    gl_Position = uMvp * vec4(pos, 1.0);
}
"#;

fn build_mesh_fs(shader_hook: &str) -> String {
    let template = r#"#version 300 es
precision highp float;
in vec3 vWorldPos;
in vec3 vNormal;
in vec2 vUv;
in vec3 vColor;
in vec4 vShadowCoord;

uniform vec3 uEye;
uniform vec3 uBaseColor;
uniform float uMetallic;
uniform float uRoughness;
uniform float uAlpha;
uniform int uAlphaMode;
uniform float uAlphaCutoff;
uniform vec3 uEmission;
uniform float uAoStrength;
uniform float uNormStrength;
uniform int uProcKind;
uniform float uProcScale;
uniform vec3 uProcC2;
uniform int uMode; // 0=Solid, 1=Material PBR, 2=X-Ray, 3=MatCapClay, 4=MatCapChrome
uniform vec3 uLightDir;
uniform vec3 uLightColor;
uniform vec3 uFillColor;
uniform vec3 uSkyIrr;
uniform vec3 uGndIrr;
uniform int uSelected;
uniform mat3 uViewRot;
uniform int uUseTex;
uniform sampler2D uBaseTex;
uniform int uUseNormTex;
uniform sampler2D uNormTex;
uniform int uUseEnvTex;
uniform sampler2D uEnvTex;
uniform sampler2D uShadowMap;
uniform int uShadowOn;
uniform int uShadowCatcher;
uniform int uLightCount;
uniform vec4 uLightPosType[8];
uniform vec4 uLightDirAng[8];
uniform vec4 uLightColInt[8];

out vec4 fragColor;

float hash21(vec2 p) {
    p = fract(p * vec2(123.34, 456.21));
    p += dot(p, p + 45.32);
    return fract(p.x * p.y);
}

float procNoise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    float a = hash21(i);
    float b = hash21(i + vec2(1.0, 0.0));
    float c = hash21(i + vec2(0.0, 1.0));
    float d = hash21(i + vec2(1.0, 1.0));
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

float procVoronoi(vec2 p) {
    vec2 n = floor(p);
    vec2 f = fract(p);
    float md = 1.0;
    for (int j = -1; j <= 1; j++) {
        for (int i = -1; i <= 1; i++) {
            vec2 g = vec2(float(i), float(j));
            vec2 o = vec2(hash21(n + g), hash21(n + g + 17.3));
            vec2 r = g + o - f;
            md = min(md, dot(r, r));
        }
    }
    return sqrt(md);
}

float sampleProcedural(int kind, vec2 uv, float scale) {
    vec2 p = uv * scale;
    if (kind == 1) return procNoise(p) * 0.65 + procNoise(p * 2.1) * 0.35;
    if (kind == 2) return clamp(procVoronoi(p), 0.0, 1.0);
    if (kind == 3) {
        vec2 c = floor(p);
        return mod(c.x + c.y, 2.0);
    }
    if (kind == 4) return clamp(uv.y, 0.0, 1.0);
    if (kind == 5) {
        float row = floor(p.y);
        float px = p.x + mod(row, 2.0) * 0.5;
        vec2 bf = fract(vec2(px, p.y));
        float mx = step(0.06, bf.x) * step(bf.x, 0.94);
        float my = step(0.10, bf.y) * step(bf.y, 0.90);
        return mx * my;
    }
    if (kind == 6) return sin(p.x * 3.14159 + procNoise(p * 0.8) * 3.5) * 0.5 + 0.5;
    return 0.0;
}

float calcShadow(vec3 N, vec3 L) {
    if (uShadowOn == 0) return 1.0;
    vec3 proj = vShadowCoord.xyz / max(vShadowCoord.w, 1e-5);
    proj = proj * 0.5 + 0.5;
    if (proj.x < 0.0 || proj.x > 1.0 || proj.y < 0.0 || proj.y > 1.0 || proj.z > 1.0) return 1.0;
    float bias = max(0.0025 * (1.0 - dot(N, L)), 0.0008);
    vec2 ts = vec2(1.0) / vec2(textureSize(uShadowMap, 0));
    float sh = 0.0;
    for (int y = -1; y <= 1; y++) {
        for (int x = -1; x <= 1; x++) {
            float d = texture(uShadowMap, proj.xy + vec2(float(x), float(y)) * ts * 1.35).r;
            sh += (proj.z - bias <= d) ? 1.0 : 0.0;
        }
    }
    return sh / 9.0;
}

vec3 evalGGX(vec3 N, vec3 V, vec3 L, vec3 albedo, float metal, float rough, vec3 radiance) {
    float ndl = max(dot(N, L), 0.0);
    if (ndl <= 0.0) return vec3(0.0);
    float ndv = max(dot(N, V), 1e-4);
    vec3 H = normalize(L + V);
    float ndh = max(dot(N, H), 0.0);
    float vdh = max(dot(V, H), 0.0);
    float a = rough * rough;
    float a2 = max(a * a, 0.002);
    float denom = ndh * ndh * (a2 - 1.0) + 1.0;
    float D = a2 / (3.14159265 * denom * denom + 1e-5);
    float k = ((rough + 1.0) * (rough + 1.0)) / 8.0;
    float G = (ndv / (ndv * (1.0 - k) + k)) * (ndl / (ndl * (1.0 - k) + k));
    vec3 F0 = mix(vec3(0.04), albedo, metal);
    vec3 F = F0 + (1.0 - F0) * pow(1.0 - vdh, 5.0);
    vec3 spec = (D * G * F) / max(4.0 * ndv * ndl, 1e-4);
    vec3 kD = (1.0 - F) * (1.0 - metal);
    vec3 diff = kD * albedo / 3.14159265;
    return (diff + spec) * radiance * ndl;
}

vec3 sampleEnvDir(vec3 R) {
    if (uUseEnvTex == 1) {
        float u = atan(R.x, R.z) / 6.2831853 + 0.5;
        float v = acos(clamp(R.y, -1.0, 1.0)) / 3.14159265;
        return texture(uEnvTex, vec2(u, v)).rgb;
    }
    return mix(uGndIrr, uSkyIrr * 1.4, clamp(R.y * 0.5 + 0.5, 0.0, 1.0));
}

void main() {
    vec3 N = normalize(vNormal);
    if (!gl_FrontFacing) N = -N;

    if (uShadowCatcher == 1) {
        float sh = calcShadow(N, normalize(uLightDir));
        float a = (1.0 - sh) * 0.58;
        fragColor = vec4(0.02, 0.02, 0.03, a);
        return;
    }

    vec3 V = normalize(uEye - vWorldPos);
    vec3 L = normalize(uLightDir);
    vec3 L2 = normalize(vec3(-0.7, 0.35, -0.55));
    vec3 H = normalize(L + V);
    float ndv = max(dot(N, V), 0.0);
    float rim = pow(1.0 - ndv, 3.0);

    vec3 albedo = uBaseColor * vColor;
    float outAlpha = uAlpha;
    if (uUseTex == 1) {
        vec4 texCol = texture(uBaseTex, vUv);
        albedo = texCol.rgb * vColor;
        outAlpha *= texCol.a;
    }
    if (uProcKind > 0) {
        float pv = sampleProcedural(uProcKind, vUv, uProcScale);
        albedo = mix(uProcC2, albedo, pv);
        if (uNormStrength > 0.01) {
            float e = 0.008;
            float px = sampleProcedural(uProcKind, vUv + vec2(e, 0.0), uProcScale) - pv;
            float py = sampleProcedural(uProcKind, vUv + vec2(0.0, e), uProcScale) - pv;
            vec3 dpdx = dFdx(vWorldPos);
            vec3 dpdy = dFdy(vWorldPos);
            vec3 r1 = cross(dpdy, N);
            vec3 r2 = cross(N, dpdx);
            float det = dot(dpdx, r1);
            if (abs(det) > 1e-6) {
                vec3 surfGrad = sign(det) * (px * r1 + py * r2);
                N = normalize(N - surfGrad * uNormStrength * 0.35);
            }
        }
    }
    if (uUseNormTex == 1 && uNormStrength > 0.01) {
        vec3 nm = texture(uNormTex, vUv).rgb * 2.0 - 1.0;
        vec3 dpdx = dFdx(vWorldPos);
        vec3 dpdy = dFdy(vWorldPos);
        vec2 duvdx = dFdx(vUv);
        vec2 duvdy = dFdy(vUv);
        vec3 T = normalize(dpdx * duvdy.y - dpdy * duvdx.y + 1e-6);
        vec3 B = normalize(cross(N, T));
        vec3 pert = normalize(T * (nm.x * uNormStrength) + B * (nm.y * uNormStrength) + N * max(nm.z, 0.1));
        N = pert;
    }

    float metal = clamp(uMetallic, 0.0, 1.0);
    float rough = clamp(uRoughness, 0.05, 1.0);
    vec3 emission = uEmission;

    // __SHADER_GRAPH_HOOK__

    if (uAlphaMode == 1 && outAlpha < uAlphaCutoff) {
        discard;
    }

    float shadow = calcShadow(N, L);
    float ndl = max(dot(N, L), 0.0);
    float ndl2 = max(dot(N, L2), 0.0);
    vec3 hemi = mix(uGndIrr, uSkyIrr, N.y * 0.5 + 0.5) * mix(1.0, 0.72, uAoStrength * 0.45);

    vec3 color;
    if (uMode == 0) {
        float wrap = max((dot(N, L) + 0.35) / 1.35, 0.0);
        float spec = pow(max(dot(N, H), 0.0), 28.0) * 0.25 * shadow;
        vec3 base = (uUseTex == 1 || uProcKind > 0) ? albedo : mix(albedo, vec3(0.80, 0.80, 0.82), 0.25);
        color = base * (hemi * 0.9 + uLightColor * wrap * 0.82 * (0.45 + 0.55 * shadow) + uFillColor * ndl2 * 0.32)
              + vec3(spec)
              + rim * vec3(0.14, 0.15, 0.18)
              + emission;
    } else if (uMode == 1) {
        // Cook-Torrance GGX PBR + IBL + Multi-Light Loop + Soft Shadows
        vec3 direct = evalGGX(N, V, L, albedo, metal, rough, uLightColor * 2.2) * shadow;
        direct += evalGGX(N, V, L2, albedo, metal, rough, uFillColor * 0.85);
        for (int i = 0; i < 8; i++) {
            if (i >= uLightCount) break;
            vec3 lp = uLightPosType[i].xyz;
            int lt = int(uLightPosType[i].w + 0.5);
            vec3 ldir = normalize(uLightDirAng[i].xyz);
            float spotCos = uLightDirAng[i].w;
            vec3 lcol = uLightColInt[i].rgb * uLightColInt[i].a;
            if (lt == 0) {
                direct += evalGGX(N, V, -ldir, albedo, metal, rough, lcol) * shadow;
            } else {
                vec3 toL = lp - vWorldPos;
                float dist = max(length(toL), 0.2);
                vec3 Lv = toL / dist;
                float atten = 1.0 / (1.0 + 0.14 * dist + 0.06 * dist * dist);
                if (lt == 2) {
                    float theta = dot(-Lv, ldir);
                    float cone = smoothstep(spotCos - 0.12, spotCos + 0.04, theta);
                    atten *= cone;
                } else if (lt == 3) {
                    atten *= max(dot(-Lv, ldir), 0.0) * 1.35;
                }
                direct += evalGGX(N, V, Lv, albedo, metal, rough, lcol * atten);
            }
        }
        vec3 R = reflect(-V, N);
        vec3 F0 = mix(vec3(0.04), albedo, metal);
        vec3 F = F0 + (max(vec3(1.0 - rough), F0) - F0) * pow(1.0 - ndv, 5.0);
        vec3 iblDiff = (1.0 - F) * (1.0 - metal) * albedo * hemi * 1.1;
        vec3 iblSpec = sampleEnvDir(R) * F * mix(1.0, 0.22, rough);
        color = direct + iblDiff + iblSpec + emission;
    } else if (uMode == 3) {
        vec3 vn = normalize(uViewRot * N);
        vec2 mc = vn.xy * 0.5 + 0.5;
        float dome = clamp(dot(vn, normalize(vec3(-0.32, 0.48, 0.82))), 0.0, 1.0);
        float back = clamp(dot(vn, normalize(vec3(0.55, -0.35, 0.55))), 0.0, 1.0);
        float spec = pow(clamp(dot(vn, normalize(vec3(-0.22, 0.45, 0.86))), 0.0, 1.0), 18.0);
        color = mix(vec3(0.28, 0.11, 0.08), vec3(0.68, 0.31, 0.22), smoothstep(0.0, 0.75, dome))
              + vec3(0.95, 0.68, 0.56) * pow(dome, 2.2) * 0.38
              + vec3(0.22, 0.15, 0.14) * back * 0.5
              + vec3(1.0, 0.90, 0.82) * spec * 0.22
              + vec3(0.25, 0.18, 0.16) * (1.0 - smoothstep(0.0, 0.85, length(mc - 0.5) * 2.0)) * 0.12;
    } else if (uMode == 4) {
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
        color = uBaseColor * (0.45 + 0.55 * ndl) + vec3(0.22, 0.28, 0.38) * f + emission;
    }

    if (uSelected == 1 && uMode != 2) {
        color += vec3(0.06, 0.025, 0.0) * rim;
    }

    fragColor = vec4(max(color, vec3(0.0)), (uAlphaMode == 2) ? outAlpha : ((uMode == 2) ? uAlpha : 1.0));
}
"#;
    template.replace("// __SHADER_GRAPH_HOOK__", shader_hook)
}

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

fn build_grid_data(up_axis: UpAxis, style: i32) -> Vec<f32> {
    let mut data = Vec::new();
    let half = 64i32;
    let is_roblox = style == 1;
    let minor = if is_roblox {
        [0.44, 0.48, 0.54, 0.55]
    } else {
        [0.34, 0.35, 0.38, 0.42]
    };
    let major = if is_roblox {
        [0.28, 0.32, 0.38, 0.80]
    } else {
        [0.46, 0.48, 0.52, 0.68]
    };
    let x_col = [0.88, 0.25, 0.25, 0.90];
    let z_col = [0.26, 0.52, 0.94, 0.90];
    let y_col = [0.34, 0.86, 0.28, 0.90];

    let max_r = half as f32;
    let seg_step = 4i32;

    let push_faded_axis = |d: &mut Vec<f32>, is_u: bool, fixed: f32, base: [f32; 4]| {
        let mut s = -half;
        while s < half {
            let s0 = s as f32;
            let s1 = (s + seg_step).min(half) as f32;
            let r0 = (fixed * fixed + s0 * s0).sqrt();
            let r1 = (fixed * fixed + s1 * s1).sqrt();
            let f0 = (1.0 - (r0 / max_r).clamp(0.0, 1.0)).powf(2.0);
            let f1 = (1.0 - (r1 / max_r).clamp(0.0, 1.0)).powf(2.0);
            if f0 > 0.004 || f1 > 0.004 {
                let (p0, p1) = match (up_axis, is_u) {
                    (UpAxis::YUp, true) => (Vec3::new(s0, 0.0, fixed), Vec3::new(s1, 0.0, fixed)),
                    (UpAxis::YUp, false) => (Vec3::new(fixed, 0.0, s0), Vec3::new(fixed, 0.0, s1)),
                    (UpAxis::ZUp, true) => (Vec3::new(s0, fixed, 0.0), Vec3::new(s1, fixed, 0.0)),
                    (UpAxis::ZUp, false) => (Vec3::new(fixed, s0, 0.0), Vec3::new(fixed, s1, 0.0)),
                };
                d.extend_from_slice(&[p0.x, p0.y, p0.z, base[0], base[1], base[2], base[3] * f0]);
                d.extend_from_slice(&[p1.x, p1.y, p1.z, base[0], base[1], base[2], base[3] * f1]);
            }
            s += seg_step;
        }
    };

    for i in -half..=half {
        let f = i as f32;
        if i == 0 {
            push_faded_axis(&mut data, true, 0.0, x_col);
            push_faded_axis(&mut data, false, 0.0, if up_axis == UpAxis::YUp { z_col } else { y_col });
        } else {
            let c = if i % 4 == 0 { major } else { minor };
            push_faded_axis(&mut data, true, f, c);
            push_faded_axis(&mut data, false, f, c);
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
        let base_fs = build_mesh_fs("");
        let mesh_id = link_program(MESH_VS, &base_fs)?;
        let shadow_id = link_program(SHADOW_VS, SHADOW_FS)?;
        let post_id = link_program(POST_VS, POST_FS)?;
        let line_id = link_program(LINE_VS, LINE_FS)?;
        let outline_id = link_program(OUTLINE_VS, OUTLINE_FS)?;
        let bg_id = link_program(BG_VS, BG_FS)?;

        let mesh_prog = MeshProgram::from_id(mesh_id);

        let shadow_prog = ShadowProgram {
            id: shadow_id,
            u_mvp: uniform_loc(shadow_id, "uMvp"),
        };

        let post_prog = PostProgram {
            id: post_id,
            u_color_tex: uniform_loc(post_id, "uColorTex"),
            u_depth_tex: uniform_loc(post_id, "uDepthTex"),
            u_texel: uniform_loc(post_id, "uTexel"),
            u_tone_map: uniform_loc(post_id, "uToneMap"),
            u_exposure: uniform_loc(post_id, "uExposure"),
            u_bloom_on: uniform_loc(post_id, "uBloomOn"),
            u_bloom_str: uniform_loc(post_id, "uBloomStr"),
            u_ssao_on: uniform_loc(post_id, "uSsaoOn"),
            u_ssao_str: uniform_loc(post_id, "uSsaoStr"),
            u_vig: uniform_loc(post_id, "uVig"),
            u_fxaa_on: uniform_loc(post_id, "uFxaaOn"),
            u_cb: uniform_loc(post_id, "uCb"),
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
            u_env_mode: uniform_loc(bg_id, "uEnvMode"),
            u_sun_dir: uniform_loc(bg_id, "uSunDir"),
            u_turbidity: uniform_loc(bg_id, "uTurbidity"),
            u_exposure: uniform_loc(bg_id, "uExposure"),
            u_cam_fwd: uniform_loc(bg_id, "uCamFwd"),
            u_cam_right: uniform_loc(bg_id, "uCamRight"),
            u_cam_up: uniform_loc(bg_id, "uCamUp"),
            u_aspect_tan: uniform_loc(bg_id, "uAspectTan"),
            u_env_tex: uniform_loc(bg_id, "uEnvTex"),
            u_has_env: uniform_loc(bg_id, "uHasEnv"),
        };

        let mut bg_vao = 0;
        unsafe { glGenVertexArrays(1, &mut bg_vao) };

        let grid_data = build_grid_data(UpAxis::YUp, 0);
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
        let (light_gizmo_vao, light_gizmo_vbo, _) = create_line_vao(&[]);

        // Shadow catcher ground quad (Y-up plane at y = 0)
        let s = 14.0f32;
        let catcher_data: [f32; 18] = [
            -s, 0.0, -s, s, 0.0, -s, s, 0.0, s,
            -s, 0.0, -s, s, 0.0, s, -s, 0.0, s,
        ];
        let (catcher_vao, catcher_vbo, _) = create_pos3_vao(&catcher_data);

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

        log_info("OpenGL ES 3.0 PBR Renderer v1.1.0 initialized successfully");

        Ok(Self {
            mesh_prog,
            shader_cache: HashMap::new(),
            shadow_prog,
            post_prog,
            line_prog,
            outline_prog,
            bg_prog,
            bg_vao,
            grid_vao,
            grid_vbo,
            grid_count,
            last_grid_up_axis: Some((UpAxis::YUp, 0)),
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
            light_gizmo_vao,
            light_gizmo_vbo,
            catcher_vao,
            catcher_vbo,
            shadow_fbo: 0,
            shadow_tex: 0,
            shadow_size: 0,
            pp_fbo: 0,
            pp_color_tex: 0,
            pp_depth_tex: 0,
            pp_w: 0,
            pp_h: 0,
            hdr_tex: 0,
            hdr_rev: 0,
            checker_tex,
            gpu_textures: HashMap::new(),
            pbr_textures: HashMap::new(),
            norm_textures: HashMap::new(),
            vcol_vbos: HashMap::new(),
            skin_vbos: HashMap::new(),
            weight_vbos: HashMap::new(),
            inst_vbos: HashMap::new(),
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

    fn upload_mip_texture(existing: GLuint, width: u32, height: u32, pixels: &[u8], clamp: bool) -> GLuint {
        unsafe {
            let mut tex = existing;
            if tex == 0 {
                glGenTextures(1, &mut tex);
            }
            let wrap = if clamp { GL_CLAMP_TO_EDGE } else { GL_REPEAT } as GLint;
            glBindTexture(GL_TEXTURE_2D, tex);
            glPixelStorei(GL_UNPACK_ALIGNMENT, 1);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR_MIPMAP_LINEAR as GLint);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR as GLint);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, wrap);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, wrap);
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
            glGenerateMipmap(GL_TEXTURE_2D);
            glBindTexture(GL_TEXTURE_2D, 0);
            tex
        }
    }

    fn ensure_shadow_fbo(&mut self, size: u32) -> bool {
        let s = size.clamp(512, 2048);
        if self.shadow_fbo != 0 && self.shadow_size == s {
            return true;
        }
        unsafe {
            if self.shadow_fbo != 0 {
                glDeleteFramebuffers(1, &self.shadow_fbo);
                self.shadow_fbo = 0;
            }
            if self.shadow_tex != 0 {
                glDeleteTextures(1, &self.shadow_tex);
                self.shadow_tex = 0;
            }
            glGenTextures(1, &mut self.shadow_tex);
            glBindTexture(GL_TEXTURE_2D, self.shadow_tex);
            glTexImage2D(
                GL_TEXTURE_2D,
                0,
                GL_DEPTH_COMPONENT24 as GLint,
                s as GLsizei,
                s as GLsizei,
                0,
                GL_DEPTH_COMPONENT,
                GL_UNSIGNED_INT,
                ptr::null(),
            );
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_NEAREST as GLint);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST as GLint);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE as GLint);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE as GLint);
            glGenFramebuffers(1, &mut self.shadow_fbo);
            glBindFramebuffer(GL_FRAMEBUFFER, self.shadow_fbo);
            glFramebufferTexture2D(GL_FRAMEBUFFER, GL_DEPTH_ATTACHMENT, GL_TEXTURE_2D, self.shadow_tex, 0);
            let none = GL_NONE;
            glDrawBuffers(1, &none);
            let ok = glCheckFramebufferStatus(GL_FRAMEBUFFER) == GL_FRAMEBUFFER_COMPLETE;
            glBindFramebuffer(GL_FRAMEBUFFER, 0);
            glBindTexture(GL_TEXTURE_2D, 0);
            if ok {
                self.shadow_size = s;
            } else {
                glDeleteFramebuffers(1, &self.shadow_fbo);
                glDeleteTextures(1, &self.shadow_tex);
                self.shadow_fbo = 0;
                self.shadow_tex = 0;
                self.shadow_size = 0;
            }
            ok
        }
    }

    fn ensure_pp_fbo(&mut self, w: GLsizei, h: GLsizei) -> bool {
        if w <= 0 || h <= 0 {
            return false;
        }
        if self.pp_fbo != 0 && self.pp_w == w && self.pp_h == h {
            return true;
        }
        unsafe {
            if self.pp_fbo != 0 {
                glDeleteFramebuffers(1, &self.pp_fbo);
                self.pp_fbo = 0;
            }
            if self.pp_color_tex != 0 {
                glDeleteTextures(1, &self.pp_color_tex);
                self.pp_color_tex = 0;
            }
            if self.pp_depth_tex != 0 {
                glDeleteTextures(1, &self.pp_depth_tex);
                self.pp_depth_tex = 0;
            }
            glGenTextures(1, &mut self.pp_color_tex);
            glBindTexture(GL_TEXTURE_2D, self.pp_color_tex);
            glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA as GLint, w, h, 0, GL_RGBA, GL_UNSIGNED_BYTE, ptr::null());
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR as GLint);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR as GLint);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE as GLint);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE as GLint);

            glGenTextures(1, &mut self.pp_depth_tex);
            glBindTexture(GL_TEXTURE_2D, self.pp_depth_tex);
            glTexImage2D(GL_TEXTURE_2D, 0, GL_DEPTH_COMPONENT24 as GLint, w, h, 0, GL_DEPTH_COMPONENT, GL_UNSIGNED_INT, ptr::null());
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_NEAREST as GLint);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST as GLint);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE as GLint);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE as GLint);

            glGenFramebuffers(1, &mut self.pp_fbo);
            glBindFramebuffer(GL_FRAMEBUFFER, self.pp_fbo);
            glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, self.pp_color_tex, 0);
            glFramebufferTexture2D(GL_FRAMEBUFFER, GL_DEPTH_ATTACHMENT, GL_TEXTURE_2D, self.pp_depth_tex, 0);
            let ok = glCheckFramebufferStatus(GL_FRAMEBUFFER) == GL_FRAMEBUFFER_COMPLETE;
            glBindFramebuffer(GL_FRAMEBUFFER, 0);
            glBindTexture(GL_TEXTURE_2D, 0);
            if ok {
                self.pp_w = w;
                self.pp_h = h;
            } else {
                glDeleteFramebuffers(1, &self.pp_fbo);
                glDeleteTextures(1, &self.pp_color_tex);
                glDeleteTextures(1, &self.pp_depth_tex);
                self.pp_fbo = 0;
                self.pp_color_tex = 0;
                self.pp_depth_tex = 0;
                self.pp_w = 0;
                self.pp_h = 0;
            }
            ok
        }
    }

    fn get_cached_mesh_prog(&mut self, preset: u8) -> &MeshProgram {
        if preset == 0 {
            return &self.mesh_prog;
        }
        let g = ShaderGraph::from_preset(preset);
        let (hash, hook) = g.compile_glsl_hook();
        if hook.is_empty() {
            return &self.mesh_prog;
        }
        if !self.shader_cache.contains_key(&hash) {
            let fs = build_mesh_fs(hook);
            if let Ok(pid) = link_program(MESH_VS, &fs) {
                log_info(&format!("Shader Cache compiled '{}' (#{hash:08x})", g.name));
                self.shader_cache.insert(hash, MeshProgram::from_id(pid));
            } else {
                return &self.mesh_prog;
            }
        }
        self.shader_cache.get(&hash).unwrap_or(&self.mesh_prog)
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
        self.pbr_textures.retain(|id, &mut (_, tex)| {
            if alive_ids.contains(id) {
                true
            } else {
                unsafe { glDeleteTextures(1, &tex) };
                false
            }
        });
        self.norm_textures.retain(|id, &mut (_, tex)| {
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
        self.skin_vbos.retain(|id, &mut (_, b_idx, b_w)| {
            if alive_ids.contains(id) && engine.rig.skins.contains_key(id) {
                true
            } else {
                unsafe {
                    glDeleteBuffers(1, &b_idx);
                    glDeleteBuffers(1, &b_w);
                }
                false
            }
        });
        self.weight_vbos.retain(|id, &mut (_, vbo)| {
            if alive_ids.contains(id) && engine.rig.wp_active && engine.rig.skins.contains_key(id) {
                true
            } else {
                unsafe { glDeleteBuffers(1, &vbo) };
                false
            }
        });
        self.inst_vbos.retain(|id, &mut (_, vbo, _)| {
            if alive_ids.contains(id) && engine.sim.gpu_instances.contains_key(id) {
                true
            } else {
                unsafe { glDeleteBuffers(1, &vbo) };
                false
            }
        });
        if let Some(ref hdr) = engine.env.hdr_env {
            if self.hdr_rev != hdr.revision {
                self.hdr_tex = Self::upload_mip_texture(self.hdr_tex, hdr.width, hdr.height, &hdr.env_rgba, true);
                self.hdr_rev = hdr.revision;
            }
        }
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
            if let Some(ref ptex) = obj.pbr_tex {
                let need_tex = self
                    .pbr_textures
                    .get(&obj.id)
                    .is_none_or(|&(rev, _)| rev != ptex.revision);
                if need_tex {
                    let prev = self.pbr_textures.get(&obj.id).map(|&(_, id)| id).unwrap_or(0);
                    let id = Self::upload_mip_texture(prev, ptex.width, ptex.height, &ptex.pixels, false);
                    self.pbr_textures.insert(obj.id, (ptex.revision, id));
                }
            }
            if let Some(ref ntex) = obj.normal_tex {
                let need_tex = self
                    .norm_textures
                    .get(&obj.id)
                    .is_none_or(|&(rev, _)| rev != ntex.revision);
                if need_tex {
                    let prev = self.norm_textures.get(&obj.id).map(|&(_, id)| id).unwrap_or(0);
                    let id = Self::upload_mip_texture(prev, ntex.width, ntex.height, &ntex.pixels, false);
                    self.norm_textures.insert(obj.id, (ntex.revision, id));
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
            if let Some(skin) = engine.rig.skins.get(&obj.id) {
                if skin.idx.len() == obj.mesh.vertices.len() && !skin.idx.is_empty() {
                    let need_sk = self
                        .skin_vbos
                        .get(&obj.id)
                        .is_none_or(|&(rev, _, _)| rev != skin.revision);
                    if need_sk {
                        let (b_idx, b_w) = self.skin_vbos.get(&obj.id).map(|&(_, a, b)| (a, b)).unwrap_or_else(|| {
                            let (mut a, mut b) = (0, 0);
                            unsafe {
                                glGenBuffers(1, &mut a);
                                glGenBuffers(1, &mut b);
                            }
                            (a, b)
                        });
                        let idx_f: Vec<[f32; 4]> = skin
                            .idx
                            .iter()
                            .map(|ix| [ix[0] as f32, ix[1] as f32, ix[2] as f32, ix[3] as f32])
                            .collect();
                        unsafe {
                            glBindBuffer(GL_ARRAY_BUFFER, b_idx);
                            glBufferData(
                                GL_ARRAY_BUFFER,
                                (idx_f.len() * size_of::<[f32; 4]>()) as GLsizeiptr,
                                idx_f.as_ptr() as *const c_void,
                                GL_DYNAMIC_DRAW,
                            );
                            glBindBuffer(GL_ARRAY_BUFFER, b_w);
                            glBufferData(
                                GL_ARRAY_BUFFER,
                                (skin.w.len() * size_of::<[f32; 4]>()) as GLsizeiptr,
                                skin.w.as_ptr() as *const c_void,
                                GL_DYNAMIC_DRAW,
                            );
                        }
                        self.skin_vbos.insert(obj.id, (skin.revision, b_idx, b_w));
                    }
                }
            }
            if let Some((hrev, heat)) = engine.weight_heat_for(obj.id) {
                if heat.len() == obj.mesh.vertices.len() && !heat.is_empty() {
                    let need_h = self
                        .weight_vbos
                        .get(&obj.id)
                        .is_none_or(|&(rev, _)| rev != hrev);
                    if need_h {
                        let vbo = self.weight_vbos.get(&obj.id).map(|&(_, b)| b).unwrap_or_else(|| {
                            let mut b = 0;
                            unsafe { glGenBuffers(1, &mut b) };
                            b
                        });
                        unsafe {
                            glBindBuffer(GL_ARRAY_BUFFER, vbo);
                            glBufferData(
                                GL_ARRAY_BUFFER,
                                (heat.len() * size_of::<[f32; 3]>()) as GLsizeiptr,
                                heat.as_ptr() as *const c_void,
                                GL_DYNAMIC_DRAW,
                            );
                        }
                        self.weight_vbos.insert(obj.id, (hrev, vbo));
                    }
                }
            }
            if let Some((irev, data)) = engine.sim.gpu_instances.get(&obj.id) {
                let need_i = self
                    .inst_vbos
                    .get(&obj.id)
                    .is_none_or(|&(rev, _, _)| rev != *irev);
                if need_i && !data.is_empty() {
                    let vbo = self.inst_vbos.get(&obj.id).map(|&(_, b, _)| b).unwrap_or_else(|| {
                        let mut b = 0;
                        unsafe { glGenBuffers(1, &mut b) };
                        b
                    });
                    unsafe {
                        glBindBuffer(GL_ARRAY_BUFFER, vbo);
                        glBufferData(
                            GL_ARRAY_BUFFER,
                            (data.len() * size_of::<[f32; 5]>()) as GLsizeiptr,
                            data.as_ptr() as *const c_void,
                            GL_DYNAMIC_DRAW,
                        );
                    }
                    self.inst_vbos.insert(obj.id, (*irev, vbo, data.len()));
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

        let (mut light_dir, mut light_col, fill_col, bg_top, bg_bot) = match engine.light_preset {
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

        // Override key directional light from Procedural Sky or HDRI dominant sun
        if engine.env.env_mode == EnvMode::ProceduralSky {
            light_dir = engine.env.sky.sun_direction();
            let elev = light_dir.y.max(0.0);
            light_col = [1.0, 0.72 + 0.26 * elev, 0.45 + 0.50 * elev];
        } else if engine.env.env_mode == EnvMode::Hdri {
            if let Some(ref hdr) = engine.env.hdr_env {
                light_dir = hdr.dominant_dir;
            }
        }

        // Gather up to 8 real scene lights from the Outliner
        let mut l_pos_type = [0.0f32; 32];
        let mut l_dir_ang = [0.0f32; 32];
        let mut l_col_int = [0.0f32; 32];
        let mut l_count = 0usize;
        let mut light_gizmo_verts: Vec<f32> = Vec::new();
        for obj in &engine.scene.objects {
            if !engine.scene.is_object_effectively_visible(obj) {
                continue;
            }
            let Some(ref ld) = obj.light else {
                continue;
            };
            let wm = engine.scene.world_matrix(obj.id);
            let wp = Vec3::new(wm.m[12], wm.m[13], wm.m[14]);
            let (_, wq, _) = wm.decompose_trs();
            let fwd = wq.rotate_vec(Vec3::new(0.0, 0.0, -1.0)).normalized_or(Vec3::new(0.0, -1.0, 0.0));
            if l_count < 8 {
                let b = l_count * 4;
                l_pos_type[b] = wp.x;
                l_pos_type[b + 1] = wp.y;
                l_pos_type[b + 2] = wp.z;
                l_pos_type[b + 3] = ld.kind as i32 as f32;

                l_dir_ang[b] = fwd.x;
                l_dir_ang[b + 1] = fwd.y;
                l_dir_ang[b + 2] = fwd.z;
                l_dir_ang[b + 3] = ld.spot_angle_deg.to_radians().cos();

                l_col_int[b] = ld.color[0];
                l_col_int[b + 1] = ld.color[1];
                l_col_int[b + 2] = ld.color[2];
                l_col_int[b + 3] = ld.intensity;
                if ld.kind == LightKind::Directional && l_count == 0 {
                    light_dir = (-fwd).normalized_or(light_dir);
                    light_col = ld.color;
                }
                l_count += 1;
            }
            // Wireframe Light Gizmo
            let gc = [ld.color[0], ld.color[1], ld.color[2], 0.92];
            match ld.kind {
                LightKind::Directional => {
                    push_line(&mut light_gizmo_verts, wp, wp + fwd * 1.6, gc);
                    push_circle(&mut light_gizmo_verts, wp, Vec3::X, Vec3::Z, 0.34, 16, gc);
                }
                LightKind::Point => {
                    push_diamond(&mut light_gizmo_verts, wp, 0.36, gc);
                }
                LightKind::Spot => {
                    let cone_len = 1.4;
                    let cone_r = cone_len * ld.spot_angle_deg.to_radians().tan().min(1.6);
                    let ref_v = if fwd.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
                    let u = fwd.cross(ref_v).normalized_or(Vec3::X);
                    let v = fwd.cross(u).normalized_or(Vec3::Z);
                    let end = wp + fwd * cone_len;
                    push_circle(&mut light_gizmo_verts, end, u, v, cone_r, 16, gc);
                    for a in [0.0f32, PI * 0.5, PI, PI * 1.5] {
                        push_line(&mut light_gizmo_verts, wp, end + (u * a.cos() + v * a.sin()) * cone_r, gc);
                    }
                }
                LightKind::Area => {
                    let hs = (ld.area_size * 0.5).clamp(0.25, 4.0);
                    let u = wq.rotate_vec(Vec3::X).normalized_or(Vec3::X) * hs;
                    let v = wq.rotate_vec(Vec3::Y).normalized_or(Vec3::Y) * hs;
                    let c0 = wp - u - v;
                    let c1 = wp + u - v;
                    let c2 = wp + u + v;
                    let c3 = wp - u + v;
                    push_line(&mut light_gizmo_verts, c0, c1, gc);
                    push_line(&mut light_gizmo_verts, c1, c2, gc);
                    push_line(&mut light_gizmo_verts, c2, c3, gc);
                    push_line(&mut light_gizmo_verts, c3, c0, gc);
                    push_line(&mut light_gizmo_verts, wp, wp + fwd * 1.0, gc);
                }
            }
        }

        // Pre-compile active object shader graph presets into Shader Cache before borrowing
        let unique_presets: Vec<u8> = engine.scene.objects.iter().map(|o| o.shader_preset).collect();
        for p in unique_presets {
            let _ = self.get_cached_mesh_prog(p);
        }

        let (sky_irr, gnd_irr) = if engine.env.env_mode == EnvMode::Hdri {
            if let Some(ref hdr) = engine.env.hdr_env {
                (hdr.sky_irradiance, hdr.ground_irradiance)
            } else {
                ([0.36, 0.40, 0.48], [0.14, 0.14, 0.16])
            }
        } else if engine.env.env_mode == EnvMode::ProceduralSky {
            let elev = light_dir.y.max(0.05);
            ([0.30 + 0.25 * elev, 0.36 + 0.22 * elev, 0.50 + 0.18 * elev], [0.16, 0.15, 0.13])
        } else {
            ([0.34, 0.36, 0.42], [0.14, 0.14, 0.16])
        };

        // Light-space matrix for Directional Shadow Map
        let light_eye = light_dir * 12.0;
        let light_up = if light_dir.y.abs() > 0.92 { Vec3::Z } else { Vec3::Y };
        let light_view = Mat4::look_at(light_eye, Vec3::ZERO, light_up);
        let light_proj = Mat4::ortho(-7.5, 7.5, -7.5, 7.5, 0.5, 28.0);
        let light_space = light_proj * light_view;

        let shadows_ready = engine.env.pp.shadow_enabled && self.ensure_shadow_fbo(engine.env.pp.shadow_res);
        let use_pp = self.ensure_pp_fbo(w, h);

        unsafe {
            // 0. Shadow Map depth pass
            if shadows_ready {
                let s = self.shadow_size as GLsizei;
                glBindFramebuffer(GL_FRAMEBUFFER, self.shadow_fbo);
                glViewport(0, 0, s, s);
                glClear(GL_DEPTH_BUFFER_BIT);
                glColorMask(GL_FALSE, GL_FALSE, GL_FALSE, GL_FALSE);
                glEnable(GL_DEPTH_TEST);
                glEnable(GL_CULL_FACE);
                glCullFace(GL_FRONT);
                glUseProgram(self.shadow_prog.id);
                for obj in &engine.scene.objects {
                    if !engine.scene.is_object_effectively_visible(obj) || obj.light.is_some() || engine.rig.cameras.contains_key(&obj.id) {
                        continue;
                    }
                    let key = Arc::as_ptr(&obj.mesh) as usize;
                    let Some(gpu) = self.gpu_meshes.get(&key) else {
                        continue;
                    };
                    let model = engine.scene.world_matrix(obj.id);
                    let lmvp = light_space * model;
                    glUniformMatrix4fv(self.shadow_prog.u_mvp, 1, GL_FALSE, lmvp.m.as_ptr());
                    glBindVertexArray(gpu.vao);
                    glDrawElements(GL_TRIANGLES, gpu.index_count, GL_UNSIGNED_INT, ptr::null());
                }
                glBindVertexArray(0);
                glDisable(GL_CULL_FACE);
                glColorMask(GL_TRUE, GL_TRUE, GL_TRUE, GL_TRUE);
            }

            // Bind offscreen Post-Process FBO (or default framebuffer on fallback)
            let (bg_top_eff, bg_bot_eff) = if engine.viewport_style == 1 {
                ([0.38, 0.65, 0.94], [0.84, 0.92, 0.98])
            } else {
                (bg_top, bg_bot)
            };
            glBindFramebuffer(GL_FRAMEBUFFER, if use_pp { self.pp_fbo } else { 0 });
            glViewport(0, 0, w, h);
            glClearColor(bg_bot_eff[0], bg_bot_eff[1], bg_bot_eff[2], 1.0);
            glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);

            // 1. Background (Studio / Procedural Sky / HDRI / Transparent)
            glDisable(GL_DEPTH_TEST);
            glDepthMask(GL_FALSE);
            glUseProgram(self.bg_prog.id);
            glUniform3f(self.bg_prog.u_top, bg_top_eff[0], bg_top_eff[1], bg_top_eff[2]);
            glUniform3f(self.bg_prog.u_bottom, bg_bot_eff[0], bg_bot_eff[1], bg_bot_eff[2]);
            glUniform1i(self.bg_prog.u_env_mode, engine.env.env_mode as i32);
            glUniform3f(self.bg_prog.u_sun_dir, light_dir.x, light_dir.y, light_dir.z);
            glUniform1f(self.bg_prog.u_turbidity, engine.env.sky.turbidity);
            glUniform1f(self.bg_prog.u_exposure, engine.env.sky.exposure);
            glUniform3f(self.bg_prog.u_cam_fwd, cam_fwd.x, cam_fwd.y, cam_fwd.z);
            glUniform3f(self.bg_prog.u_cam_right, cam_right.x, cam_right.y, cam_right.z);
            glUniform3f(self.bg_prog.u_cam_up, cam_up.x, cam_up.y, cam_up.z);
            let tan_half = (engine.camera.fovy_deg.to_radians() * 0.5).tan();
            let aspect = (w as f32 / h.max(1) as f32).max(0.1);
            glUniform2f(self.bg_prog.u_aspect_tan, tan_half * aspect, tan_half);
            if self.hdr_tex != 0 {
                glActiveTexture(GL_TEXTURE3);
                glBindTexture(GL_TEXTURE_2D, self.hdr_tex);
                glUniform1i(self.bg_prog.u_env_tex, 3);
                glUniform1i(self.bg_prog.u_has_env, 1);
            } else {
                glUniform1i(self.bg_prog.u_has_env, 0);
            }
            glBindVertexArray(self.bg_vao);
            glDrawArrays(GL_TRIANGLES, 0, 3);
            glBindVertexArray(0);
            glDepthMask(GL_TRUE);
            glEnable(GL_DEPTH_TEST);

            // 2. Dynamic infinite horizon floor grid (cached by up_axis + viewport_style)
            if engine.show_grid {
                let grid_key = (engine.camera.up_axis, engine.viewport_style);
                if self.last_grid_up_axis != Some(grid_key) {
                    let gdata = build_grid_data(engine.camera.up_axis, engine.viewport_style);
                    glBindBuffer(GL_ARRAY_BUFFER, self.grid_vbo);
                    glBufferData(
                        GL_ARRAY_BUFFER,
                        (gdata.len() * size_of::<f32>()) as GLsizeiptr,
                        gdata.as_ptr() as *const c_void,
                        GL_DYNAMIC_DRAW,
                    );
                    self.grid_count = (gdata.len() / 7) as GLsizei;
                    self.last_grid_up_axis = Some(grid_key);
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

            // 3b. Solid / Material PBR / X-Ray / MatCap fill pass + Shadow Catcher
            if engine.shading != ShadingMode::Wireframe {
                let is_xray = engine.shading == ShadingMode::XRay;
                if is_xray {
                    glDepthMask(GL_FALSE);
                } else {
                    glEnable(GL_POLYGON_OFFSET_FILL);
                    glPolygonOffset(1.0, 1.0);
                }

                let shader_mode = match engine.shading {
                    ShadingMode::Solid => 0,
                    ShadingMode::Material => 1,
                    ShadingMode::XRay => 2,
                    ShadingMode::MatCapClay => 3,
                    ShadingMode::MatCapChrome => 4,
                    ShadingMode::Wireframe => 0,
                };
                let vm = engine.camera.view_matrix();
                let view_rot3 = [
                    vm.m[0], vm.m[1], vm.m[2],
                    vm.m[4], vm.m[5], vm.m[6],
                    vm.m[8], vm.m[9], vm.m[10],
                ];

                // Bind global textures (Shadow Map on unit 2, HDRI Env on unit 3)
                if shadows_ready {
                    glActiveTexture(GL_TEXTURE2);
                    glBindTexture(GL_TEXTURE_2D, self.shadow_tex);
                }
                if self.hdr_tex != 0 {
                    glActiveTexture(GL_TEXTURE3);
                    glBindTexture(GL_TEXTURE_2D, self.hdr_tex);
                }

                for obj in &engine.scene.objects {
                    if !engine.scene.is_object_effectively_visible(obj)
                        || (engine.rig.cam_view && engine.rig.active_cam == Some(obj.id))
                        || engine.rig.cameras.contains_key(&obj.id)
                    {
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

                    // Pick cached Shader Graph program (falls back to base mesh_prog)
                    let prog = if obj.shader_preset > 0 {
                        let g = ShaderGraph::from_preset(obj.shader_preset);
                        let (hash, _) = g.compile_glsl_hook();
                        self.shader_cache.get(&hash).unwrap_or(&self.mesh_prog)
                    } else {
                        &self.mesh_prog
                    };

                    glUseProgram(prog.id);
                    glUniform3f(prog.u_eye, eye.x, eye.y, eye.z);
                    glUniform3f(prog.u_light_dir, light_dir.x, light_dir.y, light_dir.z);
                    glUniform3f(prog.u_light_color, light_col[0], light_col[1], light_col[2]);
                    glUniform3f(prog.u_fill_color, fill_col[0], fill_col[1], fill_col[2]);
                    glUniform3f(prog.u_sky_irr, sky_irr[0], sky_irr[1], sky_irr[2]);
                    glUniform3f(prog.u_gnd_irr, gnd_irr[0], gnd_irr[1], gnd_irr[2]);
                    glUniform1i(prog.u_mode, shader_mode);
                    glUniformMatrix3fv(prog.u_view_rot, 1, GL_FALSE, view_rot3.as_ptr());
                    glUniformMatrix4fv(prog.u_light_space, 1, GL_FALSE, light_space.m.as_ptr());
                    glUniform1i(prog.u_shadow_map, 2);
                    glUniform1i(prog.u_shadow_on, if shadows_ready { 1 } else { 0 });
                    glUniform1i(prog.u_shadow_catcher, 0);
                    glUniform1i(prog.u_env_tex, 3);
                    glUniform1i(prog.u_use_env_tex, if self.hdr_tex != 0 && engine.env.env_mode == EnvMode::Hdri { 1 } else { 0 });
                    glUniform1i(prog.u_light_count, l_count as GLint);
                    if l_count > 0 {
                        glUniform4fv(prog.u_light_pos_type, l_count as GLsizei, l_pos_type.as_ptr());
                        glUniform4fv(prog.u_light_dir_ang, l_count as GLsizei, l_dir_ang.as_ptr());
                        glUniform4fv(prog.u_light_col_int, l_count as GLsizei, l_col_int.as_ptr());
                    }

                    let mvp = vp * model;
                    let nmat = model.normal_mat3();
                    let mat = &obj.material;
                    glUniformMatrix4fv(prog.u_mvp, 1, GL_FALSE, mvp.m.as_ptr());
                    glUniformMatrix4fv(prog.u_model, 1, GL_FALSE, model.m.as_ptr());
                    glUniformMatrix3fv(prog.u_normal_mat, 1, GL_FALSE, nmat.as_ptr());
                    glUniform3f(prog.u_base_color, mat.base_color[0], mat.base_color[1], mat.base_color[2]);
                    glUniform1f(prog.u_metallic, mat.metallic);
                    glUniform1f(prog.u_roughness, mat.roughness);
                    glUniform1f(prog.u_alpha, if is_xray { 0.42 } else { mat.alpha });
                    glUniform1i(prog.u_alpha_mode, mat.alpha_mode as i32);
                    glUniform1f(prog.u_alpha_cutoff, mat.alpha_cutoff);
                    glUniform3f(
                        prog.u_emission,
                        mat.emission[0] * mat.emission_strength,
                        mat.emission[1] * mat.emission_strength,
                        mat.emission[2] * mat.emission_strength,
                    );
                    glUniform1f(prog.u_ao_strength, mat.ao_strength);
                    glUniform1f(prog.u_norm_strength, mat.normal_strength);
                    glUniform1i(prog.u_proc_kind, mat.proc_kind as i32);
                    glUniform1f(prog.u_proc_scale, mat.proc_scale);
                    glUniform3f(prog.u_proc_c2, mat.proc_color2[0], mat.proc_color2[1], mat.proc_color2[2]);
                    glUniform1i(prog.u_selected, if engine.scene.is_selected(obj.id) { 1 } else { 0 });

                    // Base Color Texture: Checker > Paint Texture > Imported PBR Texture
                    let tex_id = if engine.show_uv_checker {
                        self.checker_tex
                    } else if let Some(&(_, tid)) = self.gpu_textures.get(&obj.id) {
                        tid
                    } else if let Some(&(_, tid)) = self.pbr_textures.get(&obj.id) {
                        tid
                    } else {
                        0
                    };
                    if tex_id != 0 {
                        glActiveTexture(GL_TEXTURE0);
                        glBindTexture(GL_TEXTURE_2D, tex_id);
                        glUniform1i(prog.u_base_tex, 0);
                        glUniform1i(prog.u_use_tex, 1);
                    } else {
                        glUniform1i(prog.u_use_tex, 0);
                    }

                    // Normal Map on unit 1
                    if let Some(&(_, ntid)) = self.norm_textures.get(&obj.id) {
                        glActiveTexture(GL_TEXTURE1);
                        glBindTexture(GL_TEXTURE_2D, ntid);
                        glUniform1i(prog.u_norm_tex, 1);
                        glUniform1i(prog.u_use_norm_tex, 1);
                    } else {
                        glUniform1i(prog.u_use_norm_tex, 0);
                    }

                    // GPU Linear Blend Skinning (Phase 12)
                    let mut skinned_on = false;
                    if let (Some(&(_, b_idx, b_w)), Some(bmats)) =
                        (self.skin_vbos.get(&obj.id), engine.skin_matrices_for(obj.id))
                    {
                        if !bmats.is_empty() && prog.u_skinned >= 0 && prog.u_bones >= 0 {
                            let mut flat = [0.0f32; 48 * 16];
                            let n = bmats.len().min(48);
                            for i in 0..n {
                                flat[i * 16..(i + 1) * 16].copy_from_slice(&bmats[i].m);
                            }
                            glUniform1i(prog.u_skinned, 1);
                            glUniformMatrix4fv(prog.u_bones, n as GLsizei, GL_FALSE, flat.as_ptr());
                            glBindVertexArray(gpu.vao);
                            glBindBuffer(GL_ARRAY_BUFFER, b_idx);
                            glEnableVertexAttribArray(5);
                            glVertexAttribPointer(5, 4, GL_FLOAT, GL_FALSE, 0, ptr::null());
                            glBindBuffer(GL_ARRAY_BUFFER, b_w);
                            glEnableVertexAttribArray(6);
                            glVertexAttribPointer(6, 4, GL_FLOAT, GL_FALSE, 0, ptr::null());
                            skinned_on = true;
                        }
                    }
                    if !skinned_on && prog.u_skinned >= 0 {
                        glUniform1i(prog.u_skinned, 0);
                    }

                    glBindVertexArray(gpu.vao);
                    if !skinned_on {
                        glDisableVertexAttribArray(5);
                        glDisableVertexAttribArray(6);
                    }
                    if let Some(&(_, wb)) = self.weight_vbos.get(&obj.id) {
                        glBindBuffer(GL_ARRAY_BUFFER, wb);
                        glEnableVertexAttribArray(4);
                        glVertexAttribPointer(4, 3, GL_FLOAT, GL_FALSE, 0, ptr::null());
                        glUniform1i(prog.u_use_tex, 0);
                    } else if let Some(&(_, vb)) = self.vcol_vbos.get(&obj.id) {
                        glBindBuffer(GL_ARRAY_BUFFER, vb);
                        glEnableVertexAttribArray(4);
                        glVertexAttribPointer(4, 3, GL_FLOAT, GL_FALSE, 0, ptr::null());
                    } else {
                        glDisableVertexAttribArray(4);
                        glVertexAttrib3f(4, 1.0, 1.0, 1.0);
                    }
                    if let Some(&(_, ivbo, icount)) = self.inst_vbos.get(&obj.id) {
                        if prog.u_instanced >= 0 && icount > 0 {
                            glUniform1i(prog.u_instanced, 1);
                            glBindBuffer(GL_ARRAY_BUFFER, ivbo);
                            glEnableVertexAttribArray(7);
                            glVertexAttribPointer(7, 4, GL_FLOAT, GL_FALSE, 20, ptr::null());
                            glVertexAttribDivisor(7, 1);
                            glEnableVertexAttribArray(8);
                            glVertexAttribPointer(8, 1, GL_FLOAT, GL_FALSE, 20, 16 as *const c_void);
                            glVertexAttribDivisor(8, 1);
                            glDrawElementsInstanced(GL_TRIANGLES, gpu.index_count, GL_UNSIGNED_INT, ptr::null(), icount as GLsizei);
                            glVertexAttribDivisor(7, 0);
                            glVertexAttribDivisor(8, 0);
                            glDisableVertexAttribArray(7);
                            glDisableVertexAttribArray(8);
                            glUniform1i(prog.u_instanced, 0);
                        } else {
                            glDrawElements(GL_TRIANGLES, gpu.index_count, GL_UNSIGNED_INT, ptr::null());
                        }
                    } else {
                        if prog.u_instanced >= 0 {
                            glUniform1i(prog.u_instanced, 0);
                        }
                        glDrawElements(GL_TRIANGLES, gpu.index_count, GL_UNSIGNED_INT, ptr::null());
                    }
                }

                // Shadow Catcher ground plane
                if engine.env.pp.shadow_catcher && shadows_ready {
                    let cmodel = if engine.camera.up_axis == UpAxis::ZUp {
                        crate::math::Quat::from_euler_xyz(PI * 0.5, 0.0, 0.0).to_mat4()
                    } else {
                        Mat4::IDENTITY
                    };
                    let cmvp = vp * cmodel;
                    let prog = &self.mesh_prog;
                    glUseProgram(prog.id);
                    glUniformMatrix4fv(prog.u_mvp, 1, GL_FALSE, cmvp.m.as_ptr());
                    glUniformMatrix4fv(prog.u_model, 1, GL_FALSE, cmodel.m.as_ptr());
                    glUniformMatrix3fv(prog.u_normal_mat, 1, GL_FALSE, cmodel.normal_mat3().as_ptr());
                    glUniformMatrix4fv(prog.u_light_space, 1, GL_FALSE, light_space.m.as_ptr());
                    glUniform3f(prog.u_light_dir, light_dir.x, light_dir.y, light_dir.z);
                    glUniform1i(prog.u_shadow_map, 2);
                    glUniform1i(prog.u_shadow_on, 1);
                    glUniform1i(prog.u_shadow_catcher, 1);
                    if prog.u_skinned >= 0 {
                        glUniform1i(prog.u_skinned, 0);
                    }
                    glDisableVertexAttribArray(4);
                    glDisableVertexAttribArray(5);
                    glDisableVertexAttribArray(6);
                    glVertexAttrib3f(4, 1.0, 1.0, 1.0);
                    glDepthMask(GL_FALSE);
                    glBindVertexArray(self.catcher_vao);
                    glDrawArrays(GL_TRIANGLES, 0, 6);
                    glDepthMask(GL_TRUE);
                    glUniform1i(prog.u_shadow_catcher, 0);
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
                    if !engine.scene.is_object_effectively_visible(obj)
                        || engine.rig.cameras.contains_key(&obj.id)
                    {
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
            glViewport(w - triad_size - pad, h - triad_size - (pad * 10), triad_size, triad_size);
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

            // 5b. Light & Camera Gizmo wireframes
            for (&cid, cam_obj) in &engine.rig.cameras {
                if engine.rig.cam_view && engine.rig.active_cam == Some(cid) {
                    continue;
                }
                let Some(obj) = engine.scene.find(cid) else { continue };
                if !engine.scene.is_object_effectively_visible(obj) {
                    continue;
                }
                let wm = engine.scene.world_matrix(cid);
                let sel = engine.scene.is_selected(cid);
                let col = if sel { [1.0, 0.72, 0.22, 1.0] } else { [0.68, 0.78, 0.92, 0.9] };
                let apex = wm.transform_point(Vec3::ZERO);
                let d = 0.75;
                let hh = d * (cam_obj.fovy_deg().to_radians() * 0.5).tan();
                let hw = hh * (w as f32 / h.max(1) as f32).clamp(0.4, 2.4);
                let c0 = wm.transform_point(Vec3::new(-hw, -hh, -d));
                let c1 = wm.transform_point(Vec3::new(hw, -hh, -d));
                let c2 = wm.transform_point(Vec3::new(hw, hh, -d));
                let c3 = wm.transform_point(Vec3::new(-hw, hh, -d));
                for (a, b) in [(apex, c0), (apex, c1), (apex, c2), (apex, c3), (c0, c1), (c1, c2), (c2, c3), (c3, c0)] {
                    push_line(&mut light_gizmo_verts, a, b, col);
                }
                let up0 = wm.transform_point(Vec3::new(-hw * 0.5, hh + 0.04, -d));
                let up1 = wm.transform_point(Vec3::new(hw * 0.5, hh + 0.04, -d));
                let up2 = wm.transform_point(Vec3::new(0.0, hh + 0.24, -d));
                push_line(&mut light_gizmo_verts, up0, up1, col);
                push_line(&mut light_gizmo_verts, up1, up2, col);
                push_line(&mut light_gizmo_verts, up2, up0, col);
            }
            if !light_gizmo_verts.is_empty() {
                glViewport(0, 0, w, h);
                glBindBuffer(GL_ARRAY_BUFFER, self.light_gizmo_vbo);
                glBufferData(
                    GL_ARRAY_BUFFER,
                    (light_gizmo_verts.len() * size_of::<f32>()) as GLsizeiptr,
                    light_gizmo_verts.as_ptr() as *const c_void,
                    GL_DYNAMIC_DRAW,
                );
                glUseProgram(self.line_prog.id);
                glUniformMatrix4fv(self.line_prog.u_mvp, 1, GL_FALSE, vp.m.as_ptr());
                glUniform1f(self.line_prog.u_alpha, 0.92);
                glLineWidth(2.2);
                glBindVertexArray(self.light_gizmo_vao);
                glDrawArrays(GL_LINES, 0, (light_gizmo_verts.len() / 7) as GLsizei);
                glBindVertexArray(0);
            }

            // 5c. Armature Bone Display (octahedral wireframes, optional X-Ray)
            for (&aid, arm) in &engine.rig.armatures {
                let Some(obj) = engine.scene.find(aid) else { continue };
                if !engine.scene.is_object_effectively_visible(obj) {
                    continue;
                }
                let wm = engine.scene.world_matrix(aid);
                let mats = arm.pose_matrices();
                let mut bverts: Vec<f32> = Vec::new();
                let arm_sel = engine.active_armature_id() == Some(aid);
                for (i, b) in arm.bones.iter().enumerate() {
                    let m = wm * mats[i];
                    let len = b.length();
                    let w_rad = (len * 0.14).clamp(0.03, 0.18);
                    let head = m.transform_point(Vec3::ZERO);
                    let mid = m.transform_point(Vec3::new(0.0, len * 0.25, 0.0));
                    let tail = m.transform_point(Vec3::new(0.0, len, 0.0));
                    let p0 = m.transform_point(Vec3::new(w_rad, len * 0.25, 0.0));
                    let p1 = m.transform_point(Vec3::new(0.0, len * 0.25, w_rad));
                    let p2 = m.transform_point(Vec3::new(-w_rad, len * 0.25, 0.0));
                    let p3 = m.transform_point(Vec3::new(0.0, len * 0.25, -w_rad));
                    let is_act = arm_sel && i == arm.active_bone;
                    let col = if is_act {
                        [1.0, 0.65, 0.15, 1.0]
                    } else if arm_sel {
                        [0.32, 0.92, 0.96, 0.95]
                    } else {
                        [0.75, 0.80, 0.86, 0.85]
                    };
                    for &(a, c) in &[
                        (head, p0), (head, p1), (head, p2), (head, p3),
                        (tail, p0), (tail, p1), (tail, p2), (tail, p3),
                        (p0, p1), (p1, p2), (p2, p3), (p3, p0),
                        (head, mid),
                    ] {
                        push_line(&mut bverts, a, c, col);
                    }
                    push_diamond(&mut bverts, head, w_rad * 0.45, col);
                    if b.parent >= 0 && (b.parent as usize) < mats.len() {
                        let pm = wm * mats[b.parent as usize];
                        let pl = arm.bones[b.parent as usize].length();
                        let ptail = pm.transform_point(Vec3::new(0.0, pl, 0.0));
                        if (ptail - head).length() > 0.02 {
                            push_line(&mut bverts, ptail, head, [0.95, 0.95, 0.95, 0.45]);
                        }
                    }
                }
                if !bverts.is_empty() {
                    if arm.xray {
                        glDisable(GL_DEPTH_TEST);
                    }
                    glViewport(0, 0, w, h);
                    glBindBuffer(GL_ARRAY_BUFFER, self.light_gizmo_vbo);
                    glBufferData(
                        GL_ARRAY_BUFFER,
                        (bverts.len() * size_of::<f32>()) as GLsizeiptr,
                        bverts.as_ptr() as *const c_void,
                        GL_DYNAMIC_DRAW,
                    );
                    glUseProgram(self.line_prog.id);
                    glUniformMatrix4fv(self.line_prog.u_mvp, 1, GL_FALSE, vp.m.as_ptr());
                    glUniform1f(self.line_prog.u_alpha, 0.96);
                    glLineWidth(2.6);
                    glBindVertexArray(self.light_gizmo_vao);
                    glDrawArrays(GL_LINES, 0, (bverts.len() / 7) as GLsizei);
                    glBindVertexArray(0);
                    if arm.xray {
                        glEnable(GL_DEPTH_TEST);
                    }
                }
            }

            // 6. Full-screen Post-Processing pass (offscreen FBO -> screen)
            if use_pp {
                let pp = &engine.env.pp;
                glBindFramebuffer(GL_FRAMEBUFFER, 0);
                glViewport(0, 0, w, h);
                glDisable(GL_DEPTH_TEST);
                glDepthMask(GL_FALSE);
                glUseProgram(self.post_prog.id);
                glActiveTexture(GL_TEXTURE0);
                glBindTexture(GL_TEXTURE_2D, self.pp_color_tex);
                glUniform1i(self.post_prog.u_color_tex, 0);
                glActiveTexture(GL_TEXTURE1);
                glBindTexture(GL_TEXTURE_2D, self.pp_depth_tex);
                glUniform1i(self.post_prog.u_depth_tex, 1);
                glUniform2f(self.post_prog.u_texel, 1.0 / w.max(1) as f32, 1.0 / h.max(1) as f32);
                glUniform1i(self.post_prog.u_tone_map, match pp.tone_map {
                    ToneMapMode::None => 0,
                    ToneMapMode::Aces => 1,
                    ToneMapMode::AgxLite => 2,
                });
                glUniform1f(self.post_prog.u_exposure, pp.exposure);
                glUniform1i(self.post_prog.u_bloom_on, if pp.bloom_enabled { 1 } else { 0 });
                glUniform1f(self.post_prog.u_bloom_str, pp.bloom_strength);
                glUniform1i(self.post_prog.u_ssao_on, if pp.ssao_enabled { 1 } else { 0 });
                glUniform1f(self.post_prog.u_ssao_str, pp.ssao_strength);
                glUniform1f(self.post_prog.u_vig, pp.vignette_strength);
                glUniform1i(self.post_prog.u_fxaa_on, if pp.fxaa_enabled { 1 } else { 0 });
                glUniform3f(self.post_prog.u_cb, pp.color_balance[0], pp.color_balance[1], pp.color_balance[2]);
                glBindVertexArray(self.bg_vao);
                glDrawArrays(GL_TRIANGLES, 0, 3);
                glBindVertexArray(0);
                glDepthMask(GL_TRUE);
                glEnable(GL_DEPTH_TEST);
            } else {
                glViewport(0, 0, w, h);
            }
        }
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        for gpu in self.gpu_meshes.values() {
            gpu.destroy();
        }
        for prog in self.shader_cache.values() {
            unsafe { glDeleteProgram(prog.id) };
        }
        for &(_, tex) in self.gpu_textures.values() {
            unsafe { glDeleteTextures(1, &tex) };
        }
        for &(_, tex) in self.pbr_textures.values() {
            unsafe { glDeleteTextures(1, &tex) };
        }
        for &(_, tex) in self.norm_textures.values() {
            unsafe { glDeleteTextures(1, &tex) };
        }
        for &(_, vbo) in self.vcol_vbos.values() {
            unsafe { glDeleteBuffers(1, &vbo) };
        }
        for &(_, b_idx, b_w) in self.skin_vbos.values() {
            unsafe {
                glDeleteBuffers(1, &b_idx);
                glDeleteBuffers(1, &b_w);
            }
        }
        for &(_, vbo) in self.weight_vbos.values() {
            unsafe { glDeleteBuffers(1, &vbo) };
        }
        for &(_, vbo, _) in self.inst_vbos.values() {
            unsafe { glDeleteBuffers(1, &vbo) };
        }
        unsafe {
            if self.checker_tex != 0 {
                glDeleteTextures(1, &self.checker_tex);
            }
            if self.hdr_tex != 0 {
                glDeleteTextures(1, &self.hdr_tex);
            }
            if self.shadow_fbo != 0 {
                glDeleteFramebuffers(1, &self.shadow_fbo);
            }
            if self.shadow_tex != 0 {
                glDeleteTextures(1, &self.shadow_tex);
            }
            if self.pp_fbo != 0 {
                glDeleteFramebuffers(1, &self.pp_fbo);
            }
            if self.pp_color_tex != 0 {
                glDeleteTextures(1, &self.pp_color_tex);
            }
            if self.pp_depth_tex != 0 {
                glDeleteTextures(1, &self.pp_depth_tex);
            }
            glDeleteProgram(self.mesh_prog.id);
            glDeleteProgram(self.shadow_prog.id);
            glDeleteProgram(self.post_prog.id);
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
            glDeleteVertexArrays(1, &self.light_gizmo_vao);
            glDeleteVertexArrays(1, &self.catcher_vao);
            glDeleteBuffers(1, &self.grid_vbo);
            glDeleteBuffers(1, &self.gizmo_vbo);
            glDeleteBuffers(1, &self.trackball_vbo);
            glDeleteBuffers(1, &self.glyph_vbo);
            glDeleteBuffers(1, &self.cursor_vbo);
            glDeleteBuffers(1, &self.overlay_vbo);
            glDeleteBuffers(1, &self.edit_line_vbo);
            glDeleteBuffers(1, &self.edit_face_vbo);
            glDeleteBuffers(1, &self.triad_vbo);
            glDeleteBuffers(1, &self.light_gizmo_vbo);
            glDeleteBuffers(1, &self.catcher_vbo);
        }
    }
}
