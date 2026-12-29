//! Pure-Rust PBR Metallic-Roughness materials, procedural definitions,
//! Material Slots, Shader Node Graph compiler with cache, and image/mipmap helpers.

use crate::project_brs::fnv1a_32;
use crate::scene::Material;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum AlphaMode {
    Opaque = 0,
    Clip = 1,
    Blend = 2,
}

impl AlphaMode {
    pub fn from_i32(v: i32) -> Self {
        match v {
            1 => Self::Clip,
            2 => Self::Blend,
            _ => Self::Opaque,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ProceduralKind {
    None = 0,
    Noise = 1,
    Voronoi = 2,
    Checker = 3,
    Gradient = 4,
    Brick = 5,
    Wave = 6,
}

impl ProceduralKind {
    pub fn from_i32(v: i32) -> Self {
        match v {
            1 => Self::Noise,
            2 => Self::Voronoi,
            3 => Self::Checker,
            4 => Self::Gradient,
            5 => Self::Brick,
            6 => Self::Wave,
            _ => Self::None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Noise => "Noise",
            Self::Voronoi => "Voronoi",
            Self::Checker => "Checker",
            Self::Gradient => "Gradient",
            Self::Brick => "Brick",
            Self::Wave => "Wave",
        }
    }
}

#[derive(Clone, Debug)]
pub struct MaterialSlot {
    pub name: String,
    pub mat: Material,
    pub shader_preset: u8,
}

impl MaterialSlot {
    pub fn new(name: impl Into<String>, mat: Material) -> Self {
        Self {
            name: name.into(),
            mat,
            shader_preset: 0,
        }
    }
}

/// 8 built-in PBR Material Library presets.
pub fn preset_material(preset_id: i32) -> (&'static str, Material, u8) {
    match preset_id {
        0 => (
            "Metal",
            Material {
                base_color: [0.78, 0.80, 0.84],
                metallic: 0.96,
                roughness: 0.22,
                emission: [0.0, 0.0, 0.0],
                emission_strength: 0.0,
                ao_strength: 1.0,
                normal_strength: 0.4,
                alpha: 1.0,
                alpha_mode: AlphaMode::Opaque,
                alpha_cutoff: 0.5,
                proc_kind: ProceduralKind::Noise,
                proc_scale: 12.0,
                proc_color2: [0.58, 0.62, 0.68],
            },
            0,
        ),
        1 => (
            "Wood",
            Material {
                base_color: [0.56, 0.36, 0.20],
                metallic: 0.0,
                roughness: 0.62,
                emission: [0.0, 0.0, 0.0],
                emission_strength: 0.0,
                ao_strength: 1.0,
                normal_strength: 0.7,
                alpha: 1.0,
                alpha_mode: AlphaMode::Opaque,
                alpha_cutoff: 0.5,
                proc_kind: ProceduralKind::Wave,
                proc_scale: 8.0,
                proc_color2: [0.34, 0.20, 0.10],
            },
            0,
        ),
        2 => (
            "Glass",
            Material {
                base_color: [0.80, 0.93, 0.98],
                metallic: 0.05,
                roughness: 0.08,
                emission: [0.05, 0.10, 0.14],
                emission_strength: 0.15,
                ao_strength: 0.4,
                normal_strength: 0.0,
                alpha: 0.36,
                alpha_mode: AlphaMode::Blend,
                alpha_cutoff: 0.5,
                proc_kind: ProceduralKind::None,
                proc_scale: 4.0,
                proc_color2: [0.95, 0.98, 1.0],
            },
            0,
        ),
        3 => (
            "Plastic",
            Material {
                base_color: [0.86, 0.20, 0.18],
                metallic: 0.0,
                roughness: 0.24,
                emission: [0.0, 0.0, 0.0],
                emission_strength: 0.0,
                ao_strength: 1.0,
                normal_strength: 0.0,
                alpha: 1.0,
                alpha_mode: AlphaMode::Opaque,
                alpha_cutoff: 0.5,
                proc_kind: ProceduralKind::None,
                proc_scale: 4.0,
                proc_color2: [0.75, 0.14, 0.12],
            },
            0,
        ),
        4 => (
            "Concrete",
            Material {
                base_color: [0.56, 0.57, 0.58],
                metallic: 0.0,
                roughness: 0.88,
                emission: [0.0, 0.0, 0.0],
                emission_strength: 0.0,
                ao_strength: 1.0,
                normal_strength: 0.9,
                alpha: 1.0,
                alpha_mode: AlphaMode::Opaque,
                alpha_cutoff: 0.5,
                proc_kind: ProceduralKind::Voronoi,
                proc_scale: 10.0,
                proc_color2: [0.38, 0.39, 0.40],
            },
            0,
        ),
        5 => (
            "Clay",
            Material {
                base_color: [0.74, 0.38, 0.26],
                metallic: 0.0,
                roughness: 0.78,
                emission: [0.0, 0.0, 0.0],
                emission_strength: 0.0,
                ao_strength: 1.0,
                normal_strength: 0.5,
                alpha: 1.0,
                alpha_mode: AlphaMode::Opaque,
                alpha_cutoff: 0.5,
                proc_kind: ProceduralKind::Noise,
                proc_scale: 6.0,
                proc_color2: [0.58, 0.28, 0.18],
            },
            0,
        ),
        6 => (
            "Marble",
            Material {
                base_color: [0.90, 0.89, 0.86],
                metallic: 0.02,
                roughness: 0.18,
                emission: [0.0, 0.0, 0.0],
                emission_strength: 0.0,
                ao_strength: 0.8,
                normal_strength: 0.25,
                alpha: 1.0,
                alpha_mode: AlphaMode::Opaque,
                alpha_cutoff: 0.5,
                proc_kind: ProceduralKind::Wave,
                proc_scale: 5.5,
                proc_color2: [0.32, 0.36, 0.42],
            },
            3,
        ),
        _ => (
            "Fabric",
            Material {
                base_color: [0.24, 0.36, 0.58],
                metallic: 0.0,
                roughness: 0.94,
                emission: [0.0, 0.0, 0.0],
                emission_strength: 0.0,
                ao_strength: 1.0,
                normal_strength: 0.85,
                alpha: 1.0,
                alpha_mode: AlphaMode::Opaque,
                alpha_cutoff: 0.5,
                proc_kind: ProceduralKind::Brick,
                proc_scale: 16.0,
                proc_color2: [0.16, 0.24, 0.42],
            },
            0,
        ),
    }
}

/// Pure-Rust RGBA8 texture with smart mobile downscaling and box-filtered mipmap pyramid.
#[derive(Clone, Debug)]
pub struct ImageTex {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    pub mip_count: u32,
    pub revision: u64,
}

impl ImageTex {
    pub fn from_rgba(width: u32, height: u32, rgba: Vec<u8>, max_dim: u32, revision: u64) -> Result<Self, String> {
        let expected = (width as usize).saturating_mul(height as usize).saturating_mul(4);
        if width == 0 || height == 0 || rgba.len() != expected {
            return Err("Invalid RGBA texture dimensions".to_string());
        }
        let mut tex = Self {
            width,
            height,
            pixels: rgba,
            mip_count: 1,
            revision,
        };
        if max_dim > 0 {
            tex.downscale_if_needed(max_dim);
        }
        tex.mip_count = compute_mip_count(tex.width, tex.height);
        Ok(tex)
    }

    pub fn downscale_if_needed(&mut self, max_dim: u32) {
        while self.width > max_dim || self.height > max_dim {
            let nw = (self.width / 2).max(1);
            let nh = (self.height / 2).max(1);
            let mut out = vec![0u8; (nw * nh * 4) as usize];
            for y in 0..nh {
                for x in 0..nw {
                    let mut acc = [0u32; 4];
                    for dy in 0..2 {
                        for dx in 0..2 {
                            let sx = (x * 2 + dx).min(self.width - 1);
                            let sy = (y * 2 + dy).min(self.height - 1);
                            let si = ((sy * self.width + sx) * 4) as usize;
                            for c in 0..4 {
                                acc[c] += self.pixels[si + c] as u32;
                            }
                        }
                    }
                    let di = ((y * nw + x) * 4) as usize;
                    for c in 0..4 {
                        out[di + c] = (acc[c] / 4) as u8;
                    }
                }
            }
            self.width = nw;
            self.height = nh;
            self.pixels = out;
        }
        self.mip_count = compute_mip_count(self.width, self.height);
    }

    /// Generates CPU-side mipmap levels (level 1..N) for inspection/testing or fallback upload.
    pub fn build_mip_pyramid(&self) -> Vec<(u32, u32, Vec<u8>)> {
        let mut levels = Vec::new();
        let mut cur_w = self.width;
        let mut cur_h = self.height;
        let mut cur = self.pixels.clone();
        while cur_w > 1 || cur_h > 1 {
            let nw = (cur_w / 2).max(1);
            let nh = (cur_h / 2).max(1);
            let mut next = vec![0u8; (nw * nh * 4) as usize];
            for y in 0..nh {
                for x in 0..nw {
                    let mut acc = [0u32; 4];
                    for dy in 0..2 {
                        for dx in 0..2 {
                            let sx = (x * 2 + dx).min(cur_w - 1);
                            let sy = (y * 2 + dy).min(cur_h - 1);
                            let si = ((sy * cur_w + sx) * 4) as usize;
                            for c in 0..4 {
                                acc[c] += cur[si + c] as u32;
                            }
                        }
                    }
                    let di = ((y * nw + x) * 4) as usize;
                    for c in 0..4 {
                        next[di + c] = (acc[c] / 4) as u8;
                    }
                }
            }
            levels.push((nw, nh, next.clone()));
            cur_w = nw;
            cur_h = nh;
            cur = next;
        }
        levels
    }
}

pub fn compute_mip_count(w: u32, h: u32) -> u32 {
    let mut m = w.max(h).max(1);
    let mut c = 1u32;
    while m > 1 {
        m >>= 1;
        c += 1;
    }
    c
}

// ---------------------------------------------------------------------------
// Touch-friendly Shader Node Graph & Dynamic GLSL Codegen (with Shader Cache)
// ---------------------------------------------------------------------------

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ShaderNodeKind {
    TexCoord = 0,
    Procedural = 1,
    Fresnel = 2,
    ColorRamp = 3,
    MixRgb = 4,
    Emission = 5,
    PrincipledOut = 6,
}

#[derive(Clone, Debug)]
pub struct ShaderNode {
    pub id: u32,
    pub kind: ShaderNodeKind,
    pub title: &'static str,
    pub x: f32,
    pub y: f32,
    pub param: f32,
}

#[derive(Copy, Clone, Debug)]
pub struct ShaderLink {
    pub from_id: u32,
    pub to_id: u32,
}

#[derive(Clone, Debug)]
pub struct ShaderGraph {
    pub preset_id: u8,
    pub name: &'static str,
    pub nodes: Vec<ShaderNode>,
    pub links: Vec<ShaderLink>,
}

impl ShaderGraph {
    pub fn from_preset(preset_id: u8) -> Self {
        match preset_id {
            1 => Self {
                preset_id: 1,
                name: "Tooned Gold",
                nodes: vec![
                    ShaderNode { id: 1, kind: ShaderNodeKind::TexCoord, title: "UV/World", x: 0.08, y: 0.25, param: 1.0 },
                    ShaderNode { id: 2, kind: ShaderNodeKind::Fresnel, title: "Fresnel Rim", x: 0.34, y: 0.56, param: 3.2 },
                    ShaderNode { id: 3, kind: ShaderNodeKind::ColorRamp, title: "Gold Ramp", x: 0.58, y: 0.30, param: 0.65 },
                    ShaderNode { id: 4, kind: ShaderNodeKind::PrincipledOut, title: "PBR Output", x: 0.84, y: 0.42, param: 0.0 },
                ],
                links: vec![
                    ShaderLink { from_id: 1, to_id: 3 },
                    ShaderLink { from_id: 2, to_id: 3 },
                    ShaderLink { from_id: 3, to_id: 4 },
                ],
            },
            2 => Self {
                preset_id: 2,
                name: "Lava Glow",
                nodes: vec![
                    ShaderNode { id: 1, kind: ShaderNodeKind::TexCoord, title: "UV/World", x: 0.08, y: 0.30, param: 1.0 },
                    ShaderNode { id: 2, kind: ShaderNodeKind::Procedural, title: "Voronoi", x: 0.32, y: 0.30, param: 7.5 },
                    ShaderNode { id: 3, kind: ShaderNodeKind::Emission, title: "Emissive", x: 0.58, y: 0.52, param: 2.2 },
                    ShaderNode { id: 4, kind: ShaderNodeKind::PrincipledOut, title: "PBR Output", x: 0.84, y: 0.42, param: 0.0 },
                ],
                links: vec![
                    ShaderLink { from_id: 1, to_id: 2 },
                    ShaderLink { from_id: 2, to_id: 3 },
                    ShaderLink { from_id: 3, to_id: 4 },
                ],
            },
            3 => Self {
                preset_id: 3,
                name: "Marble Vein",
                nodes: vec![
                    ShaderNode { id: 1, kind: ShaderNodeKind::TexCoord, title: "UV/World", x: 0.08, y: 0.32, param: 1.0 },
                    ShaderNode { id: 2, kind: ShaderNodeKind::Procedural, title: "Wave/Noise", x: 0.34, y: 0.32, param: 6.0 },
                    ShaderNode { id: 3, kind: ShaderNodeKind::MixRgb, title: "Vein Mix", x: 0.58, y: 0.38, param: 0.55 },
                    ShaderNode { id: 4, kind: ShaderNodeKind::PrincipledOut, title: "PBR Output", x: 0.84, y: 0.42, param: 0.0 },
                ],
                links: vec![
                    ShaderLink { from_id: 1, to_id: 2 },
                    ShaderLink { from_id: 2, to_id: 3 },
                    ShaderLink { from_id: 3, to_id: 4 },
                ],
            },
            4 => Self {
                preset_id: 4,
                name: "Neon Grid",
                nodes: vec![
                    ShaderNode { id: 1, kind: ShaderNodeKind::TexCoord, title: "UV Map", x: 0.08, y: 0.32, param: 1.0 },
                    ShaderNode { id: 2, kind: ShaderNodeKind::Procedural, title: "Grid Mask", x: 0.34, y: 0.28, param: 14.0 },
                    ShaderNode { id: 3, kind: ShaderNodeKind::Emission, title: "Cyan Glow", x: 0.58, y: 0.52, param: 1.8 },
                    ShaderNode { id: 4, kind: ShaderNodeKind::PrincipledOut, title: "PBR Output", x: 0.84, y: 0.42, param: 0.0 },
                ],
                links: vec![
                    ShaderLink { from_id: 1, to_id: 2 },
                    ShaderLink { from_id: 2, to_id: 3 },
                    ShaderLink { from_id: 3, to_id: 4 },
                ],
            },
            5 => Self {
                preset_id: 5,
                name: "Rusty Metal",
                nodes: vec![
                    ShaderNode { id: 1, kind: ShaderNodeKind::TexCoord, title: "World Pos", x: 0.08, y: 0.28, param: 1.0 },
                    ShaderNode { id: 2, kind: ShaderNodeKind::Procedural, title: "Noise Mask", x: 0.32, y: 0.28, param: 9.0 },
                    ShaderNode { id: 3, kind: ShaderNodeKind::MixRgb, title: "Rust Blend", x: 0.58, y: 0.40, param: 0.5 },
                    ShaderNode { id: 4, kind: ShaderNodeKind::PrincipledOut, title: "PBR Output", x: 0.84, y: 0.42, param: 0.0 },
                ],
                links: vec![
                    ShaderLink { from_id: 1, to_id: 2 },
                    ShaderLink { from_id: 2, to_id: 3 },
                    ShaderLink { from_id: 3, to_id: 4 },
                ],
            },
            _ => Self {
                preset_id: 0,
                name: "Default PBR",
                nodes: vec![
                    ShaderNode { id: 1, kind: ShaderNodeKind::TexCoord, title: "UV/World", x: 0.10, y: 0.32, param: 1.0 },
                    ShaderNode { id: 2, kind: ShaderNodeKind::Procedural, title: "Pattern", x: 0.36, y: 0.32, param: 6.0 },
                    ShaderNode { id: 3, kind: ShaderNodeKind::MixRgb, title: "Base Mix", x: 0.60, y: 0.38, param: 1.0 },
                    ShaderNode { id: 4, kind: ShaderNodeKind::PrincipledOut, title: "PBR Output", x: 0.84, y: 0.42, param: 0.0 },
                ],
                links: vec![
                    ShaderLink { from_id: 1, to_id: 2 },
                    ShaderLink { from_id: 2, to_id: 3 },
                    ShaderLink { from_id: 3, to_id: 4 },
                ],
            },
        }
    }

    /// Generates a deterministic cache key (FNV-1a) and GLSL snippet for dynamic shader caching.
    pub fn compile_glsl_hook(&self) -> (u32, &'static str) {
        let mut sig = String::new();
        sig.push_str(self.name);
        for n in &self.nodes {
            sig.push_str(&format!(":{}:{:.2}", n.kind as u8, n.param));
        }
        let hash = fnv1a_32(sig.as_bytes());
        let snippet = match self.preset_id {
            1 => {
                // Tooned Gold
                "float band = floor(clamp(ndv, 0.0, 1.0) * 3.0) / 3.0; albedo = mix(vec3(0.45, 0.28, 0.05), vec3(1.0, 0.80, 0.26), band); emission += vec3(0.45, 0.30, 0.05) * pow(1.0 - ndv, 3.0);"
            }
            2 => {
                // Lava Glow
                "float lv = 1.0 - procVoronoi(vUv * 7.5); float crack = smoothstep(0.55, 0.92, lv); albedo = mix(vec3(0.08, 0.06, 0.06), vec3(0.95, 0.22, 0.02), crack); emission += vec3(1.8, 0.45, 0.04) * crack * crack;"
            }
            3 => {
                // Marble Vein
                "float wn = procNoise(vUv * 5.0); float vein = abs(sin((vUv.x * 6.0 + vUv.y * 4.0 + wn * 2.5) * 3.14159)); albedo = mix(vec3(0.26, 0.28, 0.34), vec3(0.94, 0.93, 0.90), smoothstep(0.06, 0.42, vein));"
            }
            4 => {
                // Neon Grid
                "vec2 gv = abs(fract(vUv * 12.0 - 0.5) - 0.5); float line = 1.0 - smoothstep(0.02, 0.08, min(gv.x, gv.y)); albedo = mix(vec3(0.05, 0.07, 0.12), vec3(0.10, 0.92, 1.0), line); emission += vec3(0.12, 0.88, 1.0) * line * 1.4;"
            }
            5 => {
                // Rusty Metal
                "float rn = procNoise(vUv * 9.0 + vWorldPos.xz * 0.6); float rust = smoothstep(0.42, 0.72, rn); albedo = mix(vec3(0.68, 0.72, 0.76), vec3(0.48, 0.20, 0.09), rust); rough = mix(0.22, 0.90, rust); metal = mix(0.92, 0.05, rust);"
            }
            _ => "",
        };
        (hash, snippet)
    }

    pub fn to_json(&self) -> String {
        let mut s = String::from("{");
        s.push_str(&format!("\"preset\":{},\"name\":\"{}\",\"nodes\":[", self.preset_id, self.name));
        for (i, n) in self.nodes.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            s.push_str(&format!(
                "{{\"id\":{},\"kind\":{},\"title\":\"{}\",\"x\":{:.2},\"y\":{:.2},\"p\":{:.2}}}",
                n.id, n.kind as u8, n.title, n.x, n.y, n.param
            ));
        }
        s.push_str("],\"links\":[");
        for (i, l) in self.links.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            s.push_str(&format!("{{\"from\":{},\"to\":{}}}", l.from_id, l.to_id));
        }
        s.push_str("]}");
        s
    }

    /// v3.6.0: Compiles the node graph into a complete, deterministic GLSL ES 3.0 fragment shader
    /// suitable for live inspection, caching, or custom shader export.
    pub fn compile_full_glsl_es3(&self) -> String {
        let (hash, hook) = self.compile_glsl_hook();
        let mut g = String::with_capacity(2048);
        g.push_str(&format!(
            "#version 300 es\n// Compiled by Blender RS v3.6.0 | Graph: {} | Hash: #{hash:08x}\nprecision highp float;\n\n",
            self.name
        ));
        g.push_str("in vec2 vUv;\nin vec3 vNormal;\nin vec3 vWorldPos;\nuniform vec3 uCamPos;\nuniform vec3 uBaseColor;\nuniform float uMetallic;\nuniform float uRoughness;\nout vec4 FragColor;\n\n");
        g.push_str("float procHash(vec2 p) { return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }\n");
        g.push_str("float procNoise(vec2 p) { vec2 i = floor(p), f = fract(p); vec2 u = f*f*(3.0-2.0*f); return mix(mix(procHash(i), procHash(i+vec2(1,0)), u.x), mix(procHash(i+vec2(0,1)), procHash(i+vec2(1,1)), u.x), u.y); }\n");
        g.push_str("float procVoronoi(vec2 p) { vec2 n = floor(p), f = fract(p); float md = 8.0; for (int j=-1; j<=1; j++) for (int i=-1; i<=1; i++) { vec2 o = vec2(float(i), float(j)); vec2 r = o + procHash(n + o) - f; md = min(md, dot(r, r)); } return sqrt(md); }\n\n");
        g.push_str("void main() {\n");
        g.push_str("    vec3 N = normalize(vNormal);\n");
        g.push_str("    vec3 V = normalize(uCamPos - vWorldPos);\n");
        g.push_str("    float ndv = clamp(dot(N, V), 0.0, 1.0);\n");
        g.push_str("    vec3 albedo = uBaseColor;\n");
        g.push_str("    float metal = uMetallic;\n");
        g.push_str("    float rough = uRoughness;\n");
        g.push_str("    vec3 emission = vec3(0.0);\n\n");
        g.push_str("    // Node evaluations\n");
        for n in &self.nodes {
            match n.kind {
                ShaderNodeKind::TexCoord => {
                    g.push_str(&format!("    vec2 n{}_uv = vUv * {:.2};\n", n.id, n.param.max(0.01)));
                }
                ShaderNodeKind::Procedural => {
                    g.push_str(&format!("    float n{}_val = procNoise(vUv * {:.2});\n", n.id, n.param.max(0.1)));
                }
                ShaderNodeKind::Fresnel => {
                    g.push_str(&format!("    float n{}_rim = pow(1.0 - ndv, {:.2});\n", n.id, n.param.max(0.2)));
                }
                ShaderNodeKind::ColorRamp => {
                    g.push_str(&format!("    vec3 n{}_ramp = mix(albedo * 0.45, albedo * 1.15, smoothstep(0.15, {:.2}, ndv));\n", n.id, n.param.clamp(0.2, 0.99)));
                }
                ShaderNodeKind::MixRgb => {
                    g.push_str(&format!("    albedo = mix(albedo, albedo * 0.85, {:.2});\n", n.param.clamp(0.0, 1.0)));
                }
                ShaderNodeKind::Emission => {
                    g.push_str(&format!("    emission += albedo * {:.2};\n", n.param.max(0.0)));
                }
                ShaderNodeKind::PrincipledOut => {
                    g.push_str(&format!("    // Output node #{}: {} links\n", n.id, self.links.len()));
                }
            }
        }
        if !hook.is_empty() {
            g.push_str(&format!("\n    // Preset shader hook ({})\n    {hook}\n", self.name));
        }
        g.push_str("\n    vec3 L = normalize(vec3(0.55, 0.85, 0.45));\n");
        g.push_str("    float ndl = max(dot(N, L), 0.0);\n");
        g.push_str("    vec3 lit = albedo * (0.22 + 0.78 * ndl) * (1.0 - 0.35 * rough) + emission;\n");
        g.push_str("    lit += vec3(0.95) * metal * pow(max(dot(reflect(-L, N), V), 0.0), mix(64.0, 4.0, rough));\n");
        g.push_str("    FragColor = vec4(pow(clamp(lit, 0.0, 1.0), vec3(1.0 / 2.2)), 1.0);\n");
        g.push_str("}\n");
        g
    }
}
